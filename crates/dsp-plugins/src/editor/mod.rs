//! The plugin editor: the widgets every front end draws with, and the Lab's own panel.
//!
//! | file | what |
//! | --- | --- |
//! | `metrics` | every size the panels lay out against |
//! | `theme` | every colour, and the `Visuals` the panels read them through |
//! | `bands` | a row of reduction bars, one a band, for a device that moves gain per frequency |
//! | `chrome` | the window, the ground, and the box a run of rows sits in |
//! | `diagram` | the delay line picture: where each arrival lands |
//! | `lfo` | the box every oscillator is drawn in: its targets, its rate, its picture, its wave |
//! | `layout` | a row of sections ending level, a centred run, and a grid that labels its edges |
//! | `widgets` | the controls a parameter gets |
//! | `lab` | the Lab's panel, and the editor that opens it |
//! | `meter` | a level, a reduction, a difference: one bar in a knob's cell, or a detector's two |
//! | `scope` | the modulation picture |
//! | `sweep` | the sweep picture |
//! | `taps` | a tap engine's box, its medium and its sweep, for any panel that nests one |
//! | `tremolo` | a tremolo's bands and its cycle, for any panel that nests one |
//! | `micropitch` | a micropitch's voices and their wobble, for any panel that nests one |
//! | `userbank` | the player's own presets, saved and recalled |
//!
//! `README.md`.

// No `use egui`: the extern prelude already resolves `egui::`. The crate stays a direct
// dependency for its `default_fonts` feature, which nothing else in the graph turns on.
// See the note in Cargo.toml, and ADR-0021 for what its absence looks like.

mod bands;
mod chrome;
mod diagram;
mod lab;
mod layout;
mod lfo;
mod meter;
mod metrics;
mod micropitch;
pub(crate) mod repaint;
mod scope;
mod sweep;
mod taps;
mod theme;
mod tremolo;
mod userbank;
mod widgets;

pub(crate) use lab::MIN_SIZE as LAB_MIN_SIZE;
pub use lab::{create, default_state, LabApp, LabTab};
pub use userbank::UserBank;

pub(crate) use bands::{band_meters, BandMeters};
pub(crate) use chrome::{chrome, measuring, section, title, while_measuring};
pub(crate) use diagram::{delay_line, Axis, Diagram, Line, Mark};
#[cfg(test)]
pub(crate) use lab::{dynamics_engaged, stages_in_path};
pub(crate) use lab::{late_lfo, layout};
pub(crate) use layout::{centred, section_row};
pub(crate) use layout::{grid_row, knob_grid, Edge, Grid};
pub(crate) use lfo::{lfo_body, Osc, Wave, LFO};
pub(crate) use meter::{meter, meter_pair, Detector, MeterOrigin};
pub(crate) use metrics::{cells, PRESET_MENU_NARROW, PRESET_MENU_WIDTH, SCOPE_KNOB_GAP};
pub(crate) use micropitch::{pitch_lfo, pitch_voices};
pub(crate) use scope::{lfo_cycle, scope, Scope, Trace, SCOPE_POINTS};
pub(crate) use sweep::{sweep_view, Sweep, SweepVoice};
pub(crate) use taps::{engine_body, engine_box, engine_medium, engine_mod};
pub(crate) use theme::{tinted, visuals, Tint};
pub(crate) use tremolo::{trem_bands, trem_lfo};
pub(crate) use userbank::user_bank_row;
pub(crate) use widgets::{
    choice, choice_row, group, knob, knob_cell, knob_enabled, knob_from_top, knob_linked, knob_row,
    knob_switched, knobs, output_mode, picker, pills, preset_menu, preset_menu_headed, quad, steps,
    toggle, uncaptioned, voice_quad, KnobCell, QuadDial, QuadFit, KNOB_WIDTH,
};

// Reached only by a front end's own tests, which measure a layout rather than model it.
#[cfg(test)]
pub(crate) use chrome::{clear_panel_widths, panel_widths};
#[cfg(test)]
pub(crate) use metrics::PANEL_GAP;
#[cfg(test)]
pub(crate) use micropitch::detune_trace;
#[cfg(test)]
pub(crate) use tremolo::{gain_trace, TREM_SCOPE_CYCLES};
