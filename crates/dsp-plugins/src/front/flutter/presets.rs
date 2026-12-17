//! The named settings, arranged by how hard the sweep is driven.
//!
//! Figures rather than a `dsp_core::Settings`: a chain over components has no engine for
//! one to resolve against, and every field here is a control on the panel (`../README.md`).
//!
//! Every one of these sets Flutter Sweep and leaves Release Flutter at zero, which is not
//! an oversight: `--bin flutter` measures the release sweep as earning nothing, so a
//! preset that set it would be claiming a sound it does not make. The first entry is the
//! compressor with the sweep off, because a plugin whose presets all flutter would hide
//! the fact that it compresses perfectly well without it.

use super::FlutterParams;
use nice_plug::prelude::*;

pub struct Preset {
    pub name: &'static str,
    pub note: &'static str,
    pub threshold: f32,
    pub ratio: f32,
    pub knee: f32,
    pub attack: f32,
    pub release: f32,
    pub makeup: f32,
    pub sweep: f32,
    pub rate: f32,
    pub shape: f32,
    pub skew: f32,
    pub bias: f32,
    pub jitter: f32,
    pub mix: f32,
}

impl Preset {
    /// Write this out over the controls. Out Gain is left alone: it is where the player
    /// set their level and no preset here is about loudness.
    pub fn apply(&self, p: &FlutterParams, setter: &ParamSetter) {
        let set = |param: &FloatParam, v: f32| {
            setter.begin_set_parameter(param);
            setter.set_parameter(param, v);
            setter.end_set_parameter(param);
        };
        set(&p.threshold, self.threshold);
        set(&p.ratio, self.ratio);
        set(&p.knee, self.knee);
        set(&p.attack, self.attack);
        set(&p.release, self.release);
        set(&p.makeup, self.makeup);
        set(&p.flutter_sweep, self.sweep);
        set(&p.flutter_rate, self.rate);
        set(&p.flutter_shape, self.shape);
        set(&p.flutter_skew, self.skew);
        set(&p.flutter_bias, self.bias);
        set(&p.flutter_jitter, self.jitter);
        set(&p.mix, self.mix);
        // Release Flutter is deliberately not written: see the module header.
    }

    /// Whether the controls still stand where this put them.
    pub fn still_applies(&self, p: &FlutterParams) -> bool {
        let same = |a: f32, b: f32| (a - b).abs() <= 1e-3 * b.abs().max(1.0);
        same(p.threshold.value(), self.threshold)
            && same(p.ratio.value(), self.ratio)
            && same(p.knee.value(), self.knee)
            && same(p.attack.value(), self.attack)
            && same(p.release.value(), self.release)
            && same(p.makeup.value(), self.makeup)
            && same(p.flutter_sweep.value(), self.sweep)
            && same(p.flutter_rate.value(), self.rate)
            && same(p.flutter_shape.value(), self.shape)
            && same(p.flutter_skew.value(), self.skew)
            && same(p.flutter_bias.value(), self.bias)
            && same(p.flutter_jitter.value(), self.jitter)
            && same(p.mix.value(), self.mix)
    }
}

pub const PRESETS: &[Preset] = &[
    Preset {
        name: "Straight",
        note: "No sweep at all: a soft-knee 4:1 bus compressor, and the thing to \
               reach for when the flutter is not what the part needs",
        threshold: -18.0,
        ratio: 4.0,
        knee: 8.0,
        attack: 15.0,
        release: 180.0,
        makeup: 3.0,
        sweep: 0.0,
        rate: 4.0,
        shape: 0.0,
        skew: 0.0,
        bias: 0.0,
        jitter: 0.0,
        mix: 1.0,
    },
    Preset {
        name: "Loose Tape",
        note: "A slow, shallow wobble under a gentle compression: the machine is \
               not quite running true, and only where you are playing hard",
        threshold: -16.0,
        ratio: 3.0,
        knee: 10.0,
        attack: 20.0,
        release: 250.0,
        makeup: 2.0,
        sweep: 3.0,
        rate: 0.8,
        shape: 0.0,
        skew: 0.0,
        bias: 0.0,
        jitter: 0.35,
        mix: 1.0,
    },
    Preset {
        name: "Forced Flutter",
        note: "The one the plugin is for: a hard, fast sweep on a tight compressor, \
               so the amplitude shakes exactly as far as you drive it over the threshold",
        threshold: -24.0,
        ratio: 8.0,
        knee: 3.0,
        attack: 3.0,
        release: 120.0,
        makeup: 6.0,
        sweep: 12.0,
        rate: 6.5,
        shape: 0.0,
        skew: 0.0,
        bias: 0.0,
        jitter: 0.0,
        mix: 1.0,
    },
    Preset {
        name: "Sick Motor",
        note: "A ramp rather than a sine, pushed off centre and jittered: the bearing \
               is going, and it only complains under load",
        threshold: -22.0,
        ratio: 6.0,
        knee: 4.0,
        attack: 8.0,
        release: 90.0,
        makeup: 5.0,
        sweep: 16.0,
        rate: 3.2,
        shape: 0.7,
        skew: 0.8,
        bias: -0.4,
        jitter: 0.6,
        mix: 1.0,
    },
    Preset {
        name: "Underneath",
        note: "A violent sweep at half mix, which is a different sound from a mild \
               one at full: the dry signal keeps the front of every note intact",
        threshold: -28.0,
        ratio: 12.0,
        knee: 2.0,
        attack: 1.5,
        release: 60.0,
        makeup: 8.0,
        sweep: 20.0,
        rate: 9.0,
        shape: 0.0,
        skew: -0.5,
        bias: 0.3,
        jitter: 0.2,
        mix: 0.5,
    },
    Preset {
        name: "Barely There",
        note: "A sweep slow enough to read as breathing rather than tremolo, which is \
               what the control does at the bottom of its range",
        threshold: -14.0,
        ratio: 2.5,
        knee: 12.0,
        attack: 30.0,
        release: 400.0,
        makeup: 1.5,
        sweep: 2.0,
        rate: 0.25,
        shape: 0.0,
        skew: 0.0,
        bias: 0.0,
        jitter: 0.5,
        mix: 1.0,
    },
];
