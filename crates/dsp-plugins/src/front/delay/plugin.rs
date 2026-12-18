//! The plugin: what the host loads, and what it does to a block.
//!
//! [`BitShopDelay`] is the chain, a [`StereoDelay`] with a ducker keyed on the input and an
//! output stage after it. `process` resolves the controls through
//! [`delay_setting`](super::params::delay_setting) and applies them once a block.
//! `README.md`.

use super::panel::{create, DelayApp};
use super::params::{delay_setting, publish_times, DelayParams, MAX_DELAY_SECS};
use crate::containment::{contain, Contained, Fault};
use crate::meters::Balance;
use crate::units::{set_host_tempo, DEFAULT_TEMPO};
use crate::VENDOR_NAME;
use dsp_core::dynamics::follower::Dynamics;
use dsp_core::instrument::engine::{BUTTERWORTH_Q, POST_HP_MIN_HZ, POST_LP_MAX_HZ};
use dsp_core::util::lin_to_db;
use dsp_core::{Biquad, DenormalGuard, StereoDelay};
use nice_plug::prelude::*;
use nice_plug_egui::EguiEditor;
use std::num::NonZeroU32;
use std::sync::Arc;

/// The panel's name and the host's listing, which are one fact.
pub(super) const TITLE: &str = "BitShop Dual Delay";

pub struct BitShopDelay {
    params: Arc<DelayParams>,
    fault: Fault,
    balance: Balance,
    delay: StereoDelay,
    /// The ducker, keyed on the input and acting on the wet alone.
    duck: Dynamics,
    /// What the lines are fed, which is the input after the channel mode has had it, and the
    /// dry the wet is blended against. Allocated in `activate` and never on the audio thread,
    /// which is `dsp-core`'s contract and holds on this side of it too.
    fed: (Vec<f32>, Vec<f32>),
    dry: (Vec<f32>, Vec<f32>),
    post_hp: [Biquad; 2],
    post_lp: [Biquad; 2],
    post_hp_hz: f32,
    post_lp_hz: f32,
    sample_rate: f32,
}

impl Default for BitShopDelay {
    fn default() -> Self {
        let sample_rate = 44_100.0;
        Self {
            params: Arc::new(DelayParams::default()),
            fault: Fault::default(),
            balance: Balance::new(),
            delay: StereoDelay::new(sample_rate, MAX_DELAY_SECS),
            duck: Dynamics::new(sample_rate),
            fed: (Vec::new(), Vec::new()),
            dry: (Vec::new(), Vec::new()),
            post_hp: [Biquad::default(), Biquad::default()],
            post_lp: [Biquad::default(), Biquad::default()],
            post_hp_hz: f32::NAN,
            post_lp_hz: f32::NAN,
            sample_rate,
        }
    }
}

impl Plugin for BitShopDelay {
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

    type Editor = EguiEditor<DelayApp>;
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
        self.sample_rate = buffer_config.sample_rate;
        self.delay.set_sample_rate(self.sample_rate, MAX_DELAY_SECS);
        self.duck.prepare(self.sample_rate);
        let n = (buffer_config.max_buffer_size as usize).max(1);
        for buf in [
            &mut self.fed.0,
            &mut self.fed.1,
            &mut self.dry.0,
            &mut self.dry.1,
        ] {
            buf.resize(n, 0.0);
        }
        self.balance.prepare(buffer_config.sample_rate);
        self.params.meters.reset();
        true
    }

    fn reset(&mut self) {
        self.balance.reset();
        self.params.meters.reset();
        self.delay.clear();
        self.duck.reset();
        for f in self.post_hp.iter_mut().chain(self.post_lp.iter_mut()) {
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

impl Contained for BitShopDelay {
    fn fault(&mut self) -> &mut Fault {
        &mut self.fault
    }

    fn play(
        &mut self,
        buffer: &mut Buffer,
        context: &mut impl ProcessContext<Self>,
    ) -> ProcessStatus {
        // Flush denormals for the duration of the callback and restore the host's MXCSR on
        // the way out. Without this a dying tail costs more than the signal.
        let _denormals = DenormalGuard::new();

        self.balance
            .observe_input(buffer, self.params.editor_state.is_open());

        let n = buffer.samples();
        if n > self.dry.0.len() {
            return ProcessStatus::Error("block larger than the negotiated maximum");
        }
        let p = Arc::clone(&self.params);

        // Before `delay_setting`, which reads it back when Sync is on, as the panel does:
        // one tempo, so the drawn time and the played one cannot differ.
        set_host_tempo(
            &p.tempo,
            context.transport().tempo.unwrap_or(DEFAULT_TEMPO as f64) as f32,
        );
        publish_times(&p);

        delay_setting(&p).apply_to(&mut self.delay);

        self.duck.set_amount_db(p.duck_amount.value());
        self.duck.set_threshold_db(p.duck_threshold.value());
        self.duck
            .set_release_ms(p.duck_release.value(), self.sample_rate);

        // Retuned only on a change, because a biquad recomputes five coefficients and a
        // control that is not moving should not pay for that every block. At the ends of
        // their ranges both are stepped over outright, so "off" is off rather than nearly
        // off, as `Engine::run` does and for the same reason.
        let (hp_hz, lp_hz) = (p.post_highpass.value(), p.post_lowpass.value());
        if hp_hz != self.post_hp_hz {
            self.post_hp_hz = hp_hz;
            for f in &mut self.post_hp {
                f.set_highpass(hp_hz, BUTTERWORTH_Q, self.sample_rate);
            }
        }
        if lp_hz != self.post_lp_hz {
            self.post_lp_hz = lp_hz;
            for f in &mut self.post_lp {
                f.set_lowpass(lp_hz, BUTTERWORTH_Q, self.sample_rate);
            }
        }
        let hp_on = hp_hz > POST_HP_MIN_HZ * 1.001;
        let lp_on = lp_hz < POST_LP_MAX_HZ * 0.999;
        if !hp_on {
            for f in &mut self.post_hp {
                f.reset();
            }
        }
        if !lp_on {
            for f in &mut self.post_lp {
                f.reset();
            }
        }

        let channels = p.input.value().to_core();

        let slice = buffer.as_slice();
        let (left, right) = slice.split_at_mut(1);
        let (left, right) = (&mut left[0][..n], &mut right[0][..n]);

        self.dry.0[..n].copy_from_slice(left);
        self.dry.1[..n].copy_from_slice(right);

        // The mode speaks about what feeds the lines, not about the plugin's own input, so
        // the dry above is untouched by it: a mono feed on a stereo source is a choice about
        // the echoes and not about the part of the signal that was never delayed.
        if channels.stereo_in() {
            self.fed.0[..n].copy_from_slice(&self.dry.0[..n]);
            self.fed.1[..n].copy_from_slice(&self.dry.1[..n]);
        } else {
            for k in 0..n {
                let mono = (self.dry.0[k] + self.dry.1[k]) * 0.5;
                self.fed.0[k] = mono;
                self.fed.1[k] = mono;
            }
        }

        self.delay
            .process(&self.fed.0[..n], &self.fed.1[..n], left, right);

        for k in 0..n {
            let (mut wl, mut wr) = (left[k], right[k]);
            if hp_on {
                wl = self.post_hp[0].process(wl);
                wr = self.post_hp[1].process(wr);
            }
            if lp_on {
                wl = self.post_lp[0].process(wl);
                wr = self.post_lp[1].process(wr);
            }
            // Keyed on the input and acting on the wet alone, so a long repeat can stay long
            // without sitting on top of the next phrase.
            let (wl, wr) = self
                .duck
                .process_sample(wl, wr, self.dry.0[k], self.dry.1[k]);

            let mix = p.mix.smoothed.next();
            let gain = p.output_gain.smoothed.next();
            left[k] = (self.dry.0[k] * (1.0 - mix) + wl * mix) * gain;
            right[k] = (self.dry.1[k] * (1.0 - mix) + wr * mix) * gain;
        }

        // What the ducker heard and what it did about it, taken at the end of the block.
        // The detector follows the dry whether or not Duck is up, so the key bar reads
        // while a player is still looking for the threshold.
        p.meters.duck.feed(
            self.duck.key_level(),
            lin_to_db(self.duck.gain()),
            n,
            self.sample_rate,
        );

        self.balance.observe_output(buffer, &p.meters);

        ProcessStatus::Normal
    }
}

impl ClapPlugin for BitShopDelay {
    const CLAP_ID: &'static str = "dev.bitshop.delay";
    const CLAP_DESCRIPTION: Option<&'static str> =
        Some("Two delay lines with a shared medium and sweep");
    const CLAP_MANUAL_URL: Option<&'static str> = Some(Self::URL);
    const CLAP_SUPPORT_URL: Option<&'static str> = Some(crate::SUPPORT_URL);
    const CLAP_FEATURES: &'static [ClapFeature] = &[
        ClapFeature::AudioEffect,
        ClapFeature::Stereo,
        ClapFeature::Delay,
    ];
}

impl Vst3Plugin for BitShopDelay {
    /// Permanent, and never reused: a host keys a saved session on this, so a collision loads
    /// the wrong plugin's state into this one. Unchanged across two reworks, because this is
    /// still the Delay, the taps left for a plugin of their own and the name gained a word,
    /// and neither of those is an identity. A host matches parameters by id, so the controls
    /// that survived keep their values and the rest arrive at their defaults.
    const VST3_CLASS_ID: [u8; 16] = *b"BitShopDelay0001";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] =
        &[Vst3SubCategory::Fx, Vst3SubCategory::Delay];
}
