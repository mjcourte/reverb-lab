//! The named starting points this front end offers.
//!
//! Figures rather than a `dsp_core::Settings`, for the reason the other chain front ends
//! give: a chain over components has no engine for one to resolve against, which is issue
//! Every field is a control on the panel, deliberately: a preset that set something
//! the panel does not show would be a patch nobody could get back to by hand.
//!
//! These are the delays anybody reaches for first. They were the Multitap's until this
//! front end existed, where every one of them sat at one tap with Spread at zero: a grid
//! held at its degenerate case, which is a panel talking itself down. They say the same
//! thing here with nothing to talk down.
//!
//! Out Gain is the one control no preset writes. A preset is a sound, and one that reached
//! the output level would undo a level set for the track rather than for the patch.

use nice_plug::prelude::*;

use super::MonoParams;
use crate::units::{InputMode, Medium, TempoDivision};

/// A named starting point for this front end.
pub struct Preset {
    pub name: &'static str,
    pub note: &'static str,

    pub input: InputMode,

    /// Milliseconds.
    pub time_ms: f32,
    pub sync: bool,
    pub div: TempoDivision,
    pub offset: f32,
    pub feedback: f32,
    pub damping_hz: f32,
    pub diffusion: f32,

    pub character: f32,
    pub device: Medium,

    /// A share of what the live time allows, which is what the control is.
    pub mod_depth: f32,
    pub mod_rate_hz: f32,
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
    pub fn apply(&self, p: &MonoParams, setter: &ParamSetter) {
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

        set(&p.time, self.time_ms);
        set(&p.offset, self.offset);
        set(&p.feedback, self.feedback);
        set(&p.damping, self.damping_hz);
        set(&p.diffusion, self.diffusion);
        set(&p.character, self.character);
        set(&p.mod_depth, self.mod_depth);
        set(&p.mod_rate, self.mod_rate_hz);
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

        set_bool(&p.sync, self.sync);

        setter.begin_set_parameter(&p.div);
        setter.set_parameter(&p.div, self.div);
        setter.end_set_parameter(&p.div);
        setter.begin_set_parameter(&p.device);
        setter.set_parameter(&p.device, self.device);
        setter.end_set_parameter(&p.device);
        setter.begin_set_parameter(&p.input);
        setter.set_parameter(&p.input, self.input);
        setter.end_set_parameter(&p.input);
    }

    /// Whether the patch on the panel is still this preset, control for control.
    pub fn still_applies(&self, p: &MonoParams) -> bool {
        fn same(a: f32, b: f32) -> bool {
            (a - b).abs() <= 1e-3 * b.abs().max(1.0)
        }

        if p.input.value() != self.input
            || p.device.value() != self.device
            || p.sync.value() != self.sync
            || p.div.value() != self.div
        {
            return false;
        }

        if !p.output_mode.is_send() && !same(p.mix.value(), self.mix) {
            return false;
        }

        let scalars = [
            (p.time.value(), self.time_ms),
            (p.offset.value(), self.offset),
            (p.feedback.value(), self.feedback),
            (p.damping.value(), self.damping_hz),
            (p.diffusion.value(), self.diffusion),
            (p.character.value(), self.character),
            (p.mod_depth.value(), self.mod_depth),
            (p.mod_rate.value(), self.mod_rate_hz),
            (p.mod_shape.value(), self.mod_shape),
            (p.mod_skew.value(), self.mod_skew),
            (p.mod_bias.value(), self.mod_bias),
            (p.mod_jitter.value(), self.mod_jitter),
            (p.duck_amount.value(), self.duck_db),
            (p.duck_threshold.value(), self.duck_threshold_db),
            (p.duck_release.value(), self.duck_release_ms),
            (p.post_highpass.value(), self.post_hp_hz),
            (p.post_lowpass.value(), self.post_lp_hz),
        ];
        scalars.iter().all(|&(now, want)| same(now, want))
    }
}

/// What a preset that is only a delay leaves alone.
const PLAIN: Preset = Preset {
    name: "",
    note: "",
    input: InputMode::Mono,
    time_ms: 300.0,
    sync: false,
    div: TempoDivision::Eighth,
    offset: 0.0,
    feedback: 0.35,
    damping_hz: 8_000.0,
    diffusion: 0.0,
    character: 0.0,
    device: Medium::Tape,
    mod_depth: 0.0,
    mod_rate_hz: 0.3,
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
/// The notes say what the layout *is*, never what it measures. A measured figure in a note
/// is a figure with nothing regenerating it, and `--bin taps` is where those live.
pub const PRESETS: &[Preset] = &[
    Preset {
        name: "Slapback",
        note: "One short repeat and a little tape on it. No loop at all, so what is heard \
               is the single reflection and nothing after it.",
        time_ms: 115.0,
        feedback: 0.0,
        damping_hz: 6_000.0,
        character: 0.25,
        mix: 0.34,
        ..PLAIN
    },
    Preset {
        name: "Quarter Note",
        note: "Locked to the host, straight, with the repeats dark enough to sit under \
               whatever is playing. The one to open on.",
        sync: true,
        div: TempoDivision::Quarter,
        feedback: 0.4,
        damping_hz: 6_500.0,
        mix: 0.3,
        ..PLAIN
    },
    Preset {
        name: "Dotted 8th",
        note: "Locked to the host at a dotted eighth. The time source is the patch here.",
        sync: true,
        div: TempoDivision::EighthDotted,
        feedback: 0.45,
        damping_hz: 7_000.0,
        mix: 0.3,
        ..PLAIN
    },
    Preset {
        name: "Tape Echo",
        note: "Darker repeats with a little wobble, the way a transport never quite holds \
               its speed.",
        time_ms: 280.0,
        feedback: 0.62,
        damping_hz: 3_200.0,
        character: 0.6,
        device: Medium::Tape,
        mod_depth: 0.12,
        mod_rate_hz: 0.55,
        mod_jitter: 0.35,
        mix: 0.34,
        ..PLAIN
    },
    Preset {
        name: "Bucket Brigade",
        note: "An analog register, where the brightness follows the delay time because the \
               delay is the clock.",
        time_ms: 320.0,
        feedback: 0.55,
        damping_hz: 9_000.0,
        character: 0.85,
        device: Medium::Bbd,
        mix: 0.35,
        ..PLAIN
    },
    Preset {
        name: "Lo-Fi Digital",
        note: "Eight bits inside the loop, so the grain accumulates as the repeats decay \
               rather than sitting at one level.",
        time_ms: 250.0,
        feedback: 0.6,
        damping_hz: 12_000.0,
        character: 0.8,
        device: Medium::Dig,
        mix: 0.4,
        ..PLAIN
    },
    Preset {
        name: "Diffused Quarter",
        note: "Every repeat is smeared, and because the smearing is in the loop each lap \
               is softer than the one before it. They stay countable and stay on the \
               beat; what changes is their edges.",
        // The simplest panel in the set is the best place to hear what diffusion does:
        // one line, one tap, no grid and no cross-feed, so the smear is the only thing
        // happening. Feedback is high enough for the laps to accumulate, the smearing is
        // in the loop, so it compounds, and still well short of where a diffused delay
        // stops being a delay (`dsp-core/src/effects/stereo_delay/README.md`).
        sync: true,
        div: TempoDivision::Quarter,
        feedback: 0.7,
        damping_hz: 4_500.0,
        diffusion: 1.0,
        mix: 0.4,
        ..PLAIN
    },
    Preset {
        name: "Ducked Eighth",
        note: "The repeats step aside while the part is playing and come up in the gaps, \
               which is what lets a long feedback sit under a busy take.",
        sync: true,
        div: TempoDivision::Eighth,
        feedback: 0.68,
        damping_hz: 7_500.0,
        duck_db: 9.0,
        duck_threshold_db: -26.0,
        duck_release_ms: 220.0,
        mix: 0.38,
        ..PLAIN
    },
    Preset {
        name: "Jungle 1",
        note: "A rack unit's starting point for a picked figure: one clean repeat at a fixed \
               time, a little feedback, the barest sweep so the repeats are not quite the \
               note, and the delay even with the dry.",
        time_ms: 318.0,
        feedback: 0.3,
        damping_hz: 10_000.0,
        device: Medium::Clean,
        mod_depth: 0.02,
        mod_rate_hz: 0.6,
        mix: 0.5,
        ..PLAIN
    },
];
