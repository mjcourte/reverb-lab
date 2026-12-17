//! The named starting points, arranged along the axis they sit on.
//!
//! Figures rather than a `dsp_core::Settings`: a chain over components has no engine for
//! one to resolve against, and every field here is a control on the panel (`../README.md`).
//!
//! The list is a tour of the axis and is meant to be read in order, the first two are
//! tremolos, the third is where the sidebands separate from the tone, and the rest are past
//! the sign change. That is the whole claim this plugin makes, written as settings.
//!
//! Out Gain is never written: a preset is a sound and the output level belongs to the
//! track. Sync is written, and written *off*, for the reason the Tremolo's presets give,
//! a preset stating a rate in hertz has to put that figure back in the path, and
//! `knob_switched` does not even draw the knob holding it while the division is on.

use nice_plug::prelude::*;

use super::RingParams;
use crate::units::HALF_TURN_DEGREES;

/// A named starting point for this front end.
pub struct Preset {
    pub name: &'static str,
    pub note: &'static str,
    pub carrier_hz: f32,
    pub depth: f32,
    /// Degrees, the unit the control reads in. Half a turn cancels on a mono sum.
    pub stereo: f32,
    pub shape: f32,
    pub skew: f32,
    pub bias: f32,
    pub jitter: f32,
}

impl Preset {
    /// The carrier's stereo offset in turns, which is the unit the component takes.
    pub fn stereo_turns(&self) -> f32 {
        self.stereo / (2.0 * HALF_TURN_DEGREES)
    }

    /// Write every control this preset owns, through the host, as one gesture each.
    pub fn apply(&self, p: &RingParams, setter: &ParamSetter) {
        let set = |param: &FloatParam, v: f32| {
            setter.begin_set_parameter(param);
            setter.set_parameter(param, v);
            setter.end_set_parameter(param);
        };
        set(&p.carrier, self.carrier_hz);
        set(&p.depth, self.depth);
        set(&p.stereo_phase, self.stereo);
        set(&p.shape, self.shape);
        set(&p.skew, self.skew);
        set(&p.bias, self.bias);
        set(&p.jitter, self.jitter);

        setter.begin_set_parameter(&p.sync);
        setter.set_parameter(&p.sync, false);
        setter.end_set_parameter(&p.sync);
    }

    /// Whether the patch is still this preset, control for control.
    pub fn still_applies(&self, p: &RingParams) -> bool {
        let same = |a: f32, b: f32| (a - b).abs() <= 1e-3 * b.abs().max(1.0);
        !p.sync.value()
            && same(p.carrier.value(), self.carrier_hz)
            && same(p.depth.value(), self.depth)
            && same(p.stereo_phase.value(), self.stereo)
            && same(p.shape.value(), self.shape)
            && same(p.skew.value(), self.skew)
            && same(p.bias.value(), self.bias)
            && same(p.jitter.value(), self.jitter)
    }
}

pub const PRESETS: &[Preset] = &[
    Preset {
        name: "Slow Tremolo",
        note: "The bottom of the axis: a carrier far below hearing, offset so it never \
               reaches zero, which is a level that breathes and nothing else",
        carrier_hz: 3.2,
        depth: 0.35,
        stereo: 0.0,
        shape: 0.0,
        skew: 0.0,
        bias: 0.0,
        jitter: 0.0,
    },
    Preset {
        name: "Chop",
        note: "The same region with a hard carrier and a fast fall: the signal is mostly \
               shut and opens in bursts, which is a gate played by an oscillator",
        carrier_hz: 7.5,
        depth: 0.48,
        stereo: 0.0,
        shape: 0.85,
        skew: 0.55,
        bias: -0.3,
        jitter: 0.0,
    },
    Preset {
        name: "Sideband Pair",
        note: "Where the two sidebands part company with the tone. The carrier is just \
               inside hearing and still never crosses zero, so what arrives is the source \
               with a pair of partials either side of every one of its own",
        carrier_hz: 95.0,
        depth: 0.45,
        stereo: 0.0,
        shape: 0.0,
        skew: 0.0,
        bias: 0.0,
        jitter: 0.0,
    },
    Preset {
        name: "Clangour",
        note: "Past the sign change, where the source stops being in the output at all and \
               only the sum and difference are left. The classic one, and the reason the \
               plugin has this name",
        carrier_hz: 740.0,
        depth: 1.0,
        stereo: 0.0,
        shape: 0.0,
        skew: 0.0,
        bias: 0.0,
        jitter: 0.0,
    },
    Preset {
        name: "Wide Ring",
        note: "The same thing with the two carriers a quarter turn apart, which gives the \
               sidebands different phases on the two sides and so spreads them. Check it \
               in mono before committing: the whole of the width is in that offset",
        carrier_hz: 180.0,
        depth: 0.9,
        stereo: 90.0,
        shape: 0.0,
        skew: 0.0,
        bias: 0.0,
        jitter: 0.0,
    },
    Preset {
        name: "Bell Metal",
        note: "A hard carrier well up the range, so each of its own harmonics brings a \
               pair of partials with it and the result is a cluster rather than two \
               notes. The brightest setting here, and the one that folds",
        carrier_hz: 1_900.0,
        depth: 1.0,
        stereo: 40.0,
        shape: 0.6,
        skew: 0.0,
        bias: 0.0,
        jitter: 0.0,
    },
    Preset {
        name: "Failing Supply",
        note: "A carrier that collapses and recovers at random, which is an oscillator on \
               a supply that cannot hold it. The jitter wanders far slower than the \
               carrier runs, so what moves is how much ring there is rather than its pitch",
        carrier_hz: 310.0,
        depth: 1.0,
        stereo: 25.0,
        shape: 0.0,
        skew: 0.0,
        bias: -0.35,
        jitter: 0.65,
    },
];
