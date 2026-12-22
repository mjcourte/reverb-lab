//! The Mono Delay: one line, read once.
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
mod presets;
#[cfg(test)]
mod tests;

pub(crate) use panel::MIN_SIZE;
pub use panel::{default_state, panel};
pub use params::MonoParams;
pub use plugin::BitShopMono;
pub use presets::{Preset, PRESETS};
