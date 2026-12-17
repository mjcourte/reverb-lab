//! A first-order allpass whose unit delay is `k` samples long: the section a spring's
//! main chirp is made of. `../../effects/README.md` is why a spring needs its own
//! structure, and `README.md` is what distinguishes the three forms.
//!
//! ```text
//!           a + z^-k
//!   H(z) = ----------
//!          1 + a z^-k
//! ```
//!
//! # Why the stretch is the whole point
//!
//! A plain first-order allpass has group delay that falls monotonically from one end of
//! the band to the other — which end depends on the sign of `a`. Cascading those gives a
//! chirp whose frequency only ever slides one way across the whole band.
//!
//! Replacing the unit delay with a `k`-sample one compresses that curve into `k` lobes
//! between DC and Nyquist, so the group delay now has a **maximum at an interior
//! frequency** rather than at an edge. That maximum is what a real spring has, and
//! [`stretch_for`] places it. Cascading `M` of these lengthens the chirp without moving
//! the peak, because every section shares `k`.
//!
//! The stretch also multiplies the delay: one section holds `k` samples of state, so a
//! cascade reaches a spring's dispersion at a fraction of the section count a plain
//! cascade would need.
//!
//! Positive `a` puts the maximum at the lobe edge and negative `a` at DC; the spring's
//! main chirp wants the former, which is why nothing here defaults the sign.

/// The longest stretch a section will hold, and so the lowest peak it can place.
pub const MAX_STRETCH: usize = 64;

/// The stretch that puts the first group-delay maximum at `peak_hz`.
///
/// The lobes of the stretched curve sit at `sample_rate / (2k)` and its odd multiples, so
/// the first one lands on `peak_hz` when `k = sample_rate / (2 * peak_hz)`. The higher
/// lobes are real and audible, which is why a cascade built on this wants a lowpass at
/// the same frequency after it.
pub fn stretch_for(peak_hz: f32, sample_rate: f32) -> usize {
    if peak_hz <= 0.0 {
        return MAX_STRETCH;
    }
    let k = (sample_rate / (2.0 * peak_hz)).round() as isize;
    k.clamp(1, MAX_STRETCH as isize) as usize
}

/// The frequency a given stretch actually peaks at, which is not quite the one asked for
/// because `k` is whole samples.
pub fn peak_for(stretch: usize, sample_rate: f32) -> f32 {
    sample_rate / (2.0 * stretch.max(1) as f32)
}

#[derive(Clone, Debug)]
pub struct StretchedAllpass {
    a: f32,
    /// `k` samples of state, written as a ring so a section costs one read and one write
    /// whatever `k` is.
    z: [f32; MAX_STRETCH],
    stretch: usize,
    head: usize,
}

impl StretchedAllpass {
    pub fn new(a: f32, stretch: usize) -> Self {
        Self {
            a: a.clamp(-0.9999, 0.9999),
            z: [0.0; MAX_STRETCH],
            stretch: stretch.clamp(1, MAX_STRETCH),
            head: 0,
        }
    }

    pub fn set_coefficient(&mut self, a: f32) {
        self.a = a.clamp(-0.9999, 0.9999);
    }

    pub fn coefficient(&self) -> f32 {
        self.a
    }

    /// Changing the stretch clears the state: the ring's contents mean a different thing
    /// at a different length, and reading them back would be reading samples from the
    /// wrong places in time.
    pub fn set_stretch(&mut self, stretch: usize) {
        let k = stretch.clamp(1, MAX_STRETCH);
        if k != self.stretch {
            self.stretch = k;
            self.reset();
        }
    }

    pub fn stretch(&self) -> usize {
        self.stretch
    }

    pub fn reset(&mut self) {
        self.z = [0.0; MAX_STRETCH];
        self.head = 0;
    }

    /// The same lattice recursion as the first-order section, with the one-sample state
    /// replaced by the oldest entry of a `k`-long ring.
    #[inline(always)]
    pub fn process(&mut self, x: f32) -> f32 {
        let tail = self.z[self.head];
        let v = x - self.a * tail;
        let y = self.a * v + tail;
        self.z[self.head] = v;
        self.head += 1;
        if self.head >= self.stretch {
            self.head = 0;
        }
        y
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::f32::consts::TAU;

    const SR: f32 = 48_000.0;

    /// Magnitude at one frequency, by correlating over whole cycles.
    fn magnitude(ap: &mut StretchedAllpass, hz: f32) -> f32 {
        let n = (SR / hz).round() as usize * 64;
        for k in 0..n {
            ap.process((TAU * hz * k as f32 / SR).sin());
        }
        let (mut re, mut im) = (0.0f64, 0.0f64);
        for k in 0..n {
            let t = TAU * hz * k as f32 / SR;
            let y = ap.process(t.sin()) as f64;
            re += y * (t as f64).cos();
            im += y * (t as f64).sin();
        }
        (2.0 * (re * re + im * im).sqrt() / n as f64) as f32
    }

    /// Group delay in samples, from the phase slope between two close frequencies.
    fn group_delay(a: f32, stretch: usize, hz: f32) -> f32 {
        let phase = |f: f32| {
            let mut ap = StretchedAllpass::new(a, stretch);
            let n = (SR / f).round() as usize * 64;
            for k in 0..n {
                ap.process((TAU * f * k as f32 / SR).sin());
            }
            let (mut re, mut im) = (0.0f64, 0.0f64);
            for k in 0..n {
                let t = TAU * f * k as f32 / SR;
                let y = ap.process(t.sin()) as f64;
                re += y * (t as f64).cos();
                im += y * (t as f64).sin();
            }
            // `re` correlates with cos and so carries sin(phase), `im` the other way
            // round: the angle wanted is atan2(sin, cos), not the reverse. Taking them
            // the other way measures `pi/2 - phase`, which negates every slope.
            re.atan2(im)
        };
        let d = hz * 0.02;
        let (p0, p1) = (phase(hz - d), phase(hz + d));
        let mut dp = p1 - p0;
        while dp > core::f64::consts::PI {
            dp -= core::f64::consts::TAU;
        }
        while dp < -core::f64::consts::PI {
            dp += core::f64::consts::TAU;
        }
        (-dp / (TAU as f64 * 2.0 * d as f64 / SR as f64)) as f32
    }

    /// It is an allpass at every stretch, which is the property the whole structure rests
    /// on: a hundred of these in a feedback loop must not change the level of anything.
    #[test]
    fn a_stretched_section_passes_every_frequency_at_the_level_it_arrived() {
        for stretch in [1usize, 2, 6, 17, 64] {
            for hz in [100.0f32, 600.0, 2_000.0, 4_800.0, 12_000.0] {
                let mut ap = StretchedAllpass::new(0.6, stretch);
                let m = magnitude(&mut ap, hz);
                assert!(
                    (m - 1.0).abs() < 0.02,
                    "stretch {stretch} at {hz} Hz came out at {m}"
                );
            }
        }
    }

    /// A stretch of one is exactly the plain first-order section.
    ///
    /// Not approximately: the ring is one entry long and the recursion is the same, so any
    /// difference would mean the ring indexing is wrong in a way the longer stretches
    /// would hide.
    #[test]
    fn a_stretch_of_one_is_the_plain_section() {
        use crate::primitives::allpass::LatticeAllpass;
        let mut plain = LatticeAllpass::new(1_000.0, SR);
        let a = plain.coefficient();
        let mut stretched = StretchedAllpass::new(a, 1);
        for k in 0..2_000 {
            let x = (k as f32 * 0.37).sin();
            assert_eq!(plain.process(x), stretched.process(x), "at sample {k}");
        }
    }

    /// The stretch puts a group-delay maximum inside the band, which a plain section
    /// cannot do.
    ///
    /// This is the reason the type exists. A plain first-order allpass is monotonic across
    /// the band; the whole of what the stretch buys is an interior peak, so the test
    /// compares against the peak frequency's neighbours on both sides.
    #[test]
    fn the_stretch_puts_a_group_delay_maximum_inside_the_band() {
        let stretch = stretch_for(4_000.0, SR);
        let peak = peak_for(stretch, SR);
        let a = 0.7;

        let at_peak = group_delay(a, stretch, peak * 0.97);
        let below = group_delay(a, stretch, peak * 0.3);
        let above = group_delay(a, stretch, peak * 1.6);

        assert!(
            at_peak > below * 1.5,
            "no rise to the peak: {below} at the bottom, {at_peak} at {peak} Hz"
        );
        assert!(
            at_peak > above * 1.5,
            "no fall past the peak: {at_peak} at {peak} Hz, {above} above"
        );
    }

    /// The peak lands where it was asked for.
    #[test]
    fn the_stretch_places_the_peak_where_it_was_asked_to() {
        for want in [2_000.0f32, 3_000.0, 4_400.0, 6_000.0] {
            let got = peak_for(stretch_for(want, SR), SR);
            let err = (got - want).abs() / want;
            assert!(err < 0.12, "asked {want} Hz, got {got} Hz");
        }
    }
}
