//! The plugin: what the host loads, and what it does to a block.

use crate::containment::{contain, Contained, Fault};
use crate::engine::EngineState;
use crate::params::{audible_halves, LabParams};
use crate::units::{host_tempo, set_host_tempo, DEFAULT_TEMPO};
use crate::{editor, VENDOR_NAME};
use dsp_core::DenormalGuard;
use nice_plug::prelude::*;
use std::num::NonZeroU32;
use std::sync::Arc;

/// The Lab's name on its panel and in the host.
///
/// `The` because it is no one module, `BitShop` so a host lists it with them.
pub const TITLE: &str = "BitShop The Lab";

pub struct BitShopLab {
    /// Crate-visible so a test can load a preset into the running plugin through the real
    /// writers, as `front::lab::tests` does to play the Reverb's presets here.
    pub(crate) params: Arc<LabParams>,
    fault: Fault,
    /// Crate-visible so `engine`'s own tests can drive the slew limiter and the block guard
    /// through an assembled plugin rather than through a state built by hand. Reaching the
    /// real thing is the point: a limiter tested on a bare `EngineState` would pass with the
    /// front end never calling it.
    pub(crate) state: EngineState,
}

impl Default for BitShopLab {
    fn default() -> Self {
        Self {
            params: Arc::new(LabParams::new()),
            fault: Fault::default(),
            state: EngineState::new(),
        }
    }
}

impl BitShopLab {
    /// `audible_halves` read from the live parameters.
    fn audible_halves_now(&self) -> (bool, bool) {
        let p = &self.params;
        audible_halves(p.early.delay_mute.value(), p.monitor.late_mute.value())
    }
}

impl Plugin for BitShopLab {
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

    type Editor = nice_plug_egui::EguiEditor<editor::LabApp>;
    type SysExMessage = ();
    type BackgroundTask = ();

    fn editor(&mut self, _async_executor: AsyncExecutor<Self>) -> Option<Self::Editor> {
        editor::create(self.params.clone())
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
        // Nothing to wake by hand: every group here is nested, so the wrapper wakes it.
        self.state.activate(
            buffer_config.sample_rate,
            (buffer_config.max_buffer_size as usize).max(1),
        );
        true
    }

    fn reset(&mut self) {
        let (early, late) = self.audible_halves_now();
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

impl Contained for BitShopLab {
    fn fault(&mut self) -> &mut Fault {
        &mut self.fault
    }

    fn play(
        &mut self,
        buffer: &mut Buffer,
        context: &mut impl ProcessContext<Self>,
    ) -> ProcessStatus {
        // Flush denormals for the duration of the callback and restore the host's
        // MXCSR on the way out. Without this the tail costs more than the signal.
        let _denormals = DenormalGuard::new();

        let p = Arc::clone(&self.params);
        set_host_tempo(
            &p.tempo,
            context.transport().tempo.unwrap_or(DEFAULT_TEMPO as f64) as f32,
        );
        let bpm = host_tempo(&p.tempo);
        self.state.render(
            &p.engine_params(),
            buffer,
            bpm,
            &p.meters,
            p.editor_state.is_open(),
        )
    }
}

impl ClapPlugin for BitShopLab {
    const CLAP_ID: &'static str = "dev.bitshop.lab";
    const CLAP_DESCRIPTION: Option<&'static str> =
        Some("Two tap delays, a feedback delay network reverb, a micropitch and a tremolo, freely routed");
    const CLAP_MANUAL_URL: Option<&'static str> = Some(Self::URL);
    const CLAP_SUPPORT_URL: Option<&'static str> = Some(crate::SUPPORT_URL);
    const CLAP_FEATURES: &'static [ClapFeature] = &[
        ClapFeature::AudioEffect,
        ClapFeature::Stereo,
        ClapFeature::Reverb,
        ClapFeature::Delay,
    ];
}

impl Vst3Plugin for BitShopLab {
    // Must be exactly 16 bytes and stable forever: it is how a host finds this plugin
    // inside saved projects.
    const VST3_CLASS_ID: [u8; 16] = *b"BitShopLab000001";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] = &[
        Vst3SubCategory::Fx,
        Vst3SubCategory::Reverb,
        Vst3SubCategory::Delay,
    ];
}
