//! The named starting points this front end offers.
//!
//! Figures rather than a `dsp_core::Settings`: a chain over components has no engine for
//! one to resolve against, and every field here is a control on the panel (`../README.md`).
//!
//! What a preset here is *for* is the pair. A sound that one engine can make belongs on the
//! [Multitap](../multitap/index.html); these are the ones that need two times at once, which
//! is the only thing this plugin can say that the Multitap cannot.
//!
//! Out Gain is the one control no preset writes. A preset is a sound, and one that reached
//! the output level would undo a level set for the track rather than for the patch.

use nice_plug::prelude::*;

use super::MegaParams;
use crate::params::{TapCross, TapEngine, TapMedium, TapSweep};
use crate::units::{InputMode, Medium, TempoDivision};
use dsp_core::primitives::multitap::MAX_TAPS;
use std::sync::LazyLock;

/// One tap's figures, in the units its own knobs read.
#[derive(Clone, Copy)]
pub struct TapFigures {
    pub spacing: f32,
    pub level: f32,
    pub pan: f32,
    pub send: f32,
    /// Into the *other* engine's loop, weighed against `send` in one budget.
    pub cross: f32,
    pub depth: f32,
    pub phase: f32,
}

const fn off(spacing: f32, pan: f32) -> TapFigures {
    TapFigures {
        spacing,
        level: 0.0,
        pan,
        send: 0.0,
        cross: 0.0,
        depth: 1.0,
        phase: 0.0,
    }
}

const fn tap(spacing: f32, level: f32, pan: f32) -> TapFigures {
    TapFigures {
        spacing,
        level,
        pan,
        send: 0.0,
        cross: 0.0,
        depth: 1.0,
        phase: 0.0,
    }
}

/// One engine's figures: a line, its grid, its medium and its sweep.
#[derive(Clone, Copy)]
pub struct EngineFigures {
    pub time_ms: f32,
    pub sync: bool,
    pub div: TempoDivision,
    pub offset: f32,
    pub feedback: f32,
    pub damping_hz: f32,
    pub diffusion: f32,

    pub tap_spread: f32,
    pub taps: [TapFigures; MAX_TAPS],
}

/// What an engine that is only a delay leaves alone.
const PLAIN_ENGINE: EngineFigures = EngineFigures {
    time_ms: 300.0,
    sync: false,
    div: TempoDivision::Eighth,
    offset: 0.0,
    feedback: 0.35,
    damping_hz: 8_000.0,
    diffusion: 0.0,
    tap_spread: 0.0,
    taps: [
        tap(0.0, 1.0, 0.0),
        off(1.0, -1.0),
        off(2.0, 1.0),
        off(3.0, -1.0),
    ],
};

/// A named starting point for this front end.
#[derive(Clone, Copy)]
pub struct Preset {
    pub name: &'static str,
    pub note: &'static str,

    pub input: InputMode,
    pub a: EngineFigures,
    pub b: EngineFigures,

    /// One medium and one sweep across both engines. Each line keeps its own damping
    /// and diffusion, which is where `Near and Far` gets bright against dark.
    pub character: f32,
    pub device: Medium,

    pub mod_depth: f32,
    pub mod_rate_hz: f32,
    pub mod_shape: f32,
    pub mod_skew: f32,
    pub mod_bias: f32,
    pub mod_jitter: f32,

    pub level_a: f32,
    pub level_b: f32,

    pub duck_db: f32,
    pub duck_threshold_db: f32,
    pub duck_release_ms: f32,

    pub post_hp_hz: f32,
    pub post_lp_hz: f32,
    pub mix: f32,
}

fn write_engine(e: &TapEngine, c: &TapCross, f: &EngineFigures, setter: &ParamSetter) {
    let set = |param: &FloatParam, v: f32| {
        setter.begin_set_parameter(param);
        setter.set_parameter(param, v);
        setter.end_set_parameter(param);
    };

    set(&e.time, f.time_ms);
    set(&e.offset, f.offset);
    set(&e.feedback, f.feedback);
    set(&e.damping, f.damping_hz);
    set(&e.diffusion, f.diffusion);
    set(&e.tap_spread, f.tap_spread);

    for ((spacing, level, pan, send, depth, phase), figures) in
        e.taps().into_iter().zip(f.taps.iter())
    {
        set(spacing, figures.spacing);
        set(level, figures.level);
        set(pan, figures.pan);
        set(send, figures.send);
        set(depth, figures.depth);
        set(phase, figures.phase);
    }

    for (param, figures) in c.sends().into_iter().zip(f.taps.iter()) {
        set(param, figures.cross);
    }

    setter.begin_set_parameter(&e.sync);
    setter.set_parameter(&e.sync, f.sync);
    setter.end_set_parameter(&e.sync);
    setter.begin_set_parameter(&e.div);
    setter.set_parameter(&e.div, f.div);
    setter.end_set_parameter(&e.div);
}

fn engine_matches(e: &TapEngine, c: &TapCross, f: &EngineFigures) -> bool {
    fn same(a: f32, b: f32) -> bool {
        (a - b).abs() <= 1e-3 * b.abs().max(1.0)
    }

    if e.sync.value() != f.sync || e.div.value() != f.div {
        return false;
    }

    let scalars = [
        (e.time.value(), f.time_ms),
        (e.offset.value(), f.offset),
        (e.feedback.value(), f.feedback),
        (e.damping.value(), f.damping_hz),
        (e.diffusion.value(), f.diffusion),
        (e.tap_spread.value(), f.tap_spread),
    ];
    if !scalars.iter().all(|&(now, want)| same(now, want)) {
        return false;
    }

    e.taps()
        .iter()
        .zip(f.taps.iter())
        .all(|((spacing, level, pan, send, depth, phase), want)| {
            same(spacing.value(), want.spacing)
                && same(level.value(), want.level)
                && same(pan.value(), want.pan)
                && same(send.value(), want.send)
                && same(depth.value(), want.depth)
                && same(phase.value(), want.phase)
        })
        && c.sends()
            .into_iter()
            .zip(f.taps.iter())
            .all(|(param, want)| same(param.value(), want.cross))
}

impl Preset {
    /// Write every control, through the host, as one gesture each.
    pub fn apply(&self, p: &MegaParams, setter: &ParamSetter) {
        let set = |param: &FloatParam, v: f32| {
            setter.begin_set_parameter(param);
            setter.set_parameter(param, v);
            setter.end_set_parameter(param);
        };

        self.write_engines(
            [(&p.a, &p.a_cross), (&p.b, &p.b_cross)],
            &p.medium,
            &p.sweep,
            setter,
        );

        set(&p.level_a, self.level_a);
        set(&p.level_b, self.level_b);
        set(&p.duck_amount, self.duck_db);
        set(&p.duck_threshold, self.duck_threshold_db);
        set(&p.duck_release, self.duck_release_ms);
        set(&p.post_highpass, self.post_hp_hz);
        set(&p.post_lowpass, self.post_lp_hz);
        if !p.output_mode.is_send() {
            set(&p.mix, self.mix);
        }

        setter.begin_set_parameter(&p.input);
        setter.set_parameter(&p.input, self.input);
        setter.end_set_parameter(&p.input);
    }

    /// The two engines, the medium and the sweep, into whichever plugin holds the groups.
    ///
    /// The Lab's early stage is the same groups, so it writes a Mega preset through this
    /// rather than through a copy of it (ADR-0077).
    pub(crate) fn write_engines(
        &self,
        engines: [(&TapEngine, &TapCross); 2],
        medium: &TapMedium,
        sweep: &TapSweep,
        setter: &ParamSetter,
    ) {
        let set = |param: &FloatParam, v: f32| {
            setter.begin_set_parameter(param);
            setter.set_parameter(param, v);
            setter.end_set_parameter(param);
        };

        for ((engine, cross), figures) in engines.into_iter().zip([&self.a, &self.b]) {
            write_engine(engine, cross, figures, setter);
        }

        // Shared across the two engines, so written once.
        set(&medium.character, self.character);
        set(&sweep.mod_depth, self.mod_depth);
        set(&sweep.mod_rate, self.mod_rate_hz);
        set(&sweep.mod_shape, self.mod_shape);
        set(&sweep.mod_skew, self.mod_skew);
        set(&sweep.mod_bias, self.mod_bias);
        set(&sweep.mod_jitter, self.mod_jitter);
        setter.begin_set_parameter(&medium.device);
        setter.set_parameter(&medium.device, self.device);
        setter.end_set_parameter(&medium.device);
    }

    /// Whether the patch on the panel is still this preset, control for control.
    pub fn still_applies(&self, p: &MegaParams) -> bool {
        fn same(a: f32, b: f32) -> bool {
            (a - b).abs() <= 1e-3 * b.abs().max(1.0)
        }

        p.input.value() == self.input
            && same(p.level_a.value(), self.level_a)
            && same(p.level_b.value(), self.level_b)
            && same(p.duck_amount.value(), self.duck_db)
            && same(p.duck_threshold.value(), self.duck_threshold_db)
            && same(p.duck_release.value(), self.duck_release_ms)
            && same(p.post_highpass.value(), self.post_hp_hz)
            && same(p.post_lowpass.value(), self.post_lp_hz)
            && (p.output_mode.is_send() || same(p.mix.value(), self.mix))
            && p.medium.device.value() == self.device
            && same(p.medium.character.value(), self.character)
            && same(p.sweep.mod_depth.value(), self.mod_depth)
            && same(p.sweep.mod_rate.value(), self.mod_rate_hz)
            && same(p.sweep.mod_shape.value(), self.mod_shape)
            && same(p.sweep.mod_skew.value(), self.mod_skew)
            && same(p.sweep.mod_bias.value(), self.mod_bias)
            && same(p.sweep.mod_jitter.value(), self.mod_jitter)
            && engine_matches(&p.a, &p.a_cross, &self.a)
            && engine_matches(&p.b, &p.b_cross, &self.b)
    }
}

/// What a preset that is only a pair of delays leaves alone.
const PLAIN: Preset = Preset {
    name: "",
    note: "",
    input: InputMode::Mono,
    a: PLAIN_ENGINE,
    b: PLAIN_ENGINE,
    character: 0.0,
    device: Medium::Tape,
    mod_depth: 0.0,
    mod_rate_hz: 0.3,
    mod_shape: 0.0,
    mod_skew: 0.0,
    mod_bias: 0.0,
    mod_jitter: 0.0,
    level_a: 1.0,
    level_b: 1.0,
    duck_db: 0.0,
    duck_threshold_db: -24.0,
    duck_release_ms: 180.0,
    post_hp_hz: 20.0,
    post_lp_hz: 20_000.0,
    mix: 0.35,
};

/// An engine the preset does not use: heard nowhere, at its plain figures.
///
/// Out of circuit rather than merely quiet (ADR-0077). Its level is zero, set with it, and
/// nothing crosses between it and the other engine, so no setting of it reaches the output.
const UNUSED_ENGINE: EngineFigures = PLAIN_ENGINE;

/// A Multitap preset as this plugin plays it: the one engine on A, and B out of circuit.
///
/// Every engine control the Multitap has is A's, the grid included, with no cross: the
/// Multitap has one loop and nowhere to send a tap but its own.
pub(crate) fn from_multitap(p: &crate::front::multitap::Preset) -> Preset {
    let taps = p.taps.map(|t| TapFigures {
        spacing: t.spacing,
        level: t.level,
        pan: t.pan,
        send: t.send,
        cross: 0.0,
        depth: t.depth,
        phase: t.phase,
    });
    Preset {
        name: p.name,
        note: p.note,
        input: p.input,
        a: EngineFigures {
            time_ms: p.time_ms,
            sync: p.sync,
            div: p.div,
            offset: p.offset,
            feedback: p.feedback,
            damping_hz: p.damping_hz,
            diffusion: p.diffusion,
            tap_spread: p.tap_spread,
            taps,
        },
        b: UNUSED_ENGINE,
        character: p.character,
        device: p.device,
        mod_depth: p.mod_depth,
        mod_rate_hz: p.mod_rate_hz,
        mod_shape: p.mod_shape,
        mod_skew: p.mod_skew,
        mod_bias: p.mod_bias,
        mod_jitter: p.mod_jitter,
        level_a: 1.0,
        level_b: 0.0,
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

/// What the menu offers: this plugin's own presets, then everything the Multitap's menu
/// offers, under the heading of each one's home.
///
/// The Multitap's own come under its name, and what it offers from the Mono Delay keeps
/// that name, so a preset is always headed with where it lives rather than with the plugin
/// it passed through.
pub static OFFERED: LazyLock<Vec<Offered>> = LazyLock::new(|| {
    let own = PRESETS.iter().map(|&preset| Offered {
        preset,
        heading: None,
    });
    let multitap = crate::front::multitap::OFFERED.iter().map(|o| Offered {
        preset: from_multitap(&o.preset),
        heading: Some(o.heading.unwrap_or("From the Multitap")),
    });
    own.chain(multitap).collect()
});

/// Every named starting point, in the order the list shows them.
///
/// Each one needs both engines. A patch whose second engine is silent, or whose two engines
/// are set alike, is a Multitap patch on a bigger panel, and
/// `every_preset_needs_both_engines` is what keeps one out of this list.
pub const PRESETS: &[Preset] = &[
    Preset {
        name: "Three Against Four",
        note: "A triplet figure against a straight one, both locked to the host. Neither \
               engine can hear the other, so the two patterns cross without smearing.",
        a: EngineFigures {
            sync: true,
            div: TempoDivision::EighthTriplet,
            feedback: 0.42,
            damping_hz: 7_000.0,
            tap_spread: 1.0,
            taps: [
                tap(0.0, 1.0, -0.8),
                tap(1.0, 0.7, 0.0),
                tap(2.0, 0.5, 0.8),
                off(3.0, -1.0),
            ],
            ..PLAIN_ENGINE
        },
        b: EngineFigures {
            sync: true,
            div: TempoDivision::Sixteenth,
            feedback: 0.3,
            damping_hz: 4_500.0,
            tap_spread: 1.0,
            taps: [
                tap(0.0, 0.8, 0.9),
                tap(1.0, 0.6, -0.3),
                tap(2.0, 0.45, 0.3),
                tap(3.0, 0.3, -0.9),
            ],
            ..PLAIN_ENGINE
        },
        // One medium across both. A bucket brigade couples brightness to delay time, so
        // the straight figure and the triplet come out at different brightnesses from one
        // setting.
        character: 0.4,
        device: Medium::Bbd,
        level_b: 0.7,
        mix: 0.4,
        ..PLAIN
    },
    Preset {
        name: "Near and Far",
        note: "A short bright figure in front of a long dark one. The two times are an \
               octave apart in the only sense a delay has, so the far one lands on every \
               second arrival of the near.",
        a: EngineFigures {
            time_ms: 220.0,
            feedback: 0.45,
            damping_hz: 11_000.0,
            tap_spread: 1.0,
            taps: [
                tap(0.0, 1.0, -0.6),
                tap(0.5, 0.6, 0.6),
                off(2.0, 1.0),
                off(3.0, -1.0),
            ],
            ..PLAIN_ENGINE
        },
        b: EngineFigures {
            time_ms: 440.0,
            feedback: 0.68,
            damping_hz: 2_800.0,
            tap_spread: 1.0,
            taps: [
                tap(0.0, 1.0, 0.9),
                tap(-0.5, 0.5, -0.9),
                off(2.0, 1.0),
                off(3.0, -1.0),
            ],
            ..PLAIN_ENGINE
        },
        // One tape machine for both figures, at less character than the far one alone would
        // take, the near one running through it too. Near against far is mostly the damping:
        // 11 kHz against 2.8.
        character: 0.45,
        device: Medium::Tape,
        mod_depth: 0.1,
        mod_rate_hz: 0.4,
        mod_jitter: 0.3,
        level_b: 0.8,
        mix: 0.42,
        ..PLAIN
    },
    Preset {
        name: "Trading Fours",
        note: "Each engine sends its off-beat taps into the other's loop instead of its \
               own, so the two patterns swap material every lap. The sends are shares of \
               one budget, so this costs nothing in level and cannot run away: what moves \
               is where each figure ends up, not how much of it there is.",
        a: EngineFigures {
            time_ms: 375.0,
            feedback: 0.62,
            damping_hz: 7_500.0,
            tap_spread: 0.8,
            taps: [
                tap(0.0, 1.0, -0.5),
                // Heard here, fed to the other engine: the pattern leaves without the
                // arrival leaving with it.
                TapFigures {
                    cross: 0.55,
                    ..tap(0.5, 0.8, 0.9)
                },
                TapFigures {
                    send: 0.2,
                    cross: 0.4,
                    ..tap(1.5, 0.55, -0.9)
                },
                off(3.0, -1.0),
            ],
            ..PLAIN_ENGINE
        },
        b: EngineFigures {
            time_ms: 500.0,
            feedback: 0.58,
            damping_hz: 4_200.0,
            tap_spread: 0.8,
            taps: [
                tap(0.0, 0.85, 0.5),
                TapFigures {
                    cross: 0.55,
                    ..tap(0.5, 0.7, -0.9)
                },
                TapFigures {
                    send: 0.2,
                    cross: 0.4,
                    ..tap(1.5, 0.5, 0.9)
                },
                off(3.0, -1.0),
            ],
            ..PLAIN_ENGINE
        },
        character: 0.3,
        device: Medium::Tape,
        mod_depth: 0.08,
        mod_rate_hz: 0.22,
        level_b: 0.9,
        mix: 0.4,
        ..PLAIN
    },
    Preset {
        name: "Two Circles",
        note: "Circular Delays twice over, at two lap lengths. Each engine's base read is \
               the end of its own cluster, so neither pattern averages into the other.",
        a: EngineFigures {
            time_ms: 900.0,
            feedback: 0.6,
            damping_hz: 8_000.0,
            // Both engines diffuse, at different amounts: the two clusters are the same
            // figure at two lap lengths, and giving the long one the softer edge is what
            // keeps it the far one rather than the loud one.
            diffusion: 0.6,
            tap_spread: 1.0,
            taps: [
                tap(0.0, 1.0, 0.0),
                tap(-0.675, 1.0, -1.0),
                tap(-0.335, 0.707, 1.0),
                off(3.0, -1.0),
            ],
            ..PLAIN_ENGINE
        },
        b: EngineFigures {
            time_ms: 600.0,
            feedback: 0.55,
            damping_hz: 5_500.0,
            diffusion: 0.35,
            tap_spread: 1.0,
            taps: [
                tap(0.0, 0.9, 0.0),
                tap(-0.667, 0.9, 1.0),
                tap(-0.333, 0.65, -1.0),
                off(3.0, -1.0),
            ],
            ..PLAIN_ENGINE
        },
        // The two clusters keep their own diffusion, which is what holds them apart;
        // the medium they run through is one.
        character: 0.5,
        device: Medium::Dig,
        level_b: 0.75,
        mix: 0.45,
        ..PLAIN
    },
];
