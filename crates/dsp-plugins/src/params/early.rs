//! The early stage around its two tap engines: what it is given, how much of it is heard,
//! and the feeds around it.
//!
//! The engines themselves are `super::taps`, nested twice by the Lab as the Mega nests
//! them. What is here is what the stage has one of whichever engine is speaking.

use nice_plug::prelude::*;

use super::smoothing::GAIN_SMOOTH_MS;

/// What the early stage has one of: whether it is heard, and what its delays are fed.
///
/// The lines, the grids, the medium and the sweep are the two `TapEngine`s and the groups
/// they share, which the Lab nests beside this rather than inside it, as the Mega does.
#[derive(Params)]
pub struct EarlyGroup {
    /// How much of the delays' input is the mono sum rather than each side's own channel.
    /// Routing, so it is the stage's and not either engine's.
    #[id = "dinfocus"]
    pub delay_input_focus: FloatParam,
    #[id = "dmute"]
    pub delay_mute: BoolParam,
}

/// How much of each engine is heard, how much of the stage is heard, and how much of it
/// feeds the tail.
///
/// Apart from [`EarlyGroup`] because these are the *amount* of a stage rather than its
/// routing. The two engine levels sit ahead of the stage's own level and of the send, so
/// the balance between A and B is set once and Early -> Out and Early -> Late both hear it.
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
    #[id = "dlvla"]
    pub level_a: FloatParam,
    #[id = "dlvlb"]
    pub level_b: FloatParam,
}

/// A level from silent to unity, smoothed as every level is.
fn level(name: &'static str, default: f32) -> FloatParam {
    FloatParam::new(name, default, FloatRange::Linear { min: 0.0, max: 1.0 })
        .with_smoother(SmoothingStyle::Linear(GAIN_SMOOTH_MS))
        .with_unit(" %")
        .with_value_to_string(formatters::v2s_f32_percentage(1))
        .with_string_to_value(formatters::s2v_f32_percentage())
}

impl Default for EarlyMixGroup {
    fn default() -> Self {
        Self {
            delay_level: level("Delay -> Out", 0.0),
            delay_send: level("Delay -> Reverb Send", 0.0),
            // A opens heard and B silent, as the core's own levels do, so a new instance is
            // one engine until a second is asked for.
            level_a: level("Engine A Level", 1.0),
            level_b: level("Engine B Level", 0.0),
        }
    }
}

impl Default for EarlyGroup {
    fn default() -> Self {
        Self {
            delay_input_focus: FloatParam::new(
                "Delay Input",
                0.0,
                FloatRange::Linear { min: 0.0, max: 1.0 },
            )
            .with_unit(" %")
            .with_value_to_string(formatters::v2s_f32_percentage(1))
            .with_string_to_value(formatters::s2v_f32_percentage()),

            // Monitoring, not sound: defaults off and no preset writes it. See
            // `audible_halves` for the rule, and `presets` for why the exception is
            // deliberate.
            delay_mute: BoolParam::new("Mute Delay", false),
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
