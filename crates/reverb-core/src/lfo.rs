//! Low-frequency oscillator for delay modulation.
//!
//! One oscillator serves both channels: the second reads the same phase accumulator at
//! an offset, so the stereo relationship cannot drift the way two independent
//! oscillators would.
//!
//! Both shapes start at zero and rise, so enabling modulation or changing shape never
//! steps the delay time.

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
}

impl Default for Lfo {
    fn default() -> Self {
        Self {
            phase: 0.0,
            inc: 0.0,
            shape: LfoShape::Sine,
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
        let p = (self.phase + offset_turns).rem_euclid(1.0);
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
