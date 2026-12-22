//! The Character: one medium and how hard it is driven, with nothing around it.
//!
//! | file | what |
//! | --- | --- |
//! | `chain` | the block and the medium's loss, which `play` and the tests both run |
//! | `help` | hover text for the controls this plugin alone shows |
//! | `panel` | the panel, and the editor that opens it |
//! | `params` | the controls |
//! | `plugin` | what the host loads, and what it does to a block |
//! | `presets` | the named starting points |
//!
//! `README.md`.

mod chain;
pub(crate) mod help;
mod panel;
mod params;
mod plugin;
mod presets;
#[cfg(test)]
mod tests;

pub(crate) use panel::MIN_SIZE;
pub use panel::{default_state, panel};
pub use params::CharacterParams;
pub use plugin::BitShopCharacter;
pub use presets::{Preset, PRESETS};
