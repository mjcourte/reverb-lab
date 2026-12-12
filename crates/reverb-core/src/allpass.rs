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
    delay: usize,
    g: f32,
}

impl Allpass {
    /// Allocate for `max_delay` but start at `delay`, so the tap can be moved
    /// later with [`set_delay`](Self::set_delay) without reallocating.
    pub fn with_capacity(max_delay: usize, delay: usize, g: f32) -> Self {
        let line = DelayLine::new(max_delay + 1);
        let delay = delay.clamp(1, line.max_delay());
        Self { line, delay, g }
    }

    /// `delay` in samples, `g` the diffusion coefficient (|g| < 1; 0.5..0.75 is typical).
    pub fn new(delay: usize, g: f32) -> Self {
        Self {
            line: DelayLine::new(delay + 1),
            delay,
            g,
        }
    }

    /// Change the delay length in samples, clamped to what was allocated.
    ///
    /// Allocating for the maximum and moving the tap keeps `size` changes
    /// real-time safe; reallocating here would not be.
    pub fn set_delay(&mut self, delay: usize) {
        self.delay = delay.clamp(1, self.line.max_delay());
    }

    pub fn set_gain(&mut self, g: f32) {
        self.g = g.clamp(-0.99, 0.99);
    }

    pub fn gain(&self) -> f32 {
        self.g
    }

    pub fn delay(&self) -> usize {
        self.delay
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
        let delayed = self.line.tap(self.delay);
        let v = x + self.g * delayed;
        self.line.write(v);
        delayed - self.g * v
    }

    /// Modulated variant: `delay_offset` is added to the nominal delay and interpolated.
    /// Modulating an allpass inside a reverb tank breaks up standing modes with far less
    /// audible pitch wobble than modulating the main delays.
    #[inline(always)]
    pub fn process_modulated(&mut self, x: f32, delay_offset: f32) -> f32 {
        let d = (self.delay as f32 + delay_offset).clamp(1.0, self.line.max_delay() as f32 - 1.0);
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
}
