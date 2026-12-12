//! Shared checks for the macro controls.
//!
//! No `Macro` trait: the three macros have no polymorphic call site, different target
//! types, and `apply_to` arities that differ. What was duplicated was the testing.
//!
//! Directions are declared rather than inferred from the endpoints. Inference would pass
//! a leg that had reversed its meaning, by following it.

use std::fmt::Debug;

/// Which way a leg is expected to move as the macro's amount rises.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dir {
    /// Never decreases.
    Up,
    /// Never increases.
    Down,
    /// Never changes.
    Flat,
}

/// One sampled point of a macro: every leg, named, in a fixed order.
pub type Legs = Vec<(&'static str, f32)>;

/// Every leg moves monotonically, and in the direction declared for it.
///
/// Declared rather than inferred on purpose. Inferring the direction from the endpoints
/// would make the check weaker than the hand-written tests it replaces: a leg that
/// reversed its meaning entirely would still pass, because the inference would simply
/// follow it.
pub fn each_leg_moves_as_declared(
    macro_name: &str,
    steps: usize,
    expected: &[(&'static str, Dir)],
    sample: impl Fn(f32) -> Legs,
) {
    assert!(steps >= 2, "{macro_name}: too few steps to see a direction");
    let first = sample(0.0);
    assert_eq!(
        first.len(),
        expected.len(),
        "{macro_name}: {} legs sampled but {} declared — a leg without a declared \
         direction is unchecked, which is the failure this exists to prevent",
        first.len(),
        expected.len()
    );
    for (sampled, declared) in first.iter().zip(expected) {
        assert_eq!(
            sampled.0, declared.0,
            "{macro_name}: leg order differs between the sample and the table"
        );
    }

    let mut prev = first;
    for k in 1..=steps {
        let amount = k as f32 / steps as f32;
        let now = sample(amount);
        for (i, (name, dir)) in expected.iter().enumerate() {
            let (a, b) = (prev[i].1, now[i].1);
            // Scaled to the leg's own magnitude: a tolerance that suits a damping cutoff
            // in hertz is meaningless for a coefficient between 0 and 1.
            let tol = 1e-6 * a.abs().max(b.abs()).max(1.0);
            let ok = match dir {
                Dir::Up => b >= a - tol,
                Dir::Down => b <= a + tol,
                Dir::Flat => (b - a).abs() <= tol,
            };
            assert!(
                ok,
                "{macro_name}: leg `{name}` is declared {dir:?} but went {a} -> {b} at \
                 amount {amount}"
            );
        }
        prev = now;
    }
}

/// Every leg stays inside the range the engine it drives will accept.
///
/// A macro that asks for something the target clamps is not obviously broken — the clamp
/// catches it — but it means the macro's own curve is a lie past that point, and the
/// control stops doing anything before it reaches its end.
pub fn every_leg_stays_within(
    macro_name: &str,
    steps: usize,
    limits: &[(&'static str, f32, f32)],
    sample: impl Fn(f32) -> Legs,
) {
    for k in 0..=steps {
        let amount = k as f32 / steps as f32;
        let now = sample(amount);
        for (name, lo, hi) in limits {
            let value = now
                .iter()
                .find(|(n, _)| n == name)
                .unwrap_or_else(|| panic!("{macro_name}: no leg named `{name}`"))
                .1;
            assert!(
                value >= *lo && value <= *hi,
                "{macro_name}: leg `{name}` reached {value} at amount {amount}, outside \
                 the {lo}..={hi} its target accepts"
            );
        }
    }
}
