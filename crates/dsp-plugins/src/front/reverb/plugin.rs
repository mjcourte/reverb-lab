//! The plugin: what the host loads, and what it does to a block.

use super::panel::{create, ReverbApp};
use super::params::ReverbParams;
use crate::containment::{contain, Contained, Fault};
use crate::units::DEFAULT_TEMPO;
use crate::{audible_halves, EngineState, VENDOR_NAME};
use dsp_core::DenormalGuard;
use nice_plug::prelude::*;
use std::num::NonZeroU32;
use std::sync::Arc;

/// The panel's name and the host's listing, which are one fact.
pub(super) const TITLE: &str = "BitShop Reverb";

pub struct BitShopReverb {
    /// Crate-visible for the reason the Lab's is: a preset loaded into the running plugin.
    pub(crate) params: Arc<ReverbParams>,
    fault: Fault,
    pub(super) state: EngineState,
}

impl Default for BitShopReverb {
    fn default() -> Self {
        Self {
            params: Arc::new(ReverbParams::new()),
            fault: Fault::default(),
            state: EngineState::new(),
        }
    }
}

impl Plugin for BitShopReverb {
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

    type Editor = nice_plug_egui::EguiEditor<ReverbApp>;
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
        self.params.wake_held_smoothers(buffer_config.sample_rate);
        self.state.activate(
            buffer_config.sample_rate,
            (buffer_config.max_buffer_size as usize).max(1),
        );
        true
    }

    fn reset(&mut self) {
        let p = &self.params;
        let (early, late) = audible_halves(false, p.monitor.late_mute.value());
        self.state.reset(early, late);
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

impl Contained for BitShopReverb {
    fn fault(&mut self) -> &mut Fault {
        &mut self.fault
    }

    fn play(
        &mut self,
        buffer: &mut Buffer,
        context: &mut impl ProcessContext<Self>,
    ) -> ProcessStatus {
        let _denormals = DenormalGuard::new();

        let p = Arc::clone(&self.params);
        let bpm = context.transport().tempo.unwrap_or(DEFAULT_TEMPO as f64) as f32;
        self.state.render(
            &p.engine_params(),
            buffer,
            bpm,
            &p.meters,
            p.editor_state.is_open(),
        )
    }
}

impl ClapPlugin for BitShopReverb {
    const CLAP_ID: &'static str = "dev.bitshop.reverb";
    const CLAP_DESCRIPTION: Option<&'static str> =
        Some("Feedback-delay-network reverb, on the same network as the delay");
    const CLAP_MANUAL_URL: Option<&'static str> = Some(Self::URL);
    const CLAP_SUPPORT_URL: Option<&'static str> = Some(crate::SUPPORT_URL);
    const CLAP_FEATURES: &'static [ClapFeature] = &[
        ClapFeature::AudioEffect,
        ClapFeature::Stereo,
        ClapFeature::Reverb,
    ];
}

impl Vst3Plugin for BitShopReverb {
    /// Permanent, and never reused: a host keys a saved session on this, so a collision
    /// loads the wrong plugin's state into this one.
    const VST3_CLASS_ID: [u8; 16] = *b"BitShopReverb001";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] =
        &[Vst3SubCategory::Fx, Vst3SubCategory::Reverb];
}
