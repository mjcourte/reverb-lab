//! The one-multiplier lattice allpass, which is a phase shift and nothing else.
//!
//! Run as the lattice rather than as a direct form, for one state word instead of two.
//!
//! The textbook reason is the other one, and it is smaller than the citation suggests. A
//! lattice is structurally lossless, so a moving coefficient cannot make it gain level,
//! which a direct form does not guarantee. Measured, the two agree to three digits while
//! the sweep stays under a few hertz; the direct form is a couple of per cent up by twenty
//! and half again by fifty, and above a few hundred the lattice is the worse of the two,
//! that regime being ring modulation rather than filtering. So the choice is right and the
//! margin is one order of magnitude, not the several the claim reads like.
//! `--bin phaser` holds the comparison.
//!
//! Gray and Markel, "Digital Lattice and Ladder Filter Synthesis", IEEE Trans. ASSP 21(6),
//! 1973. Regalia, Mitra and Vaidyanathan, "The Digital All-Pass Filter: A Versatile Signal
//! Processing Building Block", Proc. IEEE 76(1), 1988.

use core::f32::consts::PI;

/// First-order allpass, `H(z) = (z^-1 - k) / (1 - k * z^-1)`, held as `a = -k`.
///
/// Phase runs from nothing at DC to half a turn at Nyquist, passing a quarter turn at the
/// **break frequency** the coefficient places. It is the bilinear transform of the analogue
/// `(w - s) / (w + s)`, prewarped so the crossing lands where it was asked for:
///
/// ```text
///   a = (tan(pi * f_break / fs) - 1) / (tan(pi * f_break / fs) + 1)
/// ```
///
/// The sign is the whole of it. Negate `a` and the result is near unity at every frequency
/// instead, a filter that measures as flat and shifts nothing.
///
/// Two sections in series are therefore half a turn at that frequency, and half a turn
/// against the dry signal cancels. So a cascade of `2n` sections summed with its own input
/// has `n` notches, and sweeping the break frequency walks them: that is the whole of a
/// phaser, and it is why the stage count is even.
///
/// [`SchroederAllpass`](super::SchroederAllpass) cannot stand in for this. Its notches are
/// set by a delay length, so they sit evenly at `fs/M` and there are hundreds of them;
/// these are two or three, spaced by the stage count, and they move.
///
/// There is deliberately no `Default`: a zero coefficient is `z^-1`, a one-sample delay
/// rather than a pass-through, so the neutral-looking value is not neutral.
#[derive(Clone, Copy, Debug)]
pub struct LatticeAllpass {
    a: f32,
    z: f32,
}

impl LatticeAllpass {
    pub fn new(break_hz: f32, sample_rate: f32) -> Self {
        Self {
            a: Self::coefficient_for(break_hz, sample_rate),
            z: 0.0,
        }
    }

    /// The coefficient that puts the quarter-turn crossing at `break_hz`.
    ///
    /// Public and separate from [`set_break`](Self::set_break) because a cascade sweeps as
    /// one: every section shares a break frequency, so the `tan` is worth computing once
    /// for the chain rather than once for each of up to a dozen.
    ///
    /// The clamp is the one
    /// [`OnePoleLp::set_cutoff`](crate::primitives::magnitude::OnePoleLp::set_cutoff) uses, and
    /// here it holds off both ends rather than one: the pole sits at `-a`, so a break at DC
    /// drives it to `z = 1` and a break at Nyquist to `z = -1`.
    pub fn coefficient_for(break_hz: f32, sample_rate: f32) -> f32 {
        let fb = break_hz.clamp(1.0, sample_rate * 0.49);
        let t = (PI * fb / sample_rate).tan();
        (t - 1.0) / (t + 1.0)
    }

    pub fn set_break(&mut self, break_hz: f32, sample_rate: f32) {
        self.a = Self::coefficient_for(break_hz, sample_rate);
    }

    /// Set the coefficient directly, from
    /// [`coefficient_for`](Self::coefficient_for).
    pub fn set_coefficient(&mut self, a: f32) {
        self.a = a.clamp(-0.9999, 0.9999);
    }

    pub fn coefficient(&self) -> f32 {
        self.a
    }

    pub fn reset(&mut self) {
        self.z = 0.0;
    }

    #[inline(always)]
    pub fn process(&mut self, x: f32) -> f32 {
        let v = x - self.a * self.z;
        let y = self.a * v + self.z;
        self.z = v;
        y
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::f32::consts::TAU;

    const SR: f32 = 48_000.0;

    /// Probe frequencies, every one a whole divisor of [`SR`], so a correlation over whole
    /// cycles leaks nothing into the next bin and the tolerances can stay tight.
    const PROBES: [f32; 7] = [100.0, 200.0, 500.0, 1_000.0, 2_000.0, 4_000.0, 8_000.0];

    /// Gain and signed phase shift at `freq`, the latter in turns, by one DFT bin.
    ///
    /// For `y = A sin(w t + phi)` the correlations of the output against `sin(w t)` and
    /// `cos(w t)` over N whole cycles are `A N cos(phi) / 2` and `A N sin(phi) / 2`, so the
    /// angle falls out of one `atan2` and the gain out of the magnitude. The first half of
    /// the run is discarded, because the filter starts at rest.
    ///
    /// Phase comes from the sample index modulo one cycle rather than from `TAU * freq * t`.
    /// The running form reaches several hundred thousand radians by the end of a 100 Hz run,
    /// where an f32 cannot resolve a hundredth of one and the measurement is noise.
    fn response(process: &mut dyn FnMut(f32) -> f32, freq: f32) -> (f32, f32) {
        let per_cycle = (SR / freq) as usize;
        assert_eq!(
            per_cycle as f32 * freq,
            SR,
            "{freq} Hz is not a whole divisor of {SR}"
        );
        let n = per_cycle * 64;
        let turns = |k: usize| (k % per_cycle) as f32 / per_cycle as f32;
        for k in 0..n {
            process((TAU * turns(k)).sin());
        }
        let (mut re, mut im) = (0.0f64, 0.0f64);
        for k in n..2 * n {
            let w = TAU * turns(k);
            let y = f64::from(process(w.sin()));
            re += y * f64::from(w.cos());
            im += y * f64::from(w.sin());
        }
        let gain = (re.hypot(im) / (n as f64 * 0.5)) as f32;
        let shift = (re.atan2(im) / core::f64::consts::TAU) as f32;
        (gain, shift)
    }

    #[test]
    fn the_magnitude_is_unity_wherever_the_phase_is() {
        for probe in PROBES {
            let mut ap = LatticeAllpass::new(1_000.0, SR);
            let (gain, shift) = response(&mut |x| ap.process(x), probe);
            println!("{probe:>6} Hz: gain {gain:.4}, shift {shift:+.4} turns");
            assert!((gain - 1.0).abs() < 0.01, "{probe} Hz came out at {gain}");
        }
    }

    #[test]
    fn the_break_frequency_is_where_the_phase_is_a_quarter_turn() {
        for probe in PROBES {
            let mut ap = LatticeAllpass::new(probe, SR);
            let (_, shift) = response(&mut |x| ap.process(x), probe);
            println!("break at {probe:>6} Hz sits at {shift:+.4} turns");
            assert!(
                (shift + 0.25).abs() < 0.005,
                "break at {probe} Hz lags {shift} turns, not a quarter"
            );
        }
    }

    /// The fact a phaser is built on, and the reason the notch is a notch rather than a
    /// mute: two octaves either side of the break the pair is back near the dry sum of two.
    #[test]
    fn two_sections_cancel_the_dry_at_the_break_and_nowhere_near_it() {
        const BREAK: f32 = 1_000.0;
        let depth = |freq: f32| {
            let mut pair = [LatticeAllpass::new(BREAK, SR); 2];
            let mut summed = |x: f32| x + pair.iter_mut().fold(x, |s, ap| ap.process(s));
            response(&mut summed, freq).0
        };
        let (below, at_break, above) = (depth(250.0), depth(BREAK), depth(4_000.0));
        println!("notch at {BREAK} Hz: 250 Hz {below:.3}, break {at_break:.4}, 4 kHz {above:.3}");
        assert!(at_break < 0.02, "no null at the break: {at_break}");
        assert!(below > 1.5, "250 Hz should sum towards two, got {below}");
        assert!(above > 1.5, "4 kHz should sum towards two, got {above}");
    }

    /// The break sweeps six octaves twice a second under a steady tone and the level does
    /// not move, which is the claim a listener can check.
    ///
    /// It is not a test of the realisation. Direct form I passes this to the same digits at
    /// two hertz, so a mutation to one goes unnoticed here; the rates that separate them are
    /// in `--bin phaser`.
    #[test]
    fn sweeping_the_break_does_not_move_the_level() {
        let mut ap = LatticeAllpass::new(1_000.0, SR);
        let per_cycle = 48;
        let (mut in_sq, mut out_sq) = (0.0f64, 0.0f64);
        for k in 0..SR as usize {
            let octaves = 3.0 * (TAU * 2.0 * k as f32 / SR).sin();
            ap.set_break(1_000.0 * 2.0f32.powf(octaves), SR);
            let x = (TAU * (k % per_cycle) as f32 / per_cycle as f32).sin();
            let y = ap.process(x);
            in_sq += f64::from(x) * f64::from(x);
            out_sq += f64::from(y) * f64::from(y);
        }
        let ratio = (out_sq / in_sq).sqrt();
        println!("rms ratio through a sweeping allpass: {ratio:.5}");
        assert!(
            (ratio - 1.0).abs() < 0.02,
            "the sweep moved the level to {ratio}"
        );
    }
}
