//! Stereo: how far apart a pair of channels is.
//!
//! One figure over a whole capture rather than a profile over time, and a comparison: it
//! says whether two captures differ in width, not what either one's width means.

use crate::ir::Ir;

/// Stereo width in dB: the energy in the difference against the energy in the sum.
///
/// Zero is a pair of channels as far apart as they are alike, and a mono signal floors at
/// whatever the epsilon allows rather than at negative infinity. `skip` drops the head,
/// where a delay is still gliding and a detuner has not yet walked a cycle apart, so what
/// is left is the steady state the figure is about.
pub fn width_db(ir: &Ir, skip: usize) -> f32 {
    let skip = skip.min(ir.len());
    let energy = |f: fn(f32, f32) -> f32| -> f32 {
        ir.left[skip..]
            .iter()
            .zip(&ir.right[skip..])
            .map(|(l, r)| f(*l, *r) * f(*l, *r))
            .sum()
    };
    10.0 * ((energy(|l, r| l - r) + 1e-20) / (energy(|l, r| l + r) + 1e-20)).log10()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A pair whose right channel is the left at `gain`.
    fn pair(gain: f32) -> Ir {
        let left: Vec<f32> = (0..1_000).map(|k| (k as f32 * 0.1).sin()).collect();
        let right = left.iter().map(|x| x * gain).collect();
        Ir {
            left,
            right,
            sample_rate: 48_000.0,
        }
    }

    /// With the right at `g` times the left, the width is `20 log10(|1 - g| / |1 + g|)`.
    #[test]
    fn the_width_of_a_scaled_pair_is_its_closed_form() {
        assert!(width_db(&pair(0.0), 0).abs() < 1e-3);
        let want = 20.0 * (0.5f32 / 1.5).log10();
        assert!((width_db(&pair(0.5), 0) - want).abs() < 1e-3);
        assert!((width_db(&pair(-0.5), 0) + want).abs() < 1e-3);
        assert!(width_db(&pair(1.0), 0) < -100.0, "mono read as wide");
    }

    #[test]
    fn the_skipped_head_is_not_measured() {
        let mut ir = pair(0.5);
        let steady = width_db(&ir, 100);
        ir.left[..100].fill(10.0);
        ir.right[..100].fill(-10.0);
        assert_eq!(width_db(&ir, 100), steady);
        // Past the end is an empty capture rather than a panic.
        assert!(width_db(&ir, 5_000).abs() < 1e-3);
    }
}
