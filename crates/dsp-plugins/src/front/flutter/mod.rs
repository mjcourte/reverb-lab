//! The Flutter: a compressor with an oscillator inside its detector.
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
pub use params::FlutterParams;
pub use plugin::BitShopFlutter;
pub use presets::{Preset, PRESETS};
