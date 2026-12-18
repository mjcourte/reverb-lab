//! The controls, and the voices they describe.
//!
//! [`MicropitchParams`] is every control the panel and the host see; a voice resolves
//! through [`voice_setting`](super::voices::voice_setting), beside the rest of what a voice
//! is. `README.md`.

use super::panel::default_state;
use crate::meters::Meters;
use crate::params::output_gain_param;
use crate::params::OutputMode;
use dsp_core::effects::micropitch::{MAX_CENTS, MAX_DELAY_MS, MAX_DETUNE_MOD_CENTS};
use nice_plug::prelude::*;
use nice_plug_egui::EguiEditorState;
use std::sync::Arc;

#[derive(Params)]
pub struct MicropitchParams {
    pub editor_state: Arc<EguiEditorState>,

    #[id = "cents1"]
    pub cents_1: FloatParam,
    #[id = "cents2"]
    pub cents_2: FloatParam,
    #[id = "dly1"]
    pub delay_1: FloatParam,
    #[id = "dly2"]
    pub delay_2: FloatParam,
    #[id = "lev1"]
    pub level_1: FloatParam,
    #[id = "lev2"]
    pub level_2: FloatParam,
    #[id = "pan1"]
    pub pan_1: FloatParam,
    #[id = "pan2"]
    pub pan_2: FloatParam,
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

    #[id = "mdep"]
    pub mod_depth: FloatParam,
    #[id = "mrate"]
    pub mod_rate: FloatParam,
    #[id = "mshape"]
    pub mod_shape: FloatParam,
    #[id = "mskew"]
    pub mod_skew: FloatParam,
    #[id = "mbias"]
    pub mod_bias: FloatParam,
    #[id = "mjit"]
    pub mod_jitter: FloatParam,
}

impl Default for MicropitchParams {
    fn default() -> Self {
        Self {
            editor_state: default_state(),

            // Nine cents is the figure `dsp-core/src/effects/README.md` is written
            // around, and the sides open
            // opposite because that is what makes this a widener rather than a tuning
            // error. Signed, and per side, because the two are not always a mirror: a
            // doubler leans both sides whichever way suits the part.
            cents_1: voice_cents("V1 Cents", -9.0),
            cents_2: voice_cents("V2 Cents", 9.0),

            // No offset to begin with, so the plugin opens on the detune alone and the
            // offsets are something the player reaches for.
            mod_depth: FloatParam::new(
                "Detune Depth",
                0.0,
                FloatRange::Linear {
                    min: 0.0,
                    max: MAX_DETUNE_MOD_CENTS,
                },
            )
            .with_unit(" \u{a2}")
            .with_value_to_string(formatters::v2s_f32_rounded(1)),
            // Slow by default and slow at the top. A detune that wobbles fast is vibrato,
            // which is a different effect with a different name; what this is for is
            // keeping a fixed comb from sitting still.
            mod_rate: FloatParam::new(
                "Detune Rate",
                0.3,
                FloatRange::Skewed {
                    min: 0.01,
                    max: 5.0,
                    factor: FloatRange::skew_factor(-1.5),
                },
            )
            .with_unit(" Hz")
            .with_value_to_string(formatters::v2s_f32_rounded(2)),
            mod_shape: FloatParam::new(
                "Detune Shape",
                0.0,
                FloatRange::Linear { min: 0.0, max: 1.0 },
            )
            .with_value_to_string(formatters::v2s_f32_rounded(2)),
            mod_jitter: FloatParam::new(
                "Detune Jitter",
                0.0,
                FloatRange::Linear { min: 0.0, max: 1.0 },
            )
            .with_unit(" %")
            .with_value_to_string(formatters::v2s_f32_percentage(0))
            .with_string_to_value(formatters::s2v_f32_percentage()),
            mod_skew: FloatParam::new(
                "Detune Skew",
                0.0,
                FloatRange::Linear {
                    min: -1.0,
                    max: 1.0,
                },
            )
            .with_value_to_string(formatters::v2s_f32_rounded(2)),
            mod_bias: FloatParam::new(
                "Detune Bias",
                0.0,
                FloatRange::Linear {
                    min: -1.0,
                    max: 1.0,
                },
            )
            .with_value_to_string(formatters::v2s_f32_rounded(2)),
            delay_1: voice_delay("V1 Delay"),
            delay_2: voice_delay("V2 Delay"),

            // Both voices up, so the plugin opens on the widener. Turning one down is
            // how it becomes a single detuned voice against the dry.
            level_1: voice_level("V1 Level"),
            level_2: voice_level("V2 Level"),

            // Hard apart, which is the widener this plugin has always been. Bringing
            // the two together is what makes it work in mono.
            pan_1: voice_pan("V1 Pan", -1.0),
            pan_2: voice_pan("V2 Pan", 1.0),

            // The component's own blend, not a second one over it: see the module note.
            mix: FloatParam::new(
                "Micropitch Mix",
                1.0,
                FloatRange::Linear { min: 0.0, max: 1.0 },
            )
            .with_unit(" %")
            .with_value_to_string(formatters::v2s_f32_percentage(0))
            .with_string_to_value(formatters::s2v_f32_percentage()),

            output_gain: output_gain_param("Out Gain"),
            meters: Arc::new(Meters::new()),
            output_mode: OutputMode::default(),
        }
    }
}

/// One side's detune. Both sides are the same control twice, so the range, the unit and
/// the sign convention are stated once.
///
/// The ceiling is the component's own: past it the splice stops being rare enough for the
/// other tap to hide, which is the line between this and a pitch shifter.
fn voice_cents(name: &'static str, default: f32) -> FloatParam {
    FloatParam::new(
        name,
        default,
        FloatRange::Linear {
            min: -MAX_CENTS,
            max: MAX_CENTS,
        },
    )
    .with_unit(" \u{a2}")
    .with_value_to_string(formatters::v2s_f32_rounded(1))
}

/// Where a voice sits in the field.
///
/// A voice is a mono read placed in the stereo picture rather than a channel of it, so
/// both can sit in the middle: two voices hard apart carry different pitches on different
/// sides and lose most of it when the sides are summed, and two in the centre are a
/// detune that folds down intact.
fn voice_pan(name: &'static str, default: f32) -> FloatParam {
    FloatParam::new(
        name,
        default,
        FloatRange::Linear {
            min: -1.0,
            max: 1.0,
        },
    )
    .with_value_to_string(formatters::v2s_f32_rounded(2))
}

/// One voice's share of the wet signal.
///
/// Separate from Mix, which is the blend both voices share: this is how much of this
/// voice reaches that blend, so one at zero is a single detune against the dry.
fn voice_level(name: &'static str) -> FloatParam {
    FloatParam::new(name, 1.0, FloatRange::Linear { min: 0.0, max: 1.0 })
        .with_unit(" %")
        .with_value_to_string(formatters::v2s_f32_percentage(0))
        .with_string_to_value(formatters::s2v_f32_percentage())
}

/// One side's offset, in front of its detune.
fn voice_delay(name: &'static str) -> FloatParam {
    FloatParam::new(
        name,
        0.0,
        FloatRange::Skewed {
            min: 0.0,
            max: MAX_DELAY_MS,
            // Most of the useful settings are the first few milliseconds and the rest of
            // the travel is for the doubling, so the low end gets the room.
            factor: FloatRange::skew_factor(-2.0),
        },
    )
    .with_unit(" ms")
    .with_value_to_string(formatters::v2s_f32_rounded(1))
}
