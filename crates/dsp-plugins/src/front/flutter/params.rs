//! The controls, and what they set on the compressor.
//!
//! [`FlutterParams`] is every control the panel and the host see. There is no resolve
//! struct: the oscillator lives inside the detector, so the plugin sets the compressor
//! directly. `README.md`.

use super::panel::default_state;
use crate::meters::Meters;
use crate::params::GAIN_SMOOTH_MS;
use nice_plug::prelude::*;
use nice_plug_egui::EguiEditorState;
use std::sync::Arc;

#[derive(Params)]
pub struct FlutterParams {
    pub editor_state: Arc<EguiEditorState>,

    #[id = "cmpthr"]
    pub threshold: FloatParam,
    #[id = "cmprat"]
    pub ratio: FloatParam,
    #[id = "cmpknee"]
    pub knee: FloatParam,
    #[id = "cmpatk"]
    pub attack: FloatParam,
    #[id = "cmprel"]
    pub release: FloatParam,
    #[id = "cmpmk"]
    pub makeup: FloatParam,

    #[id = "cmpfswp"]
    pub flutter_sweep: FloatParam,
    #[id = "cmpfdep"]
    pub flutter_release: FloatParam,
    #[id = "cmpfrate"]
    pub flutter_rate: FloatParam,
    #[id = "cmpfshp"]
    pub flutter_shape: FloatParam,
    #[id = "cmpfskw"]
    pub flutter_skew: FloatParam,
    #[id = "cmpfbia"]
    pub flutter_bias: FloatParam,
    #[id = "cmpfjit"]
    pub flutter_jitter: FloatParam,

    #[id = "cmpmix"]
    pub mix: FloatParam,
    #[id = "outgain"]
    pub output_gain: FloatParam,

    /// What the audio thread is seeing, for the two bars on the panel. Not a parameter:
    /// nothing sets it, no host automates it, and a patch does not carry it. It travels
    /// here because the editor is built from the parameters and this is what the editor
    /// has to read.
    pub meters: Arc<Meters>,
}

impl Default for FlutterParams {
    fn default() -> Self {
        Self {
            editor_state: default_state(),

            threshold: FloatParam::new(
                "Threshold",
                -18.0,
                FloatRange::Linear {
                    min: -60.0,
                    max: 0.0,
                },
            )
            .with_unit(" dB")
            .with_value_to_string(formatters::v2s_f32_rounded(1)),

            // Skewed, because the useful detail is all between 1 and 6 and the top of the
            // range is one setting ("limiting") rather than a region.
            ratio: FloatParam::new(
                "Ratio",
                4.0,
                FloatRange::Skewed {
                    min: 1.0,
                    max: 20.0,
                    factor: FloatRange::skew_factor(-1.0),
                },
            )
            .with_value_to_string(formatters::v2s_f32_rounded(1)),

            knee: FloatParam::new(
                "Knee",
                6.0,
                FloatRange::Linear {
                    min: 0.0,
                    max: 24.0,
                },
            )
            .with_unit(" dB")
            .with_value_to_string(formatters::v2s_f32_rounded(1)),

            attack: FloatParam::new(
                "Attack",
                10.0,
                FloatRange::Skewed {
                    min: 0.1,
                    max: 200.0,
                    factor: FloatRange::skew_factor(-1.5),
                },
            )
            .with_unit(" ms")
            .with_value_to_string(formatters::v2s_f32_rounded(2)),

            // The control the flutter walks, so its range is wide enough for the sweep to
            // have somewhere to go at both ends.
            release: FloatParam::new(
                "Release",
                150.0,
                FloatRange::Skewed {
                    min: 10.0,
                    max: 2000.0,
                    factor: FloatRange::skew_factor(-1.5),
                },
            )
            .with_unit(" ms")
            .with_value_to_string(formatters::v2s_f32_rounded(0)),

            makeup: FloatParam::new(
                "Makeup",
                0.0,
                FloatRange::Linear {
                    min: -12.0,
                    max: 24.0,
                },
            )
            .with_unit(" dB")
            .with_value_to_string(formatters::v2s_f32_rounded(1)),

            // The one that does the work. In decibels because that is what a threshold is
            // measured in, and 24 dB because beyond that the quiet half of every cycle
            // stops compressing at all and the effect becomes a gate with a clock.
            flutter_sweep: FloatParam::new(
                "Flutter Sweep",
                0.0,
                FloatRange::Linear {
                    min: 0.0,
                    max: 24.0,
                },
            )
            .with_unit(" dB")
            .with_value_to_string(formatters::v2s_f32_rounded(1)),

            flutter_release: FloatParam::new(
                "Release Flutter",
                0.0,
                FloatRange::Linear { min: 0.0, max: 1.0 },
            )
            .with_unit(" %")
            .with_value_to_string(formatters::v2s_f32_percentage(0))
            .with_string_to_value(formatters::s2v_f32_percentage()),

            flutter_rate: FloatParam::new(
                "Flutter Rate",
                4.0,
                FloatRange::Skewed {
                    min: 0.05,
                    max: 20.0,
                    factor: FloatRange::skew_factor(-1.0),
                },
            )
            .with_unit(" Hz")
            .with_value_to_string(formatters::v2s_f32_rounded(2)),

            flutter_shape: FloatParam::new(
                "Flutter Shape",
                0.0,
                FloatRange::Linear { min: 0.0, max: 1.0 },
            )
            .with_value_to_string(formatters::v2s_f32_rounded(2)),

            flutter_skew: FloatParam::new(
                "Flutter Skew",
                0.0,
                FloatRange::Linear {
                    min: -1.0,
                    max: 1.0,
                },
            )
            .with_value_to_string(formatters::v2s_f32_rounded(2)),

            flutter_bias: FloatParam::new(
                "Flutter Bias",
                0.0,
                FloatRange::Linear {
                    min: -1.0,
                    max: 1.0,
                },
            )
            .with_value_to_string(formatters::v2s_f32_rounded(2)),

            flutter_jitter: FloatParam::new(
                "Flutter Jitter",
                0.0,
                FloatRange::Linear { min: 0.0, max: 1.0 },
            )
            .with_unit(" %")
            .with_value_to_string(formatters::v2s_f32_percentage(0))
            .with_string_to_value(formatters::s2v_f32_percentage()),

            // Parallel compression, and the reason the flutter is worth blending rather
            // than only dialling down: half of a hard flutter under the dry signal is a
            // different sound from a gentle flutter on its own.
            mix: FloatParam::new("Mix", 1.0, FloatRange::Linear { min: 0.0, max: 1.0 })
                .with_unit(" %")
                .with_value_to_string(formatters::v2s_f32_percentage(0))
                .with_string_to_value(formatters::s2v_f32_percentage()),

            meters: Arc::new(Meters::new()),
            output_gain: FloatParam::new(
                "Out Gain",
                1.0,
                FloatRange::Linear { min: 0.0, max: 2.0 },
            )
            .with_smoother(SmoothingStyle::Linear(GAIN_SMOOTH_MS))
            .with_value_to_string(formatters::v2s_f32_rounded(2)),
        }
    }
}
