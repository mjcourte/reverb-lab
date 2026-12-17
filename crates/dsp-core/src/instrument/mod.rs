//! One instrument assembled from the components, and what it can be set to.
//!
//! [`engine`] is the chain, and the only module in this crate allowed to know the order
//! of the stages (`README.md`). [`settings`] is what that chain is set to, [`presets`] are
//! named settings, and [`regions`] names volumes in the space the settings span.
//!
//! [`tank`] is the exception to "a component knows nothing about the chain": the pair of
//! amplifier stages that bookend the network is an arrangement rather than a part, and it
//! names a guitar amplifier, so it belongs in the tier that is allowed to
//! (`tank/README.md`).

pub mod engine;
pub mod presets;
pub mod regions;
pub mod settings;
pub mod spring_tank;
pub mod tank;
