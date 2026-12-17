//! What every plugin in the suite agrees on.
//!
//! Below the tiers, because all four reach for these: a range promises the bounds, the
//! tempo clamp respects them, and `prepare` allocates against them.

/// The vendor every front end in the suite reports to the host.
///
/// One copy, because a host groups plugins by it, and a suite that disagrees with itself
/// about its own vendor is listed twice.
pub const VENDOR_NAME: &str = "BitShop";

/// Delay-line allocation bound. Changing this reallocates on `initialize`, never in
/// `process`.
pub(crate) const MAX_DELAY_SECS: f32 = 2.0;

/// Pre-delay allocation bound, in milliseconds.
///
/// Both bounds sit at the root because all three tiers reach for them: a range promises
/// them, the tempo clamp respects them, and `prepare` allocates against them. A range that
/// outgrew one would ask in `process` for memory nobody reserved.
pub(crate) const MAX_PREDELAY_MS: f32 = 500.0;
