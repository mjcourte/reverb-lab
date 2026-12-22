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
    /// Each interval as (semitones, level, pan).
    pub intervals: [(f32, f32, f32); MAX_INTERVALS],
    /// Every voice's waveform. Each preset here is a chord of sines, as the Voicing was
    /// before it had a shape, so each still plays as it did.
    pub shape: f32,
    /// The rooms the voices are heard through.
    pub decay: f32,
    pub damping: f32,
    pub mix: f32,
}

impl Preset {
    /// Write this out over the controls. Out Gain is left alone, and on a send so is Mix,
    /// as on the reverbs. Input is left alone too: it says whether the source is stereo,
    /// which the player knows and a preset cannot.
    pub fn apply(&self, p: &VoicingParams, setter: &ParamSetter) {
        let set = |param: &FloatParam, v: f32| {
            setter.begin_set_parameter(param);
            setter.set_parameter(param, v);
            setter.end_set_parameter(param);
        };
        for (row, &(semitones, level, pan)) in p.intervals().into_iter().zip(&self.intervals) {
            set(&row.semitones, semitones);
            set(&row.level, level);
            set(&row.pan, pan);
        }
        set(&p.shape, self.shape);
        set(&p.decay, self.decay);
        set(&p.damping, self.damping);
        if !p.output_mode.is_send() {
            set(&p.mix, self.mix);
        }
    }

    /// Whether the controls still stand where this put them.
    pub fn still_applies(&self, p: &VoicingParams) -> bool {
        let same = |a: f32, b: f32| (a - b).abs() <= 1e-3 * b.abs().max(1.0);
        p.intervals()
            .into_iter()
            .zip(&self.intervals)
            .all(|(row, &(semitones, level, pan))| {
                same(row.semitones.value(), semitones)
                    && same(row.level.value(), level)
                    && same(row.pan.value(), pan)
            })
            && same(p.shape.value(), self.shape)
            && same(p.decay.value(), self.decay)
            && same(p.damping.value(), self.damping)
            && (p.output_mode.is_send() || same(p.mix.value(), self.mix))
    }
}

/// A row that is off, at the pitch the panel opens it at, so loading a preset that does
/// not use a row leaves it somewhere worth raising.
const OFF: [(f32, f32, f32); MAX_INTERVALS] = [
    (12.0, 0.0, 0.0),
    (19.0, 0.0, 0.0),
    (0.0, 0.0, 0.0),
    (-12.0, 0.0, 0.0),
];

pub const PRESETS: &[Preset] = &[
    Preset {
        name: "Octave Up",
        note: "Every partial an octave higher at half its level. Ahead of a reverb this is \
               the brightness a shimmer adds, without the shimmer's loop",
        intervals: [(12.0, 0.5, 0.0), OFF[1], OFF[2], OFF[3]],
        shape: 0.0,
        decay: 3.0,
        damping: 8_000.0,
        mix: 0.35,
    },
    Preset {
        name: "Fifth and Octave",
        note: "An open fifth over each partial and the octave over that, as a pipe organ's \
               mixture stacks them, the two a little apart",
        intervals: [(7.0, 0.35, -0.4), (12.0, 0.35, 0.4), OFF[2], OFF[3]],
        shape: 0.0,
        decay: 4.0,
        damping: 7_000.0,
        mix: 0.35,
    },
    Preset {
        name: "Sub",
        note: "An octave down. The bottom two octaves read worst, so this follows the \
               middle of a sound more faithfully than its bass",
        intervals: [OFF[0], OFF[1], OFF[2], (-12.0, 0.6, 0.0)],
        shape: 0.0,
        decay: 2.5,
        damping: 5_000.0,
        mix: 0.35,
    },
    Preset {
        name: "Major",
        note: "A major third, a fifth and an octave over every partial, spread across the \
               image. On a single note it is a chord; on a chord it is a cluster, which is \
               worth hearing once",
        intervals: [(4.0, 0.3, -0.6), (7.0, 0.3, 0.6), (12.0, 0.3, 0.0), OFF[3]],
        shape: 0.0,
        decay: 3.0,
        damping: 9_000.0,
        mix: 0.35,
    },
    Preset {
        name: "Octaves Apart",
        note: "An octave up on the left and an octave down on the right, so a centred note \
               spreads into a wide one, and in Stereo each pair leans from where its note was",
        intervals: [(12.0, 0.4, -1.0), OFF[1], OFF[2], (-12.0, 0.4, 1.0)],
        shape: 0.0,
        decay: 5.0,
        damping: 8_000.0,
        mix: 0.35,
    },
    Preset {
        name: "Voices Only",
        note: "The partials as sines at their own pitch and level, with the input gone, \
               through the shortest and brightest room: as near to what the detector \
               hears as the voices come, a tenth of a second after it hears it",
        intervals: [OFF[0], OFF[1], (0.0, 1.0, 0.0), OFF[3]],
        shape: 0.0,
        decay: 0.3,
        damping: 20_000.0,
        mix: 1.0,
    },
];
