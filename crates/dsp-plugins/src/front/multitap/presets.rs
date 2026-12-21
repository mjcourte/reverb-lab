//! The named starting points this front end offers.
//!
//! Figures rather than a `dsp_core::Settings`: a chain over components has no engine for
//! one to resolve against, and every field here is a control on the panel (`../README.md`).
//!
//! These are the layouts, which is what a tap grid is for. Two came across from the core's
//! Delay family, where they were reachable only by writing a `Settings` by hand; the rest
//! are what the grid makes sayable, a tap carrying a depth and a phase of its own.
//!
//! A sound one line read once can make belongs to the Mono Delay, and this menu offers
//! those after its own, from [`OFFERED`], because the grid plays every one of them exactly
//! as the Mono Delay does (ADR-0077).
//!
//! Out Gain is the one control no preset writes. A preset is a sound, and one that reached
//! the output level would undo a level set for the track rather than for the patch.

use nice_plug::prelude::*;

use super::MultitapParams;
use crate::units::{InputMode, Medium, TempoDivision};
use dsp_core::primitives::multitap::MAX_TAPS;
use std::sync::LazyLock;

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
#[derive(Clone, Copy)]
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
        set(&p.engine.damping, self.damping_hz);
        set(&p.engine.diffusion, self.diffusion);
        set(&p.engine.tap_spread, self.tap_spread);
        set(&p.medium.character, self.character);
        set(&p.sweep.mod_depth, self.mod_depth);
        set(&p.sweep.mod_rate, self.mod_rate_hz);
        set(&p.sweep.mod_shape, self.mod_shape);
        set(&p.sweep.mod_skew, self.mod_skew);
        set(&p.sweep.mod_bias, self.mod_bias);
        set(&p.sweep.mod_jitter, self.mod_jitter);
        set(&p.duck_amount, self.duck_db);
        set(&p.duck_threshold, self.duck_threshold_db);
        set(&p.duck_release, self.duck_release_ms);
        set(&p.post_highpass, self.post_hp_hz);
        set(&p.post_lowpass, self.post_lp_hz);
        if !p.output_mode.is_send() {
            set(&p.mix, self.mix);
        }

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
        setter.begin_set_parameter(&p.medium.device);
        setter.set_parameter(&p.medium.device, self.device);
        setter.end_set_parameter(&p.medium.device);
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
            || p.medium.device.value() != self.device
            || p.engine.sync.value() != self.sync
            || p.engine.div.value() != self.div
        {
            return false;
        }

        if !p.output_mode.is_send() && !same(p.mix.value(), self.mix) {
            return false;
        }

        let scalars = [
            (p.engine.time.value(), self.time_ms),
            (p.engine.offset.value(), self.offset),
            (p.engine.feedback.value(), self.feedback),
            (p.engine.damping.value(), self.damping_hz),
            (p.engine.diffusion.value(), self.diffusion),
            (p.engine.tap_spread.value(), self.tap_spread),
            (p.medium.character.value(), self.character),
            (p.sweep.mod_depth.value(), self.mod_depth),
            (p.sweep.mod_rate.value(), self.mod_rate_hz),
            (p.sweep.mod_shape.value(), self.mod_shape),
            (p.sweep.mod_skew.value(), self.mod_skew),
            (p.sweep.mod_bias.value(), self.mod_bias),
            (p.sweep.mod_jitter.value(), self.mod_jitter),
            (p.duck_amount.value(), self.duck_db),
            (p.duck_threshold.value(), self.duck_threshold_db),
            (p.duck_release.value(), self.duck_release_ms),
            (p.post_highpass.value(), self.post_hp_hz),
            (p.post_lowpass.value(), self.post_lp_hz),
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
    input: InputMode::Mono,
    time_ms: 300.0,
    sync: false,
    div: TempoDivision::Eighth,
    offset: 0.0,
    feedback: 0.35,
    damping_hz: 8_000.0,
    diffusion: 0.0,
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
        // The taps are read from the line and the diffusers
        // sit in the loop, so the three arrivals stay at 292, 584 and 876 ms and each lap
        // of them is softer than the last. See `dsp-core/src/effects/stereo_delay/README.md`.
        diffusion: 0.55,
        // The taps make the image, which is the whole sound: at zero they would all be heard
        // where the input already is.
        tap_spread: 1.0,
        taps: [
            // 876 ms, centre.
            BASE_TAP,
            // 292 ms, right, trimmed, the figure the original is known for.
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
        // An eight-line ring at one injection point makes the same figure, which is
        // ADR-0028's claim: that network *is* a multi-tap delay. Here it is the multi-tap
        // delay directly. Sparse on purpose, the arrivals stay countable,
        // and a density that washed them together would be a reverb.
        time_ms: 420.0,
        feedback: 0.62,
        damping_hz: 9_000.0,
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
        name: "Ping Pong",
        note: "Each repeat arrives on the other side from the last, which is a layout and \
               not a cross-feed.",
        // Cross-feed between two lines cannot do this: both lines are
        // written from the same signal unless the source is genuinely stereo, so
        // two lines at one time hold the same samples for ever and the output is centred.
        // On one line it is the Circular Delays trick again, the line is the *round trip*
        // and the two sides are two reads of it, so arrivals alternate from any source.
        time_ms: 600.0,
        feedback: 0.55,
        damping_hz: 6_000.0,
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
    Preset {
        name: "Scanner",
        note: "Four eighths that sweep from hard left to hard right and start again from \
               the left, locked to the host. Circular Delays on a beat: the lap is the \
               whole scan, so every pass arrives in the same order.",
        // The loop is the whole figure, as in Circular Delays: a half note with the base
        // read at its end on the right, and the three earlier arrivals at the first three
        // eighths as shorter reads on the same line. Only the base read feeds the loop, so
        // the next lap starts an eighth after it, on the left again.
        sync: true,
        div: TempoDivision::Half,
        feedback: 0.5,
        damping_hz: 8_000.0,
        tap_spread: 1.0,
        taps: [
            // The first eighth, hard left.
            TapFigures {
                spacing: -0.75,
                pan: -1.0,
                ..BASE_TAP
            },
            // The second, a third of the way left.
            TapFigures {
                spacing: -0.5,
                pan: -0.33,
                ..BASE_TAP
            },
            // The third, a third of the way right.
            TapFigures {
                spacing: -0.25,
                pan: 0.33,
                ..BASE_TAP
            },
            // The fourth, hard right, and the one the loop is written from.
            TapFigures {
                pan: 1.0,
                ..BASE_TAP
            },
        ],
        mix: 0.4,
        ..PLAIN
    },
];

/// A Mono Delay preset as this plugin plays it: the grid at its degenerate case, the base
/// read alone at unity with Spread at zero, which is what the Mono Delay was cut from
/// (`../mono/README.md`). Every other control is the Mono's, figure for figure.
pub(crate) fn from_mono(p: &crate::front::mono::Preset) -> Preset {
    Preset {
        name: p.name,
        note: p.note,
        input: p.input,
        time_ms: p.time_ms,
        sync: p.sync,
        div: p.div,
        offset: p.offset,
        feedback: p.feedback,
        damping_hz: p.damping_hz,
        diffusion: p.diffusion,
        tap_spread: 0.0,
        taps: ONE_TAP,
        character: p.character,
        device: p.device,
        mod_depth: p.mod_depth,
        mod_rate_hz: p.mod_rate_hz,
        mod_shape: p.mod_shape,
        mod_skew: p.mod_skew,
        mod_bias: p.mod_bias,
        mod_jitter: p.mod_jitter,
        duck_db: p.duck_db,
        duck_threshold_db: p.duck_threshold_db,
        duck_release_ms: p.duck_release_ms,
        post_hp_hz: p.post_hp_hz,
        post_lp_hz: p.post_lp_hz,
        mix: p.mix,
    }
}

/// One entry on this plugin's menu, and the heading of the home it comes from, `None` for
/// this plugin's own.
#[derive(Clone, Copy)]
pub struct Offered {
    pub preset: Preset,
    pub heading: Option<&'static str>,
}

/// What the menu offers: this plugin's own presets, then the Mono Delay's.
pub static OFFERED: LazyLock<Vec<Offered>> = LazyLock::new(|| {
    let own = PRESETS.iter().map(|&preset| Offered {
        preset,
        heading: None,
    });
    let mono = crate::front::mono::PRESETS.iter().map(|p| Offered {
        preset: from_mono(p),
        heading: Some("From the Mono Delay"),
    });
    own.chain(mono).collect()
});
