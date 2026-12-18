//! The named starting points this front end offers.
//!
//! Figures rather than a `dsp_core::Settings`: a chain over components has no engine for
//! one to resolve against, and every field here is a control on the panel (`../README.md`).
//!
//! **Times are plain milliseconds**, which is the figure a musician would say out loud
//! rather than a fraction of whichever range was loaded.
//!
//! These are re-cut from the core's Delay family rather than re-tagged. `Circular Delays`
//! and the multi-tap trains went to the Multitap Delay, which is where a layout belongs now
//! (`../README.md`). `Circulating Delay` went there too and left the core's list
//! altogether, that list being the FDN's reverb sounds
//! (`dsp-core/src/instrument/README.md`). Everything else is here, `Dual Mono Delay`
//! included: it asked for a reverb tail as well as a delay, and a tail is now the Reverb
//! plugin after this one rather than a level inside it.
//!
//! Out Gain is the one control no preset writes. A preset is a sound, and one that reached
//! the output level would undo a level set for the track rather than for the patch. Sync is
//! written, and so are both divisions: for a delay the time *source* is part of the patch,
//! and `Dotted 8th` is named for being locked to the host, so a preset states which it wants
//! rather than inheriting whatever was last used.

use nice_plug::prelude::*;

use super::DelayParams;
use crate::units::{InputMode, Medium, TempoDivision};

/// A named starting point for this front end.
pub struct Preset {
    pub name: &'static str,
    pub note: &'static str,

    pub input: InputMode,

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
    pub diffusion: f32,

    pub character: f32,
    pub device: Medium,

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
        set(&p.diffusion, self.diffusion);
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
        if !p.output_mode.is_send() {
            set(&p.mix, self.mix);
        }

        set_bool(&p.fb_link, self.fb_link);
        set_bool(&p.cf_link, self.cf_link);
        set_bool(&p.sync, self.sync);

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
            || p.div_l.value() != self.div_l
            || p.div_r.value() != self.div_r
        {
            return false;
        }
        if !p.output_mode.is_send() && !same(p.mix.value(), self.mix) {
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
            (p.diffusion.value(), self.diffusion),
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
    input: InputMode::Mono,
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
    diffusion: 0.0,
    character: 0.0,
    device: Medium::Tape,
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
/// along the one axis every delay has: a slap, then the rhythmic ones, then
/// the pair that run at odds.
///
/// The notes say what the setting *is*, never what it measures. A measured figure in a note
/// is a figure with nothing regenerating it, and `dsp-measure` is where those live.
pub const PRESETS: &[Preset] = &[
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
        name: "Dual Mono Delay",
        note: "A quarter against a dotted eighth at 120, stated in milliseconds, with the \
               sides never mixing and the two tails ending together.",
        input: InputMode::Stereo,
        time_l_ms: 500.0,
        time_r_ms: 375.0,
        feedback: 0.6,
        // 0.6 to the power of 375/500, which the link computes rather than storing: the
        // figure the core preset carried as 0.682 was this number written down.
        feedback_r: 0.6817,
        fb_link: true,
        damping_hz: 9_000.0,
        mix: 0.32,
        ..PLAIN
    },
    Preset {
        name: "Dual Digital",
        note: "Two clean delays at odds, different tails, and the sides never mix.",
        input: InputMode::Stereo,
        cross_l: 0.0,
        cross_r: 0.0,
        cf_link: false,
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
        name: "Pan Delays",
        note: "Two taps a shade off two to one: a long repeat hard left and one \
               just under half its length hard right, both recirculating, decaying \
               together and left bright.",
        // The ratio is 2.04 rather than 2, and that near-miss is the push and pull that keeps
        // it from being an even ping-pong, so neither time is rounded and nothing syncs.
        time_l_ms: 768.0,
        time_r_ms: 376.0,
        feedback: 0.6,
        // 0.6 to the power of 376/768, which the link computes.
        feedback_r: 0.7787,
        fb_link: true,
        damping_hz: 16_000.0,
        ..PLAIN
    },
    Preset {
        name: "One Way Cross",
        note: "The left keeps its own repeats; the right holds none of its own and only \
               passes the left's on, read at a longer time, so every arrival lands twice \
               at two spacings. No symmetric cross-feed reaches it.",
        // The two times must differ, and not for the usual reason. With `cross_l +
        // cross_r == 1` the two lines' writes have identical coefficients, so they hold
        // the same samples for ever and only a different *read* can part them. 0 and 1 is
        // the extreme case of that rather than an escape from it, this preset shipped at
        // one time and measured dead centre (`../README.md`).
        time_l_ms: 360.0,
        time_r_ms: 540.0,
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
