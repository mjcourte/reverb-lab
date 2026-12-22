//! The controls a parameter gets.
//!
//! | file | what |
//! | --- | --- |
//! | `knob` | the dial, its cell, its gestures, a quad of four, and a caption over a run |
//! | `switch` | a bool as a switch, in a row or in a dial's corner |
//! | `select` | one of a set: segmented buttons, a drop-down, the preset menu |
//! | `text` | the styles the panels write in, and the hover text |
//!
//! Which primitive a parameter gets is the table in `../README.md`. All of them make the
//! host's begin/set/end gesture calls, so automation records every control, painted or not.
//! The window and the box a control sits in are `../chrome.rs`.

mod knob;
mod select;
mod switch;
mod text;

pub(crate) use knob::{
    group, knob, knob_cell, knob_enabled, knob_from_top, knob_linked, knob_row, knob_switched,
    knobs, quad, uncaptioned, voice_quad, KnobCell, QuadDial, QuadFit, END_HEIGHT,
    KNOB_CELL_HEIGHT, KNOB_DIAMETER, KNOB_TEXT_HEIGHT, KNOB_WIDTH,
};

// Reached only by the two tests that check a row's width against the model.
#[cfg(test)]
pub(crate) use knob::KNOBS_PER_ROW;
pub(crate) use select::{
    choice, choice_row, dropdown, dropdown_compact, output_mode, picker, pills, preset_menu,
    preset_menu_headed, steps, tabs,
};
pub(crate) use switch::toggle;
pub(crate) use text::{secondary, tertiary};
