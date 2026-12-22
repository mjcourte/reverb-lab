//! The Reverb: the tail, and nothing in front of it.
//!
//! | file | what |
//! | --- | --- |
//! | `panel` | the panel, and the editor that opens it |
//! | `params` | what the controls resolve to |
//! | `plugin` | what the host loads |
//! | `presets` | the named starting points |
//!
//! `README.md`.

mod panel;
mod params;
mod plugin;
pub(crate) mod presets;
#[cfg(test)]
mod tests;

pub(crate) use panel::MIN_SIZE;
pub use panel::{default_state, panel};
pub use params::ReverbParams;
pub use plugin::BitShopReverb;
