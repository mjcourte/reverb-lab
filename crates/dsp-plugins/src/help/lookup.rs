//! The search: every table there is, and the one name a control is found by.

use super::{ducker, gate, line, medium, network, output, partials, routing, sweep, taps};
use crate::front;

/// Every table there is.
///
/// The components first and the plugins after, which decides the order of a search whose
/// answers are unique anyway; `tests.rs` is what keeps them unique. A plugin with no entry
/// here shows nothing another plugin does not show too.
pub(super) const TABLES: [fn(&str) -> Option<&'static str>; 22] = [
    ducker::help,
    gate::help,
    line::help,
    medium::help,
    network::help,
    output::help,
    partials::help,
    routing::help,
    sweep::help,
    taps::help,
    front::flutter::help::help,
    front::mega::help::help,
    front::micropitch::help::help,
    front::modulation::help::help,
    front::phaser::help::help,
    front::ring::help::help,
    front::settle::help::help,
    front::voicing::help::help,
    front::cascade::help::help,
    front::character::help::help,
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
