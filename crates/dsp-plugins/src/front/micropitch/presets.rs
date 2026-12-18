//! The named settings, arranged by how far apart the two sides sit.
//!
//! Figures rather than a `dsp_core::Settings`: a chain over components has no engine for
//! one to resolve against, and every field here is a control on the panel (`../README.md`).
//!
//! The machines these borrow from are set in ratios where this is set in cents, and the
//! two scales are one statement: a ratio of `r` is `1200 * log2(r)` cents. So a hair
//! either side of unity is a few cents either side of nothing, and the figures below are
//! the familiar ratios written in the units this plugin offers.
//!
//! The first few are detune alone, where the sides share a distance and differ only in
//! which way they lean. The last is a doubler: far enough back that the two are heard as
//! separate takes, and detuned so they cannot phase against each other.

use super::{MicropitchParams, VoiceSetting, VOICES};
use dsp_core::PitchSetting;
use nice_plug::prelude::*;

pub struct Preset {
    pub name: &'static str,
    pub note: &'static str,
    /// Signed detune per voice, in cents. Positive raises.
    pub cents: [f32; VOICES],
    pub delay_ms: [f32; VOICES],
    pub level: [f32; VOICES],
    pub pan: [f32; VOICES],
    pub mix: f32,
    /// How far the detune wanders either side of where it was set, in cents, and how
    /// fast. A preset states this because a detune that sits still and one that breathes
    /// are different sounds, not one sound with the player's hand on it.
    pub drift_cents: f32,
    pub drift_hz: f32,
}

impl Preset {
    pub fn setting(&self) -> VoiceSetting {
        VoiceSetting {
            voices: PitchSetting {
                cents: self.cents,
                delay_ms: self.delay_ms,
                level: self.level,
                pan: self.pan,
                mod_depth: self.drift_cents,
                mod_rate_hz: self.drift_hz,
                // Shape and Skew are the player's hand on the wobble's waveform. A preset
                // says how far and how fast, which is what makes it a different sound; it
                // does not say what the curve between the two ends looks like.
                mod_shape: 0.0,
                mod_skew: 0.0,
                mod_bias: 0.0,
                mod_jitter: 0.0,
            },
            mix: self.mix,
        }
    }

    /// Write this out over the controls.
    ///
    /// Out Gain is left alone on purpose: it is where the player set their level and no
    /// preset here is about loudness.
    pub fn apply(&self, p: &MicropitchParams, setter: &ParamSetter) {
        let set = |param: &FloatParam, v: f32| {
            setter.begin_set_parameter(param);
            setter.set_parameter(param, v);
            setter.end_set_parameter(param);
        };
        set(&p.voices.mod_depth, self.drift_cents);
        set(&p.voices.mod_rate, self.drift_hz);
        set(&p.voices.cents_1, self.cents[0]);
        set(&p.voices.cents_2, self.cents[1]);
        set(&p.voices.delay_1, self.delay_ms[0]);
        set(&p.voices.delay_2, self.delay_ms[1]);
        set(&p.voices.level_1, self.level[0]);
        set(&p.voices.level_2, self.level[1]);
        set(&p.voices.pan_1, self.pan[0]);
        set(&p.voices.pan_2, self.pan[1]);
        if !p.output_mode.is_send() {
            set(&p.mix, self.mix);
        }
    }

    /// Whether the controls still stand where this put them, so a preset the player has
    /// since moved away from stops claiming to be the one in force.
    pub fn still_applies(&self, p: &MicropitchParams) -> bool {
        let same = |a: f32, b: f32| (a - b).abs() <= 1e-3 * b.abs().max(1.0);
        same(p.voices.cents_1.value(), self.cents[0])
            && same(p.voices.cents_2.value(), self.cents[1])
            && same(p.voices.delay_1.value(), self.delay_ms[0])
            && same(p.voices.delay_2.value(), self.delay_ms[1])
            && same(p.voices.level_1.value(), self.level[0])
            && same(p.voices.level_2.value(), self.level[1])
            && same(p.voices.pan_1.value(), self.pan[0])
            && same(p.voices.pan_2.value(), self.pan[1])
            && (p.output_mode.is_send() || same(p.mix.value(), self.mix))
    }
}

pub const PRESETS: &[Preset] = &[
    Preset {
        name: "Detune",
        note: "The plain widener: one side flat, one sharp, both in the same place",
        cents: [-9.0, 9.0],
        delay_ms: [0.0, 0.0],
        level: [1.0, 1.0],
        pan: [-1.0, 1.0],
        mix: 1.0,
        drift_cents: 0.0,
        drift_hz: 0.3,
    },
    Preset {
        name: "Single Voice",
        note: "One side detuned and the other left alone, so the part leans to one \
               shoulder instead of spreading both ways",
        cents: [0.0, -7.0],
        delay_ms: [0.0, 11.0],
        level: [0.0, 1.0],
        pan: [-1.0, 1.0],
        mix: 0.45,
        drift_cents: 0.0,
        drift_hz: 0.3,
    },
    Preset {
        name: "Mono Detune",
        note: "Both voices in the middle, which is a detune that is still there after \
               the sides are summed. For a mono part going to a mono output",
        cents: [-6.0, 6.0],
        delay_ms: [0.0, 7.0],
        level: [1.0, 1.0],
        pan: [0.0, 0.0],
        mix: 0.45,
        drift_cents: 0.0,
        drift_hz: 0.3,
    },
    Preset {
        name: "Thicken",
        note: "Barely apart at all, and close behind, so a thin part gains a body \
               without gaining a second voice",
        cents: [-3.47, 3.47],
        delay_ms: [4.0, 8.0],
        level: [1.0, 1.0],
        pan: [-1.0, 1.0],
        mix: 0.4,
        drift_cents: 0.0,
        drift_hz: 0.3,
    },
    Preset {
        name: "Lead Vocal",
        note: "Tight enough that the lead stays the lead, with one side pulled back far \
               enough to open the picture and no further",
        cents: [-5.0, 5.0],
        delay_ms: [0.0, 8.0],
        level: [1.0, 1.0],
        pan: [-1.0, 1.0],
        mix: 0.25,
        drift_cents: 0.0,
        drift_hz: 0.3,
    },
    Preset {
        name: "Dual Wide",
        note: "One side flat and one sharp at different distances, which is what pushes \
               them apart: the detune alone would still sit in the middle",
        cents: [-7.0, 7.0],
        delay_ms: [3.0, 10.0],
        level: [1.0, 1.0],
        pan: [-1.0, 1.0],
        mix: 0.5,
        drift_cents: 0.0,
        drift_hz: 0.3,
    },
    Preset {
        name: "Chorus Width",
        note: "Far enough out to wobble, and offset enough that the two sides never agree \
               on where the note started",
        cents: [-14.0, 14.0],
        delay_ms: [12.0, 18.0],
        level: [1.0, 1.0],
        pan: [-1.0, 1.0],
        mix: 0.7,
        drift_cents: 0.0,
        drift_hz: 0.3,
    },
    Preset {
        name: "Wide Guitar",
        note: "The sharp side sits on top of the dry and the flat side a hair behind it. \
               Both offsets are short enough that the ear takes the three as one wide \
               player rather than as a player and an echo, which is the whole trick: the \
               detune does the widening and the delay only keeps the two sides from \
               landing on the same transient",
        cents: [8.0, -8.0],
        delay_ms: [0.0, 20.0],
        level: [1.0, 1.0],
        pan: [-1.0, 1.0],
        mix: 0.5,
        // A cent either way, so the pair travels 7..9 and never sits on one comb. Slow
        // enough to read as two players breathing rather than as vibrato, which is what
        // the same depth at a few hertz would be.
        drift_cents: 1.0,
        drift_hz: 0.18,
    },
];
