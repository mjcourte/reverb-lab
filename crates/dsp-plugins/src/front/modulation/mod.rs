//! The Modulation: chorus, vibrato and flange over one swept delay.
//!
//! | file | what |
//! | --- | --- |
//! | `help` | hover text for the controls this plugin alone shows |
//! | `panel` | the panel, and the editor that opens it |
//! | `params` | the controls, and what they resolve to |
//! | `plugin` | what the host loads, and what it does to a block |
//! | `presets` | the named starting points |
//! | `sweep` | the sweep's own setting, and the trace it draws |
//!
//! `README.md`.

pub(crate) mod help;
mod panel;
mod params;
mod plugin;
mod presets;
mod sweep;
#[cfg(test)]
mod tests;

pub(crate) use panel::MIN_SIZE;
pub use panel::{default_state, panel};
pub use params::ModulationParams;
pub use plugin::BitShopModulation;
pub use presets::{Preset, Voice, PRESETS};
pub use sweep::{sweep_setting, sweep_trace, SweepSetting, SweepTrace};
