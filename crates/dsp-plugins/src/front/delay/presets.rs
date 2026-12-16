//! The named starting points this front end offers.
//!
//! Figures rather than a `dsp_core::Settings`, for the reason the other chain front ends
//! give: a chain over components has no engine for one to resolve against, which is issue
//! #74. Every field is a control on the panel, deliberately — a preset that set something
//! the panel does not show would be a patch nobody could get back to by hand.
//!
//! **Times are plain milliseconds.** They used to be fractions of whichever Range was
//! loaded, with a conversion on the way in and a second one on the way back out; dropping
//! the Range dropped both, and what is left is the figure a musician would say out loud.
//!
//! These are re-cut from the core's Delay family rather than re-tagged, and three of that
//! family did not come. `Dual Mono Delay` and `Circulating Delay` are network sounds, and a
//! front end with no network cannot honestly carry them. `Circular Delays` and the multi-tap
//! trains went to the Multitap Delay, which is where a layout belongs now (ADR-0063). All of
//! them still load in the Lab, which shows every family.
//!
//! Out Gain is the one control no preset writes. A preset is a sound, and one that reached
//! the output level would undo a level set for the track rather than for the patch. Sync is
//! written, and so are both divisions: for a delay the time *source* is part of the patch —
//! `Dotted 8th` is named for being locked to the host — so a preset states which it wants
//! rather than inheriting whatever was last used.

use nice_plug::prelude::*;

use super::DelayParams;
use crate::units::{ChannelMode, Device, TempoDivision};

/// A named starting point for this front end.
pub struct Preset {
    pub name: &'static str,
    pub note: &'static str,

    pub input: ChannelMode,

    /// Milliseconds. The control takes them as they are.
    pub time_l_ms: f32,
    pub time_r_ms: f32,
    pub sync: bool,
    pub div_l: TempoDivision,
    pub div_r: TempoDivision,
    pub offset_l: f32,
    pub offset_r: f32,
    pub feedback: f32,
    pub feedback_r: f32,
    pub fb_link: bool,
    pub cross_l: f32,
    pub cross_r: f32,
    pub cf_link: bool,
    pub damping_hz: f32,

    pub character: f32,
    pub device: Device,
    pub char_in_loop: bool,

    /// A share of what the live times allow, which is what the control is.
    pub mod_depth: f32,
    pub mod_rate_hz: f32,
    pub mod_stereo_degrees: f32,
    pub mod_shape: f32,
    pub mod_skew: f32,
    pub mod_bias: f32,
    pub mod_jitter: f32,

    pub duck_db: f32,
    pub duck_threshold_db: f32,
    pub duck_release_ms: f32,

    pub post_hp_hz: f32,
    pub post_lp_hz: f32,
    pub mix: f32,
}

impl Preset {
    /// Write every control, through the host, as one gesture each.
    pub fn apply(&self, p: &DelayParams, setter: &ParamSetter) {
        let set = |param: &FloatParam, v: f32| {
            setter.begin_set_parameter(param);
            setter.set_parameter(param, v);
            setter.end_set_parameter(param);
        };
        let set_bool = |param: &BoolParam, v: bool| {
            setter.begin_set_parameter(param);
            setter.set_parameter(param, v);
            setter.end_set_parameter(param);
        };

        set(&p.time_l, self.time_l_ms);
        set(&p.time_r, self.time_r_ms);
        set(&p.offset_l, self.offset_l);
        set(&p.offset_r, self.offset_r);
        set(&p.feedback, self.feedback);
        set(&p.feedback_r, self.feedback_r);
        set(&p.cross_l, self.cross_l);
        set(&p.cross_r, self.cross_r);
        set(&p.damping, self.damping_hz);
        set(&p.character, self.character);
        set(&p.mod_depth, self.mod_depth);
        set(&p.mod_rate, self.mod_rate_hz);
        set(&p.mod_stereo_phase, self.mod_stereo_degrees);
        set(&p.mod_shape, self.mod_shape);
        set(&p.mod_skew, self.mod_skew);
        set(&p.mod_bias, self.mod_bias);
        set(&p.mod_jitter, self.mod_jitter);
        set(&p.duck_amount, self.duck_db);
        set(&p.duck_threshold, self.duck_threshold_db);
        set(&p.duck_release, self.duck_release_ms);
        set(&p.post_highpass, self.post_hp_hz);
        set(&p.post_lowpass, self.post_lp_hz);
        set(&p.mix, self.mix);

        set_bool(&p.fb_link, self.fb_link);
        set_bool(&p.cf_link, self.cf_link);
        set_bool(&p.sync, self.sync);
        set_bool(&p.char_in_loop, self.char_in_loop);

        setter.begin_set_parameter(&p.div_l);
        setter.set_parameter(&p.div_l, self.div_l);
        setter.end_set_parameter(&p.div_l);
        setter.begin_set_parameter(&p.div_r);
        setter.set_parameter(&p.div_r, self.div_r);
        setter.end_set_parameter(&p.div_r);
        setter.begin_set_parameter(&p.device);
        setter.set_parameter(&p.device, self.device);
        setter.end_set_parameter(&p.device);
        setter.begin_set_parameter(&p.input);
        setter.set_parameter(&p.input, self.input);
        setter.end_set_parameter(&p.input);
    }

    /// Whether the patch on the panel is still this preset, control for control.
    ///
    /// Against the preset's own declared values rather than a snapshot taken when it was
    /// applied, for the reason the other front ends give: a parameter set through the host
    /// does not necessarily read back inside the same frame.
    pub fn still_applies(&self, p: &DelayParams) -> bool {
        fn same(a: f32, b: f32) -> bool {
            (a - b).abs() <= 1e-3 * b.abs().max(1.0)
        }

        if p.input.value() != self.input
            || p.device.value() != self.device
            || p.fb_link.value() != self.fb_link
            || p.cf_link.value() != self.cf_link
            || p.sync.value() != self.sync
            || p.char_in_loop.value() != self.char_in_loop
            || p.div_l.value() != self.div_l
            || p.div_r.value() != self.div_r
        {
            return false;
        }

        [
            (p.time_l.value(), self.time_l_ms),
            (p.time_r.value(), self.time_r_ms),
            (p.offset_l.value(), self.offset_l),
            (p.offset_r.value(), self.offset_r),
            (p.feedback.value(), self.feedback),
            (p.feedback_r.value(), self.feedback_r),
            (p.cross_l.value(), self.cross_l),
            (p.cross_r.value(), self.cross_r),
            (p.damping.value(), self.damping_hz),
            (p.character.value(), self.character),
            (p.mod_depth.value(), self.mod_depth),
            (p.mod_rate.value(), self.mod_rate_hz),
            (p.mod_stereo_phase.value(), self.mod_stereo_degrees),
            (p.mod_shape.value(), self.mod_shape),
            (p.mod_skew.value(), self.mod_skew),
            (p.mod_bias.value(), self.mod_bias),
            (p.mod_jitter.value(), self.mod_jitter),
            (p.duck_amount.value(), self.duck_db),
            (p.duck_threshold.value(), self.duck_threshold_db),
            (p.duck_release.value(), self.duck_release_ms),
            (p.post_highpass.value(), self.post_hp_hz),
            (p.post_lowpass.value(), self.post_lp_hz),
            (p.mix.value(), self.mix),
        ]
        .iter()
        .all(|&(now, want)| same(now, want))
    }
}

/// What a preset that is only a delay leaves alone, so the table below says what each sound
/// *is* rather than restating silence twenty times.
const PLAIN: Preset = Preset {
    name: "",
    note: "",
    input: ChannelMode::MonoToStereo,
    time_l_ms: 350.0,
    time_r_ms: 525.0,
    sync: false,
    div_l: TempoDivision::Eighth,
    div_r: TempoDivision::QuarterDotted,
    offset_l: 0.0,
    offset_r: 0.0,
    feedback: 0.35,
    feedback_r: 0.35,
    fb_link: true,
    cross_l: 0.0,
    cross_r: 0.0,
    cf_link: true,
    damping_hz: 8_000.0,
    character: 0.0,
    device: Device::Tape,
    char_in_loop: true,
    mod_depth: 0.0,
    mod_rate_hz: 0.3,
    mod_stereo_degrees: 90.0,
    mod_shape: 0.0,
    mod_skew: 0.0,
    mod_bias: 0.0,
    mod_jitter: 0.0,
    duck_db: 0.0,
    duck_threshold_db: -24.0,
    duck_release_ms: 180.0,
    post_hp_hz: 20.0,
    post_lp_hz: 20_000.0,
    mix: 0.35,
};

/// Every named starting point, in the order the list shows them.
///
/// Arranged from shortest to longest rather than alphabetically, so the list reads as a walk
/// along the one axis every delay has: a flange, then a slap, then the rhythmic ones, then
/// the pair that run at odds.
///
/// The notes say what the setting *is*, never what it measures. A measured figure in a note
/// is a figure with nothing regenerating it, and `dsp-measure` is where those live.
pub const PRESETS: &[Preset] = &[
    Preset {
        name: "Flange",
        note: "A few milliseconds, swept deep, fed back hard. The comb is the sound.",
        time_l_ms: 3.0,
        time_r_ms: 3.0,
        feedback: 0.5,
        feedback_r: 0.5,
        // The ceiling follows the time, so a share means the same thing here as anywhere:
        // most of what three milliseconds can safely be swept by.
        mod_depth: 0.9,
        mod_rate_hz: 0.3,
        mix: 0.5,
        ..PLAIN
    },
    Preset {
        name: "Slapback",
        note: "One short repeat, both sides together, and a little tape on it.",
        time_l_ms: 115.0,
        time_r_ms: 115.0,
        feedback: 0.0,
        feedback_r: 0.0,
        damping_hz: 6_000.0,
        character: 0.25,
        mix: 0.34,
        ..PLAIN
    },
    Preset {
        name: "Lo-Fi Digital",
        note: "Eight bits in the loop, so the grain accumulates as the repeats decay.",
        time_l_ms: 250.0,
        time_r_ms: 250.0,
        feedback: 0.6,
        feedback_r: 0.6,
        damping_hz: 12_000.0,
        character: 0.8,
        device: Device::Digital,
        mix: 0.4,
        ..PLAIN
    },
    Preset {
        name: "Tape Echo",
        note: "Darker repeats with a little wobble, the way a transport never quite holds.",
        time_l_ms: 280.0,
        time_r_ms: 280.0,
        feedback: 0.62,
        feedback_r: 0.62,
        damping_hz: 3_200.0,
        character: 0.6,
        mod_depth: 0.12,
        mod_rate_hz: 0.55,
        // A transport wanders rather than oscillating, which is what jitter is for.
        mod_jitter: 0.35,
        mix: 0.34,
        ..PLAIN
    },
    Preset {
        name: "Ping Pong",
        note: "Full cross-feed, so each repeat arrives on the other side from the last.",
        time_l_ms: 300.0,
        time_r_ms: 300.0,
        feedback: 0.55,
        feedback_r: 0.55,
        cross_l: 1.0,
        cross_r: 1.0,
        damping_hz: 6_000.0,
        mix: 0.35,
        ..PLAIN
    },
    Preset {
        name: "Bucket Brigade",
        note: "An analog register: the brightness follows the delay time, as the clock does.",
        time_l_ms: 320.0,
        time_r_ms: 320.0,
        feedback: 0.55,
        feedback_r: 0.55,
        damping_hz: 9_000.0,
        character: 0.85,
        device: Device::Analog,
        mix: 0.35,
        ..PLAIN
    },
    Preset {
        name: "Dotted 8th",
        note: "Locked to the host at a dotted eighth. The time source is the patch here.",
        sync: true,
        div_l: TempoDivision::EighthDotted,
        div_r: TempoDivision::EighthDotted,
        feedback: 0.45,
        feedback_r: 0.45,
        damping_hz: 7_000.0,
        mix: 0.3,
        ..PLAIN
    },
    Preset {
        name: "Two Against Three",
        note: "A quarter against a dotted eighth, each side decaying with the other rather \
               than at its own pace.",
        sync: true,
        div_l: TempoDivision::Quarter,
        div_r: TempoDivision::EighthDotted,
        feedback: 0.55,
        // The link computes the right side from the ratio of the two times, which is the
        // whole reason this preset is playable as one patch rather than two guesses.
        fb_link: true,
        damping_hz: 7_500.0,
        mix: 0.33,
        ..PLAIN
    },
    Preset {
        name: "Dual Digital",
        note: "Two clean delays at odds, different tails, and the sides never mix.",
        input: ChannelMode::DualMono,
        time_l_ms: 398.0,
        time_r_ms: 798.0,
        feedback: 0.51,
        feedback_r: 0.31,
        fb_link: false,
        damping_hz: 16_000.0,
        mod_depth: 0.1,
        mod_rate_hz: 0.18,
        mix: 0.42,
        ..PLAIN
    },
    Preset {
        name: "One Way Cross",
        note: "The left keeps its own repeats and the right only echoes them, a lap behind. \
               No symmetric cross-feed reaches it.",
        time_l_ms: 360.0,
        time_r_ms: 360.0,
        feedback: 0.6,
        feedback_r: 0.6,
        cross_l: 0.0,
        cross_r: 1.0,
        cf_link: false,
        damping_hz: 7_000.0,
        mix: 0.38,
        ..PLAIN
    },
    Preset {
        name: "Wide Offset",
        note: "One time, two arrival points. The interleave is the offset and not the \
               cross-feed, so it survives a fold to mono.",
        time_l_ms: 420.0,
        time_r_ms: 420.0,
        offset_r: 0.5,
        feedback: 0.5,
        feedback_r: 0.5,
        damping_hz: 9_000.0,
        mix: 0.36,
        ..PLAIN
    },
];
