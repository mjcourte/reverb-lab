//! Schroeder allpass, the diffusion workhorse.
//!
//! Schroeder, "Natural Sounding Artificial Reverberation", JAES, 1962.
//!
//! `H(z) = (z^-M - g) / (1 - g * z^-M)` has unit magnitude at every frequency, so it
//! smears a transient in time without colouring it. Cascading several with coprime
//! delays is how you turn a sparse set of echoes into the dense early section a listener
//! hears as a room rather than as a set of slapbacks.

use crate::delay::DelayLine;

/// A single allpass section with an owned delay line.
#[derive(Clone, Debug)]
pub struct Allpass {
    line: DelayLine,
    /// Fractional, because the diffusion macro sweeps it. Truncating to whole samples
    /// made every stage re-land as the control moved, which measured at 27 % of output
    /// RMS per block boundary and could not be smoothed away: a quantised step is the
    /// same height however slowly the control approaches it (R19).
    delay: f32,
    g: f32,
}

impl Allpass {
    /// Allocate for `max_delay` but start at `delay`, so the tap can be moved
    /// later with [`set_delay`](Self::set_delay) without reallocating.
    pub fn with_capacity(max_delay: usize, delay: usize, g: f32) -> Self {
        let line = DelayLine::new(max_delay + 1);
        let delay = (delay as f32).clamp(1.0, line.max_delay() as f32);
        Self { line, delay, g }
    }

    /// `delay` in samples, `g` the diffusion coefficient (|g| < 1; 0.5..0.75 is typical).
    pub fn new(delay: usize, g: f32) -> Self {
        Self {
            line: DelayLine::new(delay + 1),
            delay: delay as f32,
            g,
        }
    }

    /// Change the delay length in samples, clamped to what was allocated.
    ///
    /// Allocating for the maximum and moving the tap keeps `size` changes
    /// real-time safe; reallocating here would not be.
    pub fn set_delay(&mut self, delay: f32) {
        self.delay = delay.clamp(1.0, self.line.max_delay() as f32);
    }

    pub fn set_gain(&mut self, g: f32) {
        self.g = g.clamp(-0.99, 0.99);
    }

    pub fn gain(&self) -> f32 {
        self.g
    }

    pub fn delay(&self) -> f32 {
        self.delay
    }

    /// The delayed sample, interpolated when the delay is not a whole number.
    ///
    /// Cubic rather than linear because this delay is swept: linear interpolation's
    /// fractional-delay filter nulls at Nyquist as the fraction passes a half sample, so
    /// sweeping it would trade the clicks for a high end that pumps. `tap_cubic` is exact
    /// at whole delays, so the integer branch below is an optimisation and not a
    /// different answer — it keeps the untouched path bit-for-bit and free of the
    /// four-tap read. The last branch is for lines too short to interpolate in, which
    /// only the pre-`prepare` placeholders are.
    #[inline(always)]
    fn read(&self) -> f32 {
        let d = self.delay;
        if d.fract() == 0.0 {
            self.line.tap(d as usize)
        } else if d >= 2.0 && d <= self.line.max_delay() as f32 - 2.0 {
            self.line.tap_cubic(d)
        } else {
            self.line.tap(d.round() as usize)
        }
    }

    pub fn reset(&mut self) {
        self.line.clear();
    }

    #[inline(always)]
    pub fn process(&mut self, x: f32) -> f32 {
        // A zero-gain allpass is not a no-op, it is a pure delay: with g = 0 the
        // transfer function collapses to z^-M. Running it anyway would charge the
        // signal path its full delay while smearing nothing, so bypass it. The
        // write still happens, which keeps the history coherent if g comes back up.
        if self.g == 0.0 {
            self.line.write(x);
            return x;
        }
        let delayed = self.read();
        let v = x + self.g * delayed;
        self.line.write(v);
        delayed - self.g * v
    }

    /// Modulated variant: `delay_offset` is added to the nominal delay and interpolated.
    /// Modulating an allpass inside a reverb tank breaks up standing modes with far less
    /// audible pitch wobble than modulating the main delays.
    #[inline(always)]
    pub fn process_modulated(&mut self, x: f32, delay_offset: f32) -> f32 {
        let d = (self.delay + delay_offset).clamp(1.0, self.line.max_delay() as f32 - 1.0);
        let delayed = self.line.tap_lerp(d);
        let v = x + self.g * delayed;
        self.line.write(v);
        delayed - self.g * v
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn allpass_preserves_energy() {
        // An allpass has unit magnitude everywhere, so by Parseval the output energy of
        // a finite input equals its input energy once the tail has rung out.
        let mut ap = Allpass::new(31, 0.7);
        let input: Vec<f32> = (0..64).map(|i| (i as f32 * 0.7).sin()).collect();
        let in_energy: f32 = input.iter().map(|x| x * x).sum();
        let mut out_energy = 0.0;
        for &x in &input {
            let y = ap.process(x);
            out_energy += y * y;
        }
        for _ in 0..20_000 {
            let y = ap.process(0.0);
            out_energy += y * y;
        }
        let ratio = out_energy / in_energy;
        assert!((ratio - 1.0).abs() < 1e-3, "energy ratio {ratio}");
    }

    #[test]
    fn a_fractional_delay_lands_between_the_whole_ones() {
        // The density macro sweeps these delays, and truncating them to whole samples
        // made every stage re-land as it moved (R19). Checked by where an impulse comes
        // back out: at a whole delay the echo is one sample, at a half delay it straddles
        // two. A test on `delay()` alone would pass with the read still rounding.
        let echo = |d: f32| {
            let mut ap = Allpass::with_capacity(64, 8, 0.6);
            ap.set_delay(d);
            (0..16)
                .map(|k| ap.process(if k == 0 { 1.0 } else { 0.0 }))
                .collect::<Vec<_>>()
        };
        let whole = echo(8.0);
        let half = echo(8.5);
        let next = echo(9.0);

        assert!(
            whole[8].abs() > 0.5 && whole[9].abs() < 1e-6,
            "a whole delay should put the echo in one sample, got {:?}",
            &whole[7..11]
        );
        assert!(
            next[9].abs() > 0.5 && next[8].abs() < 1e-6,
            "and the next whole delay one sample later, got {:?}",
            &next[7..11]
        );
        assert!(
            half[8].abs() > 0.1 && half[9].abs() > 0.1,
            "a half delay should straddle both, got {:?}",
            &half[7..11]
        );
    }

    #[test]
    fn a_whole_delay_is_read_without_interpolating() {
        // The interpolating read is exact at whole delays, so this is about cost and
        // about keeping the untouched path bit-for-bit: a network nobody has swept must
        // measure exactly as it did before the fractional delay existed.
        let mut rounded = Allpass::new(31, 0.7);
        let mut exact = Allpass::new(31, 0.7);
        exact.set_delay(31.0);
        for k in 0..200 {
            let x = (k as f32 * 0.37).sin();
            let a = rounded.process(x);
            let b = exact.process(x);
            assert_eq!(a, b, "the two paths diverged at sample {k}");
        }
    }
}
