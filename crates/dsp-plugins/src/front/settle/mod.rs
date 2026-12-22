//! The Settle: a resonance suppressor, and a prototype of one.
//!
//! | file | what |
//! | --- | --- |
//! | `help` | hover text for the controls this plugin alone shows |
//! | `panel` | the panel, and the editor that opens it |
//! | `params` | what the controls set on the pair |
//! | `plugin` | what the host loads |
//! | `presets` | the named starting points |
//!
//! What it is still missing is in `README.md`.

pub(crate) mod help;
mod panel;
mod params;
mod plugin;
mod presets;
#[cfg(test)]
mod tests;

pub(crate) use panel::MIN_SIZE;
pub use panel::{default_state, panel};
pub use params::SettleParams;
pub use plugin::BitShopSettle;
pub use presets::{Preset, PRESETS};
