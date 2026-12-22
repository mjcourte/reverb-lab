//! The Multitap Delay: one line, read from four places.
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

pub use panel::{default_state, panel};
pub use params::{multitap_setting, MultitapParams};
pub use plugin::BitShopMultitap;
pub use presets::{Offered, Preset, OFFERED, PRESETS};

pub(crate) use panel::MIN_SIZE;
