//! The named machines, one per mode.
//!
//! Figures rather than a `dsp_core::Settings`: a chain over components has no engine for
//! one to resolve against, and every field here is a control on the panel (`../README.md`).

use super::CharacterParams;
use crate::units::Medium;
use nice_plug::prelude::*;

pub struct Preset {
    pub name: &'static str,
    pub note: &'static str,
    pub medium: Medium,
    pub character: f32,
    pub mix: f32,
}

impl Preset {
    /// Write this out over the controls. Out Gain is left alone: it is where the player
    /// set their level and no preset here is about loudness.
    pub fn apply(&self, p: &CharacterParams, setter: &ParamSetter) {
        let set = |param: &FloatParam, v: f32| {
            setter.begin_set_parameter(param);
            setter.set_parameter(param, v);
            setter.end_set_parameter(param);
        };
        setter.begin_set_parameter(&p.medium);
        setter.set_parameter(&p.medium, self.medium);
        setter.end_set_parameter(&p.medium);
        set(&p.character, self.character);
        set(&p.mix, self.mix);
    }

    /// Whether the controls still stand where this put them.
    pub fn still_applies(&self, p: &CharacterParams) -> bool {
        let same = |a: f32, b: f32| (a - b).abs() <= 1e-3 * b.abs().max(1.0);
        p.medium.value() == self.medium
            && same(p.character.value(), self.character)
            && same(p.mix.value(), self.mix)
    }
}

pub const PRESETS: &[Preset] = &[
    Preset {
        name: "Tape Warmth",
        note: "A machine running comfortably, rounding the peaks and leaving the rest",
        medium: Medium::Tape,
        character: 0.35,
        mix: 1.0,
    },
    Preset {
        name: "Saturated Tape",
        note: "The same machine with the input up until the loud parts lean on it",
        medium: Medium::Tape,
        character: 0.8,
        mix: 1.0,
    },
    Preset {
        name: "Valve Push",
        note: "A single-ended stage worked hard enough to thicken and to sag after a hit",
        medium: Medium::Tube,
        character: 0.55,
        mix: 1.0,
    },
    Preset {
        name: "Transistor Edge",
        note: "A push-pull stage clipping both halves alike, blended under the dry",
        medium: Medium::Solid,
        character: 0.7,
        mix: 0.5,
    },
    Preset {
        name: "Companded",
        note: "The squeeze and swell of a bucket brigade's compander, without the delay",
        medium: Medium::Bbd,
        character: 0.6,
        mix: 1.0,
    },
    Preset {
        name: "Early Sampler",
        note: "Few bits at a low rate, the grain of a converter built to a price",
        medium: Medium::Dig,
        character: 0.7,
        mix: 1.0,
    },
];
