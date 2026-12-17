//! The parameter groups a front end composes, and the whole set the Lab registers.
//!
//! | file | what |
//! | --- | --- |
//! | `early` | the delay stage: its lines, its taps, the feeds around it and the tremolo |
//! | `late` | the network, its tail, and what reaches it |
//! | `dynamics` | the gate, the expander and the limiter |
//! | `output` | the post filters, the output level and the detuner in front of them |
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
mod lab;
mod late;
mod output;
mod smoothing;
#[cfg(test)]
mod tests;

pub use dynamics::{DynamicsGroup, GateGroup, LimiterGroup};
pub use early::{EarlyGroup, EarlyMixGroup, RoutingGroup, TapsGroup, TremGroup};
pub use lab::LabParams;
pub use late::{
    ContinuumGroup, LateGroup, LateMixGroup, MonitorGroup, NetworkShapeGroup, TailGroup,
};
pub use output::{MicropitchGroup, OutputGroup};

pub(crate) use output::{audible_halves, output_gain_param};
pub(crate) use smoothing::GAIN_SMOOTH_MS;

// Reached only by the engine's tests, which sweep these ranges rather than restate them.
#[cfg(test)]
pub(crate) use late::{LATE_SIZE_MAX, LATE_SIZE_MIN};
#[cfg(test)]
pub(crate) use output::POST_LP_MIN_HZ;
