//! The controls, and the settings they resolve to.
//!
//! [`MultitapParams`] is every control the panel and the host see. [`multitap_setting`] turns
//! them into the [`DelaySetting`] that `dsp-core` applies, so what a delay time means is one
//! fact and not two (`dsp-core/src/instrument/README.md`). The engine itself, its groups and
//! its resolve, is `crate::params::taps`, which the Mega Delay nests twice.
//! `README.md` is what the controls are and why they are these.

use super::panel::default_state;
use crate::meters::Meters;
use crate::params::taps::{publish_engine_time, tap_engine_setting, LEVEL_SMOOTH_MS};
use crate::params::OutputMode;
use crate::params::{output_gain_param, TapEngine, TapMedium, TapSweep};
use crate::units::{host_tempo, InputMode, DEFAULT_TEMPO};
use dsp_core::controls::delay::DelaySetting;
use dsp_core::instrument::engine::{POST_HP_MIN_HZ, POST_LP_MAX_HZ};
use nice_plug::prelude::*;
use nice_plug_egui::EguiEditorState;
use std::sync::atomic::AtomicU32;
use std::sync::Arc;

#[derive(Params)]
pub struct MultitapParams {
    pub editor_state: Arc<EguiEditorState>,

    /// What the line is fed. The dry path is untouched by it.
    #[id = "input"]
    pub input: EnumParam<InputMode>,

    /// One engine: a line, its grid, its medium and its sweep.
    ///
    /// Nested without an id prefix, so every control keeps the id it shipped with and a
    /// saved patch still loads. The Mega Delay nests two of these *with* prefixes, which is
    /// what makes it two of this plugin rather than a copy of its field list (`../README.md`).
    #[nested]
    pub engine: TapEngine,
    #[nested]
    pub medium: TapMedium,
    #[nested]
    pub sweep: TapSweep,

    // ---- Ducking ----
    #[id = "duckamt"]
    pub duck_amount: FloatParam,
    #[id = "duckthr"]
    pub duck_threshold: FloatParam,
    #[id = "duckrel"]
    pub duck_release: FloatParam,

    // ---- Output ----
    #[id = "posthp"]
    pub post_highpass: FloatParam,
    #[id = "postlp"]
    pub post_lowpass: FloatParam,
    #[id = "mix"]
    pub mix: FloatParam,
    #[id = "outgain"]
    pub output_gain: FloatParam,

    /// What the audio thread is seeing, for the bars on the panel. Not a parameter:
    /// `crate::meters` says why a reading does not travel as one.
    pub meters: Arc<Meters>,

    /// Insert or Send: `crate::params::OutputMode`.
    #[nested]
    pub output_mode: OutputMode,

    /// The host's tempo, shared back so the panel reads the same one `process` played.
    #[persist = "tempo"]
    pub tempo: Arc<AtomicU32>,
}

impl MultitapParams {
    pub fn new(time_state: Arc<AtomicU32>) -> Self {
        Self {
            editor_state: default_state(),

            engine: TapEngine::new(Arc::clone(&time_state)),
            medium: TapMedium::default(),
            sweep: TapSweep::default(),

            input: EnumParam::new("Input", InputMode::Mono),

            duck_amount: FloatParam::new(
                "Duck",
                0.0,
                FloatRange::Linear {
                    min: 0.0,
                    max: 24.0,
                },
            )
            .with_unit(" dB")
            .with_value_to_string(formatters::v2s_f32_rounded(1)),

            duck_threshold: FloatParam::new(
                "Duck Thresh",
                -24.0,
                FloatRange::Linear {
                    min: -60.0,
                    max: 0.0,
                },
            )
            .with_unit(" dB")
            .with_value_to_string(formatters::v2s_f32_rounded(1)),

            duck_release: FloatParam::new(
                "Duck Release",
                180.0,
                FloatRange::Skewed {
                    min: 20.0,
                    max: 2_000.0,
                    factor: FloatRange::skew_factor(-1.5),
                },
            )
            .with_unit(" ms")
            .with_value_to_string(formatters::v2s_f32_rounded(0)),

            post_highpass: FloatParam::new(
                "Wet High-pass",
                POST_HP_MIN_HZ,
                FloatRange::Skewed {
                    min: POST_HP_MIN_HZ,
                    max: 2_000.0,
                    factor: FloatRange::skew_factor(-2.0),
                },
            )
            .with_unit(" Hz")
            .with_value_to_string(formatters::v2s_f32_rounded(0)),

            post_lowpass: FloatParam::new(
                "Wet Low-pass",
                POST_LP_MAX_HZ,
                FloatRange::Skewed {
                    min: 1_000.0,
                    max: POST_LP_MAX_HZ,
                    factor: FloatRange::skew_factor(-2.0),
                },
            )
            .with_unit(" Hz")
            .with_value_to_string(formatters::v2s_f32_rounded(0)),

            mix: FloatParam::new("Mix", 0.35, FloatRange::Linear { min: 0.0, max: 1.0 })
                .with_smoother(SmoothingStyle::Linear(LEVEL_SMOOTH_MS))
                .with_unit(" %")
                .with_value_to_string(formatters::v2s_f32_percentage(0))
                .with_string_to_value(formatters::s2v_f32_percentage()),

            output_gain: output_gain_param("Out Gain"),
            meters: Arc::new(Meters::new()),
            output_mode: OutputMode::default(),

            tempo: Arc::new(AtomicU32::new(DEFAULT_TEMPO.to_bits())),
        }
    }
}

/// Publish the resolved time for the offset and spacing readouts.
pub(super) fn publish_time(p: &MultitapParams) {
    publish_engine_time(&p.engine, host_tempo(&p.tempo));
}

/// Every setting this panel holds, as the one thing `dsp-core` applies.
///
/// Both lines get the same time, which is what makes this a single-line delay: the stereo
/// delay has two and they are held together here, so a tap's arrival is one time and the
/// image is the grid's to decide.
pub fn multitap_setting(p: &MultitapParams) -> DelaySetting {
    // No cross group: one engine, so a tap has nowhere else to send.
    tap_engine_setting(&p.engine, &p.medium, &p.sweep, None, host_tempo(&p.tempo))
}

impl Default for MultitapParams {
    fn default() -> Self {
        Self::new(Arc::new(AtomicU32::new(300.0f32.to_bits())))
    }
}
