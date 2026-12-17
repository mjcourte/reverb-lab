//! A push-pull transistor output stage: symmetric, hard, and it does not block.
//!
//! # Symmetry
//!
//! Two devices split the waveform between them, so the even orders cancel and what is left
//! is third and above. Against the tube's second harmonic that is the whole of the
//! difference between the two, and it is a measurement rather than a voicing: `--bin
//! character` prints both harmonics for both devices side by side.
//!
//! # Recovery
//!
//! A transistor stage driven into its rails has no accumulation worth modelling, and is
//! back within a fraction of a millisecond. The constants below are not zero, because a
//! token amount with a fast drain makes the difference between the two devices something
//! `blocking_ms` measures rather than something the code assumes by leaving the mechanism
//! out of one of them.

/// How fast the threshold comes down with drive.
///
/// Below 1, so the stage stays linear further up and then turns the corner over the
/// remaining distance: a harder clip to the same ceiling.
pub(super) const KNEE: f32 = 0.75;

/// How much harder the negative half is driven than the positive one.
///
/// Unity, which is what push-pull means: both halves saturate at the same level and the
/// even orders have nothing to come from.
pub(super) const ASYMMETRY: f32 = 1.0;

/// How far the operating point moves under conduction.
pub(super) const BIAS_DEPTH: f32 = 0.04;

/// How fast the coupling capacitor charges.
pub(super) const CHARGE_SECS: f32 = 0.2e-3;

/// How fast it drains.
pub(super) const DRAIN_SECS: f32 = 0.5e-3;
