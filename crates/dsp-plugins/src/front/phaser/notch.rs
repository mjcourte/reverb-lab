//! What the sweep does to the break frequency, derived once and used twice.
//!
//! One derivation, read by `process` and by the scope alike. Two would be two chances to
//! decide what a span or a skew means, and the picture would then be a drawing of a plugin
//! that does not exist. `tremolo::cycle` and `modulation::sweep` are the same argument on
//! the gain and the delay side.

use super::PhaserParams;
use crate::editor::SCOPE_POINTS;
use crate::units::{host_tempo, swept_rate_hz, HALF_TURN_DEGREES};
use dsp_core::{swept_break_hz, Phaser};
use nice_plug::params::Param;

/// How many cycles the box holds.
///
/// One, for the reason the delay's scope draws one: a sweep is a shape, and nobody taps
/// along to it. The tremolo draws two because a skewed cycle drawn once is a curve that
/// happens to lean, and drawn twice it is a pulse with a gap after it, a rhythm, which is
/// what that control is for. Nothing here is a rhythm.
pub const SCOPE_CYCLES: usize = 1;

/// The narrowest window the scope will draw, in octaves either side of the centre.
///
/// Without a floor the box would auto-range, and then every span would fill it equally,
/// which is to say a span knob would change the numbers beside the picture and nothing in
/// the picture itself. With one, a shallow sweep looks shallow and no span at all is a
/// straight line through the middle rather than a box with no height.
/// `modulation::SCOPE_MIN_HALF` is the same floor stated as a share of the delay time.
pub(super) const SCOPE_MIN_OCTAVES: f32 = 0.5;

/// Everything the cascade is, read off the parameters once.
#[derive(Clone, Copy, Debug)]
pub struct NotchSetting {
    /// Notches, not stages. The component takes stages and [`configure`] doubles this, for
    /// the reason the panel's own header gives.
    pub notches: usize,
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
    /// The right channel's offset, in turns, which is the unit the component takes. This
    /// control already reads in turns, so unlike the gain and delay panels there is
    /// nothing to convert.
    pub stereo_turns: f32,
}

impl NotchSetting {
    /// The offsets at which a distinct break frequency is read, in drawing order.
    ///
    /// Two reads exist; they are *different* only once the sides part company. Drawing a
    /// curve twice over says there are two of something when there is one, and the
    /// component makes the same saving for the same reason. `tremolo::CycleSetting` has
    /// the four-way version of this.
    pub fn distinct_offsets(&self) -> Vec<f32> {
        if self.stereo_turns == 0.0 {
            vec![0.0]
        } else {
            vec![0.0, self.stereo_turns]
        }
    }
}

/// What a parameter set adds up to.
pub fn notch_setting(p: &PhaserParams) -> NotchSetting {
    NotchSetting {
        notches: p.notches.value().max(0) as usize,
        rate_hz: swept_rate_hz(
            p.rate.value(),
            p.rate_div.value(),
            p.sync.value(),
            host_tempo(&p.tempo),
            (p.rate.preview_plain(0.0), p.rate.preview_plain(1.0)),
        ),
        shape: p.shape.value(),
        skew: p.skew.value(),
        bias: p.bias.value(),
        jitter: p.jitter.value(),
        centre_hz: p.centre.value(),
        span_octaves: p.span.value(),
        feedback: p.feedback.value(),
        depth: p.depth.value(),
        stereo_turns: p.stereo_phase.value() / (2.0 * HALF_TURN_DEGREES),
    }
}

/// Set a cascade up to be this sweep, which is everything `process` decides before audio.
///
/// Shared with the scope and the tests rather than written twice: a picture that
/// configured its own oscillator would be a second engine that merely resembles this one.
pub fn configure(phaser: &mut Phaser, s: &NotchSetting) {
    phaser.set_stages(2 * s.notches);
    phaser.set_rate(s.rate_hz);
    phaser.set_shape_axis(s.shape);
    phaser.set_skew(s.skew);
    phaser.set_bias(s.bias);
    phaser.set_jitter(s.jitter);
    phaser.set_sweep(s.centre_hz, s.span_octaves);
    phaser.set_feedback(s.feedback);
    phaser.set_depth(s.depth);
    phaser.set_stereo_phase(s.stereo_turns);
}

/// Where the sweep puts the break, across [`SCOPE_CYCLES`] cycles.
pub struct NotchTrace {
    /// One row per *distinct* read, each `SCOPE_POINTS * SCOPE_CYCLES + 1` points long so
    /// the curve closes where it started. Hertz, ordered as
    /// [`NotchSetting::distinct_offsets`] gives them: the left channel first, which is the
    /// subject, and the right after it when the two differ.
    pub rows: Vec<Vec<f32>>,
    /// Where the break rests with the sweep stopped. Drawn as the scope's reference line.
    pub centre_hz: f32,
    pub low_hz: f32,
    pub high_hz: f32,
    pub cycle_ms: f32,
}

/// Walk the sweep for one cycle and report where the break goes.
///
/// Built from the component's own two halves, [`Phaser::lfo`] for the oscillator and
/// [`swept_break_hz`] for the mapping that turns its reading into a frequency, rather
/// than from a formula written out again here.
///
/// **Hertz on a linear axis, and the asymmetry is the point.** The sweep is geometric, so
/// a span of four octaves about 600 Hz reaches 2400 Hz up and only 150 Hz down: the curve
/// sits low in its box with a tall excursion above it. Drawing octaves instead would
/// straighten that into a symmetric wave and quietly contradict the frequency readings
/// beside the box. `modulation::sweep_trace` made the same call for the same reason, where
/// a clock-space sweep reaching further out than in is left sitting high in its box rather
/// than recentred.
///
/// The oscillator runs at `SCOPE_POINTS` samples per cycle rather than at audio rate,
/// which is the same choice the other two scopes make and for the same reason.
pub fn notch_trace(s: &NotchSetting) -> NotchTrace {
    let rate = s.rate_hz.max(1e-4);
    let mut phaser = Phaser::new(SCOPE_POINTS as f32 * rate);
    configure(&mut phaser, s);
    let mut lfo = *phaser.lfo();

    let offsets = s.distinct_offsets();
    let points = SCOPE_POINTS * SCOPE_CYCLES;
    let mut rows: Vec<Vec<f32>> = offsets
        .iter()
        .map(|_| Vec::with_capacity(points + 1))
        .collect();
    for _ in 0..=points {
        for (row, &offset) in rows.iter_mut().zip(&offsets) {
            row.push(swept_break_hz(
                s.centre_hz,
                s.span_octaves,
                lfo.value_offset(offset),
            ));
        }
        lfo.advance(1);
    }

    // The ends the curve actually reached, not the ends the span asks for: a wide span
    // around a low centre flattens against the component's floor, and a box drawn to the
    // arithmetic would leave the curve pinned to an edge with empty room beneath it.
    let (mut low, mut high) = (s.centre_hz, s.centre_hz);
    for row in &rows {
        for &hz in row {
            if hz.is_finite() {
                low = low.min(hz);
                high = high.max(hz);
            }
        }
    }

    // Widened to the floor geometrically, because the axis it bounds is a frequency: half
    // an octave either side of the centre is the same picture at 60 Hz as at 6 kHz, which
    // a floor written in hertz would not be.
    let edge = (SCOPE_MIN_OCTAVES * 0.5).exp2();
    low = low.min(s.centre_hz / edge);
    high = high.max(s.centre_hz * edge);

    NotchTrace {
        rows,
        centre_hz: s.centre_hz,
        low_hz: low,
        high_hz: high,
        cycle_ms: 1000.0 / rate,
    }
}
