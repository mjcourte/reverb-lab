//! The named starting points this front end offers.
//!
//! Figures rather than a `dsp_core::Settings`, for the reason the other chain front ends
//! give: a chain over components has no engine for one to resolve against, which is issue
//! #74. Every field is a control on the panel, deliberately — a preset that set something
//! the panel does not show would be a patch nobody could get back to by hand.
//!
//! These are the layouts, which is what a tap grid is for. Two came across from the core's
//! Delay family, where they were reachable only by writing a `Settings` by hand; the rest
//! are what the grid makes sayable now that it has six rows and not four.
//!
//! Out Gain is the one control no preset writes. A preset is a sound, and one that reached
//! the output level would undo a level set for the track rather than for the patch.

use nice_plug::prelude::*;

use super::MultitapParams;
use crate::units::{ChannelMode, Medium, TempoDivision};
use dsp_core::primitives::multitap::MAX_TAPS;

/// One tap's figures, in the units its own knobs read.
#[derive(Clone, Copy)]
pub struct TapFigures {
    /// Multiples of the base time, signed. Negative reads earlier on the same line.
    pub spacing: f32,
    pub level: f32,
    pub pan: f32,
    pub send: f32,
    /// Its share of the sweep depth. One is the depth the line was given.
    pub depth: f32,
    /// Where it reads the shared oscillator, in turns.
    pub phase: f32,
}

/// A tap that is not in use: silent, but laid out where the next one along would sit, so
/// raising Count gives a tap rather than a tap that has to be placed from nothing.
const fn off(spacing: f32, pan: f32) -> TapFigures {
    TapFigures {
        spacing,
        level: 0.0,
        pan,
        send: 0.0,
        depth: 1.0,
        phase: 0.0,
    }
}

/// The tap the delay has always had: the base read, unity, centre.
const BASE_TAP: TapFigures = TapFigures {
    spacing: 0.0,
    level: 1.0,
    pan: 0.0,
    send: 0.0,
    depth: 1.0,
    phase: 0.0,
};

/// The grid a preset that says nothing about taps wants.
const ONE_TAP: [TapFigures; MAX_TAPS] = [BASE_TAP, off(1.0, -1.0), off(2.0, 1.0), off(3.0, -1.0)];

/// A named starting point for this front end.
pub struct Preset {
    pub name: &'static str,
    pub note: &'static str,

    pub input: ChannelMode,

    /// Milliseconds.
    pub time_ms: f32,
    pub sync: bool,
    pub div: TempoDivision,
    pub offset: f32,
    pub feedback: f32,
    pub crossfeed: f32,
    pub damping_hz: f32,
    pub diffusion: f32,

    pub tap_count: i32,
    pub tap_spread: f32,
    pub taps: [TapFigures; MAX_TAPS],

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
    pub fn apply(&self, p: &MultitapParams, setter: &ParamSetter) {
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

        set(&p.engine.time, self.time_ms);
        set(&p.engine.offset, self.offset);
        set(&p.engine.feedback, self.feedback);
        set(&p.engine.crossfeed, self.crossfeed);
        set(&p.engine.damping, self.damping_hz);
        set(&p.engine.diffusion, self.diffusion);
        set(&p.engine.tap_spread, self.tap_spread);
        set(&p.engine.character, self.character);
        set(&p.engine.mod_depth, self.mod_depth);
        set(&p.engine.mod_rate, self.mod_rate_hz);
        set(&p.engine.mod_shape, self.mod_shape);
        set(&p.engine.mod_skew, self.mod_skew);
        set(&p.engine.mod_bias, self.mod_bias);
        set(&p.engine.mod_jitter, self.mod_jitter);
        set(&p.duck_amount, self.duck_db);
        set(&p.duck_threshold, self.duck_threshold_db);
        set(&p.duck_release, self.duck_release_ms);
        set(&p.post_highpass, self.post_hp_hz);
        set(&p.post_lowpass, self.post_lp_hz);
        set(&p.mix, self.mix);

        for ((spacing, level, pan, send, depth, phase), figures) in
            p.engine.taps().into_iter().zip(self.taps.iter())
        {
            set(spacing, figures.spacing);
            set(level, figures.level);
            set(pan, figures.pan);
            set(send, figures.send);
            set(depth, figures.depth);
            set(phase, figures.phase);
        }

        set_bool(&p.engine.sync, self.sync);

        setter.begin_set_parameter(&p.engine.div);
        setter.set_parameter(&p.engine.div, self.div);
        setter.end_set_parameter(&p.engine.div);
        setter.begin_set_parameter(&p.engine.tap_count);
        setter.set_parameter(&p.engine.tap_count, self.tap_count);
        setter.end_set_parameter(&p.engine.tap_count);
        setter.begin_set_parameter(&p.engine.device);
        setter.set_parameter(&p.engine.device, self.device);
        setter.end_set_parameter(&p.engine.device);
        setter.begin_set_parameter(&p.input);
        setter.set_parameter(&p.input, self.input);
        setter.end_set_parameter(&p.input);
    }

    /// Whether the patch on the panel is still this preset, control for control.
    pub fn still_applies(&self, p: &MultitapParams) -> bool {
        fn same(a: f32, b: f32) -> bool {
            (a - b).abs() <= 1e-3 * b.abs().max(1.0)
        }

        if p.input.value() != self.input
            || p.engine.device.value() != self.device
            || p.engine.tap_count.value() != self.tap_count
            || p.engine.sync.value() != self.sync
            || p.engine.div.value() != self.div
        {
            return false;
        }

        let scalars = [
            (p.engine.time.value(), self.time_ms),
            (p.engine.offset.value(), self.offset),
            (p.engine.feedback.value(), self.feedback),
            (p.engine.crossfeed.value(), self.crossfeed),
            (p.engine.damping.value(), self.damping_hz),
            (p.engine.diffusion.value(), self.diffusion),
            (p.engine.tap_spread.value(), self.tap_spread),
            (p.engine.character.value(), self.character),
            (p.engine.mod_depth.value(), self.mod_depth),
            (p.engine.mod_rate.value(), self.mod_rate_hz),
            (p.engine.mod_shape.value(), self.mod_shape),
            (p.engine.mod_skew.value(), self.mod_skew),
            (p.engine.mod_bias.value(), self.mod_bias),
            (p.engine.mod_jitter.value(), self.mod_jitter),
            (p.duck_amount.value(), self.duck_db),
            (p.duck_threshold.value(), self.duck_threshold_db),
            (p.duck_release.value(), self.duck_release_ms),
            (p.post_highpass.value(), self.post_hp_hz),
            (p.post_lowpass.value(), self.post_lp_hz),
            (p.mix.value(), self.mix),
        ];
        if !scalars.iter().all(|&(now, want)| same(now, want)) {
            return false;
        }

        p.engine.taps().iter().zip(self.taps.iter()).all(
            |((spacing, level, pan, send, depth, phase), want)| {
                same(spacing.value(), want.spacing)
                    && same(level.value(), want.level)
                    && same(pan.value(), want.pan)
                    && same(send.value(), want.send)
                    && same(depth.value(), want.depth)
                    && same(phase.value(), want.phase)
            },
        )
    }
}

/// What a preset that is only a delay leaves alone.
const PLAIN: Preset = Preset {
    name: "",
    note: "",
    input: ChannelMode::MonoToStereo,
    time_ms: 300.0,
    sync: false,
    div: TempoDivision::Eighth,
    offset: 0.0,
    feedback: 0.35,
    crossfeed: 0.0,
    damping_hz: 8_000.0,
    diffusion: 0.0,
    tap_count: 1,
    tap_spread: 0.0,
    taps: ONE_TAP,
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
        name: "Single Tap",
        note: "One read, where the delay has always had it. The place to start a layout \
               from rather than a sound in itself.",
        time_ms: 300.0,
        feedback: 0.4,
        damping_hz: 8_000.0,
        mix: 0.35,
        ..PLAIN
    },
    Preset {
        name: "Four Head Tape",
        note: "A train from one line: four pickups along it, bouncing, each quieter than \
               the last.",
        time_ms: 180.0,
        feedback: 0.4,
        damping_hz: 4_500.0,
        character: 0.45,
        tap_count: 4,
        tap_spread: 1.0,
        taps: [
            BASE_TAP,
            TapFigures {
                spacing: 1.0,
                level: 0.71,
                pan: -1.0,
                ..BASE_TAP
            },
            TapFigures {
                spacing: 2.0,
                level: 0.5,
                pan: 1.0,
                ..BASE_TAP
            },
            TapFigures {
                spacing: 3.0,
                level: 0.35,
                pan: -1.0,
                ..BASE_TAP
            },
        ],
        mix: 0.38,
        ..PLAIN
    },
    Preset {
        name: "Circular Delays",
        note: "Three arrivals that come round rather than march away. The lap is the figure, \
               and the last of the three lands in the middle.",
        // The loop is the whole cluster, not its first step: the base read sits at the end
        // and the two earlier arrivals are negative spacings, which are shorter reads on the
        // same line. 876 ms is three times the 292 ms the first arrival lands on.
        time_ms: 876.0,
        feedback: 0.5,
        damping_hz: 10_000.0,
        // The part #76 was filed over. The taps are read from the line and the diffusers
        // sit in the loop, so the three arrivals stay at 292, 584 and 876 ms and each lap
        // of them is softer than the last. ADR-0067.
        diffusion: 0.55,
        tap_count: 3,
        // The taps make the image, which is the whole sound: at zero they would all be heard
        // where the input already is.
        tap_spread: 1.0,
        taps: [
            // 876 ms, centre.
            BASE_TAP,
            // 292 ms, right, trimmed — the figure the original is known for.
            TapFigures {
                spacing: -2.0 / 3.0,
                level: 0.7079458,
                pan: 1.0,
                ..BASE_TAP
            },
            // 584 ms, left.
            TapFigures {
                spacing: -1.0 / 3.0,
                level: 1.0,
                pan: -1.0,
                ..BASE_TAP
            },
            off(3.0, -1.0),
        ],
        mix: 0.45,
        ..PLAIN
    },
    Preset {
        name: "Multiplying Train",
        note: "Two taps feeding the loop as well as the output, so each lap arrives at more \
               places than the last. A share of the feedback, never an addition to it.",
        time_ms: 240.0,
        feedback: 0.55,
        damping_hz: 6_500.0,
        tap_count: 3,
        tap_spread: 0.7,
        taps: [
            BASE_TAP,
            TapFigures {
                spacing: 0.5,
                level: 0.7,
                pan: -0.8,
                send: 0.45,
                ..BASE_TAP
            },
            TapFigures {
                spacing: 1.25,
                level: 0.5,
                pan: 0.8,
                send: 0.3,
                ..BASE_TAP
            },
            off(3.0, -1.0),
        ],
        mix: 0.4,
        ..PLAIN
    },
    Preset {
        name: "Circulating",
        note: "One injection point and four taps around the field, every one of them \
               feeding the loop, so what goes round is re-placed on every pass instead of \
               decaying where it is.",
        // The figure the Lab used to reach through an eight-line ring at one injection
        // point, which is ADR-0028's claim: that network *is* a multi-tap delay. Here it is
        // the multi-tap delay directly. Sparse on purpose — the arrivals stay countable,
        // and a density that washed them together would be a reverb.
        time_ms: 420.0,
        feedback: 0.62,
        crossfeed: 0.35,
        damping_hz: 9_000.0,
        tap_count: 4,
        tap_spread: 1.0,
        taps: [
            TapFigures {
                spacing: 0.0,
                level: 1.0,
                pan: -1.0,
                send: 0.3,
                ..BASE_TAP
            },
            TapFigures {
                spacing: 0.37,
                level: 0.82,
                pan: 0.55,
                send: 0.25,
                ..BASE_TAP
            },
            TapFigures {
                spacing: 0.81,
                level: 0.66,
                pan: -0.45,
                send: 0.2,
                ..BASE_TAP
            },
            TapFigures {
                spacing: 1.44,
                level: 0.5,
                pan: 1.0,
                send: 0.15,
                ..BASE_TAP
            },
        ],
        mix: 0.42,
        ..PLAIN
    },
    Preset {
        name: "Dotted Cluster",
        note: "Locked to the host, with two taps filling the time before the beat so the \
               figure lands on it rather than after it.",
        sync: true,
        div: TempoDivision::Quarter,
        feedback: 0.45,
        damping_hz: 7_500.0,
        tap_count: 3,
        tap_spread: 0.85,
        taps: [
            BASE_TAP,
            TapFigures {
                spacing: -0.75,
                level: 0.6,
                pan: -1.0,
                ..BASE_TAP
            },
            TapFigures {
                spacing: -0.5,
                level: 0.8,
                pan: 1.0,
                ..BASE_TAP
            },
            off(3.0, -1.0),
        ],
        mix: 0.36,
        ..PLAIN
    },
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
        name: "Ping Pong",
        note: "Each repeat arrives on the other side from the last, which is a layout and \
               not a cross-feed.",
        // Cross-feed cannot do this and the panel it used to sit on could not either: both
        // lines are written from the same signal unless the source is genuinely stereo, so
        // two lines at one time hold the same samples for ever and the output is centred.
        // On one line it is the Circular Delays trick again — the line is the *round trip*
        // and the two sides are two reads of it, so arrivals alternate from any source.
        time_ms: 600.0,
        feedback: 0.55,
        damping_hz: 6_000.0,
        tap_count: 2,
        tap_spread: 1.0,
        taps: [
            TapFigures {
                spacing: 0.0,
                level: 0.5,
                pan: -1.0,
                ..BASE_TAP
            },
            TapFigures {
                spacing: -0.5,
                level: 0.5,
                pan: 1.0,
                ..BASE_TAP
            },
            off(2.0, 1.0),
            off(3.0, -1.0),
        ],
        mix: 0.35,
        ..PLAIN
    },
];
