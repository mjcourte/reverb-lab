//! The Phaser: an allpass cascade and nothing else.
//!
//! | file | what |
//! | --- | --- |
//! | `help` | hover text for the controls this plugin alone shows |
//! | `notch` | the cascade's own setting, and the curve it draws |
//! | `panel` | the panel, and the editor that opens it |
//! | `params` | the controls, and what they resolve to |
//! | `plugin` | what the host loads, and what it does to a block |
//! | `presets` | the named starting points |
//!
//! `README.md`.

pub(crate) mod help;
mod notch;
mod panel;
mod params;
mod plugin;
mod presets;
#[cfg(test)]
mod tests;

pub use notch::{configure, notch_setting, notch_trace, NotchSetting, NotchTrace, SCOPE_CYCLES};
pub(crate) use panel::MIN_SIZE;
pub use panel::{default_state, panel};
pub use params::PhaserParams;
pub use plugin::BitShopPhaser;
pub use presets::{Preset, PRESETS};
