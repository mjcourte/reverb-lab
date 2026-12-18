//! The named starting points this front end offers.
//!
//! Figures rather than a `dsp_core::Settings`: a chain over components has no engine for
//! one to resolve against, and every field here is a control on the panel (`../README.md`).
//!
//! Out Gain is the one control a preset never writes. A preset is a sound, and one that
//! reached the output level would undo a level set for the track rather than for the patch.
//!
//! Sync is the other side of that argument and lands the other way. The rate is the patch,
//! not the track, so a preset stating one in hertz turns Sync off to put that figure back
//! in the path and its knob back on the panel.

use nice_plug::prelude::*;

use super::params::Medium;
use super::{CycleSetting, TremoloParams};
use crate::units::HALF_TURN_DEGREES;
use dsp_core::effects::tremolo::DEFAULT_CROSSOVER_HZ;
use dsp_core::TremoloSetting;

/// A named starting point for this front end.
pub struct Preset {
    pub name: &'static str,
    pub note: &'static str,
    pub rate_hz: f32,
    pub depth: f32,
    /// Degrees, the unit the control reads in. Half a turn is an auto-pan.
    pub stereo: f32,
    /// Degrees. Half a turn is a harmonic tremolo.
    pub bands: f32,
    pub crossover_hz: f32,
    pub shape: f32,
    pub skew: f32,
    pub bias: f32,
    pub jitter: f32,
    pub medium: Medium,
    pub character: f32,
    pub mix: f32,
}

impl Preset {
    /// The cycle this preset asks for, so what it does can be read without a host.
    pub fn cycle(&self) -> CycleSetting {
        CycleSetting {
            trem: TremoloSetting {
                rate_hz: self.rate_hz,
                depth: self.depth,
                shape: self.shape,
                skew: self.skew,
                bias: self.bias,
                jitter: self.jitter,
                stereo_turns: self.stereo / (2.0 * HALF_TURN_DEGREES),
                band_turns: self.bands / (2.0 * HALF_TURN_DEGREES),
                crossover_hz: self.crossover_hz,
            },
            spine: self.medium.spine(self.character),
        }
    }

    /// Write every control, through the host, as one gesture each.
    pub fn apply(&self, p: &TremoloParams, setter: &ParamSetter) {
        let set = |param: &FloatParam, v: f32| {
            setter.begin_set_parameter(param);
            setter.set_parameter(param, v);
            setter.end_set_parameter(param);
        };
        set(&p.tremolo.rate, self.rate_hz);
        set(&p.tremolo.depth, self.depth);
        set(&p.tremolo.stereo_phase, self.stereo);
        set(&p.tremolo.band_phase, self.bands);
        set(&p.tremolo.crossover, self.crossover_hz);
        set(&p.tremolo.shape, self.shape);
        set(&p.tremolo.skew, self.skew);
        set(&p.tremolo.bias, self.bias);
        set(&p.tremolo.jitter, self.jitter);
        set(&p.character, self.character);
        set(&p.mix, self.mix);

        setter.begin_set_parameter(&p.medium);
        setter.set_parameter(&p.medium, self.medium);
        setter.end_set_parameter(&p.medium);

        // Left on, the division would decide the rate and `rate_hz` above would reach
        // nothing, and `knob_switched` draws the division in that cell instead, so the
        // knob holding the figure is not even on the panel to disagree with.
        setter.begin_set_parameter(&p.tremolo.sync);
        setter.set_parameter(&p.tremolo.sync, false);
        setter.end_set_parameter(&p.tremolo.sync);
    }

    /// Whether the patch is still this preset, control for control.
    pub fn still_applies(&self, p: &TremoloParams) -> bool {
        fn same(a: f32, b: f32) -> bool {
            (a - b).abs() <= 1e-3 * b.abs().max(1.0)
        }

        // A synced patch is not this preset however the Rate knob reads: the figure in
        // the table is out of the path, and the control holding it is off the panel.
        if p.tremolo.sync.value() || p.medium.value() != self.medium {
            return false;
        }
        [
            (p.tremolo.rate.value(), self.rate_hz),
            (p.tremolo.depth.value(), self.depth),
            (p.tremolo.stereo_phase.value(), self.stereo),
            (p.tremolo.band_phase.value(), self.bands),
            (p.tremolo.crossover.value(), self.crossover_hz),
            (p.tremolo.shape.value(), self.shape),
            (p.tremolo.skew.value(), self.skew),
            (p.tremolo.bias.value(), self.bias),
            (p.tremolo.jitter.value(), self.jitter),
            (p.character.value(), self.character),
            (p.mix.value(), self.mix),
        ]
        .iter()
        .all(|&(now, want)| same(now, want))
    }
}

/// Every named starting point, in the order the list shows them.
///
/// Arranged from least movement to most rather than alphabetically, so the list reads as a
/// walk along the one axis these sounds share: a swell, then a pulse, then a chop.
///
/// The notes say what the setting *is*, never what it measures. A measured figure in a
/// note is a figure with nothing regenerating it, and `--bin trem` is where those live.
pub const PRESETS: &[Preset] = &[
    Preset {
        name: "Opto Swell",
        note: "A lamp and a cell: the gain dips sharply and takes its time coming back.",
        rate_hz: 4.2,
        depth: 0.55,
        stereo: 0.0,
        bands: 0.0,
        crossover_hz: DEFAULT_CROSSOVER_HZ,
        shape: 0.0,
        // Negative falls quickly and recovers slowly, which is the asymmetry an optical
        // cell has: the lamp dies faster than the cell forgets it.
        skew: -0.45,
        bias: 0.0,
        jitter: 0.0,
        medium: Medium::Clean,
        character: 0.0,
        mix: 1.0,
    },
    Preset {
        name: "Slow Breathe",
        note: "Mostly open, dipping once a few seconds. Bias is what keeps it open.",
        rate_hz: 0.35,
        depth: 0.7,
        stereo: 0.0,
        bands: 0.0,
        crossover_hz: DEFAULT_CROSSOVER_HZ,
        shape: 0.0,
        skew: 0.0,
        bias: 0.55,
        jitter: 0.0,
        medium: Medium::Clean,
        character: 0.0,
        mix: 1.0,
    },
    Preset {
        name: "Blackface Bias",
        note: "An amplifier wobbling its own bias, so the loud half of the cycle is the \
               dirty half.",
        rate_hz: 5.5,
        depth: 0.5,
        stereo: 0.0,
        bands: 0.0,
        crossover_hz: DEFAULT_CROSSOVER_HZ,
        // Toward the triangle, which is what a phase-shift oscillator driving a grid
        // looks like once the stage has rounded it.
        shape: -0.35,
        skew: -0.2,
        bias: 0.0,
        jitter: 0.0,
        medium: Medium::Tube,
        character: 0.5,
        mix: 1.0,
    },
    Preset {
        name: "Tape Flutter",
        note: "Shallow and unsteady: a transport that never quite holds its speed.",
        rate_hz: 6.5,
        depth: 0.3,
        stereo: 0.0,
        bands: 0.0,
        crossover_hz: DEFAULT_CROSSOVER_HZ,
        shape: 0.0,
        skew: 0.0,
        bias: 0.0,
        jitter: 0.5,
        medium: Medium::Tape,
        character: 0.4,
        mix: 1.0,
    },
    Preset {
        name: "Auto Pan",
        note: "The two sides in opposition, which is the same control reaching a \
               different effect.",
        rate_hz: 1.2,
        depth: 0.85,
        stereo: HALF_TURN_DEGREES,
        bands: 0.0,
        crossover_hz: DEFAULT_CROSSOVER_HZ,
        shape: 0.0,
        skew: 0.0,
        bias: 0.0,
        jitter: 0.0,
        medium: Medium::Clean,
        character: 0.0,
        mix: 1.0,
    },
    Preset {
        name: "Ramp Down",
        note: "A sawtooth, near enough: a triangle skewed until one side is most of the \
               cycle.",
        rate_hz: 4.0,
        depth: 0.9,
        stereo: 0.0,
        bands: 0.0,
        crossover_hz: DEFAULT_CROSSOVER_HZ,
        shape: -1.0,
        skew: -0.85,
        bias: 0.0,
        jitter: 0.0,
        medium: Medium::Bbd,
        character: 0.35,
        mix: 1.0,
    },
    Preset {
        name: "Brownface Harmonic",
        note: "The bands in opposition: the tone sweeps and the level stays where it is.",
        rate_hz: 5.0,
        depth: 1.0,
        stereo: 0.0,
        bands: HALF_TURN_DEGREES,
        // Low enough that the bass is genuinely one band and not a corner of the other.
        crossover_hz: 700.0,
        shape: 0.0,
        skew: 0.0,
        bias: 0.0,
        jitter: 0.0,
        medium: Medium::Tube,
        character: 0.3,
        mix: 1.0,
    },
    Preset {
        name: "Harmonic Chop",
        note: "Square and deep, with the edges finite rather than instant.",
        rate_hz: 7.0,
        depth: 1.0,
        stereo: 0.0,
        bands: 0.0,
        crossover_hz: DEFAULT_CROSSOVER_HZ,
        shape: 1.0,
        skew: 0.0,
        bias: 0.0,
        jitter: 0.0,
        medium: Medium::Clean,
        character: 0.0,
        mix: 1.0,
    },
    Preset {
        name: "Bit Pulse",
        note: "A chop through a cheap converter, blended back so the dry keeps its edge.",
        rate_hz: 9.0,
        depth: 1.0,
        // A quarter turn, so the two sides chop out of step rather than together.
        stereo: 90.0,
        bands: 0.0,
        crossover_hz: DEFAULT_CROSSOVER_HZ,
        shape: 0.8,
        skew: 0.0,
        bias: -0.3,
        jitter: 0.0,
        medium: Medium::Dig,
        character: 0.75,
        // The one preset that is not fully wet, and the reason it can be: with the
        // converter in the path the blend is no longer a depth change. See
        // `the_amplifier_is_what_makes_mix_a_control_of_its_own`.
        mix: 0.75,
    },
];
