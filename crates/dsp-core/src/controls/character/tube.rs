//! A single-ended triode: asymmetric, soft, and it blocks.
//!
//! # Symmetry
//!
//! One tube does the whole waveform, so the two halves see different curvature and the
//! distortion that survives is mostly second order. That is the measurable half of what
//! separates this from a transistor stage, and `--bin character` reads it as the second
//! harmonic leading the third by about 30 dB.
//!
//! # Recovery
//!
//! Drive a triode past the point where the grid draws current and the coupling capacitor
//! charges. The operating point moves away from where the signal sits and takes the
//! capacitor's own time constant to come back, which is tens of milliseconds. That is
//! blocking distortion: a valve stage pushed hard goes momentarily quiet and loose after a
//! transient rather than simply louder. `a_tube_goes_on_blocking_for_tens_of_milliseconds`
//! is the measurement, and it reads the stage's incremental gain rather than its output,
//! for the reason that test's header gives.

/// How fast the threshold comes down with drive.
///
/// At 1 the threshold reaches zero at full drive and the shaper becomes plain `tanh`,
/// which is the softest member of the family. A tube is the soft end of the axis, so it
/// takes the whole of it.
pub(super) const KNEE: f32 = 1.0;

/// How much harder the negative half is driven than the positive one.
///
/// Driving one half harder and scaling it back leaves the small-signal gain at 1 on both
/// halves while the two saturate at different levels, which is where the second harmonic
/// comes from.
pub(super) const ASYMMETRY: f32 = 2.2;

/// How far the operating point moves under conduction.
pub(super) const BIAS_DEPTH: f32 = 0.45;

/// How fast the coupling capacitor charges.
pub(super) const CHARGE_SECS: f32 = 1.0e-3;

/// How fast it drains, which is the figure the effect is named for.
pub(super) const DRAIN_SECS: f32 = 40e-3;
