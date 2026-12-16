//! The Lab: every column and every preset family at once (ADR-0053).
//!
//! The one front end that registers all of [`crate::LabParams`] rather than a cut of it.
//! It used to carry an `Application` selector that showed one slice of its columns at a
//! time; the slices are plugins of their own now (ADR-0053), so the selector was a menu
//! whose every entry led somewhere the host already lists.

pub(crate) mod presets;

#[cfg(test)]
mod tests;

use crate::editor;
use crate::engine::{EngineParams, EngineState};
use crate::params::{audible_halves, LabParams};
use crate::units::DelayRange;
use crate::units::DEFAULT_TEMPO;
use crate::VENDOR_NAME;
use dsp_core::DenormalGuard;
use nice_plug::prelude::*;
use std::num::NonZeroU32;
use std::sync::atomic::AtomicU32;
use std::sync::Arc;

/// The Lab's name on its panel and in the host.
///
/// The front ends are `BitShop <module>`; this is the one that is all of them at once.
pub const TITLE: &str = "BitShop Lab";

pub struct BitShopLab {
    params: Arc<LabParams>,
    /// Crate-visible so `engine`'s own tests can drive the slew limiter and the block guard
    /// through an assembled plugin rather than through a state built by hand. Reaching the
    /// real thing is the point: a limiter tested on a bare `EngineState` would pass with the
    /// front end never calling it.
    pub(crate) state: EngineState,
}

impl Default for BitShopLab {
    fn default() -> Self {
        let range_state = Arc::new(AtomicU32::new(DelayRange::Short.to_u32()));
        Self {
            params: Arc::new(LabParams::new(Arc::clone(&range_state))),
            state: EngineState::new(range_state),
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

impl LabParams {
    /// Every group, since the Lab is the front end that shows all of them.
    pub(crate) fn engine_params(&self) -> EngineParams<'_> {
        EngineParams {
            early: &self.early,
            early_mix: &self.early_mix,
            continuum: &self.continuum,
            network_shape: &self.network_shape,
            taps: &self.taps,
            late_mix: &self.late_mix,
            tail: &self.tail,
            late: &self.late,
            monitor: &self.monitor,
            trem: &self.trem,
            routing: &self.routing,
            output: &self.output,
            limiter: &self.limiter,
            gate: &self.gate,
            dynamics: &self.dynamics,
            micro: &self.micro,
        }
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
        // Before anything else: a held group is not in `param_map`, so the wrapper never
        // wakes its smoothers and they read zero for the life of the instance. The
        // tremolo's level is one of them, and zero there is silence where the parameter
        // says unity.
        self.params.wake_held_smoothers(buffer_config.sample_rate);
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
        // Flush denormals for the duration of the callback and restore the host's
        // MXCSR on the way out. Without this the tail costs more than the signal.
        let _denormals = DenormalGuard::new();

        let p = Arc::clone(&self.params);
        let bpm = context.transport().tempo.unwrap_or(DEFAULT_TEMPO as f64) as f32;
        self.state.render(&p.engine_params(), buffer, bpm)
    }
}

impl ClapPlugin for BitShopLab {
    const CLAP_ID: &'static str = "dev.bitshop.lab";
    const CLAP_DESCRIPTION: Option<&'static str> =
        Some("Feedback delay network reverb with a full stereo delay front end");
    const CLAP_MANUAL_URL: Option<&'static str> = Some(Self::URL);
    const CLAP_SUPPORT_URL: Option<&'static str> = None;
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
