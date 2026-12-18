//! The named tanks, arranged by how big they are.
//!
//! Figures rather than a `dsp_core::Settings`: a chain over components has no engine for
//! one to resolve against, and every field here is a control on the panel (`../README.md`).
//!
//! There are few of them and they are close together on purpose. A spring reverb is not a
//! versatile effect, the whole of it is one tank in one box, so a long list of presets
//! would be claiming a range the structure does not have.

use super::SpringParams;
use nice_plug::prelude::*;

pub struct Preset {
    pub name: &'static str,
    pub note: &'static str,
    pub size: f32,
    pub drive: f32,
    pub emphasis: f32,
    pub mix: f32,
}

impl Preset {
    /// Write this out over the controls. Out Gain is left alone: it is where the player
    /// set their level and no preset here is about loudness.
    pub fn apply(&self, p: &SpringParams, setter: &ParamSetter) {
        let set = |param: &FloatParam, v: f32| {
            setter.begin_set_parameter(param);
            setter.set_parameter(param, v);
            setter.end_set_parameter(param);
        };
        set(&p.size, self.size);
        set(&p.drive, self.drive);
        set(&p.emphasis, self.emphasis);
        if !p.output_mode.is_send() {
            set(&p.mix, self.mix);
        }
    }

    /// Whether the controls still stand where this put them.
    pub fn still_applies(&self, p: &SpringParams) -> bool {
        let same = |a: f32, b: f32| (a - b).abs() <= 1e-3 * b.abs().max(1.0);
        same(p.size.value(), self.size)
            && same(p.drive.value(), self.drive)
            && same(p.emphasis.value(), self.emphasis)
            && (p.output_mode.is_send() || same(p.mix.value(), self.mix))
    }
}

pub const PRESETS: &[Preset] = &[
    Preset {
        name: "Amp Tank",
        note: "The one in the back of a combo: a middling tank, run gently, sitting \
               behind the part rather than on it",
        size: 1.0,
        drive: 0.25,
        emphasis: 0.0,
        mix: 0.3,
    },
    Preset {
        name: "Short Tank",
        note: "The small box, where the springs are stiff and the splash is over quickly",
        size: 0.55,
        drive: 0.2,
        emphasis: 0.15,
        mix: 0.35,
    },
    Preset {
        name: "Surf",
        note: "Everything a tank will give: a long box, driven hard enough to clank, and \
               far enough forward that the splash is the sound",
        size: 1.6,
        drive: 0.75,
        emphasis: 0.45,
        mix: 0.6,
    },
    Preset {
        name: "Drip",
        note: "The emphasis well up, which lifts the top into the driver so transients \
               crack before the tank has them",
        size: 1.2,
        drive: 0.55,
        emphasis: 0.9,
        mix: 0.45,
    },
    Preset {
        name: "Long Tank",
        note: "The biggest box here, kept clean and low, for a wash that arrives late \
               and takes its time",
        size: 2.0,
        drive: 0.1,
        emphasis: 0.0,
        mix: 0.25,
    },
];
