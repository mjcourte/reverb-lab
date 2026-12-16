//! The named starting points this front end offers.
//!
//! Figures rather than a `dsp_core::Settings`: a front end that is a chain over components
//! has no engine for one to resolve against, which is issue #74 and why `docs/applications/
//! modulation.md` calls these re-cut rather than re-tagged. Every field is a control on the
//! panel, deliberately — a preset that set something the panel does not show would be a
//! patch nobody could get back to by hand.

use nice_plug::prelude::*;

use super::{ModulationParams, SweepSetting, FULL_TURN_DEGREES};
use crate::units::Medium;
use dsp_core::primitives::multitap::MAX_TAPS;

/// One voice's figures in a preset.
#[derive(Clone, Copy)]
pub struct Voice {
    pub level: f32,
    pub pan: f32,
    /// A share of `time_ms`, the same quantity the voice's own knob carries.
    pub depth: f32,
    pub phase: f32,
}

/// A voice a preset does not use.
///
/// Silent, but not at zero depth: turning it up should give a voice rather than a voice
/// that has to be dialled in from nothing.
const OFF: Voice = Voice {
    level: 0.0,
    pan: 0.0,
    depth: 0.1,
    phase: 0.0,
};

/// A named starting point for this front end.
///
/// Its own type, holding figures rather than a `dsp_core::Settings`: see the module header
/// for why a front end that is a chain over components has nothing for one to resolve
/// against. Every field is a control on the panel, deliberately — a preset that set
/// something the panel does not show would be a patch nobody could get back to by hand.
pub struct Preset {
    pub name: &'static str,
    pub note: &'static str,
    pub time_ms: f32,
    pub rate_hz: f32,
    pub feedback: f32,
    pub flavour: Medium,
    pub character: f32,
    pub shape: f32,
    pub skew: f32,
    pub bias: f32,
    pub jitter: f32,
    pub hp_hz: f32,
    pub lp_hz: f32,
    pub dry_level: f32,
    pub dry_pan: f32,
    pub voices: [Voice; MAX_TAPS],
}

impl Preset {
    /// The sweep this preset asks for, so what it does can be read without a host.
    pub fn sweep(&self) -> SweepSetting {
        let mut voices = [(0.0, 0.0, 0.0, 0.0); MAX_TAPS];
        for (slot, v) in voices.iter_mut().zip(self.voices.iter()) {
            *slot = (v.level, v.pan, v.depth, v.phase / FULL_TURN_DEGREES);
        }
        SweepSetting {
            centre_ms: self.time_ms,
            rate_hz: self.rate_hz,
            shape: self.shape,
            skew: self.skew,
            bias: self.bias,
            jitter: self.jitter,
            mapping: self.flavour.mapping(),
            spine: self.flavour.spine(self.character),
            voices,
        }
    }

    /// Write every control, through the host, as one gesture each.
    pub fn apply(&self, p: &ModulationParams, setter: &ParamSetter) {
        let set = |param: &FloatParam, v: f32| {
            setter.begin_set_parameter(param);
            setter.set_parameter(param, v);
            setter.end_set_parameter(param);
        };
        set(&p.sweep_time, self.time_ms);
        set(&p.sweep_rate, self.rate_hz);
        set(&p.sweep_feedback, self.feedback);
        set(&p.character, self.character);
        set(&p.sweep_shape, self.shape);
        set(&p.sweep_skew, self.skew);
        set(&p.sweep_bias, self.bias);
        set(&p.sweep_jitter, self.jitter);
        set(&p.wet_hp, self.hp_hz);
        set(&p.wet_lp, self.lp_hz);
        set(&p.dry_level, self.dry_level);
        set(&p.dry_pan, self.dry_pan);
        for ((level, pan, depth, phase), v) in p.voices().into_iter().zip(self.voices.iter()) {
            set(level, v.level);
            set(pan, v.pan);
            set(depth, v.depth);
            set(phase, v.phase);
        }

        setter.begin_set_parameter(&p.flavour);
        setter.set_parameter(&p.flavour, self.flavour);
        setter.end_set_parameter(&p.flavour);

        // Left on, the division would decide the rate and `rate_hz` above would reach
        // nothing — and `knob_switched` draws the division in that cell instead, so the
        // knob holding the figure is not even on the panel to disagree with.
        setter.begin_set_parameter(&p.sync);
        setter.set_parameter(&p.sync, false);
        setter.end_set_parameter(&p.sync);

        // Out Gain is left where it is. A preset is a sound, and one that reached the
        // output level would undo a level set for the track rather than for the patch.
        // Sync goes the other way because the rate is the patch and not the track.
    }
}

/// Every named starting point, in the order the list shows them.
///
/// Arranged from least movement to most rather than alphabetically, so the list reads as a
/// walk along the one axis these effects share: width first, then depth, then the comb.
pub const PRESETS: &[Preset] = &[
    Preset {
        name: "Split Ensemble",
        note: "One voice hard left, the dry hard right. Slow, lopsided, flat on top.",
        time_ms: 6.5,
        rate_hz: 0.6,
        feedback: 0.0,
        flavour: Medium::Bbd,
        character: 0.35,
        shape: 0.45,
        skew: 0.35,
        bias: 0.0,
        jitter: 0.0,
        hp_hz: 20.0,
        lp_hz: 9_000.0,
        dry_level: 1.0,
        dry_pan: 1.0,
        voices: [
            Voice {
                // Half, to sit level with the dry. A voice is one read summed from *both*
                // input channels and then placed by hand (tap spread is 1 here), so from a
                // mono source a hard-panned voice arrives at twice the level the dry
                // arrives at through the same pan law. Every other preset spreads its
                // voices against a centred dry and the doubling is not audible as a
                // balance; this one puts voice and dry in opposite corners, where it is.
                level: 0.5,
                pan: -1.0,
                depth: 0.33,
                phase: 0.0,
            },
            OFF,
            OFF,
            OFF,
        ],
    },
    Preset {
        name: "Chorus",
        note: "The plain one. Two voices half a cycle apart, shallow and slow.",
        time_ms: 14.0,
        rate_hz: 0.8,
        feedback: 0.0,
        flavour: Medium::Dig,
        character: 0.0,
        shape: 0.0,
        skew: 0.0,
        bias: 0.0,
        jitter: 0.0,
        hp_hz: 20.0,
        lp_hz: 20_000.0,
        dry_level: 1.0,
        dry_pan: 0.0,
        voices: [
            Voice {
                level: 0.7,
                pan: -1.0,
                depth: 0.11,
                phase: 0.0,
            },
            Voice {
                level: 0.7,
                pan: 1.0,
                depth: 0.11,
                phase: 180.0,
            },
            OFF,
            OFF,
        ],
    },
    // The SDD-320's four push-buttons. They differ in exactly two numbers — how far the
    // sweep goes and how fast — so they are written out as four rather than built by a
    // constructor only because every other preset here is a table entry, and a table with
    // one generated row in it reads as though that row were the odd one. The pair of
    // voices in opposition is what makes any of them a Dimension rather than a chorus:
    // width comes from the sides disagreeing about *when*, and no voice is shifted alone.
    Preset {
        name: "Dimension 1",
        note: "The subtlest of the four: a slow half-turn sweep, barely a chorus.",
        time_ms: 12.0,
        rate_hz: 0.35,
        feedback: 0.0,
        flavour: Medium::Bbd,
        character: 0.25,
        shape: 0.0,
        skew: 0.0,
        bias: 0.0,
        jitter: 0.0,
        hp_hz: 20.0,
        lp_hz: 20_000.0,
        dry_level: 1.0,
        dry_pan: 0.0,
        voices: [
            Voice {
                level: 0.6,
                pan: -1.0,
                depth: 0.029,
                phase: 0.0,
            },
            Voice {
                level: 0.6,
                pan: 1.0,
                depth: 0.029,
                phase: 180.0,
            },
            OFF,
            OFF,
        ],
    },
    Preset {
        name: "Dimension 2",
        note: "Wider, still slow enough that nothing wobbles.",
        time_ms: 12.0,
        rate_hz: 0.55,
        feedback: 0.0,
        flavour: Medium::Bbd,
        character: 0.25,
        shape: 0.0,
        skew: 0.0,
        bias: 0.0,
        jitter: 0.0,
        hp_hz: 20.0,
        lp_hz: 20_000.0,
        dry_level: 1.0,
        dry_pan: 0.0,
        voices: [
            Voice {
                level: 0.6,
                pan: -1.0,
                depth: 0.054,
                phase: 0.0,
            },
            Voice {
                level: 0.6,
                pan: 1.0,
                depth: 0.054,
                phase: 180.0,
            },
            OFF,
            OFF,
        ],
    },
    Preset {
        name: "Dimension 3",
        note: "The one most records used: obvious width, no audible pitch.",
        time_ms: 12.0,
        rate_hz: 0.9,
        feedback: 0.0,
        flavour: Medium::Bbd,
        character: 0.25,
        shape: 0.0,
        skew: 0.0,
        bias: 0.0,
        jitter: 0.0,
        hp_hz: 20.0,
        lp_hz: 20_000.0,
        dry_level: 1.0,
        dry_pan: 0.0,
        voices: [
            Voice {
                level: 0.6,
                pan: -1.0,
                depth: 0.083,
                phase: 0.0,
            },
            Voice {
                level: 0.6,
                pan: 1.0,
                depth: 0.083,
                phase: 180.0,
            },
            OFF,
            OFF,
        ],
    },
    Preset {
        name: "Dimension 4",
        note: "As far as the buttons go, where the sweep starts to be heard as movement.",
        time_ms: 12.0,
        rate_hz: 1.4,
        feedback: 0.0,
        flavour: Medium::Bbd,
        character: 0.25,
        shape: 0.0,
        skew: 0.0,
        bias: 0.0,
        jitter: 0.0,
        hp_hz: 20.0,
        lp_hz: 20_000.0,
        dry_level: 1.0,
        dry_pan: 0.0,
        voices: [
            Voice {
                level: 0.6,
                pan: -1.0,
                depth: 0.125,
                phase: 0.0,
            },
            Voice {
                level: 0.6,
                pan: 1.0,
                depth: 0.125,
                phase: 180.0,
            },
            OFF,
            OFF,
        ],
    },
    Preset {
        name: "Ensemble",
        note: "A bucket brigade swept in clock space: thick, dark, and leaning long.",
        time_ms: 8.0,
        rate_hz: 0.6,
        feedback: 0.0,
        flavour: Medium::Bbd,
        character: 0.5,
        shape: -0.6,
        skew: 0.0,
        bias: 0.0,
        jitter: 0.0,
        hp_hz: 80.0,
        lp_hz: 8_000.0,
        dry_level: 0.9,
        dry_pan: 0.0,
        voices: [
            Voice {
                level: 0.7,
                pan: -1.0,
                depth: 0.3,
                phase: 0.0,
            },
            Voice {
                level: 0.7,
                pan: 1.0,
                depth: 0.3,
                phase: 180.0,
            },
            OFF,
            OFF,
        ],
    },
    Preset {
        name: "Tri-Stereo",
        note: "Three voices a third of a cycle apart at falling depths, spread across the \
               field. Equal levels: what differs between them is how far each moves.",
        time_ms: 14.0,
        rate_hz: 0.35,
        feedback: 0.0,
        flavour: Medium::Bbd,
        character: 0.3,
        shape: 0.0,
        skew: 0.0,
        bias: 0.0,
        jitter: 0.0,
        hp_hz: 20.0,
        lp_hz: 20_000.0,
        dry_level: 0.85,
        dry_pan: 0.0,
        voices: [
            Voice {
                level: 0.6,
                pan: -1.0,
                depth: 0.25,
                phase: 0.0,
            },
            Voice {
                level: 0.6,
                pan: 0.0,
                depth: 0.16,
                phase: 120.0,
            },
            Voice {
                level: 0.6,
                pan: 1.0,
                depth: 0.08,
                phase: 240.0,
            },
            OFF,
        ],
    },
    Preset {
        name: "Symphonic",
        note: "Four voices, slow and wide, with enough jitter that they never quite line \
               up. More a wash than a wobble.",
        time_ms: 22.0,
        rate_hz: 0.22,
        feedback: 0.0,
        flavour: Medium::Tape,
        character: 0.25,
        shape: 0.0,
        skew: 0.0,
        bias: 0.0,
        jitter: 0.15,
        hp_hz: 20.0,
        lp_hz: 9_000.0,
        dry_level: 0.8,
        dry_pan: 0.0,
        voices: [
            Voice {
                level: 0.5,
                pan: -1.0,
                depth: 0.18,
                phase: 0.0,
            },
            Voice {
                level: 0.5,
                pan: -0.4,
                depth: 0.14,
                phase: 90.0,
            },
            Voice {
                level: 0.5,
                pan: 0.4,
                depth: 0.1,
                phase: 180.0,
            },
            Voice {
                level: 0.5,
                pan: 1.0,
                depth: 0.06,
                phase: 270.0,
            },
        ],
    },
    Preset {
        name: "Vibrato",
        note: "The dry turned off, so there is nothing left for the voice to beat \
               against: pitch on its own.",
        time_ms: 6.0,
        rate_hz: 5.0,
        feedback: 0.0,
        flavour: Medium::Clean,
        character: 0.0,
        shape: 0.0,
        skew: 0.0,
        bias: 0.0,
        jitter: 0.0,
        hp_hz: 20.0,
        lp_hz: 20_000.0,
        dry_level: 0.0,
        dry_pan: 0.0,
        voices: [
            Voice {
                level: 1.0,
                pan: 0.0,
                depth: 0.3,
                phase: 0.0,
            },
            OFF,
            OFF,
            OFF,
        ],
    },
    Preset {
        name: "Flange",
        note: "A sweep short enough that the comb is the sound, fed back so the peaks \
               ring. One voice in the middle, against a dry of equal weight.",
        time_ms: 2.5,
        rate_hz: 0.3,
        feedback: 0.65,
        flavour: Medium::Clean,
        character: 0.0,
        shape: -0.6,
        skew: 0.0,
        bias: 0.0,
        jitter: 0.0,
        hp_hz: 20.0,
        lp_hz: 20_000.0,
        dry_level: 1.0,
        dry_pan: 0.0,
        voices: [
            Voice {
                level: 1.0,
                pan: 0.0,
                depth: 0.6,
                phase: 0.0,
            },
            OFF,
            OFF,
            OFF,
        ],
    },
    Preset {
        name: "Jet Flange",
        note: "Feedback near the limit and a sweep that nearly closes the gap. Skewed, so \
               the climb is slower than the fall.",
        time_ms: 1.2,
        rate_hz: 0.12,
        feedback: 0.92,
        flavour: Medium::Clean,
        character: 0.0,
        shape: -1.0,
        skew: 0.45,
        bias: 0.0,
        jitter: 0.0,
        hp_hz: 120.0,
        lp_hz: 20_000.0,
        dry_level: 1.0,
        dry_pan: 0.0,
        voices: [
            Voice {
                level: 1.0,
                pan: 0.0,
                depth: 0.85,
                phase: 0.0,
            },
            OFF,
            OFF,
            OFF,
        ],
    },
];

impl Preset {
    /// Whether every control this preset sets still reads what it set.
    ///
    /// This is what clears the name out of the picker: a preset is a starting point, and
    /// once a knob has moved the patch is no longer the preset, so showing its name would
    /// claim something untrue about what is loaded.
    ///
    /// The comparison is against the preset's own declared values rather than a snapshot
    /// taken when it was applied, because a parameter set through the host does not
    /// necessarily read back inside the same frame — a snapshot would capture the values
    /// that were on their way out and clear the name immediately.
    ///
    /// The tolerance covers the round trip through normalisation and nothing else. A
    /// parameter's own smallest useful step is orders of magnitude larger, so no edit a
    /// user can make lands inside it.
    pub fn still_applies(&self, p: &ModulationParams) -> bool {
        fn same(a: f32, b: f32) -> bool {
            (a - b).abs() <= 1e-3 * b.abs().max(1.0)
        }

        // A synced patch is not this preset however the Rate knob reads: the figure in
        // the table is out of the path, and the control holding it is off the panel.
        if p.sync.value() || p.flavour.value() != self.flavour {
            return false;
        }
        let scalars = [
            (p.sweep_time.value(), self.time_ms),
            (p.sweep_rate.value(), self.rate_hz),
            (p.sweep_feedback.value(), self.feedback),
            (p.character.value(), self.character),
            (p.sweep_shape.value(), self.shape),
            (p.sweep_skew.value(), self.skew),
            (p.sweep_bias.value(), self.bias),
            (p.sweep_jitter.value(), self.jitter),
            (p.wet_hp.value(), self.hp_hz),
            (p.wet_lp.value(), self.lp_hz),
            (p.dry_level.value(), self.dry_level),
            (p.dry_pan.value(), self.dry_pan),
        ];
        if !scalars.iter().all(|&(now, want)| same(now, want)) {
            return false;
        }

        p.voices()
            .iter()
            .zip(self.voices.iter())
            .all(|((level, pan, depth, phase), want)| {
                same(level.value(), want.level)
                    && same(pan.value(), want.pan)
                    && same(depth.value(), want.depth)
                    && same(phase.value(), want.phase)
            })
    }
}
