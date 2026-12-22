//! The Cascade: a reverb whose own resonances ring longer than the rest of it.
//!
//! | file | what |
//! | --- | --- |
//! | `help` | hover text for the controls this plugin alone shows |
//! | `panel` | the panel, and the editor that opens it |
//! | `params` | the controls |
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
pub use params::CascadeParams;
pub use plugin::BitShopCascade;
pub use presets::{Preset, PRESETS};
