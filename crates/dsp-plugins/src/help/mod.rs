//! Hover text for every control, one table per component.
//!
//! Keyed on the parameter's own `name()` rather than passed in at the call site, so
//! `every_parameter_explains_itself` can walk `param_map()` and fail with the names it
//! cannot find. Passing the text in would let a control with no explanation compile and
//! draw normally.
//!
//! A control several plugins show is explained once, beside the component they share: the
//! ducker, the output stage, the delay line. A control one plugin alone shows is explained
//! in that plugin's own `help.rs`, a table of the same shape. The two kinds are searched
//! together, so a name belongs to one table only, and `no_parameter_is_explained_twice`
//! is what holds that.
//!
//! Ranges and units belong to the slider, not here.

mod ducker;
mod gate;
mod line;
mod lookup;
mod medium;
mod network;
mod output;
mod partials;
mod routing;
mod sweep;
mod taps;
#[cfg(test)]
mod tests;

pub(crate) use lookup::help;
