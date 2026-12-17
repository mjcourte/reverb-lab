//! The plugin editor: the widgets every front end draws with, and the Lab's own panel.
//!
//! | file | what |
//! | --- | --- |
//! | `metrics` | every size, and the height model the window comes from |
//! | `layout` | a row of sections ending level, and a centred run |
//! | `widgets` | the controls a parameter gets, and the frame they are drawn in |
//! | `lab` | the Lab's panel, and the editor that opens it |
//! | `knob` | the knob, and the rows it packs into |
//! | `meter` | the input and output bars |
//! | `scope` | the modulation picture |
//! | `sweep` | the sweep picture |
//! | `userbank` | the player's own presets, saved and recalled |
//!
//! `README.md`.

// No `use egui`: the extern prelude already resolves `egui::`. The crate stays a direct
// dependency for its `default_fonts` feature, which nothing else in the graph turns on.
// See the note in Cargo.toml, and ADR-0021 for what its absence looks like.

mod knob;
mod lab;
mod layout;
mod meter;
mod metrics;
mod scope;
mod sweep;
mod userbank;
mod widgets;

pub use lab::{create, default_state, LabApp};
pub use userbank::UserBank;

pub(crate) use knob::{
    knob, knob_enabled, knob_linked, knob_switched, knobs, KNOB_CELL_HEIGHT, KNOB_WIDTH,
};
pub(crate) use lab::{late_mod_traces, layout};
pub(crate) use layout::{centred, section_row};
pub(crate) use meter::{meter, MeterOrigin};
pub use metrics::WINDOW;
pub(crate) use metrics::{
    cell_width, cells, PRESET_MENU_WIDTH, ROW_SPACING, SCOPE_HEIGHT, SCOPE_KNOB_GAP, SCOPE_WIDTH,
    SHAPE_KNOBS,
};
pub(crate) use scope::{lfo_cycle, scope, Trace, SCOPE_POINTS};
pub(crate) use sweep::{sweep_picture, SweepVoice};
pub(crate) use userbank::user_bank_row;
pub(crate) use widgets::{
    choice, choice_row, chrome, grid_row, group, measuring, picker, section, steps, title, toggle,
    while_measuring,
};

// Reached only by a front end's own tests, which measure a layout rather than model it.
#[cfg(test)]
pub(crate) use metrics::PANEL_GAP;
#[cfg(test)]
pub(crate) use widgets::{clear_panel_widths, panel_widths};
