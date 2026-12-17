//! How fast a control is allowed to move.

/// Gain controls are smoothed per sample; structural controls (delay times, decay,
/// size, filter cutoffs) are applied once per block, which is inaudible for them and
/// keeps transcendentals out of the inner loop.
pub(crate) const GAIN_SMOOTH_MS: f32 = 20.0;
