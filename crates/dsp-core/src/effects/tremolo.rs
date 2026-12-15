//! Amplitude modulation of the signal entering the effects.
//!
//! The one place in the chain nothing modulated: every other modulator here moves a delay
//! time, which changes pitch, and this one moves a gain, which does not. A single delay
//! line at full mix becomes a tremolo'd slap; a long tail fed through it pumps at the
//! input rather than in the tail, which is a different sound from modulating the tail and
//! is the reason this is worth having as its own block (S5).
//!
//! The gain never exceeds unity. Tremolo that swings above 1 is a gain stage with a wobble
//! on it, and it clips the stage after it at settings that look like they only changed the
//! depth; peak-normalised is the convention on every desk this follows.
//!
//! **The gain is ramped across the block, not held for it.** The rest of this crate holds
//! modulation offsets for a block on purpose — at a sample or two of delay depth and
//! sub-hertz rates the per-block step is below the interpolator's noise floor
//! ([`crate::fdn::network`] says so where it does it). That argument does not transfer to an
//! amplitude control: at full depth and a few hertz the LFO moves a few per cent of full
//! scale across one block, and a few per cent of gain applied as a step at the block edge
//! is an audible click. R19 is the ticket about exactly that class of fault.

use crate::primitives::lfo::{Lfo, LfoShape};

/// Fastest rate the control offers. Past this a tremolo stops being an amplitude envelope
/// and starts adding sidebands, which is ring modulation and a different block.
pub const MAX_RATE_HZ: f32 = 20.0;

/// An LFO on the signal's gain, stereo-linked except for a phase offset.
#[derive(Clone, Debug)]
pub struct Tremolo {
    lfo: Lfo,
    depth: f32,
    stereo_phase_turns: f32,
    rate_hz: f32,
    sample_rate: f32,
}

impl Tremolo {
    pub fn new(sample_rate: f32) -> Self {
        Self {
            lfo: Lfo::new(4.0, sample_rate),
            depth: 0.0,
            stereo_phase_turns: 0.0,
            rate_hz: 4.0,
            sample_rate,
        }
    }

    pub fn prepare(&mut self, sample_rate: f32) {
        self.sample_rate = sample_rate;
        self.lfo.set_rate(self.rate_hz, sample_rate);
    }

    pub fn reset(&mut self) {
        self.lfo.reset();
    }

    /// How far the gain falls at the bottom of the cycle, as a fraction. At 1 the signal
    /// reaches silence; at 0 nothing happens and [`Self::process_in_place`] is a no-op.
    pub fn set_depth(&mut self, depth: f32) {
        self.depth = depth.clamp(0.0, 1.0);
    }

    pub fn depth(&self) -> f32 {
        self.depth
    }

    pub fn set_rate(&mut self, rate_hz: f32) {
        self.rate_hz = rate_hz.clamp(0.0, MAX_RATE_HZ);
        self.lfo.set_rate(self.rate_hz, self.sample_rate);
    }

    pub fn rate(&self) -> f32 {
        self.rate_hz
    }

    pub fn set_shape(&mut self, shape: LfoShape) {
        self.lfo.set_shape(shape);
    }

    /// Phase offset of the right channel, in turns. Half a turn is the two channels in
    /// opposition, which is an auto-pan rather than a tremolo.
    pub fn set_stereo_phase(&mut self, turns: f32) {
        self.stereo_phase_turns = turns.rem_euclid(1.0);
    }

    pub fn stereo_phase(&self) -> f32 {
        self.stereo_phase_turns
    }

    /// Gain for a bipolar LFO reading, in `1 - depth ..= 1`.
    #[inline(always)]
    fn gain(&self, lfo: f32) -> f32 {
        1.0 - self.depth * 0.5 * (1.0 - lfo)
    }

    /// Apply the tremolo to one block, in place.
    ///
    /// At zero depth this returns without touching the buffers, so the chain pays nothing
    /// for a block the control is off for — and, more to the point, cannot change the
    /// signal in the bit-exact sense while it is off.
    pub fn process_in_place(&mut self, left: &mut [f32], right: &mut [f32]) {
        let n = left.len().min(right.len());
        if self.depth <= 0.0 || n == 0 {
            self.lfo.advance(n);
            return;
        }

        let start = (
            self.gain(self.lfo.value_offset(0.0)),
            self.gain(self.lfo.value_offset(self.stereo_phase_turns)),
        );
        self.lfo.advance(n);
        let end = (
            self.gain(self.lfo.value_offset(0.0)),
            self.gain(self.lfo.value_offset(self.stereo_phase_turns)),
        );

        // Two transcendentals a block rather than two a sample, with the gain between them
        // interpolated. A sine over one block is close enough to a line that the error is
        // second order in the block length, and the thing this is avoiding is a step.
        let step = 1.0 / n as f32;
        for k in 0..n {
            let t = k as f32 * step;
            left[k] *= start.0 + (end.0 - start.0) * t;
            right[k] *= start.1 + (end.1 - start.1) * t;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SR: f32 = 48_000.0;

    fn block(trem: &mut Tremolo, n: usize) -> (Vec<f32>, Vec<f32>) {
        let mut l = vec![1.0f32; n];
        let mut r = vec![1.0f32; n];
        trem.process_in_place(&mut l, &mut r);
        (l, r)
    }

    #[test]
    fn zero_depth_leaves_every_sample_exactly_alone() {
        let mut trem = Tremolo::new(SR);
        trem.set_rate(5.0);
        trem.set_depth(0.0);
        for _ in 0..16 {
            let (l, r) = block(&mut trem, 128);
            assert!(l.iter().chain(r.iter()).all(|&x| x == 1.0));
        }
    }

    #[test]
    fn the_gain_never_rises_above_unity_at_any_depth_or_phase() {
        for depth in [0.1f32, 0.5, 1.0] {
            let mut trem = Tremolo::new(SR);
            trem.set_rate(20.0);
            trem.set_depth(depth);
            for _ in 0..200 {
                let (l, r) = block(&mut trem, 64);
                for x in l.iter().chain(r.iter()) {
                    assert!(*x <= 1.0 + 1e-6, "depth {depth} gave {x}");
                    assert!(*x >= -1e-6, "depth {depth} gave {x}");
                }
            }
        }
    }

    #[test]
    fn full_depth_reaches_silence_and_returns() {
        let mut trem = Tremolo::new(SR);
        trem.set_rate(10.0);
        trem.set_depth(1.0);
        let (mut lo, mut hi) = (f32::MAX, f32::MIN);
        // One full cycle at 10 Hz is 4800 samples.
        for _ in 0..100 {
            let (l, _) = block(&mut trem, 64);
            for x in l {
                lo = lo.min(x);
                hi = hi.max(x);
            }
        }
        assert!(lo < 0.01, "never reached silence, floor was {lo}");
        assert!(hi > 0.99, "never reached unity, peak was {hi}");
    }

    /// The gain moves *within* the block. Holding one value for a block is what the delay
    /// modulators do, and at amplitude it is a step at every block edge — the fault R19
    /// spent three commits on.
    #[test]
    fn the_gain_moves_inside_the_block_rather_than_stepping_at_its_edge() {
        let mut trem = Tremolo::new(SR);
        trem.set_rate(5.0);
        trem.set_depth(1.0);
        // A quarter turn in, where a sine is steepest, so the block has real movement.
        for _ in 0..4 {
            block(&mut trem, 600);
        }
        let (l, _) = block(&mut trem, 512);
        let first = l[0];
        let last = l[l.len() - 1];
        assert!(
            (last - first).abs() > 1e-4,
            "the block was flat: {first} to {last}"
        );
        // And monotonic across it, which a held value would also satisfy only by being
        // flat, so this pairs with the assertion above rather than standing alone.
        let rising = last > first;
        for pair in l.windows(2) {
            if rising {
                assert!(pair[1] >= pair[0] - 1e-6);
            } else {
                assert!(pair[1] <= pair[0] + 1e-6);
            }
        }
    }

    #[test]
    fn a_half_turn_of_stereo_phase_puts_the_channels_in_opposition() {
        let mut trem = Tremolo::new(SR);
        trem.set_rate(5.0);
        trem.set_depth(1.0);
        trem.set_stereo_phase(0.5);
        let mut worst = 0.0f32;
        for _ in 0..40 {
            let (l, r) = block(&mut trem, 256);
            for (a, b) in l.iter().zip(&r) {
                // Opposition: one channel's gain is the other's reflected about the mean,
                // so the pair sums to a constant.
                worst = worst.max((a + b - 1.0).abs());
            }
        }
        assert!(
            worst < 0.02,
            "channels are not in opposition, worst {worst}"
        );
    }

    #[test]
    fn the_rate_is_clamped_to_what_the_block_is_for() {
        let mut trem = Tremolo::new(SR);
        trem.set_rate(5_000.0);
        assert_eq!(trem.rate(), MAX_RATE_HZ);
        trem.set_rate(-1.0);
        assert_eq!(trem.rate(), 0.0);
    }

    #[test]
    fn a_reset_puts_the_cycle_back_to_its_start() {
        let mut trem = Tremolo::new(SR);
        trem.set_rate(5.0);
        trem.set_depth(1.0);
        let (before, _) = block(&mut trem, 64);
        for _ in 0..10 {
            block(&mut trem, 64);
        }
        trem.reset();
        let (after, _) = block(&mut trem, 64);
        assert_eq!(before, after);
    }
}
