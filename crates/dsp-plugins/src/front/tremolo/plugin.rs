//! The plugin: what the host loads, and what it does to a block.

use super::cycle;
use super::cycle::cycle_setting;
use super::panel::{create, TremoloApp};
use super::params::{TremoloParams, BASE_DAMPING_HZ};
use crate::containment::{contain, Contained, Fault};
use crate::meters::Balance;
use crate::units::{set_host_tempo, DEFAULT_TEMPO};
use crate::VENDOR_NAME;
use dsp_core::{Character, DenormalGuard, OnePoleLp, Tremolo};
use nice_plug::prelude::*;
use nice_plug_egui::EguiEditor;
use std::num::NonZeroU32;
use std::sync::Arc;

/// The panel's name and the host's listing, which are one fact.
pub(super) const TITLE: &str = "BitShop Tremolo";

pub struct BitShopTremolo {
    params: Arc<TremoloParams>,
    fault: Fault,
    balance: Balance,
    tremolo: Tremolo,
    /// The amplifier the cycle drives, per channel inside one block. Stateful, a valve
    /// blocks and recovers, so it is held rather than rebuilt, and reset with the rest.
    character: Character,
    /// The medium's own loss, which a bare block has nowhere to put: `apply_to_block`
    /// hands back the scale and this is the filter it scales. One pole, matching the
    /// delay's own damping, so a medium is one thing and not two slopes.
    medium_lp: [OnePoleLp; 2],
    medium_lp_hz: f32,
    /// The dry, kept so the wet can be blended against it. Allocated in `activate` and
    /// never on the audio thread, which is `dsp-core`'s contract and holds here too
    /// even though the buffers are this crate's.
    dry: (Vec<f32>, Vec<f32>),
    sample_rate: f32,
}

impl Default for BitShopTremolo {
    fn default() -> Self {
        let sample_rate = 48_000.0;
        Self {
            params: Arc::new(TremoloParams::default()),
            fault: Fault::default(),
            balance: Balance::new(),
            tremolo: Tremolo::new(sample_rate),
            character: Character::with_sample_rate(sample_rate),
            medium_lp: [OnePoleLp::new(BASE_DAMPING_HZ, sample_rate); 2],
            medium_lp_hz: BASE_DAMPING_HZ,
            dry: (Vec::new(), Vec::new()),
            sample_rate,
        }
    }
}

impl Plugin for BitShopTremolo {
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

    type Editor = EguiEditor<TremoloApp>;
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
        self.tremolo.prepare(buffer_config.sample_rate);
        self.character.set_sample_rate(buffer_config.sample_rate);
        // Forced out of step so the first block redesigns the filter at the new rate: the
        // coefficient held here was computed against whatever rate came before.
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
        self.tremolo.reset();
        self.character.reset();
        for f in &mut self.medium_lp {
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

impl Contained for BitShopTremolo {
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
        // The same refusal the FDN front end makes, for the same reason: a block over the
        // negotiated maximum is a host bug, and indexing past the end on the audio thread
        // would take the DAW with it.
        if n > self.dry.0.len() {
            return ProcessStatus::Error("block larger than the negotiated maximum");
        }
        let p = Arc::clone(&self.params);

        // Before `cycle_setting`, which reads it back out when Sync is on, as the panel
        // does: one tempo, so the drawn cycle and the played one cannot differ.
        set_host_tempo(
            &p.tempo,
            context.transport().tempo.unwrap_or(DEFAULT_TEMPO as f64) as f32,
        );

        let s = cycle_setting(&p);
        cycle::configure(&mut self.tremolo, &s);

        // The medium, on the way out. There is no loop for any of it to be inside, so the
        // block is the stage after the oscillator and the loss is the filter after that:
        // see the module header for why the oscillator is in front rather than behind.
        let settings = s.spine.apply_to_block(&mut self.character);
        let medium_hz = BASE_DAMPING_HZ * settings.damping_scale;
        if medium_hz != self.medium_lp_hz {
            self.medium_lp_hz = medium_hz;
            for f in &mut self.medium_lp {
                f.set_cutoff(medium_hz, self.sample_rate);
            }
        }
        // Stepped over outright at the ends of their ranges, so "off" is off rather than
        // nearly off. `Engine::run` does the same and for the same reason: a stage nobody
        // asked for should cost nothing *and* change nothing, down to the last bit.
        let medium_on = medium_hz < BASE_DAMPING_HZ;
        let amp_on = !self.character.is_bypassed();

        let channels = buffer.as_slice();
        let (left, right) = channels.split_at_mut(1);
        let (left, right) = (&mut left[0][..n], &mut right[0][..n]);

        self.dry.0[..n].copy_from_slice(left);
        self.dry.1[..n].copy_from_slice(right);

        self.tremolo.process_in_place(left, right);

        for k in 0..n {
            let (mut wl, mut wr) = (left[k], right[k]);
            if amp_on {
                wl = self.character.process(0, wl);
                wr = self.character.process(1, wr);
            }
            if medium_on {
                wl = self.medium_lp[0].process(wl);
                wr = self.medium_lp[1].process(wr);
            }
            let mix = p.mix.smoothed.next();
            let gain = p.output_gain.smoothed.next();
            left[k] = (self.dry.0[k] * (1.0 - mix) + wl * mix) * gain;
            right[k] = (self.dry.1[k] * (1.0 - mix) + wr * mix) * gain;
        }

        self.balance.observe_output(buffer, &p.meters);

        ProcessStatus::Normal
    }
}

impl ClapPlugin for BitShopTremolo {
    const CLAP_ID: &'static str = "dev.bitshop.tremolo";
    const CLAP_DESCRIPTION: Option<&'static str> =
        Some("Stereo tremolo and auto-pan, through an amplifier");
    const CLAP_MANUAL_URL: Option<&'static str> = Some(Self::URL);
    const CLAP_SUPPORT_URL: Option<&'static str> = Some(crate::SUPPORT_URL);
    const CLAP_FEATURES: &'static [ClapFeature] = &[
        ClapFeature::AudioEffect,
        ClapFeature::Stereo,
        ClapFeature::Tremolo,
    ];
}

impl Vst3Plugin for BitShopTremolo {
    // Exactly 16 bytes and stable forever: it is how a host finds this plugin inside saved
    // projects, and it must differ from every other plugin this crate exports.
    const VST3_CLASS_ID: [u8; 16] = *b"BitShopTremolo01";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] =
        &[Vst3SubCategory::Fx, Vst3SubCategory::Modulation];
}
