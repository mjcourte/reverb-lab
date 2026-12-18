//! The plugin: what the host loads, and what it does to a block.

use super::panel::{create, ModulationApp};
use super::params::{configure, ModulationParams, BASE_DAMPING_HZ, MAX_SWEEP_SECS};
use super::sweep::sweep_setting;
use crate::containment::{contain, Contained, Fault};
use crate::meters::Balance;
use crate::units::{set_host_tempo, DEFAULT_TEMPO};
use crate::VENDOR_NAME;
use dsp_core::instrument::engine::{BUTTERWORTH_Q, POST_HP_MIN_HZ, POST_LP_MAX_HZ};
use dsp_core::primitives::multitap::pan_gains;
use dsp_core::{Biquad, DenormalGuard, OnePoleLp, StereoDelay};
use nice_plug::prelude::*;
use nice_plug_egui::EguiEditor;
use std::num::NonZeroU32;
use std::sync::Arc;

/// The panel's name and the host's listing, which are one fact.
pub(super) const TITLE: &str = "BitShop Modulation";

pub struct BitShopModulation {
    params: Arc<ModulationParams>,
    fault: Fault,
    balance: Balance,
    sweep: StereoDelay,
    /// The input, kept so the voices can be heard against it and so the delay reads from a
    /// buffer it is not writing. Allocated in `activate` and never on the audio thread,
    /// which is `dsp-core`'s contract and holds on this side of it too.
    dry: (Vec<f32>, Vec<f32>),
    /// Two biquads a side, on the wet alone. Retuned only when the control moves and reset
    /// when it reaches the end of its range, which is how `Engine` runs its own pair: a
    /// filter nobody asked for should cost nothing and change nothing.
    wet_hp: [Biquad; 2],
    wet_lp: [Biquad; 2],
    wet_hp_hz: f32,
    wet_lp_hz: f32,
    /// The medium's own loss, applied to what is heard rather than only to what
    /// circulates. See the note beside its use in `process`.
    medium_lp: [OnePoleLp; 2],
    medium_lp_hz: f32,
    sample_rate: f32,
}

impl Default for BitShopModulation {
    fn default() -> Self {
        let sample_rate = 48_000.0;
        Self {
            params: Arc::new(ModulationParams::default()),
            fault: Fault::default(),
            balance: Balance::new(),
            sweep: StereoDelay::new(sample_rate, MAX_SWEEP_SECS),
            dry: (Vec::new(), Vec::new()),
            wet_hp: [Biquad::highpass(POST_HP_MIN_HZ, BUTTERWORTH_Q, sample_rate); 2],
            wet_lp: [Biquad::lowpass(POST_LP_MAX_HZ, BUTTERWORTH_Q, sample_rate); 2],
            wet_hp_hz: POST_HP_MIN_HZ,
            wet_lp_hz: POST_LP_MAX_HZ,
            medium_lp: [OnePoleLp::new(BASE_DAMPING_HZ, sample_rate); 2],
            medium_lp_hz: BASE_DAMPING_HZ,
            sample_rate,
        }
    }
}

impl Plugin for BitShopModulation {
    const NAME: &'static str = TITLE;
    const VENDOR: &'static str = VENDOR_NAME;
    const URL: &'static str = env!("CARGO_PKG_HOMEPAGE");
    const EMAIL: &'static str = "";
    const VERSION: &'static str = env!("CARGO_PKG_VERSION");

    const AUDIO_IO_LAYOUTS: &'static [AudioIOLayout] = &[AudioIOLayout {
        main_input_channels: NonZeroU32::new(2),
        main_output_channels: NonZeroU32::new(2),
        ..AudioIOLayout::const_default()
    }];

    type Editor = EguiEditor<ModulationApp>;
    type SysExMessage = ();
    type BackgroundTask = ();

    fn editor(&mut self, _async_executor: AsyncExecutor<Self>) -> Option<Self::Editor> {
        create(self.params.clone())
    }

    fn params(&self) -> Arc<dyn Params> {
        self.params.clone()
    }

    fn activate(
        &mut self,
        _layout: &AudioIOLayout,
        buffer_config: &BufferConfig,
        _context: &mut impl ActivateContext<Self>,
    ) -> bool {
        self.fault.clear();
        self.sweep
            .set_sample_rate(buffer_config.sample_rate, MAX_SWEEP_SECS);
        self.sample_rate = buffer_config.sample_rate;
        // Forced out of step so the first block redesigns both at the new rate: the
        // coefficients held here were computed against whatever rate came before.
        self.wet_hp_hz = f32::NAN;
        self.wet_lp_hz = f32::NAN;
        self.medium_lp_hz = f32::NAN;
        let max_block = (buffer_config.max_buffer_size as usize).max(1);
        self.dry.0.resize(max_block, 0.0);
        self.dry.1.resize(max_block, 0.0);
        self.balance.prepare(buffer_config.sample_rate);
        self.params.meters.reset();
        true
    }

    fn reset(&mut self) {
        self.balance.reset();
        self.params.meters.reset();
        self.sweep.clear();
        // Snapped rather than glided: the delay eases to a new time over tens of
        // milliseconds, which is right for a knob and wrong for the first block after a
        // transport jump, where it would be heard as a pitch dive into the patch.
        self.sweep.snap_times();
        for f in &mut self.medium_lp {
            f.reset();
        }
        for f in self.wet_hp.iter_mut().chain(self.wet_lp.iter_mut()) {
            f.reset();
        }
    }

    fn process(
        &mut self,
        buffer: &mut Buffer,
        _aux: &mut AuxiliaryBuffers,
        context: &mut impl ProcessContext<Self>,
    ) -> ProcessStatus {
        contain(self, buffer, context)
    }
}

impl Contained for BitShopModulation {
    fn fault(&mut self) -> &mut Fault {
        &mut self.fault
    }

    fn play(
        &mut self,
        buffer: &mut Buffer,
        context: &mut impl ProcessContext<Self>,
    ) -> ProcessStatus {
        let _denormals = DenormalGuard::new();

        self.balance
            .observe_input(buffer, self.params.editor_state.is_open());

        let n = buffer.samples();
        if n > self.dry.0.len() {
            return ProcessStatus::Error("block larger than the negotiated maximum");
        }
        let p = Arc::clone(&self.params);

        // Before `sweep_setting`, which reads it back out when Sync is on, as the panel
        // does: one tempo, so the drawn sweep and the played one cannot differ.
        set_host_tempo(
            &p.tempo,
            context.transport().tempo.unwrap_or(DEFAULT_TEMPO as f64) as f32,
        );

        let s = sweep_setting(&p);
        configure(&mut self.sweep, &s, p.sweep_feedback.value());

        // The medium's loss, on the way out.
        //
        // `configure` sets this on the delay too, where it damps the feedback path only,
        // for the same reason the character blocks moved. A voice is a read off the line
        // and the line is the medium, so what is heard has been through it once; this is
        // that once. It stays on the delay as well, which is what makes a repeat darker
        // than the one before.
        //
        // One pole, matching the delay's own damping, so the medium is one thing and not
        // two slopes. Retuned only on a change, like the two filters below it.
        //
        // `apply_to` sets this on the delay, where it damps the feedback path only, for
        // the same reason as above. A voice is a read off the line and the line is the
        // medium, so what is heard has been through it once; this is that once. It stays
        // on the delay as well, which is what makes a repeat darker than the one before.
        //
        // One pole, matching the delay's own damping, so that the medium is one thing and
        // not two slopes.
        let medium_hz = BASE_DAMPING_HZ * s.spine.settings().damping_scale;
        if medium_hz != self.medium_lp_hz {
            self.medium_lp_hz = medium_hz;
            for f in &mut self.medium_lp {
                f.set_cutoff(medium_hz, self.sample_rate);
            }
        }
        let medium_on = medium_hz < BASE_DAMPING_HZ;
        // Retuned only on a change, because a biquad recomputes five coefficients and a
        // control that is not moving should not pay for that every block. At the ends of
        // their ranges both are stepped over outright, so "off" is off rather than nearly
        // off, as `Engine::run` does and for the same reason.
        let (hp_hz, lp_hz) = (p.wet_hp.value(), p.wet_lp.value());
        if hp_hz != self.wet_hp_hz {
            self.wet_hp_hz = hp_hz;
            for f in &mut self.wet_hp {
                f.set_highpass(hp_hz, BUTTERWORTH_Q, self.sample_rate);
            }
        }
        if lp_hz != self.wet_lp_hz {
            self.wet_lp_hz = lp_hz;
            for f in &mut self.wet_lp {
                f.set_lowpass(lp_hz, BUTTERWORTH_Q, self.sample_rate);
            }
        }
        let hp_on = hp_hz > POST_HP_MIN_HZ * 1.001;
        let lp_on = lp_hz < POST_LP_MAX_HZ * 0.999;
        if !hp_on {
            for f in &mut self.wet_hp {
                f.reset();
            }
        }
        if !lp_on {
            for f in &mut self.wet_lp {
                f.reset();
            }
        }

        let channels = buffer.as_slice();
        let (left, right) = channels.split_at_mut(1);
        let (left, right) = (&mut left[0][..n], &mut right[0][..n]);

        self.dry.0[..n].copy_from_slice(left);
        self.dry.1[..n].copy_from_slice(right);
        self.sweep
            .process(&self.dry.0[..n], &self.dry.1[..n], left, right);

        // The same law the voices are placed by, so the dry sent to a voice's place lands
        // in the same place rather than a decibel and a half away from it.
        let (dry_l, dry_r) = pan_gains(p.dry_pan.value());
        for k in 0..n {
            let (mut wl, mut wr) = (left[k], right[k]);
            if medium_on {
                wl = self.medium_lp[0].process(wl);
                wr = self.medium_lp[1].process(wr);
            }
            if hp_on {
                wl = self.wet_hp[0].process(wl);
                wr = self.wet_hp[1].process(wr);
            }
            if lp_on {
                wl = self.wet_lp[0].process(wl);
                wr = self.wet_lp[1].process(wr);
            }
            let dry = p.dry_level.smoothed.next();
            let gain = p.output_gain.smoothed.next();
            left[k] = (wl + self.dry.0[k] * dry * dry_l) * gain;
            right[k] = (wr + self.dry.1[k] * dry * dry_r) * gain;
        }

        self.balance.observe_output(buffer, &p.meters);

        ProcessStatus::Normal
    }
}

impl ClapPlugin for BitShopModulation {
    const CLAP_ID: &'static str = "dev.bitshop.modulation";
    const CLAP_DESCRIPTION: Option<&'static str> =
        Some("Chorus, vibrato and flange over one swept delay, with up to four voices");
    const CLAP_MANUAL_URL: Option<&'static str> = Some(Self::URL);
    const CLAP_SUPPORT_URL: Option<&'static str> = Some(crate::SUPPORT_URL);
    const CLAP_FEATURES: &'static [ClapFeature] = &[
        ClapFeature::AudioEffect,
        ClapFeature::Stereo,
        ClapFeature::Chorus,
        ClapFeature::Flanger,
    ];
}

impl Vst3Plugin for BitShopModulation {
    // Exactly 16 bytes, stable forever, and distinct from every other plugin this crate
    // exports: `every_exported_plugin_has_an_identity_of_its_own` enforces the last.
    const VST3_CLASS_ID: [u8; 16] = *b"BitShopModulatn1";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] =
        &[Vst3SubCategory::Fx, Vst3SubCategory::Modulation];
}
