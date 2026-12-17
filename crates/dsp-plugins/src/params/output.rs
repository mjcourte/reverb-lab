//! What leaves the chain: the post filters, the output level, and the detuner in front of
//! them.

use nice_plug::prelude::*;

use super::smoothing::GAIN_SMOOTH_MS;
use crate::units::InputMode;
use dsp_core::instrument::engine::{POST_HP_MIN_HZ, POST_LP_MAX_HZ};

/// Post filter bounds. The ends come from the engine, which is where the fact that a
/// filter at its end is bypassed outright rather than run near unity actually lives; the
/// inner bounds are this crate's own, because they are the parameter's useful range and
/// not a property of the chain.
pub(crate) const POST_HP_MAX_HZ: f32 = 1_000.0;
pub(crate) const POST_LP_MIN_HZ: f32 = 1_000.0;

/// The level at the very end, as every front end in the suite states it.
///
/// One range and one unit for all thirteen: linear gain under a decibel formatter, from
/// -36 dB to +12 dB, skewed so the knob's travel is even in decibels. Eleven of them used
/// to carry a bare 0 to 2 ratio instead, which is the same control in units nobody mixes
/// in, and a suite whose plugins disagree about what the output knob means is a suite that
/// has to be learned twice.
///
/// Logarithmic smoothing, because a gain in decibels moves evenly in decibels and a linear
/// ramp between two of them does not.
///
/// The name is the caller's only to the extent that nothing here needs to know it, and
/// every caller passes the same one: `help/output.rs` explains one control, so a second
/// spelling would be a second entry saying what this one says.
pub(crate) fn output_gain_param(name: impl Into<String>) -> FloatParam {
    FloatParam::new(
        name,
        nice_plug::util::db_to_gain(0.0),
        FloatRange::Skewed {
            min: nice_plug::util::db_to_gain(OUTPUT_GAIN_DB.0),
            max: nice_plug::util::db_to_gain(OUTPUT_GAIN_DB.1),
            factor: FloatRange::gain_skew_factor(OUTPUT_GAIN_DB.0, OUTPUT_GAIN_DB.1),
        },
    )
    .with_smoother(SmoothingStyle::Logarithmic(GAIN_SMOOTH_MS))
    .with_unit(" dB")
    .with_value_to_string(formatters::v2s_f32_gain_to_db(2))
    .with_string_to_value(formatters::s2v_f32_gain_to_db())
}

/// What the output level spans, in decibels.
///
/// Twelve up is enough to rescue a quiet patch and thirty-six down is quiet rather than
/// off, which is deliberate: Mix is the control that means none of this, and a level knob
/// that also mutes is two controls on one dial.
pub(crate) const OUTPUT_GAIN_DB: (f32, f32) = (-36.0, 12.0);

/// Which halves the mutes leave audible, as `(early, late)`.
///
/// A free function because the rule is the whole feature and deserves to be testable
/// without a buffer.
///
/// There is no solo. A mute on every send and every output says the same thing and more,
/// since hearing one path on its own is any other path muted; `../DEAD-ENDS.md` is the
/// record.
pub(crate) fn audible_halves(early_mute: bool, late_mute: bool) -> (bool, bool) {
    (!early_mute, !late_mute)
}

/// The detuner's two parameters, as a group a front end can own on its own.
///
/// The first of the groups ADR-0053 regroups `LabParams` into, so a front end composes what
/// it owns rather than inheriting all seventy-eight. A plain `#[nested]` inlines these
/// fields without prefixing their ids, so `mpcents` and `mpmix` are what the host was
/// already promised, which is the whole reason this shape was chosen over a struct per
/// front end.
#[derive(Params)]
pub struct MicropitchGroup {
    #[id = "mpcents"]
    pub micropitch_cents: FloatParam,
    #[id = "mpmix"]
    pub micropitch_mix: FloatParam,
}

impl Default for MicropitchGroup {
    fn default() -> Self {
        Self {
            // Cheap where pitch shifting is not: the splice interval is
            // window / |1 - ratio|, so nine cents splices ~190x rarer than an octave.
            micropitch_cents: FloatParam::new(
                "Micropitch",
                9.0,
                FloatRange::Linear {
                    min: 0.0,
                    max: 50.0,
                },
            )
            .with_unit(" cents")
            .with_value_to_string(formatters::v2s_f32_rounded(1)),

            micropitch_mix: FloatParam::new(
                "Micropitch Mix",
                0.0,
                FloatRange::Linear { min: 0.0, max: 1.0 },
            )
            .with_unit(" %")
            .with_value_to_string(formatters::v2s_f32_percentage(1))
            .with_string_to_value(formatters::s2v_f32_percentage()),
        }
    }
}

/// What every front end ends with: the dry/wet blend, the level and the post filters.
///
/// The one group no front end can do without. `Mix` is the master blend; the per-stage
/// levels live with their stages.
#[derive(Params)]
pub struct OutputGroup {
    #[id = "chanmode"]
    pub channel_mode: EnumParam<InputMode>,
    #[id = "mix"]
    pub mix: FloatParam,
    #[id = "outgain"]
    pub output_gain: FloatParam,
    // Post tone, outside every feedback loop. NOT substitutes for the in-loop damping
    // controls: damping changes T60 per band, these change level per band and leave
    // every decay time alone.
    #[id = "posthp"]
    pub post_highpass: FloatParam,
    #[id = "postlp"]
    pub post_lowpass: FloatParam,
}

impl Default for OutputGroup {
    fn default() -> Self {
        Self {
            // Mono -> Stereo is the commonest case for a reverb, so it is the default.
            channel_mode: EnumParam::new("Channel Mode", InputMode::Mono),

            mix: FloatParam::new("Mix", 0.35, FloatRange::Linear { min: 0.0, max: 1.0 })
                .with_smoother(SmoothingStyle::Linear(GAIN_SMOOTH_MS))
                .with_unit(" %")
                .with_value_to_string(formatters::v2s_f32_percentage(1))
                .with_string_to_value(formatters::s2v_f32_percentage()),

            output_gain: output_gain_param("Out Gain"),

            post_highpass: FloatParam::new(
                "Wet High-pass",
                POST_HP_MIN_HZ,
                FloatRange::Skewed {
                    min: POST_HP_MIN_HZ,
                    max: POST_HP_MAX_HZ,
                    factor: FloatRange::skew_factor(-1.0),
                },
            )
            .with_unit(" Hz")
            .with_value_to_string(formatters::v2s_f32_rounded(0)),

            post_lowpass: FloatParam::new(
                "Wet Low-pass",
                POST_LP_MAX_HZ,
                FloatRange::Skewed {
                    min: POST_LP_MIN_HZ,
                    max: POST_LP_MAX_HZ,
                    factor: FloatRange::skew_factor(-1.0),
                },
            )
            .with_unit(" Hz")
            .with_value_to_string(formatters::v2s_f32_rounded(0)),
        }
    }
}
