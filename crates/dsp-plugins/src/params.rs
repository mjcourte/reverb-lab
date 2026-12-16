//! The parameter groups, and the whole set the Lab registers.
//!
//! A group is the unit a front end composes: it owns the ones it shows and holds the rest at
//! their defaults, and `#[nested]` inlines each group's fields without prefixing their ids,
//! so regrouping cannot change what a saved project reads back (ADR-0053). A group no front
//! end can own in part is doing half the job of being a group, which is what cut `TailGroup`
//! out of `LateGroup` and `EarlyMixGroup` out of `EarlyGroup`.

use crate::units::{
    format_ms, parse_leading_f32, DelayRange, Device, GatePosition, InputMode, LineCount,
    MixTopology, ModShape, TempoDivision,
};
use crate::MAX_PREDELAY_MS;
use nice_plug::prelude::*;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;

/// Gain controls are smoothed per sample; structural controls (delay times, decay,
/// size, filter cutoffs) are applied once per block, which is inaudible for them and
/// keeps transcendentals out of the inner loop.
pub(crate) const GAIN_SMOOTH_MS: f32 = 20.0;

/// Post filter bounds. The ends come from the engine, which is where the fact that a
/// filter at its end is bypassed outright rather than run near unity actually lives; the
/// inner bounds are this crate's own, because they are the parameter's useful range and
/// not a property of the chain.
use dsp_core::instrument::engine::{POST_HP_MIN_HZ, POST_LP_MAX_HZ};
pub(crate) const POST_HP_MAX_HZ: f32 = 1_000.0;
pub(crate) const POST_LP_MIN_HZ: f32 = 1_000.0;
/// Size bounds. Named because the region reachability test sweeps them, and a test
/// carrying its own copy of a range is a test that stops meaning anything when the
/// range moves.
pub(crate) const LATE_SIZE_MIN: f32 = 0.25;
pub(crate) const LATE_SIZE_MAX: f32 = 2.0;

/// Which halves the mutes leave audible, as `(early, late)`.
///
/// A free function because the rule is the whole feature and deserves to be testable
/// without a buffer.
///
/// Solo used to live here too, solo-in-place, with the desk's rule that mute wins over
/// solo on the same half. It was removed when the signal path became a feed matrix: a
/// mute on every send and every output says the same thing and more, since what solo was
/// for Ã¢ÂÂ hearing one path on its own Ã¢ÂÂ is any other path muted, and the matrix makes that
/// reachable without a second control that can contradict the first (R90).
pub(crate) fn audible_halves(early_mute: bool, late_mute: bool) -> (bool, bool) {
    (!early_mute, !late_mute)
}

/// The detuner's two parameters, as a group a front end can own on its own.
///
/// The first of the groups ADR-0053 regroups `LabParams` into, so a front end composes
/// what it owns rather than inheriting all seventy-eight. Held with a plain `#[nested]`,
/// which inlines these fields without prefixing their IDs: `mpcents` and `mpmix` are what the
/// host was already promised and what it keeps being promised, which is the whole reason this
/// shape was chosen over a fresh struct per front end.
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

/// The delay: the stereo delay in front of the network, with its taps, its character and
/// its modulation.
///
/// The one group that cannot be built with `Default`, because the two time parameters
/// format themselves against whichever range is selected and so close over the range's
/// atomic. That is why `range` belongs here rather than with the output: the formatter and
/// the control it reads have to be constructed together.
#[derive(Params)]
pub struct EarlyGroup {
    #[id = "range"]
    pub range: EnumParam<DelayRange>,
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
    #[id = "dcloop"]
    pub delay_char_in_loop: BoolParam,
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
    pub mod_shape: EnumParam<ModShape>,
    #[id = "modphase"]
    pub mod_stereo_phase: FloatParam,
}

/// How much of the early stage is heard, and how much of it feeds the tail.
///
/// Split out of [`EarlyGroup`] so the Reverb front end can own these two without owning
/// the delay. They are not delay controls: they are the *amount* of a stage, and a panel
/// with no times, taps or feedback on it still has an opinion about how much early
/// reflection is in the sound and how hard it drives the tail.
///
/// Unlike the `TailGroup` split, no preset forced this one. The reverb presets were
/// checked first and every one of them leaves both at the base value Ã¢ÂÂ `Settings::default`
/// already has the early stage silent and the network up, "so a preset that writes nothing
/// about the halves still arrives as a reverb rather than as a delay". The boundary moved
/// for the control surface alone, which is the thinner reason of the two and is recorded
/// as such.
#[derive(Params)]
pub struct EarlyMixGroup {
    #[id = "dlevel"]
    pub delay_level: FloatParam,
    // Taken from the delay ahead of its level, so it is pre-fader: muting the delay to
    // listen to the tail must not also stop feeding the tail. It belongs to the delay
    // rather than to the feed matrix it was drawn beside, which is why it outlives the
    // matrix ADR-0053 deletes Ã¢ÂÂ a DAW chain can express the matrix, but not a send taken
    // from inside a stage.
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

impl EarlyGroup {
    /// Builds the group against the shared delay range, which the two time parameters
    /// format and parse themselves against.
    pub fn new(range_state: Arc<AtomicU32>) -> Self {
        let (fmt_l, parse_l) = (Arc::clone(&range_state), Arc::clone(&range_state));
        let (fmt_r, parse_r) = (Arc::clone(&range_state), Arc::clone(&range_state));

        Self {
            range: EnumParam::new("Delay Range", DelayRange::Short),

            // Normalised, with the range doing the mapping; the formatter prints the
            // real time so the host still shows milliseconds.
            delay_time_l: FloatParam::new(
                "Delay Time L",
                0.5,
                FloatRange::Linear { min: 0.0, max: 1.0 },
            )
            .with_value_to_string(Arc::new(move |t| {
                format_ms(DelayRange::from_u32(fmt_l.load(Ordering::Relaxed)).time_ms(t))
            }))
            .with_string_to_value(Arc::new(move |s| {
                let range = DelayRange::from_u32(parse_l.load(Ordering::Relaxed));
                parse_leading_f32(s).map(|ms| range.norm_from_ms(ms))
            })),

            delay_time_r: FloatParam::new(
                "Delay Time R",
                0.65,
                FloatRange::Linear { min: 0.0, max: 1.0 },
            )
            .with_value_to_string(Arc::new(move |t| {
                format_ms(DelayRange::from_u32(fmt_r.load(Ordering::Relaxed)).time_ms(t))
            }))
            .with_string_to_value(Arc::new(move |s| {
                let range = DelayRange::from_u32(parse_r.load(Ordering::Relaxed));
                parse_leading_f32(s).map(|ms| range.norm_from_ms(ms))
            })),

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
            delay_char_in_loop: BoolParam::new("Character In Loop", true),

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
            // different rates, which is not an entry in any table (R78, ADR-0029).
            mod_skew: FloatParam::new(
                "Mod Skew",
                0.0,
                FloatRange::Linear {
                    min: -1.0,
                    max: 1.0,
                },
            )
            .with_value_to_string(formatters::v2s_f32_rounded(2)),

            mod_shape: EnumParam::new("Mod Shape", ModShape::Sine),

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

/// What every front end ends with: the dry/wet blend, the level, the ceiling and the post
/// filters.
///
/// The one group no front end can do without, which is why it is a group rather than being
/// left in whichever struct happened to hold it. `Mix` is the master blend; the per-stage
/// levels live with their stages.
/// The output limiter's ceiling, alone, so a front end can leave the limiter out.
///
/// Split from [`OutputGroup`] for the Reverb, which has no limiter on its panel: a
/// parameter a panel does not draw is one the host can still automate and the player
/// cannot see, which is the failure the group split exists to avoid. Same reasoning as
/// `TailGroup` out of `LateGroup`, and the id is unchanged, so a saved patch still loads.
#[derive(Params)]
pub struct LimiterGroup {
    #[id = "outceil"]
    pub output_ceiling: FloatParam,
}

impl Default for LimiterGroup {
    fn default() -> Self {
        Self {
            // Not smoothed: it is a threshold rather than a gain, and the limiter's own
            // release is what stops a change in it being heard as a step.
            output_ceiling: FloatParam::new(
                "Ceiling",
                -0.3,
                FloatRange::Linear {
                    min: -24.0,
                    max: dsp_core::dynamics::limiter::MAX_CEILING_DB,
                },
            )
            .with_unit(" dB")
            .with_value_to_string(Arc::new(|db| format!("{db:.1}")))
            .with_string_to_value(Arc::new(parse_leading_f32)),
        }
    }
}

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
            // Mono -> Stereo is both the commonest case for a reverb and exactly what the
            // plugin did before this existed, so it is the default.
            channel_mode: EnumParam::new("Channel Mode", InputMode::Mono),

            mix: FloatParam::new("Mix", 0.35, FloatRange::Linear { min: 0.0, max: 1.0 })
                .with_smoother(SmoothingStyle::Linear(GAIN_SMOOTH_MS))
                .with_unit(" %")
                .with_value_to_string(formatters::v2s_f32_percentage(1))
                .with_string_to_value(formatters::s2v_f32_percentage()),

            output_gain: FloatParam::new(
                "Output",
                nice_plug::util::db_to_gain(0.0),
                FloatRange::Skewed {
                    min: nice_plug::util::db_to_gain(-36.0),
                    max: nice_plug::util::db_to_gain(12.0),
                    factor: FloatRange::gain_skew_factor(-36.0, 12.0),
                },
            )
            .with_smoother(SmoothingStyle::Logarithmic(GAIN_SMOOTH_MS))
            .with_unit(" dB")
            .with_value_to_string(formatters::v2s_f32_gain_to_db(2))
            .with_string_to_value(formatters::s2v_f32_gain_to_db()),

            // ---- Delay ----
            // Post tone, outside every feedback loop. These are NOT substitutes for
            // the in-loop damping controls: damping changes T60 per band, these change
            // level per band and leave every decay time alone.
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

/// The feed matrix, which ADR-0053 deletes.
///
/// Grouped rather than left scattered precisely because it is going: play-testing rejected
/// the signal-path row, and a DAW chain expresses everything a triangular matrix can short
/// of one source feeding two destinations at independent gains, which is a bus. Keeping it
/// whole means the front ends that do not want it simply do not compose it, and when the
/// last one stops composing it the group goes in one piece.
#[derive(Params)]
pub struct RoutingGroup {
    // ---- Input feeds ----
    //
    // The two feeds that were hardcoded to unity. With these and the send, series,
    // parallel and the blend between them are positions on continuous controls rather
    // than a routing enum: there was never a structural obstruction here, only two
    // numbers nobody had exposed. ADR-0029 for the test a mode has to pass, R21.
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
            // Both default to unity, which is what they were before they were controls:
            // opening this version of the plugin sounds like the last one.
            //
            // These are *input* feeds. The `-> Out` levels remain output levels, and the
            // mutes act on the output side only, so the feeds, the levels and two
            // monitoring switches decide what reaches the ear. Turning a feed down
            // silences what a half is given; turning a level down silences what it
            // returns, and a tail already ringing hears the difference.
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

            // The tremolo's row of the feed matrix. Its input feed defaults to zero and
            // the rest with it, so the chain opens as the two-insert one it was before
            // the tremolo existed, and nothing a preset does not mention changes.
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

/// The tremolo, which the standalone Tremolo plugin does not use.
///
/// Its own front end is a chain over `dsp_core::Tremolo` with six parameters of its own
/// (ADR-0053), so this group exists for the engine-backed front ends that keep the tremolo
/// as an insert. `trem_level` travels with it rather than with the feed matrix, matching
/// `delay_level` and `late_level` sitting with their own stages.
#[derive(Params)]
pub struct TremGroup {
    // ---- Input modulation (tremolo) ----
    // Amplitude rather than delay time, so it belongs to the input and not to the delay
    // the block above modulates. Where it sits is not here: it is the feeds, with the
    // other two inserts' (S5, R90).
    // The tremolo's row of the feed matrix, here rather than in `RoutingGroup` because a
    // feed is only meaningful where the stage it feeds is. A panel that does not draw the
    // tremolo must not leave a host able to automate what the tremolo sends, and holding
    // one group is how that is said once. Forward-only, which keeps the three a DAG and
    // so needs no stability argument.
    #[id = "infeedt"]
    pub input_to_trem: FloatParam,
    #[id = "tremdel"]
    pub trem_to_delay: FloatParam,
    #[id = "tremrev"]
    pub trem_to_reverb: FloatParam,
    #[id = "tremrate"]
    pub trem_rate: FloatParam,
    #[id = "tremdepth"]
    pub trem_depth: FloatParam,
    #[id = "tremshape"]
    pub trem_shape: EnumParam<ModShape>,
    #[id = "tremphase"]
    pub trem_stereo_phase: FloatParam,
    #[id = "tremlvl"]
    pub trem_level: FloatParam,
}

impl Default for TremGroup {
    fn default() -> Self {
        Self {
            input_to_trem: FloatParam::new(
                "Input -> Trem",
                0.0,
                FloatRange::Linear { min: 0.0, max: 1.0 },
            )
            .with_smoother(SmoothingStyle::Linear(GAIN_SMOOTH_MS))
            .with_unit(" %")
            .with_value_to_string(formatters::v2s_f32_percentage(1))
            .with_string_to_value(formatters::s2v_f32_percentage()),

            trem_to_delay: FloatParam::new(
                "Trem -> Delay",
                0.0,
                FloatRange::Linear { min: 0.0, max: 1.0 },
            )
            .with_smoother(SmoothingStyle::Linear(GAIN_SMOOTH_MS))
            .with_unit(" %")
            .with_value_to_string(formatters::v2s_f32_percentage(1))
            .with_string_to_value(formatters::s2v_f32_percentage()),

            trem_to_reverb: FloatParam::new(
                "Trem -> Reverb",
                0.0,
                FloatRange::Linear { min: 0.0, max: 1.0 },
            )
            .with_smoother(SmoothingStyle::Linear(GAIN_SMOOTH_MS))
            .with_unit(" %")
            .with_value_to_string(formatters::v2s_f32_percentage(1))
            .with_string_to_value(formatters::s2v_f32_percentage()),

            trem_rate: FloatParam::new(
                "Trem Rate",
                4.0,
                FloatRange::Skewed {
                    min: 0.05,
                    max: dsp_core::effects::tremolo::MAX_RATE_HZ,
                    factor: FloatRange::skew_factor(-1.0),
                },
            )
            .with_unit(" Hz")
            .with_value_to_string(formatters::v2s_f32_rounded(2)),

            // Full depth reaches silence, so the top of this range is a gate with a sine
            // on it rather than a louder tremolo.
            trem_depth: FloatParam::new(
                "Trem Depth",
                0.6,
                FloatRange::Linear { min: 0.0, max: 1.0 },
            )
            .with_unit(" %")
            .with_value_to_string(formatters::v2s_f32_percentage(1)),

            trem_shape: EnumParam::new("Trem Shape", ModShape::Sine),

            // Half a turn is the two channels in opposition, which is an auto-pan and not
            // a tremolo at all Ã¢ÂÂ the same control reaching a different effect, so it is
            // one knob and not a mode (ADR-0029).
            trem_stereo_phase: FloatParam::new(
                "Trem Phase",
                0.0,
                FloatRange::Linear {
                    min: 0.0,
                    max: 360.0,
                },
            )
            .with_unit(" deg")
            .with_value_to_string(formatters::v2s_f32_rounded(0)),

            trem_level: FloatParam::new(
                "Trem -> Out",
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

/// The seven controls that walk the one structure from a delay to a cloud, which every
/// engine-backed front end owns.
///
/// Split out of [`LateGroup`] because the Delay front end is owed these and not the rest.
/// ADR-0028 claims delay and reverb are one structure and Density is the control that
/// walks it, so a Delay plugin without Density would deny the thesis the project is built
/// on. Size, decay, tone and level come with it: Density chooses where on the axis you are,
/// and those four are what the position is heard as.
///
/// Line count and topology are here on narrower evidence. They are the network's own
/// structure rather than front-panel controls for a delay. The evidence was `Circulating
/// Delay`, which ran entirely on the network at eight lines and a ping-pong ring, and a
/// preset that loads a ring the panel cannot move off is worse than a panel with two
/// controls more than it needs. That preset has since left this list (ADR-0065), but the
/// controls stay: the Lab is the whole parameter set, and a ring is still a thing the
/// network can be wired into.
#[derive(Params)]
pub struct ContinuumGroup {
    #[id = "ldensity"]
    pub late_density: FloatParam,
    #[id = "llines"]
    pub late_lines: EnumParam<LineCount>,
    #[id = "ldecay"]
    pub late_decay: FloatParam,
    #[id = "lsize"]
    pub late_size: FloatParam,
    #[id = "ltone"]
    pub late_tone: FloatParam,
}

/// How much of the tail reaches the output, alone, so a front end can leave it out.
///
/// Split from [`ContinuumGroup`] for the Reverb, where it is redundant: with no early
/// stage to balance against, the tail level and Mix are one gain in series and every
/// reverb preset sets this to full. The Lab needs it, because there it is what sets the
/// early stage against the late one. Same move as `LimiterGroup`, and the id is
/// unchanged so a saved patch still loads.
#[derive(Params)]
pub struct LateMixGroup {
    #[id = "llevel"]
    pub late_level: FloatParam,
}

impl Default for LateMixGroup {
    fn default() -> Self {
        Self {
            late_level: FloatParam::new(
                "Reverb -> Out",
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

impl ContinuumGroup {
    /// The group with the one default that differs between front ends supplied.
    ///
    /// Density and the reverb level are the only two: a Reverb opens as a cloud at full
    /// level, a Delay opens at the identity end of the same axis, and every other control
    /// here means the same thing wherever you are on it. The axis is shared (ADR-0028);
    /// where a front end starts on it is not.
    fn with_defaults(density: f32) -> Self {
        Self {
            // See dsp_core::controls::density for why those six are not independent.
            late_density: FloatParam::new(
                "Density",
                density,
                FloatRange::Linear { min: 0.0, max: 1.0 },
            )
            .with_unit(" %")
            .with_value_to_string(formatters::v2s_f32_percentage(1))
            .with_string_to_value(formatters::s2v_f32_percentage()),

            // A CPU ceiling, not a sound-design control: the spine still walks the
            // whole journey, it just does so within this budget.
            late_lines: EnumParam::new("Lines (Max)", LineCount::Sixteen),

            late_decay: FloatParam::new(
                "Decay (T60)",
                1.8,
                FloatRange::Skewed {
                    min: 0.05,
                    max: 20.0,
                    factor: FloatRange::skew_factor(-1.5),
                },
            )
            .with_unit(" s")
            .with_value_to_string(formatters::v2s_f32_rounded(2)),

            late_size: FloatParam::new(
                "Size",
                1.0,
                FloatRange::Linear {
                    min: LATE_SIZE_MIN,
                    max: LATE_SIZE_MAX,
                },
            )
            .with_value_to_string(formatters::v2s_f32_rounded(2)),

            // In-loop, and the only control that can make a band ring LONGER than
            // the calibrated decay. A damping low-pass can only ever shorten.
            late_tone: FloatParam::new("Tone", 0.5, FloatRange::Linear { min: 0.0, max: 1.0 })
                .with_unit(" %")
                .with_value_to_string(formatters::v2s_f32_percentage(1))
                .with_string_to_value(formatters::s2v_f32_percentage()),
        }
    }

    /// Where a Delay front end opens: the identity end of the axis, with the network
    /// silent.
    ///
    /// An FDN whose mixing matrix is the identity is a bank of independent delay lines,
    /// so density at zero is not the reverb turned down Ã¢ÂÂ it is the delay (ADR-0028).
    /// The level is zero with it, because a delay that opened with a tail would be a
    /// reverb that happens to have a delay panel, which is the product confusion the
    /// suite exists to end. Both controls are on the panel, so walking to a cloud is one
    /// gesture away rather than hidden.
    pub fn for_delay() -> Self {
        Self::with_defaults(0.0)
    }
}

impl Default for ContinuumGroup {
    /// Where the Lab and the Reverb open: a cloud at full level.
    fn default() -> Self {
        Self::with_defaults(1.0)
    }
}

/// Where the tail starts, where it is fed, and whether it moves: the network controls a
/// delay turns out to need.
///
/// Split out of [`LateGroup`] on the presets, not on taste. Building the Delay front end
/// on the continuum alone failed its own check: `Circulating Delay` wanted no pre-delay,
/// one injection point and no modulation, and `Dual Mono Delay` wants the rings fully
/// separated. Those are not the network interior Ã¢ÂÂ they are how a delay places and feeds
/// a tail, and a front end that could not reach them would load those presets quietly
/// wrong. The first of the two has since left the list (ADR-0065); the split it argued for
/// is unchanged, because the second still asks for it.
///
/// The modulation rate travels with its depth even though no preset asks for it,
/// because a depth control whose rate lives on another panel is half a control.
#[derive(Params)]
pub struct TailGroup {
    #[id = "lpre"]
    pub late_predelay: FloatParam,
    #[id = "lmoddep"]
    pub late_mod_depth: FloatParam,
    #[id = "lmodrate"]
    pub late_mod_rate: FloatParam,
    #[id = "lmodshp"]
    pub late_mod_shape: FloatParam,
    #[id = "lmodskw"]
    pub late_mod_skew: FloatParam,
    #[id = "lmodbia"]
    pub late_mod_bias: FloatParam,
    #[id = "lmodjit"]
    pub late_mod_jitter: FloatParam,
}

impl Default for TailGroup {
    fn default() -> Self {
        Self {
            late_predelay: FloatParam::new(
                "Pre-delay",
                20.0,
                FloatRange::Skewed {
                    min: 0.0,
                    max: MAX_PREDELAY_MS,
                    factor: FloatRange::skew_factor(-1.5),
                },
            )
            .with_unit(" ms")
            .with_value_to_string(formatters::v2s_f32_rounded(1)),

            // Defaults to 0, so existing sessions are unchanged.
            // tail is heard as ringing even when it is spectrally smooth, and measurement
            // says the tail here *is* smooth: 29.9 % late-band peakiness against 29.6 %
            // for an ideally diffuse reference. So diffusion was never the lever;
            // modulation is, and its effect is temporal, which no spectral measure sees.
            // That makes it a judgement for ears, so it needs to be reachable.
            late_mod_depth: FloatParam::new(
                "Reverb Mod Depth",
                0.15,
                FloatRange::Skewed {
                    min: 0.0,
                    max: 3.0,
                    factor: FloatRange::skew_factor(-1.0),
                },
            )
            .with_unit(" ms")
            .with_value_to_string(formatters::v2s_f32_rounded(3)),

            // Movement without pitch movement. Delay modulation resamples, so it shifts
            // pitch Ã¢ÂÂ and in a feedback loop every pass shifts it again: 0.5 ms measured
            late_mod_rate: FloatParam::new(
                "Reverb Mod Rate",
                0.7,
                FloatRange::Skewed {
                    min: 0.05,
                    max: 5.0,
                    factor: FloatRange::skew_factor(-1.0),
                },
            )
            .with_unit(" Hz")
            .with_value_to_string(formatters::v2s_f32_rounded(2)),

            // The same four the delay sweep has, on the network's own oscillator. Safe at
            // every setting for a reason that is the mixer's rather than theirs: a line
            // sweep moves a read position and never touches the matrix, so no waveform
            // here can cost the losslessness ADR-0001..0004 guarantee.
            late_mod_shape: FloatParam::new(
                "Reverb Mod Shape",
                0.0,
                FloatRange::Linear { min: 0.0, max: 1.0 },
            )
            .with_value_to_string(formatters::v2s_f32_rounded(2)),

            late_mod_skew: FloatParam::new(
                "Reverb Mod Skew",
                0.0,
                FloatRange::Linear {
                    min: -1.0,
                    max: 1.0,
                },
            )
            .with_value_to_string(formatters::v2s_f32_rounded(2)),

            late_mod_bias: FloatParam::new(
                "Reverb Mod Bias",
                0.0,
                FloatRange::Linear {
                    min: -1.0,
                    max: 1.0,
                },
            )
            .with_value_to_string(formatters::v2s_f32_rounded(2)),

            late_mod_jitter: FloatParam::new(
                "Reverb Mod Jitter",
                0.0,
                FloatRange::Linear { min: 0.0, max: 1.0 },
            )
            .with_unit(" %")
            .with_value_to_string(formatters::v2s_f32_percentage(0))
            .with_string_to_value(formatters::s2v_f32_percentage()),
        }
    }
}

/// The network's shape: how the lines are grouped, where the input enters, and how far
/// apart the groups are held.
///
/// Its own group because the Reverb holds all four while the Lab shows them. Measured
/// against Scatter at sixteen lines they move nothing an ear is given to notice â density,
/// mixing time and T60 come out flat across every ring count â and the first three only
/// do anything once the fourth is up (`--bin topology`). The ids are the ones they had in
/// `ContinuumGroup`, `TailGroup` and `LateGroup`, so a patch written before the move still
/// loads: a group is where a parameter is declared, and an id is what a host stores.
#[derive(Params)]
pub struct NetworkShapeGroup {
    #[id = "ltopo"]
    pub late_topology: EnumParam<MixTopology>,
    #[id = "linfocus"]
    pub late_input_focus: FloatParam,
    #[id = "lringamt"]
    pub late_ring_amount: FloatParam,
    #[id = "lgsep"]
    pub late_group_separation: FloatParam,
}

impl Default for NetworkShapeGroup {
    fn default() -> Self {
        Self {
            late_topology: EnumParam::new("Mix Topology", MixTopology::Scatter),

            late_input_focus: FloatParam::new(
                "Input Focus",
                0.0,
                FloatRange::Linear { min: 0.0, max: 1.0 },
            )
            .with_unit(" %")
            .with_value_to_string(formatters::v2s_f32_percentage(1))
            .with_string_to_value(formatters::s2v_f32_percentage()),

            late_ring_amount: FloatParam::new(
                "Ring Amount",
                1.0,
                FloatRange::Linear { min: 0.0, max: 1.0 },
            )
            .with_unit(" %")
            .with_value_to_string(formatters::v2s_f32_percentage(1))
            .with_string_to_value(formatters::s2v_f32_percentage()),

            late_group_separation: FloatParam::new(
                "Ring Separation",
                0.0,
                FloatRange::Linear { min: 0.0, max: 1.0 },
            )
            .with_unit(" %")
            .with_value_to_string(formatters::v2s_f32_percentage(1))
            .with_string_to_value(formatters::s2v_f32_percentage()),
        }
    }
}

/// The early stage's tap train, which only the tap plugins draw.
///
/// Its own group because the Lab is a dual delay now, and a dual delay has one tap a
/// side: the trains went to the Multitap and the Mega, where a layout is the subject
/// rather than a row of four knobs under a delay (ADR-0063). Held at a count of one,
/// which is what the default already was, so holding it changes no sound — only who can
/// reach it. The ids are unchanged, so a patch written before the move still loads.
#[derive(Params)]
pub struct TapsGroup {
    #[id = "dtaps"]
    pub delay_taps: IntParam,
    #[id = "dtapsp"]
    pub delay_tap_spacing: FloatParam,
    #[id = "dtapdk"]
    pub delay_tap_decay: FloatParam,
    #[id = "dtapspr"]
    pub delay_tap_spread: FloatParam,
}

impl Default for TapsGroup {
    fn default() -> Self {
        Self {
            // The output pattern. One tap is the delay as it was before taps existed, so
            // the defaults here are what every existing patch already sounds like.
            delay_taps: IntParam::new("Taps", 1, IntRange::Linear { min: 1, max: 4 }),

            // Signed, and the sign is the whole point: forwards the pattern fills the
            // time after the first repeat, backwards it fills the time before it and the
            // lap becomes the figure (ADR-0046). Far enough backwards a tap would read
            // ahead of the input, which the line clamps rather than refuses Ã¢ÂÂ the usable
            // depth is a count of taps at a time.
            delay_tap_spacing: FloatParam::new(
                "Tap Spacing",
                1.0,
                FloatRange::Linear {
                    min: -1.0,
                    max: 2.0,
                },
            )
            .with_unit(" x")
            .with_value_to_string(formatters::v2s_f32_rounded(2)),

            delay_tap_decay: FloatParam::new(
                "Tap Decay",
                3.0,
                FloatRange::Linear {
                    min: 0.0,
                    max: 12.0,
                },
            )
            .with_unit(" dB")
            .with_value_to_string(formatters::v2s_f32_rounded(1)),

            delay_tap_spread: FloatParam::new(
                "Tap Spread",
                0.0,
                FloatRange::Linear { min: 0.0, max: 1.0 },
            )
            .with_unit(" %")
            .with_value_to_string(formatters::v2s_f32_percentage(1))
            .with_string_to_value(formatters::s2v_f32_percentage()),
        }
    }
}

/// The network: everything behind the delay, which ADR-0053 gives to the Reverb front end
/// and, in part, to the Delay one.
///
/// The Delay front end needs `late_density`, `late_size`, `late_decay`, `late_tone` and
/// `late_level` whatever else it does without: Density is the control that walks a delay to
/// a cloud (ADR-0028), so a delay without it would deny the claim the project is built on,
/// and the delay family reached the network often enough to be worth the control even now
/// that no preset of it runs on the network alone (ADR-0065).
#[derive(Params)]
pub struct LateGroup {
    #[id = "lmtxdep"]
    pub late_matrix_depth: FloatParam,
    #[id = "lmtxrate"]
    pub late_matrix_rate: FloatParam,
    #[id = "ldstdep"]
    pub late_dist_depth: FloatParam,
    #[id = "ldstrate"]
    pub late_dist_rate: FloatParam,
    #[id = "lwidth"]
    pub late_width: FloatParam,
    #[id = "lfreeze"]
    pub late_freeze: BoolParam,
}

/// The tail's monitor switch, alone, so a front end can leave it out.
///
/// Split from [`LateGroup`] for the Reverb, where it is half a control: it is one side
/// of the Lab's A/B pair and the other side, `delay_mute`, is in a group this front end
/// already holds. On a panel with one stage, muting that stage is the bypass the host
/// already provides. Same move as `LimiterGroup` and `LateMixGroup`, id unchanged.
#[derive(Params)]
pub struct MonitorGroup {
    #[id = "lmute"]
    pub late_mute: BoolParam,
}

impl Default for MonitorGroup {
    fn default() -> Self {
        Self {
            late_mute: BoolParam::new("Mute Reverb", false),
        }
    }
}

impl Default for LateGroup {
    fn default() -> Self {
        Self {
            // Promoted out of the macro, and the hardcoded 0.7 Hz rate with it. A static
            // 59.7 cents of spread in a three-second tail against the 3.8 cents a single
            // pass predicts. Rotating the mixing matrix resamples nothing, so the same
            // amount of movement costs 0.55 cents instead. Lossless at every setting,
            // measured to +0.08 dB at full depth.
            late_matrix_depth: FloatParam::new(
                "Matrix Mod Depth",
                0.25,
                FloatRange::Linear { min: 0.0, max: 1.0 },
            )
            .with_unit(" %")
            .with_value_to_string(formatters::v2s_f32_percentage(1))
            .with_string_to_value(formatters::s2v_f32_percentage()),

            late_matrix_rate: FloatParam::new(
                "Matrix Mod Rate",
                0.11,
                FloatRange::Skewed {
                    min: 0.01,
                    max: 4.0,
                    factor: FloatRange::skew_factor(-1.0),
                },
            )
            .with_unit(" Hz")
            .with_value_to_string(formatters::v2s_f32_rounded(2)),

            // Unipolar, and the panel calls it Spread rather than Focus: it rests at the
            // input spread over every line and reaches toward one, so what the control
            // does is take the spread away and give it back. Focus itself is held at rest
            // on this panel Ã¢ÂÂ standing still it measures close to a level trade, and only
            // moving does it become a character (`--bin distribution`).
            late_dist_depth: FloatParam::new(
                "Spread Mod Depth",
                0.0,
                FloatRange::Linear { min: 0.0, max: 1.0 },
            )
            .with_unit(" %")
            .with_value_to_string(formatters::v2s_f32_percentage(1))
            .with_string_to_value(formatters::s2v_f32_percentage()),

            late_dist_rate: FloatParam::new(
                "Spread Mod Rate",
                0.3,
                FloatRange::Skewed {
                    min: 0.01,
                    max: 4.0,
                    factor: FloatRange::skew_factor(-1.0),
                },
            )
            .with_unit(" Hz")
            .with_value_to_string(formatters::v2s_f32_rounded(2)),

            // Promoted out of the density macro. The spine widened the image as
            // density rose, which is reasonable for a reverb but wrong for a sparse
            // circulating delay, where wide pans are the whole point: at density
            // 0.10 the spine gave a spread of 0.300 and the taps nearly collapsed
            // to the centre. Density and stereo width are not the same axis.
            late_width: FloatParam::new("Width", 1.0, FloatRange::Linear { min: 0.0, max: 1.0 })
                .with_unit(" %")
                .with_value_to_string(formatters::v2s_f32_percentage(1))
                .with_string_to_value(formatters::s2v_f32_percentage()),

            // Infinite hold. Nearly free because the mixing matrix is orthogonal at
            // every setting, so unity gains preserve the state's energy exactly.
            late_freeze: BoolParam::new("Freeze", false),
        }
    }
}

/// The gate and expander, which ADR-0053 gives to the Reverb front end alone, at the end.
///
/// One knob covers both: 1:1 is the bypass and 20:1 is indistinguishable from a hard gate,
/// so the mode switch the hardware needs is not reproduced here (ADR-0029).
#[derive(Params)]
pub struct GateGroup {
    #[id = "gatepos"]
    pub gate_position: EnumParam<GatePosition>,
    #[id = "gatethr"]
    pub gate_threshold: FloatParam,
    #[id = "gaterng"]
    pub gate_range: FloatParam,
    #[id = "gaterat"]
    pub gate_ratio: FloatParam,
    #[id = "gateatk"]
    pub gate_attack: FloatParam,
    #[id = "gatehld"]
    pub gate_hold: FloatParam,
    #[id = "gaterel"]
    pub gate_release: FloatParam,
}

impl Default for GateGroup {
    fn default() -> Self {
        Self {
            gate_position: EnumParam::new("Gate", GatePosition::Off),

            gate_threshold: FloatParam::new(
                "Gate Threshold",
                -40.0,
                FloatRange::Linear {
                    min: -80.0,
                    max: 0.0,
                },
            )
            .with_unit(" dB")
            .with_step_size(0.1),

            // A floor rather than a target: 40 dB down already reads as a gate, and
            // cutting all the way to silence reads as a fault instead.
            gate_range: FloatParam::new(
                "Gate Range",
                40.0,
                FloatRange::Linear {
                    min: 0.0,
                    max: 80.0,
                },
            )
            .with_unit(" dB")
            .with_step_size(0.1),

            // 1:1 is the bypass and 20:1 is indistinguishable from a hard gate, so this
            // one knob covers both the gate and the expander the hardware splits into a
            // mode switch.
            gate_ratio: FloatParam::new(
                "Gate Ratio",
                20.0,
                FloatRange::Linear {
                    min: 1.0,
                    max: 20.0,
                },
            )
            .with_step_size(0.1),

            gate_attack: FloatParam::new(
                "Gate Attack",
                1.0,
                FloatRange::Skewed {
                    min: 0.05,
                    max: 100.0,
                    factor: FloatRange::skew_factor(-1.0),
                },
            )
            .with_value_to_string(Arc::new(format_ms)),

            gate_hold: FloatParam::new(
                "Gate Hold",
                10.0,
                FloatRange::Skewed {
                    min: 0.0,
                    max: 500.0,
                    factor: FloatRange::skew_factor(-1.0),
                },
            )
            .with_value_to_string(Arc::new(format_ms)),

            gate_release: FloatParam::new(
                "Gate Release",
                100.0,
                FloatRange::Skewed {
                    min: 1.0,
                    max: 2_000.0,
                    factor: FloatRange::skew_factor(-1.0),
                },
            )
            .with_value_to_string(Arc::new(format_ms)),
        }
    }
}

/// Ducking and swell, which key on the input and act on the whole wet.
///
/// ADR-0053 gives this group to both the Delay and the Reverb front ends, because it has no
/// position in the chain to argue about: it is keyed on what comes in and applied to what
/// goes out, so either product can carry it without carrying the other's structure.
#[derive(Params)]
pub struct DynamicsGroup {
    #[id = "duckamt"]
    pub duck_amount: FloatParam,
    #[id = "duckthr"]
    pub duck_threshold: FloatParam,
    #[id = "duckrel"]
    pub duck_release: FloatParam,
    #[id = "swell"]
    pub swell: FloatParam,
}

impl Default for DynamicsGroup {
    fn default() -> Self {
        Self {
            duck_amount: FloatParam::new(
                "Duck",
                dsp_core::dynamics::follower::BYPASS_AMOUNT_DB,
                FloatRange::Linear {
                    min: dsp_core::dynamics::follower::BYPASS_AMOUNT_DB,
                    max: 24.0,
                },
            )
            .with_unit(" dB")
            .with_value_to_string(Arc::new(|db| format!("{db:.1}")))
            .with_string_to_value(Arc::new(parse_leading_f32)),

            duck_threshold: FloatParam::new(
                "Duck Thresh",
                -30.0,
                FloatRange::Linear {
                    min: -60.0,
                    max: 0.0,
                },
            )
            .with_unit(" dB")
            .with_value_to_string(Arc::new(|db| format!("{db:.1}")))
            .with_string_to_value(Arc::new(parse_leading_f32)),

            swell: FloatParam::new("Swell", 0.0, FloatRange::Linear { min: 0.0, max: 1.0 })
                .with_unit(" %")
                .with_value_to_string(formatters::v2s_f32_percentage(1))
                .with_string_to_value(formatters::s2v_f32_percentage()),

            duck_release: FloatParam::new(
                "Duck Release",
                200.0,
                FloatRange::Skewed {
                    min: dsp_core::dynamics::follower::MIN_RELEASE_MS,
                    max: 2_000.0,
                    factor: FloatRange::skew_factor(-1.0),
                },
            )
            .with_value_to_string(Arc::new(format_ms)),
        }
    }
}

#[derive(Params)]
pub struct LabParams {
    /// No longer persisted. The framework stopped saving window size with preset state,
    /// and `Arc<EguiEditorState>` is no longer a `PersistentField` Ã¢ÂÂ so a `#[persist]`
    /// here is not a lost nicety but a compile error.
    pub editor_state: std::sync::Arc<nice_plug_egui::EguiEditorState>,

    // ---- Output ----
    #[nested]
    pub output: OutputGroup,

    #[nested]
    pub limiter: LimiterGroup,

    // ---- Post tone, outside every feedback loop ----
    pub micro: MicropitchGroup,
    pub taps: TapsGroup,

    // ---- Delay section ----
    #[nested]
    pub early: EarlyGroup,
    #[nested]
    pub early_mix: EarlyMixGroup,

    #[nested]
    pub routing: RoutingGroup,

    pub trem: TremGroup,

    // ---- Late reflections (FDN) ----
    #[nested]
    pub continuum: ContinuumGroup,

    #[nested]
    pub network_shape: NetworkShapeGroup,

    #[nested]
    pub late_mix: LateMixGroup,

    #[nested]
    pub tail: TailGroup,

    #[nested]
    pub late: LateGroup,

    #[nested]
    pub monitor: MonitorGroup,

    // ---- Gate / expander ----
    pub gate: GateGroup,

    #[nested]
    pub dynamics: DynamicsGroup,
}

impl LabParams {
    /// Every group this panel holds, as `Params`, for walking their parameters.
    ///
    /// The tremolo, the micropitch and the gate still run; what they no longer are is
    /// controls, here or in a host. The Lab is the delay and the reverb now, built up
    /// from the two front ends that earned their own plugins, and a stage with no panel
    /// must not be left automatable from a host where the player cannot see it.
    fn held_groups(&self) -> [&dyn Params; 4] {
        [&self.micro, &self.trem, &self.gate, &self.taps]
    }

    /// Bring the held groups' smoothers to their parameters' values.
    ///
    /// The wrapper does this at activate for everything in `param_map`, and a held group
    /// is by definition not in it, so without this their smoothers read zero for the life
    /// of the instance. That is not a quiet stage: `trem_level` at zero is silence where
    /// the parameter says unity, and the Reverb front end shipped mute for exactly this
    /// reason before anyone noticed.
    pub(crate) fn wake_held_smoothers(&self, sample_rate: f32) {
        for group in self.held_groups() {
            for (_, ptr, _) in group.param_map() {
                // Safe: the parameter set outlives this call, which is the requirement.
                unsafe { ptr._internal_update_smoother(sample_rate, true) };
            }
        }
    }
}

impl Default for LabParams {
    fn default() -> Self {
        Self::new(Arc::new(AtomicU32::new(DelayRange::Short.to_u32())))
    }
}

impl LabParams {
    pub fn new(range_state: Arc<AtomicU32>) -> Self {
        Self {
            editor_state: crate::editor::default_state(),

            output: OutputGroup::default(),
            limiter: LimiterGroup::default(),

            micro: MicropitchGroup::default(),
            taps: TapsGroup::default(),

            early: EarlyGroup::new(range_state),
            early_mix: EarlyMixGroup::default(),
            trem: TremGroup::default(),
            routing: RoutingGroup::default(),

            // ---- Late ----
            continuum: ContinuumGroup::default(),
            network_shape: NetworkShapeGroup::default(),
            late_mix: LateMixGroup::default(),
            monitor: MonitorGroup::default(),

            tail: TailGroup::default(),

            late: LateGroup::default(),

            gate: GateGroup::default(),

            dynamics: DynamicsGroup::default(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::presets;

    /// The exact set of parameter IDs the host sees, pinned.
    ///
    /// An ID is a permanent promise: a project stores it, so changing, dropping or
    /// prefixing one silently loads a session with that control at its default. This list
    /// exists so the suite split can be proven not to touch them Ã¢ÂÂ the parameters are being
    /// regrouped into nested `Params` structs so each front end can own a subset, and plain
    /// `#[nested]` inlines fields without prefixing precisely so that this test keeps
    /// passing (ADR-0053).
    ///
    /// Deliberately the whole list rather than a count: a count cannot tell a rename from a
    /// reorder, and it was a count alone that let `Surface::for_name` go wrong.
    #[test]
    fn the_host_sees_exactly_these_parameter_ids() {
        const PINNED: [&str; 63] = [
            "chanmode", "dchar", "dcloop", "dcross", "ddamp", "ddivl", "ddivr", "dfb", "dfblink",
            "dfbr", "dflav", "dinfocus", "dlevel", "dlink", "dmute", "doffl", "doffr", "dsend",
            "dsync", "dtimel", "dtimer", "duckamt", "duckrel", "duckthr", "infeedd", "infeedr",
            "inout", "ldecay", "ldensity", "ldstdep", "ldstrate", "lfreeze", "lgsep", "linfocus",
            "llevel", "llines", "lmoddep", "lmodbia", "lmodjit", "lmodshp", "lmodskw", "lmodrate",
            "lmtxdep", "lmtxrate", "lmute", "lpre", "lringamt", "lsize", "ltone", "ltopo",
            "lwidth", "mix", "moddepth", "modphase", "modrate", "modshape", "modskew", "outceil",
            "outgain", "posthp", "postlp", "range", "swell",
        ];

        let params = LabParams::default();
        let mut got: Vec<String> = params
            .param_map()
            .into_iter()
            .map(|(id, _, _)| id)
            .collect();
        got.sort_unstable();
        let got: Vec<&str> = got.iter().map(String::as_str).collect();

        let mut want: Vec<&str> = PINNED.to_vec();
        want.sort_unstable();
        assert_eq!(got, want, "the parameter IDs the host is promised");
    }

    #[test]
    fn every_preset_can_be_written_back_into_the_controls() {
        // A resolved preset cannot be inverted, so the annex in `presets::Surface` says
        // which range and which divisions it was written in. What that cannot fix is a
        // setting the controls have no way to express: a line count between the menu's
        // steps, or a sweep deeper than the range allows. Either loads as a preset that
        // is quietly not the preset.
        for p in presets::all() {
            let n = p.name;
            let s = &p.settings;
            assert_eq!(
                LineCount::from_count(s.lines).count(),
                s.lines,
                "{n}: {} lines is between the menu's steps",
                s.lines
            );
            let depth = s.mod_depth_ms / p.surface.range.max_mod_depth_ms();
            assert!(
                (0.0..=1.0).contains(&depth),
                "{n}: {} ms of sweep is more than {:?} allows",
                s.mod_depth_ms,
                p.surface.range
            );
            assert_eq!(
                MixTopology::from_core(s.topology).to_core(),
                s.topology,
                "{n}: the topology menu cannot express {:?}",
                s.topology
            );
        }
    }

    #[test]
    fn preset_names_are_unique_and_described() {
        let all = presets::all();
        assert!(all.len() >= 10, "only {} presets", all.len());
        let mut names: Vec<&str> = all.iter().map(|p| p.name).collect();
        for p in &all {
            assert!(!p.name.is_empty(), "a preset has no name");
            assert!(!p.note.is_empty(), "{} has no description", p.name);
        }
        names.sort_unstable();
        let before = names.len();
        names.dedup();
        assert_eq!(before, names.len(), "duplicate preset name");
    }

    #[test]
    fn every_preset_value_is_inside_its_parameter_range() {
        // A preset value outside its parameter's range does not fail loudly, it clamps,
        // and the preset then sounds like something nobody chose. Round-tripping each
        // value through the parameter's own normalisation catches that: the trip is
        // lossless for a legal value and lossy for one that had to be clamped.
        let params = LabParams::default();
        let check = |name: &str, label: &str, param: &FloatParam, value: f32| {
            let back = param.preview_plain(param.preview_normalized(value));
            let tolerance = (value.abs() * 1e-3).max(1e-4);
            assert!(
                (back - value).abs() <= tolerance,
                "{name}: {label} {value} is out of range (clamped to {back})"
            );
        };
        for p in presets::all() {
            let n = p.name;
            check(n, "mix", &params.output.mix, p.settings.levels.mix);
            check(
                n,
                "post_highpass",
                &params.output.post_highpass,
                p.settings.post_hp_hz,
            );
            check(
                n,
                "post_lowpass",
                &params.output.post_lowpass,
                p.settings.post_lp_hz,
            );
            check(
                n,
                "delay_offset_l",
                &params.early.delay_offset_l,
                p.settings.delay_offset.0,
            );
            check(
                n,
                "delay_offset_r",
                &params.early.delay_offset_r,
                p.settings.delay_offset.1,
            );
            check(
                n,
                "delay_feedback",
                &params.early.delay_feedback,
                p.settings.feedback.0,
            );
            check(
                n,
                "delay_crossfeed",
                &params.early.delay_crossfeed,
                p.settings.crossfeed,
            );
            check(
                n,
                "delay_damping",
                &params.early.delay_damping,
                p.settings.delay_damping_hz,
            );
            check(
                n,
                "delay_level",
                &params.early_mix.delay_level,
                p.settings.levels.delay_level,
            );
            check(
                n,
                "delay_send",
                &params.early_mix.delay_send,
                p.settings.levels.send,
            );
            check(
                n,
                "input_to_delay",
                &params.routing.input_to_delay,
                p.settings.levels.input_to_delay,
            );
            check(
                n,
                "input_to_reverb",
                &params.routing.input_to_reverb,
                p.settings.levels.input_to_reverb,
            );
            // Depth is a fraction of what the range allows, which is how it is stored and
            // what the write-back divides by.
            check(
                n,
                "mod_depth",
                &params.early.mod_depth,
                p.settings.mod_depth_ms / p.surface.range.max_mod_depth_ms(),
            );
            check(
                n,
                "mod_rate",
                &params.early.mod_rate,
                p.settings.mod_rate_hz,
            );
            check(
                n,
                "mod_stereo_phase",
                &params.early.mod_stereo_phase,
                p.settings.mod_stereo_phase_turns * 360.0,
            );
            check(
                n,
                "late_predelay",
                &params.tail.late_predelay,
                p.settings.predelay_ms,
            );
            check(
                n,
                "late_density",
                &params.continuum.late_density,
                p.settings.density,
            );
            check(
                n,
                "late_input_focus",
                &params.network_shape.late_input_focus,
                p.settings.late_input_focus,
            );
            check(
                n,
                "late_decay",
                &params.continuum.late_decay,
                p.settings.decay_secs,
            );
            check(n, "late_size", &params.continuum.late_size, p.settings.size);
            check(
                n,
                "late_level",
                &params.late_mix.late_level,
                p.settings.levels.late_level,
            );

            // Delay times are given in milliseconds and must fall inside the range the
            // preset selects, or the normalised value clamps at an end stop.
            for (label, ms) in [
                ("delay_ms_l", p.settings.delay_ms.0),
                ("delay_ms_r", p.settings.delay_ms.1),
            ] {
                let norm = p.surface.range.norm_from_ms(ms);
                assert!(
                    (0.0..=1.0).contains(&norm),
                    "{n}: {label} {ms} ms is outside {:?} ({:.1}-{:.1} ms), norm {norm:.3}",
                    p.surface.range,
                    p.surface.range.time_ms(0.0),
                    p.surface.range.time_ms(1.0)
                );
            }
        }
    }

    #[test]
    fn the_delay_presets_and_the_reverb_presets_are_actually_different() {
        // A preset list where everything sounds alike is worse than none, because it
        // suggests the space has been explored when it has not.
        let all = presets::all();
        let by = |name: &str| all.iter().find(|p| p.name == name).unwrap().clone();
        let slapback = by("Slapback");
        let cathedral = by("Cathedral");
        // The delay presets lean on the delay; the reverb presets silence it.
        assert!(
            slapback.settings.levels.delay_level > 0.5
                && slapback.settings.levels.late_level < 0.01
        );
        assert!(
            cathedral.settings.levels.late_level > 0.5
                && cathedral.settings.levels.delay_level < 0.01
        );
        // And the two ends of the reverb landmarks differ on every axis that defines one.
        let ambience = by("Ambience");
        assert!(cathedral.settings.size > ambience.settings.size * 2.0);
        // Effective brightness, not in-loop damping alone. Cathedral now keeps
        // its in-loop damping mild and takes the darkness in the post filter,
        // because heavy in-loop damping narrows the band that is still decaying
        // and a narrowband tail throbs. Whichever filter is lower sets the top.
        // Brightness now lives entirely outside the loop: the tone macro keeps loop
        // damping in the safe band, so the post low-pass is what makes a preset dark.
        let brightness = |p: &crate::presets::Preset| p.settings.post_lp_hz;
        assert!(
            brightness(&cathedral) < brightness(&ambience) * 0.5,
            "Cathedral should be much darker overall: {} against {}",
            brightness(&cathedral),
            brightness(&ambience)
        );
        assert!(cathedral.settings.decay_secs > ambience.settings.decay_secs * 5.0);
        // `Circulating Delay` was checked here for its ring and focused input until this
        // list became the FDN's reverb sounds and a circulating delay became a delay sound:
        // the figure is now the Multitap plugin's `Circulating` preset, where
        // `circulating_walks_the_field_instead_of_decaying_in_place` checks it.
    }

    #[test]
    fn every_parameter_explains_itself() {
        // The failure mode this exists for is a parameter added with no hover text. That
        // cannot be caught at the call site, because a control helper that is given no
        // text still compiles and still draws its row. Here it is a failing test that
        // names the gap.
        // Every front end, not only the Lab. The others reach the same `help` table
        // through the same control helpers, so a parameter of theirs with no entry draws
        // a control that explains nothing Ã¢ÂÂ and the gap was invisible while this looked
        // at one parameter set.
        let lab = LabParams::new(Arc::new(AtomicU32::new(DelayRange::Short.to_u32())));
        let mut maps: Vec<(&str, Vec<(String, String)>)> = Vec::new();
        let named = |label: &'static str, params: &dyn Params| {
            let rows = params
                .param_map()
                .into_iter()
                // Safe: the parameter set outlives this call, which is the whole of the
                // requirement.
                .map(|(_, ptr, _)| unsafe { ptr.name() }.to_string())
                .map(|name| (label.to_string(), name))
                .collect::<Vec<_>>();
            rows
        };
        let mut all: Vec<(String, String)> = named("Lab", &lab);
        all.extend(named("Delay", &crate::front::delay::DelayParams::default()));
        all.extend(named(
            "Reverb",
            &crate::front::reverb::ReverbParams::default(),
        ));
        all.extend(named(
            "Tremolo",
            &crate::front::tremolo::TremoloParams::default(),
        ));
        all.extend(named(
            "Micropitch",
            &crate::front::micropitch::MicropitchParams::default(),
        ));
        all.extend(named("Mega", &crate::front::mega::MegaParams::default()));
        all.extend(named("Mono", &crate::front::mono::MonoParams::default()));
        all.extend(named(
            "Multitap",
            &crate::front::multitap::MultitapParams::default(),
        ));
        all.extend(named(
            "Modulation",
            &crate::front::modulation::ModulationParams::default(),
        ));
        all.extend(named(
            "Phaser",
            &crate::front::phaser::PhaserParams::default(),
        ));
        all.extend(named(
            "Spring",
            &crate::front::spring::SpringParams::default(),
        ));
        all.extend(named(
            "Flutter",
            &crate::front::flutter::FlutterParams::default(),
        ));
        all.extend(named("Ring", &crate::front::ring::RingParams::default()));
        maps.clear();

        // The list above is written by hand, so adding a plugin and forgetting to add it
        // here leaves the new front end unchecked and this still green. That happened Ã¢ÂÂ
        // the spring landed with four unexplained controls and nothing noticed Ã¢ÂÂ so the
        // count is now tied to the enum every front end is registered in anyway. Lab is
        // the one that is not in it, being the whole parameter set rather than a view of
        // some of it.
        let covered: std::collections::BTreeSet<&str> =
            all.iter().map(|(front, _)| front.as_str()).collect();
        assert_eq!(
            covered.len(),
            crate::headless::FrontEnd::ALL.len() + 1,
            "a front end is missing from this test: covered {covered:?}"
        );

        let total = all.len();
        let mut unexplained: Vec<String> = all
            .into_iter()
            .filter(|(_, name)| crate::help::help(name).is_none())
            .map(|(front, name)| format!("{front}/{name}"))
            .collect();
        unexplained.sort_unstable();
        unexplained.dedup();
        assert!(
            unexplained.is_empty(),
            "{} of {total} parameters have no hover text: {}",
            unexplained.len(),
            unexplained.join(", ")
        );
    }

    #[test]
    fn every_parameter_reaches_the_host() {
        // A field with no `#[id]` is silently skipped by derive(Params): it still
        // compiles, `value()` still returns the default, and the editor still shows it,
        // but the host never sees it and it is never saved. That happened to Ring
        // Separation and only a count caught it. Bump this number deliberately when
        // adding a parameter; a surprise drop of one means a missing `#[id]`.
        let params = LabParams::new(Arc::new(AtomicU32::new(DelayRange::Short.to_u32())));
        let exposed = params.param_map().len();
        assert_eq!(
            exposed, 63,
            "{exposed} parameters reach the host; if that is one fewer than expected, \
             look for a field whose #[id] went missing"
        );
    }

    #[test]
    fn a_mute_silences_its_own_half_and_nothing_else() {
        //  early mute  late mute     early  late
        let cases = [
            (false, false, true, true),
            (true, false, false, true),
            (false, true, true, false),
            (true, true, false, false),
        ];
        for (em, lm, early, late) in cases {
            assert_eq!(audible_halves(em, lm), (early, late), "mutes {em}/{lm}");
        }
    }

    #[test]
    fn a_fresh_instance_has_both_halves_audible() {
        // The failure this exists for is a default of `true` on a mute, which would ship
        // a plugin that is silent on load and looks broken rather than muted.
        let params = LabParams::default();
        assert_eq!(
            audible_halves(
                params.early.delay_mute.value(),
                params.monitor.late_mute.value()
            ),
            (true, true)
        );
    }

    /// The gate has to ramp, not switch. A `BoolParam` carries no smoother, so the
    /// obvious implementation multiplies the level by 0 or 1 and clicks on a sounding
    /// tail Ã¢ÂÂ which is exactly when a mute gets pressed. This asserts the ramp exists
    /// and lasts about as long as the levels' own.
    #[test]
    fn a_mute_ramps_rather_than_steps() {
        let sr = 48_000.0;
        let gate: Smoother<f32> = Smoother::new(SmoothingStyle::Linear(GAIN_SMOOTH_MS));
        gate.reset(1.0);
        gate.set_target(sr, 0.0);
        assert!(
            gate.next() < 1.0 && gate.next() > 0.0,
            "the gate reached its target within two samples, so it is a step"
        );
        let expected = (GAIN_SMOOTH_MS * 1e-3 * sr) as usize;
        let mut steps = 2;
        while gate.next() > 0.0 && steps < expected * 4 {
            steps += 1;
        }
        assert!(
            steps >= expected / 2 && steps <= expected * 2,
            "the ramp took {steps} samples, not the {expected} that {GAIN_SMOOTH_MS} ms asks for"
        );
    }

    /// No preset note quotes a measured figure, because nothing checks one.
    ///
    /// Two of them did. Plate claimed it mixed in 72 ms and Hall in 412 ms, "5.7x slower
    /// than Plate"; the pair were consistent with each other and with no measurement that
    /// can be reproduced now Ã¢ÂÂ the landmark centres read 52 and 102 ms, and the settings
    /// rebuilt over `Fdn` and the density spine read 48 and 118. Neither is the chain a
    /// preset actually describes, which is assembled here in `BitShopLab` and so cannot be
    /// reached from `dsp-measure` at all. See R53.
    ///
    /// A figure in a note is user-visible, has no test behind it and ages silently, which
    /// is the whole argument for keeping it out. Relative claims are fine and the other
    /// seventeen notes are already written that way. Settings are fine too Ã¢ÂÂ "nine cents",
    /// "8-bit", "1/8D" are all checkable against the preset beside them, and none of them
    /// puts a unit after a digit.
    ///
    /// A bare "x" is forbidden because a ratio is a measurement: "5.7x slower" was half of
    /// what was wrong here, and checking for "x slower" alone let "2.5x denser" through.
    #[test]
    fn a_preset_note_quotes_only_figures_the_preset_is_set_to() {
        // This used to forbid figures outright, because a preset was a pile of parameters
        // and nothing could check one: two notes had quoted mixing times that reproduce
        // under no method available (R52). A preset is a config now (ADR-0045), so the
        // ban becomes a check Ã¢ÂÂ a note may say what the preset is set to, and may not say
        // anything else.
        //
        // Only figures carrying a unit are checked, because a bare number in prose is
        // usually a count rather than a claim: "three arrivals" is not a measurement.
        for p in presets::all() {
            let s = &p.settings;
            let pct = |v: f32| v * 100.0;
            let ms: Vec<f32> = vec![
                s.delay_ms.0,
                s.delay_ms.1,
                s.predelay_ms,
                s.mod_depth_ms,
                s.gate.attack_ms,
                s.gate.hold_ms,
                s.gate.release_ms,
                s.duck.release_ms,
            ];
            let hz: Vec<f32> = vec![
                s.delay_damping_hz,
                s.post_hp_hz,
                s.post_lp_hz,
                s.mod_rate_hz,
                s.late_mod_rate,
                s.matrix_rate,
            ];
            let percent: Vec<f32> = vec![
                s.feedback.0,
                s.feedback.1,
                s.crossfeed,
                s.levels.mix,
                s.levels.delay_level,
                s.levels.late_level,
                s.density,
                s.tone,
                s.width,
                s.ring_amount,
                s.group_separation,
                s.character,
                s.micropitch_mix,
                s.tap_spread,
            ]
            .into_iter()
            .map(pct)
            .collect();
            let times: Vec<f32> = vec![s.size, s.tap_spacing, s.delay_ms.1 / s.delay_ms.0];

            for (value, unit) in figures(p.note) {
                let against: Vec<f32> = match unit.as_str() {
                    "ms" => ms.clone(),
                    "Hz" => hz.clone(),
                    "kHz" => hz.iter().map(|v| v / 1000.0).collect(),
                    "%" => percent.clone(),
                    "x" => times.clone(),
                    // A unit nobody quotes settings in. Seconds are the decay, which a
                    // note is welcome to name, and cents are the micropitch.
                    _ => continue,
                };
                // Half a unit, so a note may round what it quotes and may not round it
                // into a different figure: 797.5 ms can be written 798, and 399 cannot.
                let near = |want: f32| (want - value).abs() <= 0.5f32.max(0.002 * value.abs());
                assert!(
                    against.iter().copied().any(near),
                    "{}'s note quotes {value} {unit}, which the preset is not set to: {:?}",
                    p.name,
                    p.note
                );
            }
        }
    }

    /// Every `<number> <unit>` in a sentence, as the pair.
    fn figures(note: &str) -> Vec<(f32, String)> {
        let chars: Vec<char> = note.chars().collect();
        let mut out = Vec::new();
        let mut i = 0;
        while i < chars.len() {
            if !chars[i].is_ascii_digit() {
                i += 1;
                continue;
            }
            let start = i;
            while i < chars.len() && (chars[i].is_ascii_digit() || chars[i] == '.') {
                i += 1;
            }
            let value: String = chars[start..i].iter().collect();
            let rest: String = chars[i..].iter().collect();
            let unit = rest.trim_start();
            for name in ["kHz", "ms", "Hz", "%", "x", "s"] {
                if unit.starts_with(name) {
                    if let Ok(parsed) = value.trim_end_matches('.').parse::<f32>() {
                        out.push((parsed, name.to_string()));
                    }
                    break;
                }
            }
        }
        out
    }
}
