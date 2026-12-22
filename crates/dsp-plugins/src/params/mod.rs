//! The parameter groups a front end composes, and the whole set the Lab registers.
//!
//! | file | what |
//! | --- | --- |
//! | `early` | what surrounds the delay stage: its input focus, its mute, its levels and the feeds around it |
//! | `late` | the network, its tail, and what reaches it |
//! | `dynamics` | the gate, the expander and the limiter |
//! | `output` | the blend, the channel menu, the post filters and the output level |
//! | `output_mode` | Insert or Send and what Insert had before Send |
//! | `taps` | a tap engine: a line, its four-tap grid, its medium and its sweep |
//! | `tremolo` | a tremolo's cycle: its rate, depth, offsets and shape |
//! | `feeds` | what the pitch voices and the tremolo are fed and what they feed |
//! | `micropitch` | a micropitch's voices and the wobble they share |
//! | `partials` | the loop that lengthens a tail and feeds voices of it back, and voices at intervals of what a network is fed |
//! | `lab` | the whole set, as the Lab registers it |
//! | `smoothing` | how fast a control is allowed to move |
//!
//! A group is the unit a front end composes: it owns the ones it shows and holds the rest
//! at their defaults, and `#[nested]` inlines each group's fields without prefixing their
//! ids, so regrouping cannot change what a saved project reads back (ADR-0053). A group no
//! front end can own in part is doing half the job of being a group.
//!
//! `../../README.md`.

mod dynamics;
mod early;
mod feeds;
mod lab;
mod late;
pub(crate) mod micropitch;
mod output;
mod output_mode;
mod partials;
mod smoothing;
pub(crate) mod taps;
#[cfg(test)]
mod tests;
mod tremolo;

pub use dynamics::{DynamicsGroup, GateGroup, LimiterGroup};
pub use early::{EarlyGroup, EarlyMixGroup, RoutingGroup};
pub use feeds::InsertFeedGroup;
pub use lab::LabParams;
pub(crate) use late::{network_damping_param, network_decay_param, wave_shape};
pub use late::{
    ContinuumGroup, LateGroup, LateMixGroup, MonitorGroup, NetworkShapeGroup, TailGroup,
};
pub(crate) use micropitch::pitch_setting;
pub use micropitch::MicropitchGroup;
pub use output::OutputGroup;
pub use output_mode::OutputMode;
pub(crate) use partials::{feedback_param, interval_level_param, interval_param, length_param};
pub use partials::{FeedInterval, LateVoicesGroup, LengthenGroup, VoiceRow, MAX_FEEDBACK, REACH};
pub use taps::{TapCross, TapEngine, TapMedium, TapRefs, TapSweep};
pub(crate) use tremolo::tremolo_setting;
pub use tremolo::TremoloGroup;

pub(crate) use output::{audible_halves, output_gain_param};
pub(crate) use output_mode::SendTargets;
pub(crate) use smoothing::GAIN_SMOOTH_MS;

// Reached only by the engine's tests, which sweep these ranges rather than restate them.
#[cfg(test)]
pub(crate) use late::{LATE_SIZE_MAX, LATE_SIZE_MIN};
#[cfg(test)]
pub(crate) use output::POST_LP_MIN_HZ;
