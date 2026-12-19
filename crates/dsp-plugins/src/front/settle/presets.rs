//! The named settings, arranged by how hard the thing is driven.
//!
//! Figures rather than a `dsp_core::Settings`: a chain over components has no engine for
//! one to resolve against, and every field here is a control on the panel
//! (`../README.md`).
//!
//! Every band here is a claim about where a problem lives, so each one says whose problem.
//! The broadband entry is first because a suppressor that only worked on a stated band
//! would be an equaliser with extra steps.

use super::SettleParams;
use nice_plug::prelude::*;

pub struct Preset {
    pub name: &'static str,
    pub note: &'static str,
    pub low: f32,
    pub high: f32,
    pub amount: f32,
    pub speed: f32,
}

impl Preset {
    /// Write this out over the controls. Out Gain is left alone: it is where the player
    /// set their level and no preset here is about loudness.
    pub fn apply(&self, p: &SettleParams, setter: &ParamSetter) {
        let set = |param: &FloatParam, v: f32| {
            setter.begin_set_parameter(param);
            setter.set_parameter(param, v);
            setter.end_set_parameter(param);
        };
        set(&p.low, self.low);
        set(&p.high, self.high);
        set(&p.amount, self.amount);
        set(&p.speed, self.speed);
    }

    /// Whether the controls still stand where this put them.
    pub fn still_applies(&self, p: &SettleParams) -> bool {
        let same = |a: f32, b: f32| (a - b).abs() <= 1e-3 * b.abs().max(1.0);
        same(p.low.value(), self.low)
            && same(p.high.value(), self.high)
            && same(p.amount.value(), self.amount)
            && same(p.speed.value(), self.speed)
    }
}

pub const PRESETS: &[Preset] = &[
    Preset {
        name: "Broadband",
        note: "The whole span, gently. Finds what is ringing without being told where \
               to look, which is the thing a per-band detector can do and a single band \
               cannot",
        low: 40.0,
        high: 16_000.0,
        amount: 0.35,
        speed: 0.0,
    },
    Preset {
        name: "High Gain Guitar",
        note: "150 to 350 Hz, the region a rhythm take is usually accused of. Measured \
               against a real one, the work lands at 176 and 220 Hz",
        low: 150.0,
        high: 350.0,
        amount: 0.45,
        speed: 0.0,
    },
    Preset {
        name: "Low Mud",
        note: "The bottom two octaves, slowly. A mode down here is narrow in hertz and \
               cannot be measured quickly, so hurrying it only finds variance",
        low: 40.0,
        high: 250.0,
        amount: 0.4,
        speed: -0.6,
    },
    Preset {
        name: "Harsh",
        note: "The upper middle, where a resonance reads as edge rather than as weight. \
               Quick, because a band up here rings for a fraction of the time",
        low: 2_000.0,
        high: 6_000.0,
        amount: 0.4,
        speed: 0.4,
    },
    Preset {
        name: "Too Much",
        note: "The top of the dial, which is there to be heard and not used: past about \
               half, the cut keeps deepening and the band stops getting any flatter",
        low: 40.0,
        high: 16_000.0,
        amount: 1.0,
        speed: 0.0,
    },
];
