//! The Dual Delay: two delay lines, a medium and a sweep.
//!
//! | file | what |
//! | --- | --- |
//! | `params` | the controls, and the one setting they resolve to |
//! | `plugin` | what the host loads, and what it does to a block |
//! | `panel` | the panel, and the editor that opens it |
//! | `presets` | the named starting points |
//!
//! `README.md`.

mod panel;
mod params;
mod plugin;
mod presets;
#[cfg(test)]
mod tests;

pub use panel::{default_state, panel};
pub use params::DelayParams;
pub use plugin::BitShopDelay;
pub use presets::{Preset, PRESETS};

pub(crate) use panel::MIN_SIZE;
pub(crate) use params::shape_name;
