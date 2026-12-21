//! The named settings: one chord each, over whatever the input is already playing.
//!
//! Figures rather than a `dsp_core::Settings`: a chain over components has no engine for
//! one to resolve against, and every field here is a control on the panel
//! (`../README.md`).

use super::VoicingParams;
use dsp_core::MAX_INTERVALS;
use nice_plug::prelude::*;

pub struct Preset {
    pub name: &'static str,
    pub note: &'static str,
    /// Each interval as (semitones, level).
    pub intervals: [(f32, f32); MAX_INTERVALS],
    pub source: f32,
}

impl Preset {
    /// Write this out over the controls. Out Gain is left alone: it is where the player
    /// set their level and no preset here is about loudness.
    pub fn apply(&self, p: &VoicingParams, setter: &ParamSetter) {
        let set = |param: &FloatParam, v: f32| {
            setter.begin_set_parameter(param);
            setter.set_parameter(param, v);
            setter.end_set_parameter(param);
        };
        for (row, &(semitones, level)) in p.intervals().into_iter().zip(&self.intervals) {
            set(&row.semitones, semitones);
            set(&row.level, level);
        }
        set(&p.source, self.source);
    }

    /// Whether the controls still stand where this put them.
    pub fn still_applies(&self, p: &VoicingParams) -> bool {
        let same = |a: f32, b: f32| (a - b).abs() <= 1e-3 * b.abs().max(1.0);
        p.intervals()
            .into_iter()
            .zip(&self.intervals)
            .all(|(row, &(semitones, level))| {
                same(row.semitones.value(), semitones) && same(row.level.value(), level)
            })
            && same(p.source.value(), self.source)
    }
}

/// A row that is off, at the pitch the panel opens it at, so loading a preset that does
/// not use a row leaves it somewhere worth raising.
const OFF: [(f32, f32); MAX_INTERVALS] = [(12.0, 0.0), (19.0, 0.0), (0.0, 0.0), (-12.0, 0.0)];

pub const PRESETS: &[Preset] = &[
    Preset {
        name: "Octave Up",
        note: "Every partial an octave higher at half its level. Ahead of a reverb this is \
               the brightness a shimmer adds, without the shimmer's loop",
        intervals: [(12.0, 0.5), OFF[1], OFF[2], OFF[3]],
        source: 1.0,
    },
    Preset {
        name: "Fifth and Octave",
        note: "An open fifth over each partial and the octave over that, as a pipe organ's \
               mixture stacks them",
        intervals: [(7.0, 0.35), (12.0, 0.35), OFF[2], OFF[3]],
        source: 1.0,
    },
    Preset {
        name: "Sub",
        note: "An octave down. The bottom two octaves read worst, so this follows the \
               middle of a sound more faithfully than its bass",
        intervals: [OFF[0], OFF[1], OFF[2], (-12.0, 0.6)],
        source: 1.0,
    },
    Preset {
        name: "Major",
        note: "A major third, a fifth and an octave over every partial. On a single note \
               it is a chord; on a chord it is a cluster, which is worth hearing once",
        intervals: [(4.0, 0.3), (7.0, 0.3), (12.0, 0.3), OFF[3]],
        source: 1.0,
    },
    Preset {
        name: "Voices Only",
        note: "The partials as sines at their own pitch and level, with the input gone. \
               What the detector hears, and a tenth of a second after it hears it",
        intervals: [OFF[0], OFF[1], (0.0, 1.0), OFF[3]],
        source: 0.0,
    },
];
