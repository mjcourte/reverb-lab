//! One instrument assembled from the components, and what it can be set to.
//!
//! [`engine`] is the chain, and the only module in this crate allowed to know the order
//! of the stages (ADR-0044). [`settings`] is what that chain is set to, [`presets`] are
//! named settings, and [`regions`] names volumes in the space the settings span.

pub mod engine;
pub mod presets;
pub mod regions;
pub mod settings;
