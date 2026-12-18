//! The controls, and the one setting they resolve to.
//!
//! [`DelayParams`] is every control the panel and the host see. [`delay_setting`] turns
//! them into the [`DelaySetting`] that `dsp-core` applies, so what a delay time means is one
//! fact and not two (`dsp-core/src/instrument/README.md`). `README.md` is what the controls
//! are and why they are these.

use super::panel::default_state;
use crate::meters::Meters;
use crate::params::output_gain_param;
use crate::params::OutputMode;
use crate::units::{
    format_ms, host_tempo, parse_leading_f32, parse_shape, InputMode, Medium, TempoDivision,
    DEFAULT_TEMPO,
};
use dsp_core::controls::character::Flavour;
use dsp_core::controls::delay::DelaySetting;
use dsp_core::instrument::engine::{POST_HP_MIN_HZ, POST_LP_MAX_HZ};
use dsp_core::ModMapping;
use nice_plug::prelude::*;
use nice_plug_egui::EguiEditorState;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;

const LEVEL_SMOOTH_MS: f32 = 20.0;

/// The longest either line may be set to.
///
/// Two seconds, which is where a delay stops being a delay and becomes a looper. A constant
/// rather than a literal because three things have to agree about it: the taper both time
/// knobs are drawn on, the allocation below, and every preset's stated figure.
pub(super) const MAX_TIME_MS: f32 = 2_000.0;

/// The shortest, which is a flange rather than a delay.
pub(super) const MIN_TIME_MS: f32 = 0.1;

/// How much of the knob's travel the short end gets.
///
/// Negative widens the start of the range. At this value the knob's midpoint lands near
/// forty milliseconds, between a chorus and a slap, and the flange times sit in the first
/// third of the travel rather than in the first percent. The cost of one knob covering four
/// decades is a tighter short end, which is the trade `../DEAD-ENDS.md` records.
const TIME_SKEW: f32 = -2.5;

/// Delay-line allocation bound, in seconds.
///
/// Not the crate's [`crate::MAX_DELAY_SECS`], which sizes the Lab's line: here the output tap
/// sits at the time *plus* the offset, and the offset is a share of the time reaching one, so
/// the longest read is twice [`MAX_TIME_MS`] with the sweep's own excursion on top. The delay
/// clamps a read it cannot serve rather than failing, so getting this wrong is silent: the
/// offset stops moving once it reaches the end of the line.
pub(super) const MAX_DELAY_SECS: f32 = 2.0 * MAX_TIME_MS / 1000.0 + 0.5;

/// The widest sweep the Depth control will ask for, whatever the times are.
///
/// Past this a "modulated delay" is a delay being dragged around. It is a ceiling and not
/// the depth: the real one is [`sweep_ceiling_ms`], which is usually smaller.
pub(super) const MAX_SWEEP_MS: f32 = 60.0;

/// How much of the shorter line's own time the sweep may use.
///
/// At most one half, so the deepest swing leaves the read pointer at half the resting time
/// rather than near zero: the oscillator's excursion stays bounded by the depth whatever the
/// bias is set to, which makes this a floor and not a hope.
const SWEEP_SHARE: f32 = 0.5;

/// How the sweep reaches the delay time.
///
/// Linear, which is what [`StereoDelay`] defaults to and therefore what is played. The clock
/// mapping belongs with the Analog device, a BBD sweeping by its clock, but wiring the device
/// to the mapping changes what an existing patch sounds like and so wants a measurement
/// first. Named here so the picture and the audio cannot drift apart, which
/// `the_picture_draws_the_mapping_the_delay_plays` holds them to.
pub(super) const SWEEP_MAPPING: ModMapping = ModMapping::Linear;

#[derive(Params)]
pub struct DelayParams {
    pub editor_state: Arc<EguiEditorState>,

    /// What the two lines are fed. The dry path is untouched by it: the mode is a statement
    /// about the delay's input, not about the plugin's.
    #[id = "input"]
    pub input: EnumParam<InputMode>,

    // ---- The two lines ----
    #[id = "dtimel"]
    pub time_l: FloatParam,
    #[id = "dtimer"]
    pub time_r: FloatParam,
    #[id = "dsync"]
    pub sync: BoolParam,
    #[id = "ddivl"]
    pub div_l: EnumParam<TempoDivision>,
    #[id = "ddivr"]
    pub div_r: EnumParam<TempoDivision>,
    #[id = "doffl"]
    pub offset_l: FloatParam,
    #[id = "doffr"]
    pub offset_r: FloatParam,
    #[id = "dfb"]
    pub feedback: FloatParam,
    #[id = "dfbr"]
    pub feedback_r: FloatParam,
    #[id = "dfblink"]
    pub fb_link: BoolParam,
    /// How much of the right line is written into the left.
    #[id = "dcross"]
    pub cross_l: FloatParam,
    /// How much of the left line is written into the right.
    #[id = "dcrossr"]
    pub cross_r: FloatParam,
    #[id = "dcflink"]
    pub cf_link: BoolParam,
    #[id = "ddamp"]
    pub damping: FloatParam,
    #[id = "ddiff"]
    pub diffusion: FloatParam,

    // ---- The medium ----
    #[id = "dchar"]
    pub character: FloatParam,
    #[id = "dflav"]
    pub device: EnumParam<Medium>,

    // ---- The sweep ----
    #[id = "moddepth"]
    pub mod_depth: FloatParam,
    #[id = "modrate"]
    pub mod_rate: FloatParam,
    #[id = "modphase"]
    pub mod_stereo_phase: FloatParam,
    /// The shape as a position on one axis, not a named choice.
    ///
    /// A new id rather than the old `modshape`: that one held an enum, and a host restoring
    /// a stored variant into a float would be restoring a number that never meant this.
    #[id = "modaxis"]
    pub mod_shape: FloatParam,
    #[id = "modskew"]
    pub mod_skew: FloatParam,
    #[id = "modbias"]
    pub mod_bias: FloatParam,
    #[id = "modjit"]
    pub mod_jitter: FloatParam,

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

    /// The left line's resolved time in milliseconds, for its offset's readout.
    ///
    /// An offset is a share of its own line's time, and a share is not a number anyone can
    /// act on: "thirty percent" says nothing about whether the two sides interleave. The
    /// readout therefore prints the milliseconds it comes to, and a formatter is a closure
    /// with no parameters to read, so the resolved time has to reach it some other way.
    ///
    /// Written by the panel and by `process`, read by nothing else. The resolve takes its
    /// times from the controls, which is the rule `../README.md` records paying to learn.
    #[persist = "timel"]
    pub time_state_l: Arc<AtomicU32>,
    #[persist = "timer"]
    pub time_state_r: Arc<AtomicU32>,
}

/// A time control: milliseconds on a logarithmic taper.
///
/// Milliseconds rather than a normalised position mapped through a Range, so a preset states
/// the figure it means and a host shows the figure a musician would say out loud.
fn time_param(name: &'static str, default_ms: f32) -> FloatParam {
    FloatParam::new(
        name,
        default_ms,
        FloatRange::Skewed {
            min: MIN_TIME_MS,
            max: MAX_TIME_MS,
            factor: FloatRange::skew_factor(TIME_SKEW),
        },
    )
    .with_value_to_string(Arc::new(format_ms))
    .with_string_to_value(Arc::new(parse_leading_f32))
}

/// An offset control, reading in the milliseconds it comes to as well as the share it is.
fn offset_param(name: &'static str, time: Arc<AtomicU32>) -> FloatParam {
    FloatParam::new(name, 0.0, FloatRange::Linear { min: 0.0, max: 1.0 })
        .with_value_to_string(Arc::new(move |share| {
            let ms = f32::from_bits(time.load(Ordering::Relaxed));
            // A percentage alone: the field is narrow, and the milliseconds are already on
            // the knob above.
            let _ = ms;
            format!("{:.0} %", share * 100.0)
        }))
        .with_string_to_value(formatters::s2v_f32_percentage())
}

fn crossfeed_param(name: &'static str) -> FloatParam {
    FloatParam::new(name, 0.0, FloatRange::Linear { min: 0.0, max: 1.0 })
        .with_unit(" %")
        .with_value_to_string(formatters::v2s_f32_percentage(1))
        .with_string_to_value(formatters::s2v_f32_percentage())
}

fn feedback_param(name: &'static str) -> FloatParam {
    FloatParam::new(name, 0.35, FloatRange::Linear { min: 0.0, max: 1.5 })
        .with_unit(" %")
        .with_value_to_string(formatters::v2s_f32_percentage(1))
        .with_string_to_value(formatters::s2v_f32_percentage())
}

impl DelayParams {
    pub fn new(time_state_l: Arc<AtomicU32>, time_state_r: Arc<AtomicU32>) -> Self {
        Self {
            editor_state: default_state(),

            input: EnumParam::new("Input", InputMode::Mono),

            time_l: time_param("Delay Time L", 350.0),
            time_r: time_param("Delay Time R", 525.0),

            sync: BoolParam::new("Delay Sync", false),
            div_l: EnumParam::new("Delay Div L", TempoDivision::Eighth),
            div_r: EnumParam::new("Delay Div R", TempoDivision::QuarterDotted),

            // A fraction of that channel's own time rather than a time in ms, so the
            // interleave survives a tempo change. The offset sits outside the loop, so the
            // repeat spacing is unchanged: a ping-pong pattern with no cross-feed.
            offset_l: offset_param("Delay Offset L", Arc::clone(&time_state_l)),
            offset_r: offset_param("Delay Offset R", Arc::clone(&time_state_r)),

            feedback: feedback_param("Delay Feedback"),
            feedback_r: feedback_param("Delay Feedback R"),
            // Defaults on, so a patch that says nothing has one decay.
            fb_link: BoolParam::new("Feedback Link R to L", true),

            cross_l: crossfeed_param("Delay Cross-feed"),
            cross_r: crossfeed_param("Delay Cross-feed R"),
            // Defaults on, so a patch that says nothing has one cross-feed: the asymmetric
            // pair is the new reach, not the new normal.
            cf_link: BoolParam::new("Cross-feed Link R to L", true),

            damping: FloatParam::new(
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

            diffusion: FloatParam::new(
                "Delay Diffusion",
                0.0,
                FloatRange::Linear { min: 0.0, max: 1.0 },
            )
            .with_unit(" %")
            .with_value_to_string(formatters::v2s_f32_percentage(1))
            .with_string_to_value(formatters::s2v_f32_percentage()),

            character: FloatParam::new(
                "Delay Character",
                0.0,
                FloatRange::Linear { min: 0.0, max: 1.0 },
            )
            .with_unit(" %")
            .with_value_to_string(formatters::v2s_f32_percentage(1))
            .with_string_to_value(formatters::s2v_f32_percentage()),

            device: EnumParam::new("Character Device", Medium::Tape),

            // In the loop each repeat passes the blocks again, so grain and distortion
            // build as the echo dies; measured at +3.18 dB of accumulated quantisation
            // noise by repeat 6 against a post quantiser's +0.04 dB.

            // A share of whatever the live times allow, not milliseconds: one knob cannot be
            // calibrated in milliseconds across four decades of delay time, which is what
            // `sweep_ceiling_ms` works out per block.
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

            mod_stereo_phase: FloatParam::new(
                "Mod Stereo",
                90.0,
                FloatRange::Linear {
                    min: 0.0,
                    max: 180.0,
                },
            )
            .with_unit(" deg")
            .with_value_to_string(formatters::v2s_f32_rounded(0)),

            mod_shape: FloatParam::new(
                "Mod Shape",
                0.0,
                FloatRange::Linear {
                    min: -1.0,
                    max: 1.0,
                },
            )
            .with_value_to_string(Arc::new(shape_name))
            .with_string_to_value(Arc::new(parse_shape)),

            mod_skew: FloatParam::new(
                "Mod Skew",
                0.0,
                FloatRange::Linear {
                    min: -1.0,
                    max: 1.0,
                },
            )
            .with_value_to_string(formatters::v2s_f32_rounded(2)),

            mod_bias: FloatParam::new(
                "Mod Bias",
                0.0,
                FloatRange::Linear {
                    min: -1.0,
                    max: 1.0,
                },
            )
            .with_value_to_string(formatters::v2s_f32_rounded(2)),

            mod_jitter: FloatParam::new(
                "Mod Jitter",
                0.0,
                FloatRange::Linear { min: 0.0, max: 1.0 },
            )
            .with_unit(" %")
            .with_value_to_string(formatters::v2s_f32_percentage(0))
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
            time_state_l,
            time_state_r,
        }
    }
}

/// What to call a position on the shape axis.
///
/// The three names are landmarks on one control rather than a list it steps through, so a
/// position between two of them is named for the nearer and marked as being on the way.
pub(crate) fn shape_name(axis: f32) -> String {
    let (name, at) = if axis < -0.5 {
        ("Triangle", -1.0)
    } else if axis > 0.5 {
        ("Square", 1.0)
    } else {
        ("Sine", 0.0)
    };
    if (axis - at).abs() < 1e-3 {
        name.to_string()
    } else {
        format!("{name} {axis:+.2}")
    }
}

/// The widest sweep the two live times can take, in milliseconds.
///
/// Keyed on the **shorter** of the two, because a swing that would carry the short line's
/// read pointer through zero is not made safe by the long line having room: the depth is one
/// control over both. The ceiling is capped outright as well, so a two-second delay does not
/// offer a sweep that would drag it half a second either way.
///
/// One rule rather than a table of four numbers per range, and one that follows the times
/// actually set rather than the band they were chosen from: two lines inside one range can be
/// an order of magnitude apart.
pub(super) fn sweep_ceiling_ms(time_l: f32, time_r: f32) -> f32 {
    (time_l.min(time_r) * SWEEP_SHARE).min(MAX_SWEEP_MS)
}

/// The right side's feedback, computed so both sides decay at the same rate in time.
///
/// A repeat train at gain `g` and time `t` falls to `g^(T/t)` after `T` seconds, so the two
/// sides share an envelope exactly when `ln(g_l)/t_l == ln(g_r)/t_r`, which is this. The
/// consequence is the part worth knowing: **the longer line needs the lower feedback**, since
/// it gets fewer repeats per second and so has to lose more in each one. That is the opposite
/// of what a linked pair of knobs suggests, and the reason this is computed rather than
/// dialled.
///
/// It is an equal *decay*, not an equal number of repeats: the long side still gets fewer,
/// and that is the point of running two.
///
/// Feedback at or past unity is left alone. There the train does not decay, there is no rate
/// to match, and raising the other side to match would turn one runaway into two.
pub(super) fn linked_feedback(g_l: f32, time_l: f32, time_r: f32, max: f32) -> f32 {
    if g_l <= 0.0 || g_l >= 1.0 || time_l <= 0.0 || time_r <= 0.0 {
        return g_l;
    }
    g_l.powf(time_r / time_l).clamp(0.0, max)
}

/// Every setting this panel holds, as the one thing `dsp-core` applies.
///
/// The two sides become two values, the two links become two more, and the sweep's share
/// becomes the milliseconds the live times allow. What it returns is applied by `dsp-core`,
/// not here. See the module header.
pub fn delay_setting(p: &DelayParams) -> DelaySetting {
    let (time_l, time_r) = resolved_times(p, host_tempo(&p.tempo));

    let fb_l = p.feedback.value();
    let fb_r = if p.fb_link.value() {
        linked_feedback(fb_l, time_l, time_r, p.feedback_r.preview_plain(1.0))
    } else {
        p.feedback_r.value()
    };

    DelaySetting {
        time_ms: (time_l, time_r),
        offset: (p.offset_l.value(), p.offset_r.value()),
        feedback: (fb_l, fb_r),
        // Nothing overrules this any more. The old Dual Mono mode forced it to zero, which
        // made the menu a second place to set a control the panel already carries; two
        // presets wanted it and now say so in cross-feed (`../README.md`).
        crossfeed: {
            let l = p.cross_l.value();
            (
                l,
                if p.cf_link.value() {
                    l
                } else {
                    p.cross_r.value()
                },
            )
        },
        damping_hz: p.damping.value(),
        diffusion: p.diffusion.value(),
        // Clean is the absence of a medium, so it reaches a clean path through an amount of
        // zero rather than through a set of blocks of its own.
        flavour: p.device.value().to_core().unwrap_or(Flavour::Digital),
        character: match p.device.value().to_core() {
            Some(_) => p.character.value(),
            None => 0.0,
        },
        // Always inside the loop: outside it a medium colours the summed output once and
        // every repeat identically, which is not what a medium does to a train of repeats.
        character_in_loop: true,
        mod_depth_ms: p.mod_depth.value() * sweep_ceiling_ms(time_l, time_r),
        mod_rate_hz: p.mod_rate.value(),
        mod_skew: p.mod_skew.value(),
        mod_shape_axis: p.mod_shape.value(),
        mod_bias: p.mod_bias.value(),
        mod_jitter: p.mod_jitter.value(),
        mod_stereo_phase_turns: p.mod_stereo_phase.value() / 360.0,
        // One tap, where the delay has always read. The grid is the Multitap Delay's.
        ..DelaySetting::default()
    }
}

/// Where the two lines rest, in milliseconds, whichever control is deciding.
pub(super) fn resolved_times(p: &DelayParams, bpm: f32) -> (f32, f32) {
    if p.sync.value() {
        (p.div_l.value().time_ms(bpm), p.div_r.value().time_ms(bpm))
    } else {
        (p.time_l.value(), p.time_r.value())
    }
}

/// Publish the resolved times for the two offset readouts.
///
/// Called by the panel and by `process`, so a time moved on screen reaches them in the same
/// frame rather than on the next block the audio thread runs.
pub(super) fn publish_times(p: &DelayParams) {
    let (l, r) = resolved_times(p, host_tempo(&p.tempo));
    p.time_state_l.store(l.to_bits(), Ordering::Relaxed);
    p.time_state_r.store(r.to_bits(), Ordering::Relaxed);
}

impl Default for DelayParams {
    fn default() -> Self {
        Self::new(
            Arc::new(AtomicU32::new(350.0f32.to_bits())),
            Arc::new(AtomicU32::new(525.0f32.to_bits())),
        )
    }
}
