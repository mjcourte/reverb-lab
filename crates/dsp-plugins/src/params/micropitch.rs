//! A micropitch's voices and the wobble over them, as a parameter group any front end can
//! nest.
//!
//! The Micropitch nests it without an id prefix, so every control keeps the id it shipped
//! with. Its mix, output gain and output mode stay on that plugin, being what a standalone
//! detuner needs around the voices rather than the voices themselves.
//! `../front/micropitch/README.md` is what the controls are and why they are these.

use dsp_core::effects::micropitch::{MAX_CENTS, MAX_DELAY_MS, MAX_DETUNE_MOD_CENTS};
use dsp_core::PitchSetting;
use nice_plug::prelude::*;

/// How many voices there are. Two today, because the component is two sides: a left and a
/// right, each with its own detune and its own distance. Named rather than written as a
/// literal because the panel, the presets and the write-out all walk the same count.
pub const VOICES: usize = 2;

/// Each voice's detune, offset, level and place, and the one wobble the pair share.
#[derive(Params)]
pub struct MicropitchGroup {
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

impl Default for MicropitchGroup {
    fn default() -> Self {
        Self {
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

/// What a group adds up to, in the core's own terms. Every front end that nests the group
/// resolves it through this.
pub(crate) fn pitch_setting(g: &MicropitchGroup) -> PitchSetting {
    PitchSetting {
        cents: [g.cents_1.value(), g.cents_2.value()],
        delay_ms: [g.delay_1.value(), g.delay_2.value()],
        level: [g.level_1.value(), g.level_2.value()],
        pan: [g.pan_1.value(), g.pan_2.value()],
        mod_depth: g.mod_depth.value(),
        mod_rate_hz: g.mod_rate.value(),
        mod_shape: g.mod_shape.value(),
        mod_skew: g.mod_skew.value(),
        mod_bias: g.mod_bias.value(),
        mod_jitter: g.mod_jitter.value(),
    }
}
