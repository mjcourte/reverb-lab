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
