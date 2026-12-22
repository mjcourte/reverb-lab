//! The Micropitch: only the detuner.
//!
//! | file | what |
//! | --- | --- |
//! | `help` | hover text for the controls this plugin alone shows |
//! | `panel` | the panel, and the editor that opens it |
//! | `params` | what the controls resolve to |
//! | `plugin` | what the host loads |
//! | `presets` | the named starting points |
//! | `voices` | what the detune voices resolve to |
//!
//! `README.md`.

pub(crate) mod help;
mod panel;
mod params;
mod plugin;
mod presets;
#[cfg(test)]
mod tests;
mod voices;

pub use crate::params::micropitch::VOICES;
pub(crate) use panel::MIN_SIZE;
pub use panel::{default_state, panel};
pub use params::MicropitchParams;
pub use plugin::BitShopMicropitch;
pub use presets::{Preset, PRESETS};
pub use voices::{configure, voice_setting, VoiceSetting};
