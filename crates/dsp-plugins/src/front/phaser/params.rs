//! The controls the cascade is set from.
//!
//! [`PhaserParams`] is every control the panel and the host see; the resolve is
//! [`notch_setting`](super::notch::notch_setting), beside the curve it draws. `README.md`.

use super::panel::default_state;
use crate::meters::Meters;
use crate::params::output_gain_param;
use crate::units::{parse_shape, TempoDivision, DEFAULT_TEMPO, HALF_TURN_DEGREES};
use dsp_core::effects::phaser::{MAX_BREAK_HZ, MIN_BREAK_HZ};
use dsp_core::LfoShape;
use nice_plug::prelude::*;
use nice_plug_egui::EguiEditorState;
use std::sync::atomic::AtomicU32;
use std::sync::Arc;

#[derive(Params)]
pub struct PhaserParams {
    pub editor_state: Arc<EguiEditorState>,

    #[id = "phnotch"]
    pub notches: IntParam,
    #[id = "phrate"]
    pub rate: FloatParam,
    #[id = "phsync"]
    pub sync: BoolParam,
    #[id = "phdiv"]
    pub rate_div: EnumParam<TempoDivision>,
    #[id = "phshape"]
    pub shape: FloatParam,
    #[id = "phskew"]
    pub skew: FloatParam,
    #[id = "phbias"]
    pub bias: FloatParam,
    #[id = "phjitter"]
    pub jitter: FloatParam,
    #[id = "phcentre"]
    pub centre: FloatParam,
    #[id = "phspan"]
    pub span: FloatParam,
    #[id = "phfb"]
    pub feedback: FloatParam,
    #[id = "phdepth"]
    pub depth: FloatParam,
    #[id = "phphase"]
    pub stereo_phase: FloatParam,

    #[id = "outgain"]
    pub output_gain: FloatParam,

    /// What the audio thread is seeing, for the bars on the panel. Not a parameter:
    /// `crate::meters` says why a reading does not travel as one.
    pub meters: Arc<Meters>,

    /// The last tempo the host reported, for the panel to draw a synced sweep with.
    #[persist = "tempo"]
    pub tempo: Arc<AtomicU32>,
}

impl Default for PhaserParams {
    fn default() -> Self {
        Self {
            editor_state: default_state(),

            // Notches and not stages, because notches are what is heard and because a
            // stage count has a wrong answer. Each section is a quarter turn at the
            // break, so an odd count cannot reach the half turn a null needs; exposing
            // the pair count leaves nothing to round.
            notches: IntParam::new("Notches", 2, IntRange::Linear { min: 1, max: 6 }),

            rate: FloatParam::new(
                "Notch Rate",
                0.3,
                FloatRange::Skewed {
                    min: 0.02,
                    max: 20.0,
                    factor: FloatRange::skew_factor(-1.5),
                },
            )
            .with_unit(" Hz")
            .with_value_to_string(formatters::v2s_f32_rounded(2)),

            // Eighths at the default tempo is 4 Hz, which is a phaser that moves rather
            // than one that crawls, the free Rate defaults slower because a knob invites
            // being turned and a division does not.
            sync: BoolParam::new("Notch Sync", false),
            rate_div: EnumParam::new("Notch Div", TempoDivision::Eighth),

            // The axis, with the three named shapes as places to stand on it: -1
            // triangle, 0 sine, +1 square. A knob and not a menu, because the places
            // between them are the point (ADR-0029), which is why the tremolo's and the
            // chorus's shapes are knobs too. The readout names a landmark when it
            // is standing on one, so the panel can still say "Triangle".
            //
            // Triangle rather than the tremolo's sine, because that is where the menu
            // this replaced started and the default sound does not change under a control
            // that was only meant to gain the places in between.
            shape: FloatParam::new(
                "Notch Shape",
                LfoShape::Triangle.position(),
                FloatRange::Linear {
                    min: -1.0,
                    max: 1.0,
                },
            )
            .with_value_to_string(Arc::new(|v| {
                let name = LfoShape::nearest(v);
                if (v - name.position()).abs() < 1e-3 {
                    format!("{name:?}")
                } else {
                    format!("{v:+.2}")
                }
            }))
            .with_string_to_value(Arc::new(parse_shape)),

            skew: FloatParam::new(
                "Notch Skew",
                0.0,
                FloatRange::Linear {
                    min: -1.0,
                    max: 1.0,
                },
            )
            .with_value_to_string(formatters::v2s_f32_rounded(2)),

            bias: FloatParam::new(
                "Notch Bias",
                0.0,
                FloatRange::Linear {
                    min: -1.0,
                    max: 1.0,
                },
            )
            .with_value_to_string(formatters::v2s_f32_rounded(2)),

            jitter: FloatParam::new(
                "Notch Jitter",
                0.0,
                FloatRange::Linear { min: 0.0, max: 1.0 },
            )
            .with_unit(" %")
            .with_value_to_string(formatters::v2s_f32_percentage(0))
            .with_string_to_value(formatters::s2v_f32_percentage()),

            centre: FloatParam::new(
                "Notch Centre",
                600.0,
                FloatRange::Skewed {
                    min: MIN_BREAK_HZ,
                    max: MAX_BREAK_HZ,
                    factor: FloatRange::skew_factor(-2.0),
                },
            )
            .with_unit(" Hz")
            .with_value_to_string(formatters::v2s_f32_rounded(0)),

            // Octaves because the sweep is geometric: a span that is right at 200 Hz is
            // inaudible at 2 kHz written in hertz.
            span: FloatParam::new("Notch Span", 4.0, FloatRange::Linear { min: 0.0, max: 8.0 })
                .with_unit(" oct")
                .with_value_to_string(formatters::v2s_f32_rounded(2)),

            feedback: FloatParam::new(
                "Notch Feedback",
                0.0,
                FloatRange::Linear {
                    min: 0.0,
                    max: 0.875,
                },
            )
            .with_unit(" %")
            .with_value_to_string(formatters::v2s_f32_percentage(0))
            .with_string_to_value(formatters::s2v_f32_percentage()),

            depth: FloatParam::new(
                "Notch Depth",
                1.0,
                FloatRange::Linear { min: 0.0, max: 1.0 },
            )
            .with_unit(" %")
            .with_value_to_string(formatters::v2s_f32_percentage(0))
            .with_string_to_value(formatters::s2v_f32_percentage()),

            // Degrees, because that is what a player means by "the other side of the
            // cycle"; the component takes turns, and `notch_setting` is where the two
            // meet. Half a turn is the whole travel: beyond it the sides simply swap.
            stereo_phase: FloatParam::new(
                "Notch Phase",
                0.0,
                FloatRange::Linear {
                    min: 0.0,
                    max: HALF_TURN_DEGREES,
                },
            )
            .with_unit(" \u{b0}")
            .with_value_to_string(formatters::v2s_f32_rounded(0)),

            tempo: Arc::new(AtomicU32::new(DEFAULT_TEMPO.to_bits())),

            output_gain: output_gain_param("Out Gain"),
            meters: Arc::new(Meters::new()),
        }
    }
}
