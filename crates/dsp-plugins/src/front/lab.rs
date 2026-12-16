//! The Lab: every column and every preset family at once (ADR-0053).
//!
//! The one front end that registers all of [`crate::LabParams`] rather than a cut of it, and
//! the only one with an [`Application`] selector, which chooses which of the editor's columns
//! are on screen without changing what the plugin is (ADR-0047, superseded in part by
//! ADR-0053: the other four front ends are products, an application is a view).

use crate::editor;
use crate::engine::{EngineParams, EngineState};
use crate::params::{audible_halves, LabParams};
use crate::units::DelayRange;
use crate::units::DEFAULT_TEMPO;
use crate::VENDOR_NAME;
use dsp_core::{DenormalGuard, Family};
use nice_plug::prelude::*;
use std::num::NonZeroU32;
use std::sync::atomic::AtomicU32;
use std::sync::Arc;

/// The Lab's name on its panel and in the host.
///
/// The front ends are `BitShop <module>`; this is the one that is all of them at once.
pub const TITLE: &str = "BitShop Lab";

/// Which application the editor is showing.
///
/// **Not a mode, and not a different effect.** Every application plays the same engine
/// with the same parameters, and nothing is switched off: Density still walks from a
/// delay to a wash wherever you are standing. What an application decides is which part
/// of the panel is on screen and which presets the menu offers, because the panel is one
/// instrument's worth of controls and the complaint it draws is that all of it is always
/// visible (D11, R70). ADR-0047.
///
/// It is persisted editor state rather than a parameter: a view is not a sound, a host
/// should not automate it, and a preset should not move the user's window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Application {
    /// Everything, which is what the plugin has always shown.
    Lab,
    Delay,
    Modulation,
    Reverb,
}

impl Application {
    pub const ALL: [Application; 4] = [Self::Lab, Self::Delay, Self::Modulation, Self::Reverb];

    pub fn label(self) -> &'static str {
        match self {
            Self::Lab => "Lab (everything)",
            Self::Delay => "Delay",
            Self::Modulation => "Modulation",
            Self::Reverb => "Reverb",
        }
    }

    /// Which of the editor's four columns this application draws.
    ///
    /// The column is the unit because the window's height model is per column and a test
    /// recounts it from the source: gating a column leaves that model exact, where gating
    /// a section inside one would make every count depend on which application is open.
    ///
    /// Which columns an application shows, now that each column is a set of modules
    /// rather than a kind of control. Early owns its own modulation, late owns Structure
    /// and its own, and what is left — tremolo, micropitch, dynamics — is in the third,
    /// which is why Modulation now asks for it and for Early both: chorus is a position
    /// of the delay, and the tremolo is not.
    pub fn columns(self) -> [bool; 4] {
        match self {
            // Early, late, the standalone modules, and the tail of the chain.
            Self::Lab => [true, true, true, true],
            Self::Delay => [true, false, false, true],
            Self::Modulation => [true, false, true, true],
            Self::Reverb => [false, true, true, true],
        }
    }

    /// Which presets the menu offers. The Lab offers all of them.
    pub fn shows(self, family: Family) -> bool {
        match self {
            Self::Lab => true,
            Self::Delay => matches!(family, Family::Delay),
            Self::Modulation => matches!(family, Family::Modulation),
            Self::Reverb => matches!(family, Family::Reverb),
        }
    }

    pub fn to_u32(self) -> u32 {
        match self {
            Self::Lab => 0,
            Self::Delay => 1,
            Self::Modulation => 2,
            Self::Reverb => 3,
        }
    }

    pub fn from_u32(value: u32) -> Self {
        match value {
            1 => Self::Delay,
            2 => Self::Modulation,
            3 => Self::Reverb,
            _ => Self::Lab,
        }
    }
}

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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::presets;

    #[test]
    fn every_application_is_a_panel_and_a_menu_that_exist() {
        // An application that showed no columns would be an empty window, and one whose
        // families have no presets would be a menu that opens on nothing. Both are the
        // kind of mistake that only shows up in a host.
        let presets = presets::all();
        for app in Application::ALL {
            assert!(
                app.columns().iter().any(|shown| *shown),
                "{} shows no columns",
                app.label()
            );
            assert!(
                presets.iter().any(|p| app.shows(p.family)),
                "{} offers no presets",
                app.label()
            );
            assert_eq!(
                Application::from_u32(app.to_u32()),
                app,
                "{} does not survive being saved",
                app.label()
            );
        }
        // Every column belongs to somebody: a column no application draws is a section
        // of the panel that has become unreachable without anyone noticing, which is the
        // failure R82 and the audit after it turned up twice in the DSP.
        for column in 0..4 {
            assert!(
                Application::ALL.iter().any(|app| app.columns()[column]),
                "column {column} is drawn by no application"
            );
        }
        // The Lab is the whole thing, which is what makes it the default and the
        // fallback: nothing can be reachable only from a narrower view.
        assert_eq!(Application::Lab.columns(), [true; 4]);
        assert!(
            presets.iter().all(|p| Application::Lab.shows(p.family)),
            "the Lab hides a preset"
        );
    }

    #[test]
    fn an_unknown_saved_application_opens_the_lab() {
        // Sessions outlive versions: one saved by a build that had more applications than
        // this one must open on everything rather than on an empty window.
        assert_eq!(Application::from_u32(99), Application::Lab);
    }
}
