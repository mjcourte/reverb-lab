//! The Tremolo: an oscillator on the gain, and the amplifier it drives.
//!
//! | file | what |
//! | --- | --- |
//! | `cycle` | the gain cycle's own setting, and the trace it draws |
//! | `help` | hover text for the controls this plugin alone shows |
//! | `panel` | the panel, and the editor that opens it |
//! | `params` | the controls, and what they resolve to |
//! | `plugin` | what the host loads, and what it does to a block |
//! | `presets` | the named starting points |
//!
//! `README.md`.

mod cycle;
pub(crate) mod help;
mod panel;
mod params;
mod plugin;
mod presets;
#[cfg(test)]
mod tests;

pub use cycle::{cycle_setting, gain_trace, CycleSetting, GainTrace, MEDIA, SCOPE_CYCLES};
pub(crate) use panel::MIN_SIZE;
pub use panel::{default_state, panel};
pub use params::TremoloParams;
pub use plugin::BitShopTremolo;
pub use presets::{Preset, PRESETS};
