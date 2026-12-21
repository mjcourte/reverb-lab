//! The named settings: a space each, how much longer what rings in it rings, and what is
//! fed back from it.
//!
//! Figures rather than a `dsp_core::Settings`: a chain over components has no engine for
//! one to resolve against, and every field here is a control on the panel
//! (`../README.md`). One of them is the same space with nothing lengthened, so the effect
//! can be heard against its absence by switching presets.

use super::params::FeedInterval;
use super::CascadeParams;
use nice_plug::prelude::*;

pub struct Preset {
    pub name: &'static str,
    pub note: &'static str,
    pub decay: f32,
    pub size: f32,
    pub damping: f32,
    pub length: f32,
    pub feedback: f32,
    pub interval: FeedInterval,
    pub mix: f32,
}

impl Preset {
    /// Write this out over the controls. Out Gain is left alone, and on a send so is Mix:
    /// `../README.md`.
    pub fn apply(&self, p: &CascadeParams, setter: &ParamSetter) {
        let set = |param: &FloatParam, v: f32| {
            setter.begin_set_parameter(param);
            setter.set_parameter(param, v);
            setter.end_set_parameter(param);
        };
        set(&p.decay, self.decay);
        set(&p.size, self.size);
        set(&p.damping, self.damping);
        set(&p.length, self.length);
        set(&p.feedback, self.feedback);
        setter.begin_set_parameter(&p.interval);
        setter.set_parameter(&p.interval, self.interval);
        setter.end_set_parameter(&p.interval);
        if !p.output_mode.is_send() {
            set(&p.mix, self.mix);
        }
    }

    /// Whether the controls still stand where this put them.
    pub fn still_applies(&self, p: &CascadeParams) -> bool {
        let same = |a: f32, b: f32| (a - b).abs() <= 1e-3 * b.abs().max(1.0);
        same(p.decay.value(), self.decay)
            && same(p.size.value(), self.size)
            && same(p.damping.value(), self.damping)
            && same(p.length.value(), self.length)
            && same(p.feedback.value(), self.feedback)
            && p.interval.value() == self.interval
            && (p.output_mode.is_send() || same(p.mix.value(), self.mix))
    }
}

pub const PRESETS: &[Preset] = &[
    Preset {
        name: "Hall, Lengthened",
        note: "A three second hall whose notes ring three times as long as its wash. The \
               figure the network was measured at",
        decay: 3.0,
        size: 1.0,
        damping: 8_000.0,
        length: 3.0,
        feedback: 0.0,
        interval: FeedInterval::OctaveUp,
        mix: 0.35,
    },
    Preset {
        name: "Hall, Plain",
        note: "The same hall with nothing lengthened, to switch to and back: what the \
               Length dial adds is the difference",
        decay: 3.0,
        size: 1.0,
        damping: 8_000.0,
        length: 1.0,
        feedback: 0.0,
        interval: FeedInterval::OctaveUp,
        mix: 0.35,
    },
    Preset {
        name: "Short Room, Long Notes",
        note: "A room under a second, and its notes held eight times longer, so a chord \
               outlasts the space it was played in",
        decay: 0.8,
        size: 0.6,
        damping: 10_000.0,
        length: 8.0,
        feedback: 0.0,
        interval: FeedInterval::OctaveUp,
        mix: 0.3,
    },
    Preset {
        name: "Bloom",
        note: "A medium space at six times, where a held note grows out of the wash \
               rather than fading into it",
        decay: 2.0,
        size: 1.2,
        damping: 6_000.0,
        length: 6.0,
        feedback: 0.0,
        interval: FeedInterval::OctaveUp,
        mix: 0.4,
    },
    Preset {
        name: "Dark Drone",
        note: "A long, dark tail with its notes at four times. The bottom two octaves are \
               read least well, so the lowest notes lengthen least",
        decay: 8.0,
        size: 1.8,
        damping: 2_500.0,
        length: 4.0,
        feedback: 0.0,
        interval: FeedInterval::OctaveUp,
        mix: 0.5,
    },
    Preset {
        name: "Climbing Hall",
        note: "The lengthened hall with each note fed back an octave up at half its level, \
               so a chord gathers its octaves above it as it fades",
        decay: 3.0,
        size: 1.0,
        damping: 9_000.0,
        length: 3.0,
        feedback: 0.5,
        interval: FeedInterval::OctaveUp,
        mix: 0.35,
    },
    Preset {
        name: "Falling Fifths",
        note: "A long dark space where each note sinks a fifth at a time, every step \
               quieter than the last, until the bottom stops reading",
        decay: 6.0,
        size: 1.4,
        damping: 4_000.0,
        length: 4.0,
        feedback: 0.6,
        interval: FeedInterval::FifthDown,
        mix: 0.45,
    },
];
