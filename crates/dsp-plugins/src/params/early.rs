//! The delay stage: its two lines, what its loop does to them, and the feeds around it.

use nice_plug::prelude::*;
use std::sync::Arc;

use super::smoothing::GAIN_SMOOTH_MS;
use crate::units::{
    delay_norm_from_ms, delay_time_ms, format_ms, parse_leading_f32, Device, TempoDivision,
};

/// The delay: the stereo delay in front of the network, with its taps, its character and
/// its modulation.
///
/// The one group that cannot be built with `Default`, because the two time parameters
/// format themselves against whichever range is selected and so close over the range's
/// atomic. That is why `range` belongs here rather than with the output: the formatter and
/// the control it reads have to be constructed together.
#[derive(Params)]
pub struct EarlyGroup {
    #[id = "dtimel"]
    pub delay_time_l: FloatParam,
    #[id = "dtimer"]
    pub delay_time_r: FloatParam,
    #[id = "doffl"]
    pub delay_offset_l: FloatParam,
    #[id = "doffr"]
    pub delay_offset_r: FloatParam,
    #[id = "dsync"]
    pub delay_sync: BoolParam,
    #[id = "ddivl"]
    pub delay_div_l: EnumParam<TempoDivision>,
    #[id = "ddivr"]
    pub delay_div_r: EnumParam<TempoDivision>,
    #[id = "dlink"]
    pub delay_link: BoolParam,
    #[id = "dfbr"]
    pub delay_feedback_r: FloatParam,
    #[id = "dfblink"]
    pub delay_fb_link: BoolParam,
    #[id = "dfb"]
    pub delay_feedback: FloatParam,
    #[id = "dinfocus"]
    pub delay_input_focus: FloatParam,
    #[id = "dcross"]
    pub delay_crossfeed: FloatParam,
    #[id = "dchar"]
    pub delay_character: FloatParam,
    #[id = "dflav"]
    pub delay_device: EnumParam<Device>,
    #[id = "ddamp"]
    pub delay_damping: FloatParam,
    #[id = "dmute"]
    pub delay_mute: BoolParam,

    // ---- Delay modulation (chorus / flange) ----
    #[id = "moddepth"]
    pub mod_depth: FloatParam,
    #[id = "modrate"]
    pub mod_rate: FloatParam,
    #[id = "modskew"]
    pub mod_skew: FloatParam,
    #[id = "modshape"]
    pub mod_shape: FloatParam,
    #[id = "modphase"]
    pub mod_stereo_phase: FloatParam,
}

/// How much of the early stage is heard, and how much of it feeds the tail.
///
/// Split out of [`EarlyGroup`] so the Reverb front end can own these two without owning the
/// delay. They are not delay controls, they are the *amount* of a stage: a panel with no
/// times, taps or feedback still has an opinion about how much early reflection is in the
/// sound and how hard it drives the tail. Unlike the `TailGroup` split, no preset forced
/// this one, which is the thinner reason of the two and recorded as such.
#[derive(Params)]
pub struct EarlyMixGroup {
    #[id = "dlevel"]
    pub delay_level: FloatParam,
    // Taken from the delay ahead of its level, so it is pre-fader: muting the delay to
    // listen to the tail must not also stop feeding the tail. It belongs to the delay
    // rather than to the feed matrix it is drawn beside, a DAW chain being able to express
    // the matrix but not a send taken from inside a stage.
    #[id = "dsend"]
    pub delay_send: FloatParam,
}

impl Default for EarlyMixGroup {
    fn default() -> Self {
        Self {
            delay_level: FloatParam::new(
                "Delay -> Out",
                0.0,
                FloatRange::Linear { min: 0.0, max: 1.0 },
            )
            .with_smoother(SmoothingStyle::Linear(GAIN_SMOOTH_MS))
            .with_unit(" %")
            .with_value_to_string(formatters::v2s_f32_percentage(1))
            .with_string_to_value(formatters::s2v_f32_percentage()),

            delay_send: FloatParam::new(
                "Delay -> Reverb Send",
                0.0,
                FloatRange::Linear { min: 0.0, max: 1.0 },
            )
            .with_smoother(SmoothingStyle::Linear(GAIN_SMOOTH_MS))
            .with_unit(" %")
            .with_value_to_string(formatters::v2s_f32_percentage(1))
            .with_string_to_value(formatters::s2v_f32_percentage()),
        }
    }
}

impl Default for EarlyGroup {
    fn default() -> Self {
        Self::new()
    }
}

impl EarlyGroup {
    /// Builds the group. The two time parameters format and parse themselves against the
    /// one band of delay times there is, which is [`crate::units::DELAY_TIME_MS`].
    pub fn new() -> Self {
        Self {
            // Normalised, with the band doing the mapping; the formatter prints the
            // real time so the host still shows milliseconds.
            delay_time_l: FloatParam::new(
                "Delay Time L",
                0.5,
                FloatRange::Linear { min: 0.0, max: 1.0 },
            )
            .with_value_to_string(Arc::new(|t| format_ms(delay_time_ms(t))))
            .with_string_to_value(Arc::new(|s| parse_leading_f32(s).map(delay_norm_from_ms))),

            delay_time_r: FloatParam::new(
                "Delay Time R",
                0.65,
                FloatRange::Linear { min: 0.0, max: 1.0 },
            )
            .with_value_to_string(Arc::new(|t| format_ms(delay_time_ms(t))))
            .with_string_to_value(Arc::new(|s| parse_leading_f32(s).map(delay_norm_from_ms))),

            // Offsets are a fraction of that channel's own delay time, not a
            // time in ms, so 50 % interleaves the channels perfectly whatever
            // the delay time or tempo. The offset sits outside the feedback
            // loop, so the repeat spacing is unchanged: this is a ping-pong
            // pattern with no cross-feed.
            delay_offset_l: FloatParam::new(
                "Delay Offset L",
                0.0,
                FloatRange::Linear { min: 0.0, max: 1.0 },
            )
            .with_unit(" % of time")
            .with_value_to_string(formatters::v2s_f32_percentage(1))
            .with_string_to_value(formatters::s2v_f32_percentage()),

            delay_offset_r: FloatParam::new(
                "Delay Offset R",
                0.0,
                FloatRange::Linear { min: 0.0, max: 1.0 },
            )
            .with_unit(" % of time")
            .with_value_to_string(formatters::v2s_f32_percentage(1))
            .with_string_to_value(formatters::s2v_f32_percentage()),

            delay_link: BoolParam::new("Delay Link L/R", false),
            delay_sync: BoolParam::new("Delay Sync", false),
            delay_div_l: EnumParam::new("Delay Div L", TempoDivision::Eighth),
            delay_div_r: EnumParam::new("Delay Div R", TempoDivision::QuarterDotted),

            delay_feedback_r: FloatParam::new(
                "Delay Feedback R",
                0.35,
                FloatRange::Linear { min: 0.0, max: 1.5 },
            )
            .with_unit(" %")
            .with_value_to_string(formatters::v2s_f32_percentage(1))
            .with_string_to_value(formatters::s2v_f32_percentage()),

            // Defaults on, so every existing preset and session keeps one feedback.
            delay_fb_link: BoolParam::new("Feedback Link R to L", true),

            delay_feedback: FloatParam::new(
                "Delay Feedback",
                0.35,
                // Past unity, which is only safe while something in the loop is bounding
                // it. The engine holds anything above 0.995 back to it unless an in-loop
                // saturator is active, so this range is reachable with Character up and
                // Char In Loop on, and inert otherwise. At 1.5 a linear loop would reach
                // 1e7 over six seconds of 150 ms repeats; saturated it settles at 1.34.
                FloatRange::Linear { min: 0.0, max: 1.5 },
            )
            .with_unit(" %")
            .with_value_to_string(formatters::v2s_f32_percentage(1))
            .with_string_to_value(formatters::s2v_f32_percentage()),

            delay_crossfeed: FloatParam::new(
                "Delay Cross-feed",
                0.0,
                FloatRange::Linear { min: 0.0, max: 1.0 },
            )
            .with_unit(" %")
            .with_value_to_string(formatters::v2s_f32_percentage(1))
            .with_string_to_value(formatters::s2v_f32_percentage()),

            // One axis of degradation, per flavour. The flavour decides which blocks the
            // axis drives, because an eight-bit bucket brigade is not a thing.
            delay_character: FloatParam::new(
                "Delay Character",
                0.0,
                FloatRange::Linear { min: 0.0, max: 1.0 },
            )
            .with_unit(" %")
            .with_value_to_string(formatters::v2s_f32_percentage(1))
            .with_string_to_value(formatters::s2v_f32_percentage()),

            delay_device: EnumParam::new("Character Device", Device::Tape),

            // In the loop each repeat passes through the blocks again, so grain and
            // distortion build as the echo dies; measured at +3.18 dB of accumulated
            // quantisation noise by repeat 6 against a post quantiser's +0.04 dB.
            delay_damping: FloatParam::new(
                "Delay Damping",
                8_000.0,
                FloatRange::Skewed {
                    min: 200.0,
                    max: 20_000.0,
                    factor: FloatRange::skew_factor(-2.0),
                },
            )
            .with_unit(" Hz")
            .with_value_to_string(formatters::v2s_f32_rounded(0)),

            // Monitoring, not sound: both default off and neither is written by a
            // preset. See `audible_halves` for the rule, and `presets` for why the
            // preset exception is deliberate.
            delay_mute: BoolParam::new("Mute Delay", false),

            // ---- Delay modulation ----
            // Depth is a fraction of the range's own maximum, so one control stays
            // useful whether you are flanging at 1 ms or wobbling a 1 s delay.
            mod_depth: FloatParam::new("Mod Depth", 0.0, FloatRange::Linear { min: 0.0, max: 1.0 })
                .with_unit(" %")
                .with_value_to_string(formatters::v2s_f32_percentage(1))
                .with_string_to_value(formatters::s2v_f32_percentage()),

            mod_rate: FloatParam::new(
                "Mod Rate",
                0.3,
                FloatRange::Skewed {
                    min: 0.01,
                    max: 30.0,
                    factor: FloatRange::skew_factor(-1.5),
                },
            )
            .with_unit(" Hz")
            .with_value_to_string(formatters::v2s_f32_rounded(2)),

            // One control over the shapes that exist rather than a longer list of them:
            // the analogue choruses worth copying are a sine that rises and falls at
            // different rates, which is not an entry in any table (ADR-0029).
            mod_skew: FloatParam::new(
                "Mod Skew",
                0.0,
                FloatRange::Linear {
                    min: -1.0,
                    max: 1.0,
                },
            )
            .with_value_to_string(formatters::v2s_f32_rounded(2)),

            // An axis, as the late sweep's shape knob is and as every other front end's is:
            // -1 triangle, 0 sine, +1 square, with everything between it reachable.
            mod_shape: FloatParam::new(
                "Mod Shape",
                0.0,
                FloatRange::Linear {
                    min: -1.0,
                    max: 1.0,
                },
            )
            .with_value_to_string(formatters::v2s_f32_rounded(2)),

            mod_stereo_phase: FloatParam::new(
                "Mod Stereo Phase",
                90.0,
                FloatRange::Linear {
                    min: 0.0,
                    max: 180.0,
                },
            )
            .with_unit(" deg")
            .with_value_to_string(formatters::v2s_f32_rounded(0)),

            delay_input_focus: FloatParam::new(
                "Delay Input",
                0.0,
                FloatRange::Linear { min: 0.0, max: 1.0 },
            )
            .with_unit(" %")
            .with_value_to_string(formatters::v2s_f32_percentage(1))
            .with_string_to_value(formatters::s2v_f32_percentage()),
        }
    }
}

/// The feed matrix, which ADR-0053 deletes.
///
/// Grouped rather than left scattered precisely because it is going: a DAW chain expresses
/// everything a triangular matrix can short of one source feeding two destinations at
/// independent gains, which is a bus. Whole, so a front end that does not want it simply
/// does not compose it and the group goes in one piece.
#[derive(Params)]
pub struct RoutingGroup {
    // ---- Input feeds ----
    //
    // The two feeds that were hardcoded to unity. With these and the send, series, parallel
    // and the blend between them are positions on continuous controls rather than a routing
    // enum (ADR-0029).
    #[id = "infeedd"]
    pub input_to_delay: FloatParam,
    #[id = "infeedr"]
    pub input_to_reverb: FloatParam,
    #[id = "inout"]
    pub input_to_out: FloatParam,
}

impl Default for RoutingGroup {
    fn default() -> Self {
        Self {
            // Both default to unity. These are *input* feeds: the `-> Out` levels are
            // output levels and the mutes act on the output side only, so turning a feed
            // down silences what a half is given while turning a level down silences what
            // it returns, and a tail already ringing hears the difference.
            input_to_delay: FloatParam::new(
                "Input -> Delay",
                1.0,
                FloatRange::Linear { min: 0.0, max: 1.0 },
            )
            .with_smoother(SmoothingStyle::Linear(GAIN_SMOOTH_MS))
            .with_unit(" %")
            .with_value_to_string(formatters::v2s_f32_percentage(1))
            .with_string_to_value(formatters::s2v_f32_percentage()),

            input_to_reverb: FloatParam::new(
                "Input -> Reverb",
                1.0,
                FloatRange::Linear { min: 0.0, max: 1.0 },
            )
            .with_smoother(SmoothingStyle::Linear(GAIN_SMOOTH_MS))
            .with_unit(" %")
            .with_value_to_string(formatters::v2s_f32_percentage(1))
            .with_string_to_value(formatters::s2v_f32_percentage()),

            // The dry's own level, so every path out of the matrix has one. It scales
            // the dry before Mix blends it, which is two controls over one path: whether
            // that reads well is a play-testing question, not one the chain settles.
            input_to_out: FloatParam::new(
                "In -> Out",
                1.0,
                FloatRange::Linear { min: 0.0, max: 1.0 },
            )
            .with_smoother(SmoothingStyle::Linear(GAIN_SMOOTH_MS))
            .with_unit(" %")
            .with_value_to_string(formatters::v2s_f32_percentage(1))
            .with_string_to_value(formatters::s2v_f32_percentage()),
        }
    }
}
