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
mod medium;
mod network;
mod output;
mod routing;
mod sweep;
mod taps;
#[cfg(test)]
mod tests;

use crate::front;

/// Every table there is.
///
/// The components first and the plugins after, which decides the order of a search whose
/// answers are unique anyway; `tests.rs` is what keeps them unique. A plugin with no entry
/// here shows nothing another plugin does not show too.
const TABLES: [fn(&str) -> Option<&'static str>; 17] = [
    ducker::help,
    gate::help,
    line::help,
    medium::help,
    network::help,
    output::help,
    routing::help,
    sweep::help,
    taps::help,
    front::flutter::help::help,
    front::mega::help::help,
    front::micropitch::help::help,
    front::modulation::help::help,
    front::phaser::help::help,
    front::ring::help::help,
    front::spring::help::help,
    front::tremolo::help::help,
];

/// The hover text for a control, by its display name.
///
/// Deliberately not a range or a unit: the slider shows both, and repeating them here
/// would only give two places to get them wrong.
pub fn help(name: &str) -> Option<&'static str> {
    TABLES.iter().find_map(|table| table(name))
}
