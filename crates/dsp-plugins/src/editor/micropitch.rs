//! A micropitch drawn: its voices, and the wobble over their detune.
//!
//! Every panel that nests a `MicropitchGroup` draws it through these, as `taps.rs` is
//! drawn through by every panel that nests a tap engine. The box titles are the caller's,
//! because a panel holding several oscillators has to say which is which.

use super::{
    group, knob, knobs, lfo_body, scope, tinted, Osc, Scope, Tint, Trace, Wave, SCOPE_POINTS,
};
use crate::params::micropitch::VOICES;
use crate::params::{pitch_setting, MicropitchGroup};
use dsp_core::primitives::lfo::Lfo;
use dsp_core::PitchSetting;
use nice_plug::prelude::*;

/// The smallest half-height the picture takes, in cents, so a small detune is drawn small.
const SCOPE_MIN_CENTS: f32 = 2.0;

/// The voices: a group per control with the voices inside it, which is the delay panel's
/// idiom. The caption says what the pair is and the knobs under it say which voice.
///
/// They are V1 and V2 rather than L and R because a voice is placed by its own Pan and is
/// not a channel; hard apart is only where they start. The colour is what carries a voice
/// across four groups and into the picture.
pub(crate) fn pitch_voices(ui: &mut egui::Ui, g: &MicropitchGroup, setter: &ParamSetter) {
    let pair = |ui: &mut egui::Ui, name: &str, voices: [&FloatParam; VOICES]| {
        group(ui, name, VOICES, |ui| {
            for (i, (label, param)) in ["V1", "V2"].into_iter().zip(voices).enumerate() {
                tinted(ui, Tint::voice(i), |ui| knob(ui, label, param, setter));
            }
        });
    };
    knobs(ui, |ui| {
        pair(ui, "Detune", [&g.cents_1, &g.cents_2]);
        pair(ui, "Delay", [&g.delay_1, &g.delay_2]);
        // One voice at zero is a single detune against the dry, which is why
        // this is a level per voice rather than a balance between them.
        pair(ui, "Level", [&g.level_1, &g.level_2]);
        // Both in the centre is the mono setting: a detune that is still a
        // detune after the sides are summed.
        pair(ui, "Pan", [&g.pan_1, &g.pan_2]);
    });
}

/// The wobble, and what it does to the detunes themselves.
///
/// Signed, so a pair leaning opposite ways is two curves either side of zero and the depth
/// opens them out. One drift for both voices, so every track carries both their colours,
/// which is the same thing the picture says.
///
/// `size` is the picture's, narrowed to a column that has less room than it asks for.
pub(crate) fn pitch_lfo(
    ui: &mut egui::Ui,
    g: &MicropitchGroup,
    setter: &ParamSetter,
    size: egui::Vec2,
) {
    let osc = Osc {
        name: "Drift",
        wave: Wave {
            shape: &g.mod_shape,
            skew: &g.mod_skew,
            bias: &g.mod_bias,
            jitter: &g.mod_jitter,
        },
    };
    let side = |ui: &mut egui::Ui| {
        knob(ui, "Depth", &g.mod_depth, setter);
        knob(ui, "Rate", &g.mod_rate, setter);
    };
    lfo_body(
        ui,
        Some(Tint::shared(&[0, 1])),
        &[osc],
        side,
        |ui| {
            let trace = detune_trace(&pitch_setting(g));
            let traces: Vec<Trace<'_>> = trace
                .voices
                .iter()
                .enumerate()
                // Both voices are the subject here: there are two of them and the
                // point is what they do to each other, so neither fades.
                .map(|(i, points)| Trace {
                    weight: 1.0,
                    ..Trace::voice(points, i)
                })
                .collect();
            scope(
                ui,
                &traces,
                &Scope {
                    size: egui::vec2(size.x.min(ui.available_width()), size.y),
                    y_range: (trace.low_cents, trace.high_cents),
                    // Zero, which is where a voice that is not detuned sits.
                    baseline: 0.0,
                    x_span: trace.cycle_ms,
                    y_unit: " \u{a2}",
                },
            );
        },
        setter,
    );
}

/// What the wobble does to each voice's detune, over one cycle.
///
/// Built from `Lfo` and the same sign handling `Micropitch::tick_mod` uses, rather than
/// from a formula written out again here: a picture drawn from its own idea of the
/// waveform is a second implementation, and the first time the two disagree the picture is
/// the one that convinces.
///
/// Signed cents, not magnitudes, so a pair at +8 and -8 is drawn as two curves on opposite
/// sides of zero, which is what the setting is, rather than as one curve twice.
pub(crate) struct DetuneTrace {
    /// Signed cents, one row per voice, `SCOPE_POINTS + 1` points covering a whole cycle
    /// so the curve closes where it started.
    pub(crate) voices: Vec<Vec<f32>>,
    pub(crate) low_cents: f32,
    pub(crate) high_cents: f32,
    cycle_ms: f32,
}

pub(crate) fn detune_trace(s: &PitchSetting) -> DetuneTrace {
    let rate = s.mod_rate_hz.max(1e-4);
    let mut lfo = Lfo::new(rate, SCOPE_POINTS as f32 * rate);
    lfo.set_shape_axis(s.mod_shape);
    lfo.set_skew(s.mod_skew);
    lfo.set_bias(s.mod_bias);
    lfo.set_jitter(s.mod_jitter);

    let mut voices: Vec<Vec<f32>> = (0..VOICES)
        .map(|_| Vec::with_capacity(SCOPE_POINTS + 1))
        .collect();
    for _ in 0..=SCOPE_POINTS {
        for (voice, row) in voices.iter_mut().enumerate() {
            // The half cycle between the sides, and the lean, both as `tick_mod` has them.
            let m = lfo.value_offset(0.5 * voice as f32);
            let lean = if s.cents[voice] == 0.0 {
                0.0
            } else if s.cents[voice] < 0.0 {
                -1.0
            } else {
                1.0
            };
            row.push(s.cents[voice] + lean * s.mod_depth * m);
        }
        lfo.advance(1);
    }

    // Wide enough to hold the detunes themselves even at no depth, so turning the depth up
    // opens the curves out inside a fixed box rather than leaving the box where it was.
    let mut half = SCOPE_MIN_CENTS;
    for row in &voices {
        for &v in row {
            if v.is_finite() {
                half = half.max(v.abs());
            }
        }
    }
    // A little past the widest the curves reach, so a resting detune is a line inside the
    // box rather than one lying along its edge, where it reads as the border.
    half *= 1.15;
    DetuneTrace {
        voices,
        low_cents: -half,
        high_cents: half,
        cycle_ms: 1000.0 / rate,
    }
}
