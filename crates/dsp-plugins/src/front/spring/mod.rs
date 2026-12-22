//! The Spring: a tank and the amplifier around it.
//!
//! | file | what |
//! | --- | --- |
//! | `help` | hover text for the controls this plugin alone shows |
//! | `panel` | the panel, and the editor that opens it |
//! | `params` | what the controls resolve to |
//! | `plugin` | what the host loads |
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
pub use params::SpringParams;
pub use plugin::BitShopSpring;
pub use presets::{Preset, PRESETS};
