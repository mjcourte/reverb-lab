//! Low-frequency oscillator for delay modulation.
//!
//! One oscillator serves both channels: the second reads the same phase accumulator at
//! an offset, so the stereo relationship cannot drift the way two independent
//! oscillators would.
//!
//! Both shapes start at zero and rise, so enabling modulation or changing shape never
//! steps the delay time.
//!
//! **Skew is a warp of the phase, not a third shape.** The analogue choruses worth
//! copying are "asymmetric sine-ish" — a sine that rises and falls at different rates,
//! because the circuit charging the sweep is not the circuit discharging it — and that is
//! not an entry in a table of waveforms. One control over the shapes that exist reaches
//! them continuously, with the centre being exactly the shape there was, which is the
//! kind of decision ADR-0029 prefers: a knob along an axis, with the named shapes as
//! landmarks on it rather than as the only places to stand. R78.

use core::f32::consts::TAU;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LfoShape {
    /// Smooth. The default for chorus and for tape-style wow.
    #[default]
    Sine,
    /// Linear sweep in time, which is how most classic flangers move.
    Triangle,
}

#[derive(Clone, Copy, Debug)]
pub struct Lfo {
    /// Normalised phase in turns, `0.0..1.0`.
    phase: f32,
    /// Phase increment per sample, in turns.
    inc: f32,
    shape: LfoShape,
    /// How much of the cycle is spent rising, as a signed departure from half.
    skew: f32,
}

impl Default for Lfo {
    fn default() -> Self {
        Self {
            phase: 0.0,
            inc: 0.0,
            shape: LfoShape::Sine,
            skew: 0.0,
        }
    }
}

impl Lfo {
    pub fn new(rate_hz: f32, sample_rate: f32) -> Self {
        let mut lfo = Self::default();
        lfo.set_rate(rate_hz, sample_rate);
        lfo
    }

    pub fn set_rate(&mut self, rate_hz: f32, sample_rate: f32) {
        self.inc = (rate_hz.max(0.0) / sample_rate).min(0.5);
    }

    /// How asymmetric the sweep is, `-1.0` to `1.0`.
    ///
    /// Positive rises quickly and falls slowly; negative does the reverse. Zero is the
    /// shape as it was, to the last bit of the arithmetic.
    pub fn set_skew(&mut self, skew: f32) {
        self.skew = skew.clamp(-1.0, 1.0);
    }

    pub fn skew(&self) -> f32 {
        self.skew
    }

    /// The phase a skewed oscillator is really at.
    ///
    /// A smooth distortion of the phase rather than a piecewise one: `p` becomes
    /// `p + k sin(2 pi p) / 2 pi`, which is analytic everywhere, so no setting can put a
    /// corner in the sweep — and a corner is a click in the delay. The obvious
    /// alternative, two linear rates meeting at a breakpoint, has to put that breakpoint
    /// either at the peak (where it moves the zero crossings, so changing skew steps the
    /// delay time) or at a zero crossing (where the slope is largest and the corner is
    /// worst).
    ///
    /// This one holds both ends still: phase 0 and phase 1/2 are fixed points whatever
    /// the skew, because `sin` vanishes at both. So the sweep still starts at zero and
    /// rises, and only the peak between them moves. `k` stays below 1 so the warped
    /// phase never runs backwards.
    #[inline(always)]
    fn warp(&self, p: f32) -> f32 {
        if self.skew == 0.0 {
            return p;
        }
        let k = 0.9 * self.skew;
        (p + k * (TAU * p).sin() / TAU).rem_euclid(1.0)
    }

    pub fn set_shape(&mut self, shape: LfoShape) {
        self.shape = shape;
    }

    pub fn shape(&self) -> LfoShape {
        self.shape
    }

    pub fn reset(&mut self) {
        self.phase = 0.0;
    }

    /// Bipolar output in `-1.0..=1.0` at the current phase plus `offset_turns`.
    #[inline(always)]
    pub fn value_offset(&self, offset_turns: f32) -> f32 {
        let p = self.warp((self.phase + offset_turns).rem_euclid(1.0));
        match self.shape {
            LfoShape::Sine => (p * TAU).sin(),
            // Rises 0 -> 1 -> 0 -> -1 -> 0 across the cycle.
            LfoShape::Triangle => {
                if p < 0.25 {
                    4.0 * p
                } else if p < 0.75 {
                    2.0 - 4.0 * p
                } else {
                    4.0 * p - 4.0
                }
            }
        }
    }

    /// Bipolar output at the current phase.
    #[inline(always)]
    pub fn value(&self) -> f32 {
        self.value_offset(0.0)
    }

    /// Advance by `samples`.
    #[inline(always)]
    pub fn advance(&mut self, samples: usize) {
        self.phase = (self.phase + self.inc * samples as f32).fract();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The centre of the control is the oscillator there was, or every patch moves.
    #[test]
    fn no_skew_is_the_shape_it_always_was() {
        for shape in [LfoShape::Sine, LfoShape::Triangle] {
            let mut plain = Lfo::new(1.0, 48_000.0);
            plain.set_shape(shape);
            let mut skewed = plain;
            skewed.set_skew(0.0);
            for k in 0..256 {
                let p = k as f32 / 256.0;
                assert_eq!(
                    plain.value_offset(p),
                    skewed.value_offset(p),
                    "{shape:?} moved at phase {p}"
                );
            }
        }
    }

    /// What skew is for: the sweep takes longer one way than the other. Measured as
    /// where the peak falls between the two zero crossings, which is the only thing
    /// "asymmetric" can mean for a shape that still goes up once and down once.
    #[test]
    fn skew_moves_the_peak_and_leaves_the_crossings_alone() {
        let peak_at = |skew: f32| {
            let mut lfo = Lfo::new(1.0, 48_000.0);
            lfo.set_skew(skew);
            let steps = 8192;
            let mut best = (0.0f32, f32::MIN);
            for k in 0..steps {
                let p = k as f32 / steps as f32;
                let v = lfo.value_offset(p);
                if v > best.1 {
                    best = (p, v);
                }
            }
            best
        };
        let (centre, height) = peak_at(0.0);
        assert!(
            (centre - 0.25).abs() < 0.01,
            "the plain peak is at {centre}"
        );
        assert!((height - 1.0).abs() < 1e-3);

        // A warp of time, not of level: the peak moves and keeps its height.
        let (early, tall) = peak_at(1.0);
        assert!(
            early < 0.15,
            "a fast rise should put the peak early, not at {early}"
        );
        assert!((tall - 1.0).abs() < 1e-3, "the peak lost height: {tall}");
        let (late, tall) = peak_at(-1.0);
        assert!(
            late > 0.35,
            "a slow rise should put the peak late, not at {late}"
        );
        assert!((tall - 1.0).abs() < 1e-3, "the peak lost height: {tall}");

        // The ends are fixed, which is what lets skew be turned while a note is playing:
        // the oscillator still starts at zero and still crosses back at the half.
        for skew in [-1.0f32, -0.4, 0.4, 1.0] {
            let mut lfo = Lfo::new(1.0, 48_000.0);
            lfo.set_skew(skew);
            assert!(lfo.value_offset(0.0).abs() < 1e-6, "skew {skew} steps at 0");
            assert!(
                lfo.value_offset(0.5).abs() < 1e-5,
                "skew {skew} steps at 1/2"
            );
        }
    }

    /// A corner in the sweep is a click in the delay. The warp breaks at the peak, where
    /// the slope is zero, so the worst skew must still be smooth there.
    #[test]
    fn the_skewed_sweep_has_no_corner_in_it() {
        let steps = 20_000;
        for skew in [-1.0f32, -0.5, 0.5, 1.0] {
            let mut lfo = Lfo::new(1.0, 48_000.0);
            lfo.set_skew(skew);
            let values: Vec<f32> = (0..steps)
                .map(|k| lfo.value_offset(k as f32 / steps as f32))
                .collect();
            // Second difference: a kink shows up here as a spike against its neighbours.
            let mut worst = 0.0f32;
            for w in values.windows(3) {
                worst = worst.max((w[0] - 2.0 * w[1] + w[2]).abs());
            }
            // A sine's own curvature at this step size, with room for the warp's two
            // different rates meeting. A corner would be orders of magnitude larger.
            assert!(
                worst < 1e-5,
                "skew {skew} puts a corner in the sweep: {worst:e}"
            );
        }
    }

    #[test]
    fn both_shapes_start_at_zero_and_stay_bounded() {
        for shape in [LfoShape::Sine, LfoShape::Triangle] {
            let mut lfo = Lfo::new(1.0, 48_000.0);
            lfo.set_shape(shape);
            assert!(lfo.value().abs() < 1e-6, "{shape:?} does not start at zero");
            for _ in 0..48_000 * 3 {
                let v = lfo.value();
                assert!((-1.0..=1.0).contains(&v), "{shape:?} out of range: {v}");
                lfo.advance(1);
            }
        }
    }

    #[test]
    fn completes_one_cycle_per_period() {
        let fs = 48_000.0;
        let mut lfo = Lfo::new(2.0, fs);
        lfo.set_shape(LfoShape::Triangle);
        // A quarter period in should be at the positive peak.
        lfo.advance((fs / 2.0 / 4.0) as usize);
        assert!(
            (lfo.value() - 1.0).abs() < 1e-3,
            "quarter-cycle value {}",
            lfo.value()
        );
        // Three quarters in, the negative peak.
        lfo.advance((fs / 2.0 / 2.0) as usize);
        assert!(
            (lfo.value() + 1.0).abs() < 1e-3,
            "three-quarter value {}",
            lfo.value()
        );
    }

    #[test]
    fn phase_offset_gives_quadrature() {
        let mut lfo = Lfo::new(1.0, 48_000.0);
        lfo.advance(12_000); // quarter cycle at 1 Hz
        assert!((lfo.value_offset(0.0) - 1.0).abs() < 1e-3);
        // A quarter turn behind is back at zero crossing.
        assert!(lfo.value_offset(0.75).abs() < 1e-3);
    }
}
