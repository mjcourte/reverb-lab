//! The two text styles the panels use beside the primary one, and the hover text.
//!
//! Separated from the primary by size rather than by colour: egui's `.weak()` is about
//! 45 % of the text colour, which on this ground is grey on grey.

use super::super::metrics::{END_SIZE, SECONDARY_SIZE};

/// Explanatory text at a size and contrast that can actually be read. See SECONDARY_SIZE.
pub(crate) fn secondary(ui: &egui::Ui, text: &str) -> egui::RichText {
    egui::RichText::new(text)
        .size(SECONDARY_SIZE)
        .color(ui.visuals().text_color())
}

/// Dimmer and smaller than `secondary`, for text that should be readable but never read
/// first: the knob end values, which are a scale rather than a value.
pub(crate) fn tertiary(ui: &egui::Ui, text: &str) -> egui::RichText {
    egui::RichText::new(text)
        .size(END_SIZE)
        .color(ui.visuals().weak_text_color())
}

/// Attach a parameter's explanation to a whole control row.
///
/// On the row rather than on the label, so hovering the control explains it too, the
/// label is the smaller target and not the one the hand is already heading for.
///
/// Silent when a parameter has no entry. The test that would otherwise belong here lives
/// beside the table in `help`, where it can see every parameter the host knows about
/// rather than only the ones some call site happened to reach.
pub(crate) fn explain(response: egui::Response, name: &str) {
    if let Some(text) = crate::help::help(name) {
        // Both, because a greyed-out control is the one a reader most wants explained and
        // `on_hover_text` alone says nothing once a widget stops being interactive.
        response.on_hover_text(text).on_disabled_hover_text(text);
    }
}
