//! A deterministic noise source for the stages that need one.
//!
//! Deterministic on purpose: a dither generator and a noise floor both have to be
//! measurable, and a test that reads a different figure every run cannot assert one. An
//! xorshift costs three shifts and is flat enough to be hiss.
#[derive(Clone, Debug)]
pub(super) struct Rng {
    state: u32,
}

impl Rng {
    pub(crate) const fn new(seed: u32) -> Self {
        // Zero is the xorshift's fixed point, so it is not allowed to be the seed.
        Self {
            state: if seed == 0 { 0x6d2b_79f5 } else { seed },
        }
    }

    /// Uniform on `-1..1`.
    #[inline]
    pub(crate) fn bipolar(&mut self) -> f32 {
        let mut x = self.state;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.state = x;
        // 24 bits into the mantissa, which is all a single-precision float has.
        ((x >> 8) as f32 / 8_388_608.0) - 1.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_noise_source_is_flat_enough_to_be_hiss_and_repeatable_enough_to_measure() {
        // Both properties the stages that use it depend on. A biased or correlated source
        // would make the dither a tone and the register's floor a hum.
        let mut a = Rng::new(0x1234_5678);
        let mut b = Rng::new(0x1234_5678);
        let n = 1 << 16;
        let (mut mean, mut power, mut corr, mut prev) = (0.0f64, 0.0f64, 0.0f64, 0.0f32);
        for k in 0..n {
            let v = a.bipolar();
            assert_eq!(v, b.bipolar(), "two streams from one seed diverged at {k}");
            assert!((-1.0..1.0).contains(&v), "{v} is outside -1..1");
            mean += v as f64;
            power += (v * v) as f64;
            corr += (v * prev) as f64;
            prev = v;
        }
        let mean = mean / n as f64;
        let power = power / n as f64;
        let corr = corr / n as f64 / power;
        assert!(mean.abs() < 0.01, "the source has a {mean:.4} offset");
        assert!(
            corr.abs() < 0.02,
            "neighbouring samples correlate at {corr:.4}"
        );
    }
}
