//! The Multitap Delay: one line, read from four places.
//!
//! | file | what |
//! | --- | --- |
//! | `panel` | the panel, and the editor that opens it |
//! | `params` | the controls, and what they resolve to |
//! | `plugin` | what the host loads, and what it does to a block |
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
pub use params::{multitap_setting, MultitapParams, TapCross, TapEngine, TapMedium, TapSweep};
pub use plugin::BitShopMultitap;
pub use presets::{Preset, PRESETS};

// The Mega Delay is two of this engine side by side, so it draws this panel's sections and
// resolves through its setting rather than growing a second copy of either.
pub(crate) use panel::{engine_line, engine_medium, engine_mod, engine_taps, MIN_SIZE};
pub(crate) use params::{publish_engine_time, tap_engine_setting, MAX_DELAY_SECS};
// The delay line picture is drawn from what these two resolve, and the sketch of it in
// `headless/swatch.rs` belongs to no plugin.
pub(crate) use params::{engine_time, live_taps};
