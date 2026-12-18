//! A tremolo drawn: its bands, its oscillator and the gain the cycle hands out.
//!
//! Every panel that nests a `TremoloGroup` draws it through these, as `taps.rs` is drawn
//! through by every panel that nests a tap engine. The box titles are the caller's,
//! because a panel holding several oscillators has to say which is which.

use super::{
    knob, knob_enabled, knob_switched, knobs, lfo_body, scope, Osc, Scope, Trace, Wave,
    SCOPE_POINTS,
};
use crate::params::{tremolo_setting, TremoloGroup};
use dsp_core::{Tremolo, TremoloSetting};
use nice_plug::prelude::*;

/// How many cycles the box holds.
///
/// Two rather than one, which is the difference between a shape and a rhythm. A skewed
/// cycle drawn once is a curve that happens to lean; drawn twice it is a pulse with a gap
/// after it, which is what the control is actually for. The delay's scope draws one
/// because a sweep is a shape and nobody taps along to it.
pub(crate) const TREM_SCOPE_CYCLES: usize = 2;

/// How the signal is divided before the cycle reaches it.
pub(crate) fn trem_bands(ui: &mut egui::Ui, g: &TremoloGroup, setter: &ParamSetter) {
    knobs(ui, |ui| {
        knob(ui, "Bands", &g.band_phase, setter);
        // One band and the crossover decides nothing, which the component
        // makes literally true by never running the filter.
        let split = g.band_phase.value() > 0.0;
        knob_enabled(ui, "Split", &g.crossover, setter, split);
    });
}

/// The cycle itself: Depth, Rate and Stereo, the gain they add up to, and the wave.
///
/// `bpm` is the host's tempo, which is what a synced rate is drawn at. `size` is the
/// picture's, narrowed to a column that has less room than it asks for.
pub(crate) fn trem_lfo(
    ui: &mut egui::Ui,
    g: &TremoloGroup,
    setter: &ParamSetter,
    bpm: f32,
    size: egui::Vec2,
) {
    let osc = Osc {
        name: "Tremolo",
        wave: Wave {
            shape: &g.shape,
            skew: &g.skew,
            bias: &g.bias,
            jitter: &g.jitter,
        },
    };
    let side = |ui: &mut egui::Ui| {
        knob(ui, "Depth", &g.depth, setter);
        knob_switched(ui, "Rate", &g.rate, &g.rate_div, &g.sync, setter);
        knob(ui, "Stereo", &g.stereo_phase, setter);
    };
    lfo_body(
        ui,
        None,
        &[osc],
        side,
        |ui| {
            let trace = gain_trace(&tremolo_setting(g, bpm));
            // The first curve is the subject and the rest are context, so they fade
            // rather than compete. There are as many as there are *different* gains:
            // with the sides together and one band there is one, and a second curve
            // drawn exactly under the first would say otherwise.
            let traces: Vec<Trace<'_>> = trace
                .rows
                .iter()
                .enumerate()
                .map(|(i, points)| Trace::fading(points, i))
                .collect();
            scope(
                ui,
                &traces,
                &Scope {
                    size: egui::vec2(size.x.min(ui.available_width()), size.y),
                    // Fixed at the whole of the gain's range rather than fitted to the
                    // trace. A box that auto-ranged would make every depth fill it
                    // equally, which is to say the Depth knob would change the numbers
                    // beside the picture and nothing inside it.
                    y_range: (0.0, 1.0),
                    baseline: trace.mean,
                    x_span: trace.cycle_ms * TREM_SCOPE_CYCLES as f32,
                    y_unit: "",
                },
            );
        },
        setter,
    );
}

/// The offsets at which a distinct gain is read, in the order the picture draws them.
///
/// Four reads exist; fewer are *different*. With the sides together the two channels
/// take the same gain, with one band the two bands do, and drawing a curve twice over
/// says there are two of something when there is one. The component makes the same
/// saving for the same reason, which is why a band offset of zero is bit-exact.
fn distinct_offsets(s: &TremoloSetting) -> Vec<f32> {
    let (stereo, bands) = (s.stereo_turns, s.band_turns);
    let mut offsets = vec![0.0];
    if stereo != 0.0 {
        offsets.push(stereo);
    }
    if bands != 0.0 {
        offsets.push(bands);
        if stereo != 0.0 {
            offsets.push(stereo + bands);
        }
    }
    offsets
}

/// The gains the cycle hands out, across [`TREM_SCOPE_CYCLES`] cycles.
pub(crate) struct GainTrace {
    /// One row per *distinct* gain, each `SCOPE_POINTS * TREM_SCOPE_CYCLES + 1` points long
    /// so the curve closes where it started. Ordered as [`distinct_offsets`] gives them:
    /// the low band's left channel first, which is the subject, and whichever of the other
    /// three differ from it after.
    pub(crate) rows: Vec<Vec<f32>>,
    /// What the drawn curves average to.
    ///
    /// The level the cycle costs, which is the one reading Shape, Skew and Bias all move
    /// and none of them announces. Drawn as the scope's reference line. With the bands
    /// apart it is the average *across* them, so it is the level of a signal with as much
    /// energy either side of the crossover, and that it barely moves while the curves do
    /// is the whole of what a harmonic tremolo is.
    pub(crate) mean: f32,
    cycle_ms: f32,
}

/// Walk the cycle and report the gain, one row per channel.
///
/// Built from the component's own two halves, [`Tremolo::lfo`] for the oscillator and
/// [`Tremolo::gain_for`] for the law that turns its reading into a gain, rather than from
/// a formula written out again here. `a_copy_of_the_oscillator_through_the_gain_law_is_what_the_audio_gets`
/// in `dsp-core` is the measurement that this is the same arithmetic the audio takes.
///
/// The amplifier is deliberately not in the picture. Character acts on the signal, not on
/// the gain, so a trace through it would be a drawing of what one envelope-shaped input
/// happens to come out as rather than of what the four knobs below the box do. What the
/// amplifier costs in depth is a figure, and `--bin trem` is where figures live.
///
/// The oscillator runs at `SCOPE_POINTS` samples per cycle rather than at audio rate,
/// which keeps the jitter's corner the same number of wobbles per cycle it has when heard,
/// since the corner and the rate scale together, down to where one cycle holds more
/// wobbles than the box holds points. The delay's scope says the same thing about itself.
pub(crate) fn gain_trace(s: &TremoloSetting) -> GainTrace {
    let rate = s.rate_hz.max(1e-4);
    let mut trem = Tremolo::new(SCOPE_POINTS as f32 * rate);
    s.apply_to(&mut trem);
    let mut lfo = *trem.lfo();

    let offsets = distinct_offsets(s);
    let points = SCOPE_POINTS * TREM_SCOPE_CYCLES;
    let mut rows: Vec<Vec<f32>> = offsets
        .iter()
        .map(|_| Vec::with_capacity(points + 1))
        .collect();
    for _ in 0..=points {
        for (row, &offset) in rows.iter_mut().zip(&offsets) {
            row.push(trem.gain_for(lfo.value_offset(offset)));
        }
        lfo.advance(1);
    }

    // Over the drawn span rather than over one cycle: with jitter running the two differ,
    // and the line should describe the picture it is drawn on.
    let (sum, n) = rows.iter().fold((0.0f32, 0usize), |(sum, n), row| {
        (sum + row.iter().sum::<f32>(), n + row.len())
    });
    GainTrace {
        rows,
        mean: sum / n as f32,
        cycle_ms: 1000.0 / rate,
    }
}
