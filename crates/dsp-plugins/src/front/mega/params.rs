//! The controls, which are two of the Multitap's tap engines side by side.
//!
//! [`MegaParams`] holds the pair and the output stage around them; each engine resolves
//! through [`tap_engine_setting`](crate::params::taps::tap_engine_setting) rather than
//! through a copy of it here. `README.md`.

use super::panel::default_state;
use crate::meters::Meters;
use crate::params::output_gain_param;
use crate::params::OutputMode;
use crate::params::{TapCross, TapEngine, TapMedium, TapSweep};
use crate::units::{InputMode, DEFAULT_TEMPO};
use nice_plug::prelude::*;
use nice_plug_egui::EguiEditorState;
use std::sync::atomic::AtomicU32;
use std::sync::Arc;

const LEVEL_SMOOTH_MS: f32 = 20.0;

#[derive(Params)]
pub struct MegaParams {
    pub editor_state: Arc<EguiEditorState>,

    #[id = "ginput"]
    pub input: EnumParam<InputMode>,

    /// The two engines, each the Multitap's own parameter group.
    ///
    /// Prefixed, so `a` and `b` get distinct ids from one declaration; the Multitap nests
    /// the same group without a prefix and keeps the ids it shipped with (`../README.md`).
    #[nested(id_prefix = "a", group = "Engine A")]
    pub a: TapEngine,

    #[nested(id_prefix = "b", group = "Engine B")]
    pub b: TapEngine,

    /// One medium and one sweep across both engines, nested without a prefix.
    ///
    /// The engines are split over tap *times*: a grid needs its own time or every
    /// tap arrives twice from one point in the image. It says nothing about what the
    /// repeats are made of, and two engines through one tape machine is an ordinary
    /// patch. Damping and Diffusion stayed on the line for the case this does not
    /// cover: `Near and Far` is a bright figure in front of a dark one, and that is a
    /// damping cutoff rather than a device.
    /// Where each engine's taps send, across to the other one.
    #[nested(id_prefix = "a", group = "Engine A")]
    pub a_cross: TapCross,
    #[nested(id_prefix = "b", group = "Engine B")]
    pub b_cross: TapCross,

    #[nested]
    pub medium: TapMedium,
    #[nested]
    pub sweep: TapSweep,

    // ---- How much of each engine reaches the output ----
    #[id = "glvla"]
    pub level_a: FloatParam,
    #[id = "glvlb"]
    pub level_b: FloatParam,

    // ---- Ducking ----
    #[id = "gduckamt"]
    pub duck_amount: FloatParam,
    #[id = "gduckthr"]
    pub duck_threshold: FloatParam,
    #[id = "gduckrel"]
    pub duck_release: FloatParam,

    // ---- Output ----
    #[id = "gposthp"]
    pub post_highpass: FloatParam,
    #[id = "gpostlp"]
    pub post_lowpass: FloatParam,
    #[id = "gmix"]
    pub mix: FloatParam,
    #[id = "goutgain"]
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

impl Default for MegaParams {
    fn default() -> Self {
        let a = TapEngine::new(Arc::new(AtomicU32::new(300.0f32.to_bits())));
        let b = TapEngine::new(Arc::new(AtomicU32::new(300.0f32.to_bits())));

        Self {
            editor_state: default_state(),
            input: EnumParam::new("Input", InputMode::Mono),
            a,
            b,
            a_cross: TapCross::default(),
            b_cross: TapCross::default(),
            medium: TapMedium::default(),
            sweep: TapSweep::default(),

            level_a: FloatParam::new(
                "Engine A Level",
                1.0,
                FloatRange::Linear { min: 0.0, max: 1.0 },
            )
            .with_smoother(SmoothingStyle::Linear(LEVEL_SMOOTH_MS))
            .with_unit(" %")
            .with_value_to_string(formatters::v2s_f32_percentage(1))
            .with_string_to_value(formatters::s2v_f32_percentage()),

            level_b: FloatParam::new(
                "Engine B Level",
                1.0,
                FloatRange::Linear { min: 0.0, max: 1.0 },
            )
            .with_smoother(SmoothingStyle::Linear(LEVEL_SMOOTH_MS))
            .with_unit(" %")
            .with_value_to_string(formatters::v2s_f32_percentage(1))
            .with_string_to_value(formatters::s2v_f32_percentage()),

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
                20.0,
                FloatRange::Skewed {
                    min: 20.0,
                    max: 2_000.0,
                    factor: FloatRange::skew_factor(-2.0),
                },
            )
            .with_unit(" Hz")
            .with_value_to_string(formatters::v2s_f32_rounded(0)),

            post_lowpass: FloatParam::new(
                "Wet Low-pass",
                20_000.0,
                FloatRange::Skewed {
                    min: 1_000.0,
                    max: 20_000.0,
                    factor: FloatRange::skew_factor(-2.0),
                },
            )
            .with_unit(" Hz")
            .with_value_to_string(formatters::v2s_f32_rounded(0)),

            mix: FloatParam::new("Mix", 0.35, FloatRange::Linear { min: 0.0, max: 1.0 })
                .with_smoother(SmoothingStyle::Linear(LEVEL_SMOOTH_MS))
                .with_unit(" %")
                .with_value_to_string(formatters::v2s_f32_percentage(1))
                .with_string_to_value(formatters::s2v_f32_percentage()),

            output_gain: output_gain_param("Out Gain"),
            meters: Arc::new(Meters::new()),
            output_mode: OutputMode::default(),

            tempo: Arc::new(AtomicU32::new(DEFAULT_TEMPO.to_bits())),
        }
    }
}
