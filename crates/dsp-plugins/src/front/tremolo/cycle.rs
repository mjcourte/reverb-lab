//! What the tremolo does to the gain, derived once and used twice.
//!
//! One derivation, read by `process` and by the scope alike. Two would be two chances to
//! decide what a depth or a skew means, and the picture would then be a drawing of a
//! plugin that does not exist. `modulation::sweep` is the same argument on the delay side.

use super::params::Medium;
use super::TremoloParams;
use crate::units::{host_tempo, swept_rate_hz, HALF_TURN_DEGREES};
use dsp_core::controls::character::CharacterSpine;
use dsp_core::Tremolo;
use nice_plug::params::Param;

use crate::editor::SCOPE_POINTS;

/// How many cycles the box holds.
///
/// Two rather than one, which is the difference between a shape and a rhythm. A skewed
/// cycle drawn once is a curve that happens to lean; drawn twice it is a pulse with a gap
/// after it, which is what the control is actually for. The delay's scope draws one
/// because a sweep is a shape and nobody taps along to it.
pub const SCOPE_CYCLES: usize = 2;

/// Everything the tremolo is, read off the parameters once.
#[derive(Clone, Copy, Debug)]
pub struct CycleSetting {
    pub rate_hz: f32,
    pub depth: f32,
    pub shape: f32,
    pub skew: f32,
    pub bias: f32,
    pub jitter: f32,
    /// The right channel's offset, in turns, which is the unit the component takes. The
    /// control reads in degrees and is converted here and nowhere else.
    pub stereo_turns: f32,
    /// The high band's offset against the low, in turns. Zero is one band, half a turn is
    /// a harmonic tremolo, and the places between are the axis.
    pub band_turns: f32,
    pub crossover_hz: f32,
    pub spine: CharacterSpine,
}

impl CycleSetting {
    /// The offsets at which a distinct gain is read, in the order the picture draws them.
    ///
    /// Four reads exist; fewer are *different*. With the sides together the two channels
    /// take the same gain, with one band the two bands do, and drawing a curve twice over
    /// says there are two of something when there is one. The component makes the same
    /// saving for the same reason, which is why a band offset of zero is bit-exact.
    pub fn distinct_offsets(&self) -> Vec<f32> {
        let mut offsets = vec![0.0];
        if self.stereo_turns != 0.0 {
            offsets.push(self.stereo_turns);
        }
        if self.band_turns != 0.0 {
            offsets.push(self.band_turns);
            if self.stereo_turns != 0.0 {
                offsets.push(self.stereo_turns + self.band_turns);
            }
        }
        offsets
    }
}

/// What a parameter set adds up to.
pub fn cycle_setting(p: &TremoloParams) -> CycleSetting {
    CycleSetting {
        rate_hz: swept_rate_hz(
            p.tremolo.rate.value(),
            p.tremolo.rate_div.value(),
            p.tremolo.sync.value(),
            host_tempo(&p.tempo),
            (
                p.tremolo.rate.preview_plain(0.0),
                p.tremolo.rate.preview_plain(1.0),
            ),
        ),
        depth: p.tremolo.depth.value(),
        shape: p.tremolo.shape.value(),
        skew: p.tremolo.skew.value(),
        bias: p.tremolo.bias.value(),
        jitter: p.tremolo.jitter.value(),
        // Half a turn is the whole of this control's travel, so the divisor is a half
        // turn in degrees and not a whole one.
        stereo_turns: p.tremolo.stereo_phase.value() / (2.0 * HALF_TURN_DEGREES),
        band_turns: p.tremolo.band_phase.value() / (2.0 * HALF_TURN_DEGREES),
        crossover_hz: p.tremolo.crossover.value(),
        spine: p.medium.value().spine(p.character.value()),
    }
}

/// Set a tremolo up to be this cycle, which is everything `process` decides before audio.
///
/// Shared with the scope and the tests rather than written twice: a picture that
/// configured its own oscillator would be a second engine that merely resembles this one.
pub fn configure(trem: &mut Tremolo, s: &CycleSetting) {
    trem.set_rate(s.rate_hz);
    trem.set_depth(s.depth);
    trem.set_shape_axis(s.shape);
    trem.set_skew(s.skew);
    trem.set_bias(s.bias);
    trem.set_jitter(s.jitter);
    trem.set_stereo_phase(s.stereo_turns);
    trem.set_crossover_hz(s.crossover_hz);
    trem.set_band_phase(s.band_turns);
}

/// The gains the cycle hands out, across [`SCOPE_CYCLES`] cycles.
pub struct GainTrace {
    /// One row per *distinct* gain, each `SCOPE_POINTS * SCOPE_CYCLES + 1` points long so
    /// the curve closes where it started. Ordered as
    /// [`CycleSetting::distinct_offsets`] gives them: the low band's left channel first,
    /// which is the subject, and whichever of the other three differ from it after.
    pub rows: Vec<Vec<f32>>,
    /// What the drawn curves average to.
    ///
    /// The level the cycle costs, which is the one reading Shape, Skew and Bias all move
    /// and none of them announces. Drawn as the scope's reference line. With the bands
    /// apart it is the average *across* them, so it is the level of a signal with as much
    /// energy either side of the crossover, and that it barely moves while the curves do
    /// is the whole of what a harmonic tremolo is.
    pub mean: f32,
    pub cycle_ms: f32,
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
pub fn gain_trace(s: &CycleSetting) -> GainTrace {
    let rate = s.rate_hz.max(1e-4);
    let mut trem = Tremolo::new(SCOPE_POINTS as f32 * rate);
    configure(&mut trem, s);
    let mut lfo = *trem.lfo();

    let offsets = s.distinct_offsets();
    let points = SCOPE_POINTS * SCOPE_CYCLES;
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

/// Every medium, in the order the panel shows them. Here rather than in the panel because
/// the tests walk the same list.
pub const MEDIA: [Medium; 6] = [
    Medium::Clean,
    Medium::Bbd,
    Medium::Dig,
    Medium::Tape,
    Medium::Tube,
    Medium::Solid,
];
