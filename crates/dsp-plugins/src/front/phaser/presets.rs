//! The named starting points this front end offers.
//!
//! Figures rather than a `dsp_core::Settings`: a chain over components has no engine for
//! one to resolve against, and every field here is a control on the panel (`../README.md`).
//!
//! The names are of the machines these settle near, not claims to be them. A four-stage
//! cascade with no feedback is the shape a Phase 90 has; what a particular unit did with
//! its op-amps is not in here and is not claimed to be.

use nice_plug::prelude::*;

use super::{NotchSetting, PhaserParams};
use crate::units::HALF_TURN_DEGREES;
use dsp_core::LfoShape;

/// The three named places on the shape axis, so a table below reads as shapes.
///
/// Taken from the component rather than written as -1, 0 and 1: the axis is the LFO's to
/// define, and a preset that hard-coded a landmark would be a second opinion about where
/// one is.
const TRIANGLE: f32 = LfoShape::Triangle.position();
const SINE: f32 = LfoShape::Sine.position();
const SQUARE: f32 = LfoShape::Square.position();

/// A named starting point for this front end.
///
/// Its own type holding figures, for the reason the module header gives. Out Gain is
/// absent on purpose: a preset is a sound, and one that reached the output level would
/// undo a level set for the track rather than for the patch. Sync is absent for the
/// opposite reason and is still written: the rate is the patch, so a preset stating one
/// in hertz turns Sync off rather than leaving its own figure out of the path.
pub struct Preset {
    pub name: &'static str,
    pub note: &'static str,
    pub notches: i32,
    pub rate_hz: f32,
    /// Position on the shape axis: `-1` triangle, `0` sine, `+1` square.
    pub shape: f32,
    pub skew: f32,
    pub bias: f32,
    pub jitter: f32,
    pub centre_hz: f32,
    pub span_octaves: f32,
    pub feedback: f32,
    pub depth: f32,
    pub stereo_degrees: f32,
}

impl Preset {
    /// The sweep this preset asks for, so what it does can be read without a host.
    pub fn sweep(&self) -> NotchSetting {
        NotchSetting {
            notches: self.notches.max(0) as usize,
            rate_hz: self.rate_hz,
            shape: self.shape,
            skew: self.skew,
            bias: self.bias,
            jitter: self.jitter,
            centre_hz: self.centre_hz,
            span_octaves: self.span_octaves,
            feedback: self.feedback,
            depth: self.depth,
            stereo_turns: self.stereo_degrees / (2.0 * HALF_TURN_DEGREES),
        }
    }

    /// Write every control, through the host, as one gesture each.
    pub fn apply(&self, p: &PhaserParams, setter: &ParamSetter) {
        let set = |param: &FloatParam, v: f32| {
            setter.begin_set_parameter(param);
            setter.set_parameter(param, v);
            setter.end_set_parameter(param);
        };
        set(&p.rate, self.rate_hz);
        set(&p.skew, self.skew);
        set(&p.bias, self.bias);
        set(&p.jitter, self.jitter);
        set(&p.centre, self.centre_hz);
        set(&p.span, self.span_octaves);
        set(&p.feedback, self.feedback);
        set(&p.depth, self.depth);
        set(&p.stereo_phase, self.stereo_degrees);
        set(&p.shape, self.shape);

        setter.begin_set_parameter(&p.notches);
        setter.set_parameter(&p.notches, self.notches);
        setter.end_set_parameter(&p.notches);

        // Left on, the division would decide the rate and `rate_hz` above would reach
        // nothing: `a_synced_sweep_ignores_the_rate_knob` is that claim, and
        // `knob_switched` draws the division in that cell, so the knob holding the figure
        // is not even on the panel to disagree with. Three of these are named for a speed.
        setter.begin_set_parameter(&p.sync);
        setter.set_parameter(&p.sync, false);
        setter.end_set_parameter(&p.sync);
    }

    /// Whether the patch on the panel is still this preset, so the picker can stop
    /// claiming a name the controls have moved away from.
    ///
    /// Against the preset's own declared values rather than a snapshot taken when it was
    /// applied, for the reason `modulation::Preset::still_applies` gives: a parameter set
    /// through the host does not necessarily read back inside the same frame, and a
    /// snapshot would capture the values on their way out and clear the name at once.
    ///
    /// The tolerance covers the round trip through normalisation and nothing else. Every
    /// control's own smallest useful step is orders of magnitude larger, so no edit a user
    /// can make lands inside it.
    pub fn still_applies(&self, p: &PhaserParams) -> bool {
        fn same(a: f32, b: f32) -> bool {
            (a - b).abs() <= 1e-3 * b.abs().max(1.0)
        }

        // A synced patch is not this preset however the Rate knob reads: the figure in
        // the table is out of the path, and the control holding it is off the panel.
        if p.sync.value() || p.notches.value() != self.notches {
            return false;
        }
        [
            (p.shape.value(), self.shape),
            (p.rate.value(), self.rate_hz),
            (p.skew.value(), self.skew),
            (p.bias.value(), self.bias),
            (p.jitter.value(), self.jitter),
            (p.centre.value(), self.centre_hz),
            (p.span.value(), self.span_octaves),
            (p.feedback.value(), self.feedback),
            (p.depth.value(), self.depth),
            (p.stereo_phase.value(), self.stereo_degrees),
        ]
        .iter()
        .all(|&(now, want)| same(now, want))
    }
}

/// Every named starting point, in the order the list shows them.
///
/// Arranged by how fast the notches travel rather than alphabetically, so the list reads
/// as a walk along the one axis every phaser shares: parked first, then the slow sweeps,
/// then the ones fast enough to be heard as a throb rather than as a movement.
pub const PRESETS: &[Preset] = &[
    Preset {
        name: "Fixed Notch",
        note: "No sweep at all. Four notches parked where the centre puts them, which is a \
               comb to tune by ear rather than a movement.",
        notches: 4,
        rate_hz: 0.02,
        shape: TRIANGLE,
        skew: 0.0,
        bias: 0.0,
        jitter: 0.0,
        centre_hz: 800.0,
        span_octaves: 0.0,
        feedback: 0.0,
        depth: 1.0,
        stereo_degrees: 0.0,
    },
    Preset {
        name: "Wide Pad",
        note: "Six notches crawling the long way across the band, the sides half a cycle \
               apart. For something held rather than something played.",
        notches: 6,
        rate_hz: 0.08,
        shape: SINE,
        skew: 0.0,
        bias: 0.0,
        jitter: 0.0,
        centre_hz: 400.0,
        span_octaves: 6.0,
        feedback: 0.2,
        depth: 0.8,
        stereo_degrees: 90.0,
    },
    Preset {
        name: "Small Stone",
        note: "Four notches, no resonance, a wide and even sweep. The one most people \
               picture when they say phaser.",
        notches: 4,
        rate_hz: 0.35,
        shape: TRIANGLE,
        skew: 0.0,
        bias: 0.0,
        jitter: 0.0,
        centre_hz: 500.0,
        span_octaves: 4.0,
        feedback: 0.0,
        depth: 1.0,
        stereo_degrees: 0.0,
    },
    Preset {
        name: "Script Phase",
        note: "Two notches and nothing else: no resonance, no stereo, one knob's worth of \
               effect. Sits under a part instead of on top of it.",
        notches: 2,
        rate_hz: 0.5,
        shape: SINE,
        skew: 0.0,
        bias: 0.0,
        jitter: 0.0,
        centre_hz: 650.0,
        span_octaves: 3.0,
        feedback: 0.0,
        depth: 1.0,
        stereo_degrees: 0.0,
    },
    Preset {
        name: "Block Phase",
        note: "The same two notches with the loop closed, which pulls a peak up beside \
               each one and gives the sweep an edge to follow.",
        notches: 2,
        rate_hz: 0.8,
        shape: SINE,
        skew: 0.0,
        bias: 0.0,
        jitter: 0.0,
        centre_hz: 650.0,
        span_octaves: 3.0,
        feedback: 0.45,
        depth: 1.0,
        stereo_degrees: 0.0,
    },
    Preset {
        name: "Jet",
        note: "Six notches near the top of the feedback range. The peaks ring enough that \
               the sweep reads as pitch travelling rather than as filtering.",
        notches: 6,
        rate_hz: 1.2,
        shape: TRIANGLE,
        skew: 0.0,
        bias: 0.0,
        jitter: 0.0,
        centre_hz: 700.0,
        span_octaves: 5.0,
        feedback: 0.8,
        depth: 1.0,
        stereo_degrees: 0.0,
    },
    Preset {
        name: "Vibe",
        note: "Narrow, quick and leaning, with the fall longer than the rise. A throb in \
               one place rather than a sweep across the band.",
        notches: 2,
        rate_hz: 4.0,
        shape: SINE,
        skew: 0.5,
        bias: 0.0,
        jitter: 0.0,
        centre_hz: 900.0,
        span_octaves: 1.5,
        feedback: 0.3,
        depth: 0.9,
        stereo_degrees: 0.0,
    },
    Preset {
        name: "Warble",
        note: "Fast enough that the notches stop being a sweep and start being a texture. \
               Square shape, so they step rather than travel.",
        notches: 3,
        rate_hz: 8.0,
        shape: SQUARE,
        skew: 0.0,
        bias: 0.0,
        jitter: 0.0,
        centre_hz: 1_200.0,
        span_octaves: 2.0,
        feedback: 0.5,
        depth: 1.0,
        stereo_degrees: 0.0,
    },
];
