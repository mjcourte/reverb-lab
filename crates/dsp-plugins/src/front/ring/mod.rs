//! The Ring: one carrier, and the three effects it reaches.
//!
//! | file | what |
//! | --- | --- |
//! | `help` | hover text for the controls this plugin alone shows |
//! | `panel` | the panel, and the editor that opens it |
//! | `params` | the controls, and what they resolve to |
//! | `plugin` | what the host loads, and what it does to a block |
//! | `presets` | the named starting points |
//!
//! `README.md`.

pub(crate) mod help;
mod panel;
mod params;
mod plugin;
mod presets;
#[cfg(test)]
mod tests;

pub(crate) use panel::MIN_SIZE;
pub use panel::{default_state, panel};
pub use params::RingParams;
pub use plugin::BitShopRing;
pub use presets::{Preset, PRESETS};
