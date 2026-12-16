//! The plugin editor.
//!
//! Laid out by signal flow rather than parameter id. `nice_plug_egui` ships only
//! `ParamSlider`, so there are four primitives here, and which one a parameter gets is a
//! rule nothing enforces:
//!
//! * `row` — a slider, for continuous parameters, where dragging is the point.
//! * `toggle` — a switch, for bools. Two states should not look like a range.
//! * `choice` — segmented buttons, for enums with exactly **two** options.
//! * `dropdown` — a combo box, for three or more. One row at any count, where segmented
//!   buttons wrap and a wrapped selector once pushed a section off the bottom.
//!
//! All four make the host's begin/set/end gesture calls, so automation records every
//! control, painted or not.
//!
//! Density and Decay sit side by side deliberately: Density drives six internal settings
//! and Decay is pointedly not one of them, so the independence is visible.
//!
//! ## Sizing
//!
//! Labels are added with `add_sized` at a fixed `LABEL_WIDTH` and every column is the same
//! computed `COLUMN_WIDTH`. Both rules exist because the first version picked widths by
//! eye and clipped the Tone column's sliders: `set_min_width` on an inner column cannot
//! widen the window, so content is cut off rather than the window growing to suit.

// No `use egui`: the extern prelude already resolves `egui::`. The crate stays a direct
// dependency for its `default_fonts` feature, which nothing else in the graph turns on —
// see the note in Cargo.toml, and ADR-0021 for what its absence looks like.
use nice_plug::context::gui::GuiContext;
use nice_plug::editor::dpi::LogicalSize;
use nice_plug::prelude::*;
use nice_plug_egui::{
    baseview, create_egui_editor, resizable_window::ResizableWindow, EguiEditor, EguiEditorState,
    EguiNiceSettings, Frame, NiceEguiApp, RepaintNotifier,
};
use std::sync::Arc;

use crate::front::lab;
use crate::{presets, Application, LabParams};

/// The knob and the scope, each in its own file.
///
/// What is left here is layout: what the panels are, how wide a column is, and the height
/// model that has to agree with both. Those two are *drawing* — their own geometry, no
/// stake in any of that — and they are what gets tuned by hand, so they are where a hand
/// can find them.
mod knob;
mod scope;
mod sweep;
mod userbank;

pub(crate) use knob::{
    dual_knob, knob, knob_enabled, knob_linked, knob_switched, knobs, KNOB_CELL_HEIGHT, KNOB_WIDTH,
};
pub(crate) use scope::{scope, Trace, SCOPE_POINTS};
pub(crate) use sweep::{sweep_picture, SweepVoice};
pub(crate) use userbank::user_bank_row;
pub use userbank::UserBank;

/// Widest label is "Bass Crossover"; this leaves room for it without wrapping.
const LABEL_WIDTH: f32 = 116.0;
const SLIDER_WIDTH: f32 = 150.0;

/// How wide a captioned button group may grow before it wraps.
///
/// The same width as the slider a selector stands in place of, so moving the caption above
/// the buttons took a whole `LABEL_WIDTH` off the column and changed nothing about how the
/// names themselves lay out. Narrowing it as well looked tidier on a panel of four short
/// words and turned the Lab's "Scatter (continuous)" into three stacked lines.
pub(crate) const CHOICE_WIDTH: f32 = SLIDER_WIDTH;
/// The switch pill. Narrow, because its whole job is to not look like a slider.
const TOGGLE_WIDTH: f32 = 36.0;
/// Half the row, less the two switches, their On/Off words and the gaps around them.
const PAIR_LABEL_WIDTH: f32 =
    0.5 * (PANEL_WIDTH - 2.0 * (TOGGLE_WIDTH + TOGGLE_STATE_WIDTH + 2.0 * ROW_SPACING));
/// Room for "Off", which is the wider of the two words.
const TOGGLE_STATE_WIDTH: f32 = 24.0;
/// Explanatory text: the notes, the subtitle, the map axis labels.
///
/// egui's own `.small().weak()` was the obvious thing to reach for and is wrong here on
/// both counts. `.weak()` is roughly 45 % of the text colour, which on this dark
/// background is grey on grey; `.small()` is about 9 pt. Those defaults suit a desktop
/// app read up close, not a plugin window across a desk on a second monitor. Secondary
/// text keeps the full text colour and separates itself by size alone.
const SECONDARY_SIZE: f32 = 11.5;
/// Inset between the window frame and anything drawn in it.
///
/// There was none, which is why the "R" of the title and every left-most character sat
/// against the edge. `i8` because that is what `egui::Margin` takes.
const WINDOW_MARGIN: i8 = 10;
const ROW_HEIGHT: f32 = 20.0;
pub(crate) const ROW_SPACING: f32 = 6.0;

/// The section panels: how far the rows sit inside one, how round its corners are, how
/// much of the ground shows through it, and the gap to the next panel down.
const PANEL_MARGIN: f32 = 8.0;
const PANEL_RADIUS: u8 = 6;
const PANEL_ALPHA: u8 = 150;
pub(crate) const PANEL_GAP: f32 = 10.0;

/// Between a panel title and whatever shares its row.
///
/// Enough that the heading and a control beside it read as two things rather than one run
/// of text, and not so much that a narrow front end's header stretches past its widest
/// section.
const TITLE_GAP: f32 = 14.0;
const PANEL_STROKE: f32 = 1.0;

const MONITOR_LABEL_WIDTH: f32 = 54.0;
const MONITOR_BUTTON_WIDTH: f32 = 48.0;

/// The caption over a group of knobs inside a panel.
const GROUP_CAPTION_HEIGHT: f32 = 13.0;

/// Size of the end labels under a knob and of the scope's axis figures. Smaller than
/// `SECONDARY_SIZE`, because two numbers under every knob is a lot of text and they are a
/// scale rather than a value. Here rather than in `knob`, where the rest of that geometry
/// went: the scope wants it too, and it is a typeface decision rather than a dimension.
const END_SIZE: f32 = 9.5;

/// What a panel costs a column beyond the rows inside it.
const PANEL_CHROME: f32 = 2.0 * PANEL_MARGIN + PANEL_GAP;
/// What a panel's frame adds across: its margin and its hairline stroke, both sides.
#[cfg(test)]
const PANEL_CHROME_X: f32 = 2.0 * (PANEL_MARGIN + PANEL_STROKE);

/// What one row actually needs, plus a little slack.
/// A row, measured rather than added up.
///
/// `ParamSlider` draws its value box at the width of the text in it, so a row is as wide
/// as its longest formatted value and no arithmetic here can know that. The widest in the
/// editor is "0.0 % of time" at 372.5 points; this is that, rounded up, and
/// `every_section_panel_is_the_same_width` is what notices when a new value outgrows it.
const PANEL_WIDTH: f32 = 378.0;

/// The four columns side by side, which is how wide the editor really is. The region map
/// is capped to it so the whole thing reads as one block rather than a wide strip under a
/// narrow one.
const COLUMNS: f32 = 4.0;
const COLUMNS_WIDTH: f32 = COLUMNS * COLUMN_WIDTH + (COLUMNS - 1.0) * ROW_SPACING;

/// A column is one panel wide. Nothing sits outside a panel any more, so these are the
/// same measurement seen from the two sides of the panel margin.
const COLUMN_WIDTH: f32 = PANEL_WIDTH + 2.0 * (PANEL_MARGIN + PANEL_STROKE);

/// What the layout needs: the columns, the margin now that it is real, and an allowance
/// for the two separators and a scrollbar. That allowance was 80 while it also stood in
/// for a margin that was never applied, so this figure is unchanged.
///
/// This sizes the window no longer. [`WINDOW`] does, and this is what gets checked against
/// it: a layout that outgrows the window has content off the edge of it, which
/// `the_layout_fits_the_window` fails on.
///
/// Nothing draws from these two: they are the layout model, and their only consumer is
/// the test that checks it fits the window. Keeping them out of `cfg(test)` keeps the
/// arithmetic beside the constants it is made of.
#[allow(dead_code)]
const CONTENT_WIDTH: u32 = (COLUMNS_WIDTH + 2.0 * WINDOW_MARGIN as f32) as u32;

/// The ground the whole editor is drawn on.
///
/// Flat. It was a 2-bit noise field baked in as a 2.9 MB PNG and uploaded as a seven
/// megabyte texture, which is gone for two reasons: the texture was cached for the life of
/// the editor and did not survive the graphics context being recreated, so a host that
/// reset the device left the editor on bare grey until it was reopened; and the artwork
/// was most of the binary.
///
/// The value is what the old missing-artwork fallback used, so this is the ground the
/// editor already fell back to whenever the file would not decode.
pub(crate) const GROUND: egui::Color32 = egui::Color32::from_gray(32);

/// The window the Lab opens at.
///
/// ADR-0032 made the background artwork decide this, because a photograph cannot be
/// resized without either softening it or leaving the window partly uncovered. ADR-0052
/// turned that around once the artwork was generated rather than photographed, and with
/// the ground now painted rather than decoded there is no artwork left to have an opinion:
/// this is simply the size the columns want.
///
/// `every_computed_window_is_a_fixed_point` is what holds it to that — the layout's own
/// measurement has to come back to these two numbers.
pub(crate) const WINDOW: (u32, u32) = (1672, 1080);
const WIDTH: u32 = WINDOW.0;
const HEIGHT: u32 = WINDOW.1;

/// One section heading: a label plus its spacing.
const HEADING_HEIGHT: f32 = 26.0;
/// The Notes block, which is one wrapped paragraph since R14 moved the other two onto
/// the controls they describe. At SECONDARY_SIZE rather than egui's
/// 9 pt small, which makes them taller as well as legible.
const NOTES_HEIGHT: f32 = 88.0;

/// What a column needs, from its row, knob-row and heading counts.
const fn column_height(
    rows: f32,
    knob_rows: f32,
    group_rows: f32,
    headings: f32,
    extra: f32,
) -> f32 {
    // `headings` counts sections, and every section is now a panel: its margins, its gap
    // to the next, and its heading. Leaving the panel out is what made the model read
    // 61 px short of the truth when the panels went in.
    rows * (ROW_HEIGHT + ROW_SPACING)
        + knob_rows * KNOB_CELL_HEIGHT
        + group_rows * (KNOB_CELL_HEIGHT + GROUP_CAPTION_HEIGHT)
        + headings * (HEADING_HEIGHT + PANEL_CHROME)
        + extra
}

/// Taller of two, since `f32::max` is not a `const fn`.
const fn taller(a: f32, b: f32) -> f32 {
    if a > b {
        a
    } else {
        b
    }
}

/// Every column is modelled, and the window takes the tallest.
///
/// It used to model only the column believed to be tallest, and that figure was wrong
/// three times — tempo sync put the Modulation heading off the bottom, micropitch left
/// the window 52 pixels short, and the region row below moved the lead from the third
/// column to the second, which is what prompted this. Modelling all three means a row
/// moving between columns cannot silently pick the wrong one.
///
/// The counts are not reasoned about and no longer need re-running by hand:
/// `the_column_counts_match_the_layout` reads this file and recounts them, so a row added
/// without updating these fails the suite rather than quietly resizing the window.
///
/// Knob rows are counted as rows of up to `KNOBS_PER_ROW`, one group at a time, because
/// each `knobs` block wraps on its own: two groups of two are two rows, not one.
///
/// Only the last column carries the Notes block. Every multi-row selector is one row
/// now that the enums are drop-downs, which is where the space for the delay rows came
/// from: Range was four rows, Channel Mode four, Mix Topology three.
const COLUMN_ROWS: [f32; 4] = [5.0, 3.0, 3.0, 1.0];
const COLUMN_KNOB_ROWS: [f32; 4] = [1.0, 2.0, 3.0, 2.0];
const COLUMN_GROUP_ROWS: [f32; 4] = [4.0, 3.0, 1.0, 0.0];
const COLUMN_HEADINGS: [f32; 4] = [1.0, 1.0, 4.0, 2.0];
/// The band across the top, which the section scan sees but no column holds.
#[cfg(test)]
const BAND_HEADINGS: f32 = 2.0;
/// The band: a heading, its knob rows, and the panel around them. One row, because the
/// feed matrix is drawn as a single run of knobs; it was briefly three, one per
/// destination, and the columns could not afford the height (R90).
#[cfg(test)]
const SIGNAL_PATH_ROWS: f32 = 1.0;
#[cfg(test)]
const BAND_HEIGHT: f32 = HEADING_HEIGHT + SIGNAL_PATH_ROWS * KNOB_CELL_HEIGHT + PANEL_CHROME;
const fn modelled(i: usize, extra: f32) -> f32 {
    column_height(
        COLUMN_ROWS[i],
        COLUMN_KNOB_ROWS[i],
        COLUMN_GROUP_ROWS[i],
        COLUMN_HEADINGS[i],
        extra,
    )
}
const COLUMN_1: f32 = modelled(0, 0.0);
const COLUMN_2: f32 = modelled(1, 0.0);
const COLUMN_3: f32 = modelled(2, 0.0);
const COLUMN_4: f32 = modelled(3, NOTES_HEIGHT);
const TALLEST_COLUMN: f32 = taller(taller(COLUMN_1, COLUMN_2), taller(COLUMN_3, COLUMN_4));
/// The preset row and its separator. The title row is not
/// counted here and never was; `SLACK` absorbs it.
///
/// The presets were a wrapped grid of fixed-width buttons, eighteen of them at
/// 118 pixels each, which ran to three rows inside this width — the 96 this held
/// before. One dropdown is one row: 20 for the row and 10 for the separator.
///
/// It also used to carry about 17 pixels for a margin that was never applied. That is
/// real now and counted in `CONTENT_HEIGHT` instead, so this no longer claims it.
const CHROME_HEIGHT: f32 = 32.0 + PANEL_CHROME;
/// Slack, because these are estimates of what egui will lay out and the cost of being a
/// little too tall is nothing while the cost of being short is a hidden section.
const SLACK: f32 = 40.0;
#[allow(dead_code)]
const CONTENT_HEIGHT: u32 =
    (TALLEST_COLUMN + CHROME_HEIGHT + SLACK + 2.0 * WINDOW_MARGIN as f32) as u32;

pub fn default_state() -> Arc<EguiEditorState> {
    // A logical size and an explicit zoom factor, so the state carries the host's
    // scaling rather than assuming pixels.
    EguiEditorState::from_size(LogicalSize::new(WIDTH as f64, HEIGHT as f64), 1.0)
}

/// A caption over a run of knobs that share a target, so the target is named once.
///
/// Modulation is the case that asks for it: Delay Depth, Delay Rate, Reverb Depth,
/// Reverb Rate, Matrix Depth and Matrix Rate repeat the target three times and the
/// quantity twice, and at `KNOB_WIDTH` the repeated half is what gets truncated away.
/// Captioned, the knobs read Depth and Rate under a heading that says what they modulate.
///
/// It saves height rather than costing it, which is not obvious. A caption is one line,
/// but a group is also a unit that wraps whole: three pairs fit two-per-row where six
/// loose knobs wrapped four-and-two, so Modulation loses a knob row and gains two
/// captions.
///
/// `wide` is the group's width in knobs, stated rather than measured because
/// `horizontal_wrapped` has to know how much room the group needs before its contents
/// are drawn — the same reason `knob` allocates an exact cell.
pub(crate) fn group(ui: &mut egui::Ui, title: &str, wide: usize, body: impl FnOnce(&mut egui::Ui)) {
    let width = wide as f32 * KNOB_WIDTH + (wide as f32 - 1.0) * ROW_SPACING;
    let cell = egui::vec2(width, KNOB_CELL_HEIGHT + GROUP_CAPTION_HEIGHT);
    ui.allocate_ui_with_layout(cell, egui::Layout::top_down(egui::Align::Center), |ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        ui.add_sized(
            [width, GROUP_CAPTION_HEIGHT],
            egui::Label::new(secondary(ui, title)).truncate(),
        );
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = ROW_SPACING;
            body(ui);
        });
    });
}

/// Dimmer and smaller than `secondary`, for text that should be readable but never read
/// first: the knob end values, which are a scale rather than a value.
fn tertiary(ui: &egui::Ui, text: &str) -> egui::RichText {
    egui::RichText::new(text)
        .size(END_SIZE)
        .color(ui.visuals().weak_text_color())
}

/// A group of segmented buttons for an enum parameter.
///
/// `nice_plug_egui` ships only `ParamSlider`, and a slider is a poor fit for a handful of
/// named choices: you cannot see the options without dragging through them. These are
/// ordinary egui selectable labels driven through `ParamSetter`, with the begin/set/end
/// gesture calls the host needs in order to record the change as automation.
/// `Enum::variants` supplies the names and `from_index` the values, so this works for any
/// enum parameter without naming its variants here.
///
/// The caption sits **above** the buttons rather than in a column beside them. A reserved
/// label column costs `LABEL_WIDTH` whether the word is "Mode" or "Interpolation", and on
/// a panel holding one selector and one knob that was most of the panel. Knobs have
/// captioned their own cell since they arrived; this is the same rule applied one widget
/// across, and it is why a selector no longer widens the panel it sits in.
///
/// Used where seeing every option at once beats opening a list to pick between them. Long
/// lists still go to `dropdown`: these buttons wrap, and a wrapped selector is what pushed
/// a section off the bottom of the window once already.
pub(crate) fn choice<T>(ui: &mut egui::Ui, label: &str, param: &EnumParam<T>, setter: &ParamSetter)
where
    T: Enum + PartialEq + Copy + 'static,
{
    let group = ui.vertical(|ui| {
        // Bounded so a long variant name wraps instead of widening the panel, and narrow
        // enough that four short names stack two by two rather than running out in a line.
        ui.set_max_width(CHOICE_WIDTH);
        ui.label(secondary(ui, label));
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = egui::Vec2::new(4.0, 3.0);
            let current = param.value();
            for (i, name) in T::variants().iter().enumerate() {
                let variant = T::from_index(i);
                if ui.selectable_label(current == variant, *name).clicked() {
                    setter.begin_set_parameter(param);
                    setter.set_parameter(param, variant);
                    setter.end_set_parameter(param);
                }
            }
        });
    });
    explain(group.response, param.name());
}

/// The same buttons as [`choice`], on one line with the caption, and never wrapped.
///
/// `choice` caps its width so that four long variant names stack two by two, which is
/// what a column of knobs wants. A two-variant switch in that form spends a whole row on
/// the wrap and buys nothing by it, so this is the form for those.
pub(crate) fn choice_row<T>(
    ui: &mut egui::Ui,
    label: &str,
    param: &EnumParam<T>,
    setter: &ParamSetter,
) where
    T: Enum + PartialEq + Copy + 'static,
{
    let group = ui.horizontal(|ui| {
        ui.label(secondary(ui, label));
        ui.spacing_mut().item_spacing = egui::Vec2::new(4.0, 3.0);
        let current = param.value();
        for (i, name) in T::variants().iter().enumerate() {
            let variant = T::from_index(i);
            if ui.selectable_label(current == variant, *name).clicked() {
                setter.begin_set_parameter(param);
                setter.set_parameter(param, variant);
                setter.end_set_parameter(param);
            }
        }
    });
    explain(group.response, param.name());
}

/// A captioned dropdown for an enum parameter, where [`choice`] would be a row of buttons.
///
/// Caption above rather than beside, unlike [`dropdown`], which is the Lab's row form and
/// wants a column of labels to line up with.
///
/// For a chooser whose variants are a *mode* rather than a voicing: the panel reads it once
/// when setting the patch up and then leaves it alone, so it is worth one line of height
/// rather than four. `choice` stays for the ones a hand moves about while listening — the
/// device list, where seeing all five at once is the point.
pub(crate) fn picker<T>(ui: &mut egui::Ui, label: &str, param: &EnumParam<T>, setter: &ParamSetter)
where
    T: Enum + PartialEq + Copy + 'static,
{
    // Horizontal, so a header grows sideways to take it rather than growing taller. A
    // caption stacked above its own control is a second row, and in a title bar that row
    // pushes every panel below it down the window.
    let group = ui.horizontal(|ui| {
        ui.label(secondary(ui, label));
        let current = param.value();
        let names = T::variants();
        let shown = names
            .iter()
            .enumerate()
            .find(|(i, _)| T::from_index(*i) == current)
            .map_or("", |(_, name)| *name);
        egui::ComboBox::from_id_salt(label)
            .selected_text(shown)
            .width(CHOICE_WIDTH)
            .show_ui(ui, |ui| {
                for (i, name) in names.iter().enumerate() {
                    let variant = T::from_index(i);
                    if ui.selectable_label(current == variant, *name).clicked() {
                        setter.begin_set_parameter(param);
                        setter.set_parameter(param, variant);
                        setter.end_set_parameter(param);
                    }
                }
            });
    });
    explain(group.response, param.name());
}

/// A group of segmented buttons for a small integer parameter.
///
/// A count is a choice and not a quantity you aim at, and `knob` cannot tell the
/// difference: it maps the whole travel onto the range, so four values sit a third of a
/// travel apart and reaching the next one takes a deliberate pull. That reads as a knob
/// that sticks, which is what Voices was before this.
///
/// Captioned above like `choice`, bounded like it, and for the same reasons. A handful of
/// values, not a range.
pub(crate) fn steps(ui: &mut egui::Ui, label: &str, param: &IntParam, setter: &ParamSetter) {
    let group = ui.vertical(|ui| {
        ui.label(secondary(ui, label));
        // One row, and no `CHOICE_WIDTH` cap on it. A count is a ruler: read along it and
        // the gap between two values is the distance between two marks, so a wrap puts the
        // last mark under the first and says the scale restarts there. Named choices are
        // the opposite — they wrap into a tidy grid, which is why `choice` keeps the cap
        // and this does not. The two shared one width because they looked alike.
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing = egui::Vec2::new(4.0, 3.0);
            let current = param.value();
            // Read off the parameter rather than passed in, so the buttons cannot offer a
            // value the host would clamp.
            for v in param.preview_plain(0.0)..=param.preview_plain(1.0) {
                if ui.selectable_label(current == v, v.to_string()).clicked() {
                    setter.begin_set_parameter(param);
                    setter.set_parameter(param, v);
                    setter.end_set_parameter(param);
                }
            }
        });
    });
    explain(group.response, param.name());
}

/// A row of controls that does not wrap, with blank space before the first.
///
/// [`knobs`] wraps at four, which is what a panel of knobs wants and what two callers
/// cannot have: the voice grid's rows are five columns wide and every column has to stay
/// under its own heading, and a row centred beneath a scope has exactly four with no way
/// to say where it should start. `lead` is that blank space, in points — it puts a row
/// under the voices rather than under the dry, and centres a row beneath a box wider than
/// itself.
pub(crate) fn grid_row(ui: &mut egui::Ui, lead: f32, body: impl FnOnce(&mut egui::Ui)) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        if lead > 0.0 {
            ui.add_space(lead);
        }
        body(ui);
    });
}

/// A bool parameter as a switch.
///
/// Bools were going through `row`, which meant a `ParamSlider`: a full-width track with
/// "On" or "Off" written in it, draggable, and looking exactly like the twenty continuous
/// controls around it. Nothing about it said *two states*. This is a switch — a pill with
/// a knob that slides — so a glance tells them apart.
///
/// Painted rather than assembled from widgets because egui has no switch, but the
/// gesture plumbing is the same as everywhere else: begin, set, end, so the host records
/// the change as automation.
pub(crate) fn toggle(ui: &mut egui::Ui, label: &str, param: &BoolParam, setter: &ParamSetter) {
    let row = ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = ROW_SPACING;
        ui.add_sized([LABEL_WIDTH, ROW_HEIGHT], egui::Label::new(label));
        toggle_switch(ui, param, setter);
    });
    explain(row.response, param.name());
}

/// The switch and its On/Off word, without a label: the part `toggle` and `toggle_pair`
/// share.
fn toggle_switch(ui: &mut egui::Ui, param: &BoolParam, setter: &ParamSetter) {
    let drawn = ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = ROW_SPACING;
        let on = param.value();
        let size = egui::vec2(TOGGLE_WIDTH, ROW_HEIGHT - 4.0);
        let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click());
        if response.clicked() {
            setter.begin_set_parameter(param);
            setter.set_parameter(param, !on);
            setter.end_set_parameter(param);
        }
        if ui.is_rect_visible(rect) {
            // Animated, so the knob slides and the eye follows which way it went.
            let how = ui.ctx().animate_bool(response.id, on);
            let visuals = ui.style().interact_selectable(&response, on);
            let radius = rect.height() * 0.5;
            ui.painter().rect_filled(
                rect,
                egui::CornerRadius::same(radius as u8),
                visuals.bg_fill,
            );
            let centre = egui::pos2(
                egui::lerp((rect.left() + radius)..=(rect.right() - radius), how),
                rect.center().y,
            );
            ui.painter()
                .circle_filled(centre, radius * 0.72, visuals.fg_stroke.color);
        }
        let state = secondary(ui, if on { "On" } else { "Off" });
        ui.label(state);
    });
    explain(drawn.response, param.name());
}

/// Two toggles on one row.
///
/// A toggle is a label, a switch and the word On or Off, and in a `PANEL_WIDTH` column
/// that leaves well over half the row empty. Four of them down the delay section cost
/// four rows to carry four bits, which is what pushed the tallest column past the window.
/// Paired, the same four fit in two rows with room to spare.
///
/// `PAIR_LABEL_WIDTH` is what is left of the row once both switches and both On/Off
/// words are paid for, halved. Half of `LABEL_WIDTH` was the obvious guess and was far
/// too mean: it truncated "Feedback Link" to "Feedbac...", which is the one thing a
/// label must not do. A label that still outgrows it is truncated rather than allowed to
/// push its switch out of line.
fn toggle_pair(
    ui: &mut egui::Ui,
    left: (&str, &BoolParam),
    right: (&str, &BoolParam),
    setter: &ParamSetter,
) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = ROW_SPACING;
        for (label, param) in [left, right] {
            ui.add_sized(
                [PAIR_LABEL_WIDTH, ROW_HEIGHT],
                egui::Label::new(secondary(ui, label)).truncate(),
            );
            toggle_switch(ui, param, setter);
        }
    });
}

/// A mute for one half, as a lit button on a row of its own.
///
/// It was a mute and a solo until the signal path became a feed matrix. A mute on every
/// send and every output says what solo said — hearing one path alone is every other path
/// muted — without a second control able to contradict the first, so the pair went and the
/// primitive kept its shape (R90).
///
/// Still a primitive of its own rather than a `toggle` row, for the reason it always was:
/// a switch is the wrong affordance. On a desk a mute is a button that lights, and lighting
/// is how you see at a glance that a half is silent for a reason rather than because a
/// level is down.
///
/// Both buttons make the full begin/set/end gesture calls, as every other primitive does,
/// so a host records them as automation.
pub(crate) fn monitor_row(ui: &mut egui::Ui, label: &str, mute: &BoolParam, setter: &ParamSetter) {
    let row = ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = ROW_SPACING;
        ui.add_sized([MONITOR_LABEL_WIDTH, ROW_HEIGHT], egui::Label::new(label));
        // Sized for the signal-path cluster, which is where these now live: beside the
        // knobs rather than in a column of full-width rows.
        let on = mute.value();
        let button = egui::Button::selectable(on, "Mute");
        let response = ui.add_sized([MONITOR_BUTTON_WIDTH, ROW_HEIGHT], button);
        if response.clicked() {
            setter.begin_set_parameter(mute);
            setter.set_parameter(mute, !on);
            setter.end_set_parameter(mute);
        }
        explain(response, mute.name());
    });
    row.response.on_hover_text(
        "Mute silences this half. Solo used to sit beside it and was removed with the feed \
         matrix: hearing one path on its own is every other path muted, and that needs no \
         second control able to contradict the first.",
    );
}

/// An enum parameter as a drop-down.
///
/// The segmented buttons below are fine for two options and bad for more. Range has four
/// and took four rows; Channel Mode four and took four; Mix Topology five and took three;
/// the tempo divisions have thirteen and were left as sliders precisely because thirteen
/// buttons wrapped into five rows and pushed a whole section off the bottom of the
/// window. A drop-down is one row whatever the count, and unlike a slider it shows the
/// options without dragging through them.
fn dropdown<T>(ui: &mut egui::Ui, label: &str, param: &EnumParam<T>, setter: &ParamSetter)
where
    T: Enum + PartialEq + Copy + 'static,
{
    let row = ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = ROW_SPACING;
        ui.add_sized([LABEL_WIDTH, ROW_HEIGHT], egui::Label::new(label));
        let current = param.value();
        let names = T::variants();
        egui::ComboBox::from_id_salt(label)
            .selected_text(names[current.to_index()])
            .width(SLIDER_WIDTH)
            .show_ui(ui, |ui| {
                for (i, name) in names.iter().enumerate() {
                    let variant = T::from_index(i);
                    if ui.selectable_label(current == variant, *name).clicked() {
                        setter.begin_set_parameter(param);
                        setter.set_parameter(param, variant);
                        setter.end_set_parameter(param);
                    }
                }
            });
    });
    explain(row.response, param.name());
}

/// A titled group of rows, on a panel of its own.
///
/// The panel is not decoration. The background has a lot of local contrast, and a label
/// drawn straight onto it loses wherever it crosses a bright patch — which is R68, found
/// by looking at the first render. A translucent panel puts a known, even tone behind the
/// text while still letting the ground read through it, and a shadow separates the two so
/// the panel looks like it is in front rather than painted on.
///
/// The ground was a photograph when that was found and is generated noise now (ADR-0052),
/// which changes nothing here: four grey levels scattered pixel by pixel give a label just
/// as much to lose itself against as a photograph did.
///
/// Translucent rather than opaque on purpose: at `PANEL_ALPHA` the ground still shows
/// through, so a panel reads as a recess in it rather than a rectangle laid on top.
/// Raising it to 255 would buy legibility by flattening that away.
/// `width` is the panel's inner width, or `None` to shrink-wrap its contents.
///
/// Every section in a column passes `PANEL_WIDTH`, which is what keeps a column's edges
/// straight. The band across the top passes `None`: its panels sit side by side, so a
/// common width there would be padding rather than alignment — and a stated width would
/// mean hand-adding the widths of five knobs, two gaps and a monitor pair, which is a sum
/// that was wrong by 92 points the first time and would go wrong again on the next edit.
pub(crate) fn section(
    ui: &mut egui::Ui,
    title: &str,
    width: Option<f32>,
    body: impl FnOnce(&mut egui::Ui),
) {
    let drawn = panel().show(ui, |ui| {
        // Top-down explicitly, because a frame's contents inherit the layout around it and
        // a section is a heading over a stack whatever it has been dropped into. Without
        // this, a section placed in a `horizontal_top` row puts its own heading to the
        // left of its contents and lays every row of them out side by side. Every other
        // caller is already in a vertical, where this changes nothing.
        ui.vertical(|ui| {
            // Both bounds, so a short section's panel is as wide as a tall one's rather
            // than shrinking to its widest row. Ragged panel edges down a column read as
            // a mistake.
            if let Some(width) = width {
                ui.set_min_width(width);
                ui.set_max_width(width);
            }

            ui.label(egui::RichText::new(title).strong());
            ui.add_space(2.0);
            body(ui);
        });
    });
    record_panel(title, width, drawn.response.rect.width());
    ui.add_space(PANEL_GAP);
}

/// Remember how wide a section's panel came out, for the test that checks they match.
///
/// A test cannot ask egui what a past frame laid out, and reading panel edges back out of
/// the rendered picture breaks the first time the finish changes. Compiled out entirely
/// when not testing.
#[cfg(test)]
fn record_panel(title: &str, asked: Option<f32>, got: f32) {
    PANEL_WIDTHS.with(|w| w.borrow_mut().push((title.to_string(), asked, got)));
}

#[cfg(not(test))]
fn record_panel(_title: &str, _asked: Option<f32>, _got: f32) {}

#[cfg(test)]
thread_local! {
    static PANEL_WIDTHS: std::cell::RefCell<Vec<(String, Option<f32>, f32)>> =
        const { std::cell::RefCell::new(Vec::new()) };
}

/// Forget what the last layout recorded, so a test measures its own.
#[cfg(test)]
pub(crate) fn clear_panel_widths() {
    PANEL_WIDTHS.with(|w| w.borrow_mut().clear());
}

/// How wide each section's panel came out, in the order they were laid out.
///
/// A test cannot ask egui what a past frame laid out, and reading panel edges back out of
/// the rendered picture breaks the first time the finish changes. This is how a panel that
/// has to line up with another one is held to it — measured rather than modelled, which is
/// the rule `the_layout_fits_the_window` was rewritten to follow.
#[cfg(test)]
pub(crate) fn panel_widths() -> Vec<(String, Option<f32>, f32)> {
    PANEL_WIDTHS.with(|w| w.borrow().clone())
}

/// The frame every section sits in.
///
/// Darker than the ground it sits on, by an alpha rather than by a colour, so the panel
/// reads as a recess in the ground instead of as a rectangle painted over it. This used
/// to branch on `dark_mode` to serve a light finish too; there is one finish now, and
/// `chrome` pins the visuals to match it.
fn panel() -> egui::Frame {
    let fill = egui::Color32::from_black_alpha(PANEL_ALPHA);
    egui::Frame::new()
        .fill(fill)
        .inner_margin(PANEL_MARGIN)
        .corner_radius(PANEL_RADIUS)
        // A hairline of the opposite tone, which is what stops two stacked panels from
        // reading as one tall one where their shadows overlap.
        .stroke(egui::Stroke::new(
            PANEL_STROKE,
            egui::Color32::from_white_alpha(18),
        ))
        .shadow(egui::epaint::Shadow {
            offset: [0, 2],
            blur: 10,
            spread: 0,
            color: egui::Color32::from_black_alpha(160),
        })
}

/// An enum drop-down without the fixed-width label a column row gives it.
///
/// `dropdown` pairs a `LABEL_WIDTH` label with the selector so that every row in a column
/// starts at the same offset. In the title row there is no column to line up with, and
/// that label width would be a gap rather than an alignment.
fn dropdown_compact<T>(ui: &mut egui::Ui, param: &EnumParam<T>, setter: &ParamSetter)
where
    T: Enum + PartialEq + Copy + 'static,
{
    let current = param.value();
    let names = T::variants();
    let response = egui::ComboBox::from_id_salt(param.name())
        .selected_text(names[current.to_index()])
        .width(SLIDER_WIDTH)
        .show_ui(ui, |ui| {
            for (i, name) in names.iter().enumerate() {
                let variant = T::from_index(i);
                if ui.selectable_label(current == variant, *name).clicked() {
                    setter.begin_set_parameter(param);
                    setter.set_parameter(param, variant);
                    setter.end_set_parameter(param);
                }
            }
        });
    explain(response.response, param.name());
}

/// One of the four equal-width columns.
/// One column of sections, drawn only when the application on screen has it.
///
/// The flag is a parameter rather than an `if` around the call so that the layout
/// scanner in this file's tests still sees one `column(` per column: the height model is
/// per column and counted from this source, and an application that hides one does not
/// change what the others need.
fn column(ui: &mut egui::Ui, shown: bool, body: impl FnOnce(&mut egui::Ui)) {
    if !shown {
        return;
    }

    ui.vertical(|ui| {
        // Both bounds, not just the minimum: the maximum is what stops a wrapped
        // paragraph from pushing a column wider than its share and clipping a neighbour.
        ui.set_min_width(COLUMN_WIDTH);
        ui.set_max_width(COLUMN_WIDTH);
        body(ui);
    });
}

/// The editor, as a value the framework drives.
///
/// The context arrives once in `build` rather than every frame, so the app holds it and
/// makes a setter from it when it draws.
pub struct LabApp {
    params: Arc<LabParams>,
    presets: Vec<presets::Preset>,
    /// Index of the preset last applied, for the dropdown's label only.
    last_preset: Option<usize>,
    /// The player's own presets, which are files rather than a table in the source and
    /// so keep their own listing. Editor state for the same reason `last_preset` is.
    bank: UserBank,
    gui: Option<GuiContext>,
}

thread_local! {
    /// Set while a panel is being laid out only so that it can be measured.
    ///
    /// Two things consult it, both to break the same circle. A front end's window size is
    /// now *computed* by laying its panel out, and the parameters a layout needs carry the
    /// window size with them — so without this, measuring a panel would ask for the number
    /// the measurement is producing. The editor state does not affect layout, so while
    /// this is set any size will do for it. The ground is skipped for the same reason plus
    /// a cheaper one: generating a noise field costs real time and cannot move a control.
    static MEASURING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Whether the frame being laid out is a measurement rather than a picture.
pub(crate) fn measuring() -> bool {
    MEASURING.with(|m| m.get())
}

/// Lay something out as a measurement. Not re-entrant, and does not need to be.
///
/// The flag is cleared by a guard rather than after the call. A panic in the layout would
/// otherwise leave it set for the life of the thread, and every panel drawn on that thread
/// afterwards would report its minimum size instead of the size it wants — a working
/// layout at the wrong dimensions, which nothing downstream can tell from the real thing.
pub(crate) fn while_measuring<R>(f: impl FnOnce() -> R) -> R {
    struct Clear;
    impl Drop for Clear {
        fn drop(&mut self) {
            MEASURING.with(|m| m.set(false));
        }
    }

    MEASURING.with(|m| m.set(true));
    let _clear = Clear;
    f()
}

/// The window, the ground it is painted on, and the inset inside it.
///
/// Everything a panel *sits in* and nothing a panel *draws*, which is the line that lets
/// the Lab and the three front ends share it. Before this existed the front ends had none
/// of it: ADR-0053 gave them panels of their own and each one drew straight onto the raw
/// `ui`, so they shipped with no ground, no frame and no inset, flush against the corner.
/// Nothing could see that either, for the same reason the clipped windows survived — the
/// first render of one is what showed it.
///
/// Returns what the contents came to, inset included, which is what a window has to cover.
/// Measured rather than modelled, for the reason [`layout`]'s own measurement gives.
pub(crate) fn chrome(
    ui: &mut egui::Ui,
    id: &str,
    min_size: egui::Vec2,
    contents: impl FnOnce(&mut egui::Ui),
) -> egui::Vec2 {
    let content = std::cell::Cell::new(egui::Vec2::ZERO);

    ResizableWindow::new(id).min_size(min_size).show(ui, |ui| {
        // Inside the window rather than before it, because `ResizableWindow` is a
        // `CentralPanel` and a central panel fills its rect with `panel_fill` before the
        // closure runs. Painted before any widget, so everything lands on top.
        //
        // Dark, whatever the host asked for: the panels, their hairlines and the text are
        // all built for a dark ground, and a host reporting a light theme would otherwise
        // get light panels and dark text over this, which is the one combination that
        // cannot be read.
        ui.visuals_mut().dark_mode = true;
        ui.painter()
            .rect_filled(ui.ctx().content_rect(), 0.0, GROUND);

        // NONE rather than default: it paints no fill or stroke, so this is an inset and
        // nothing else.
        let inner = egui::Frame::NONE
            .inner_margin(WINDOW_MARGIN)
            .show(ui, |ui| {
                contents(ui);
                ui.min_rect().size()
            });
        content.set(inner.inner + egui::Vec2::splat(2.0 * WINDOW_MARGIN as f32));
    });

    release_the_keyboard(ui.ctx());

    content.get()
}

/// Hand the keyboard back to the host unless a value is actually being typed.
///
/// `egui-baseview` asks `egui_wants_keyboard_input()` whether the editor handled a key and
/// reports it to the backend as an `EventStatus`. egui answers yes whenever **any** widget
/// holds focus, and a clicked button or knob keeps focus after the click, so one click
/// anywhere took the spacebar from the transport until the editor closed.
///
/// **This works where the backend reads that status, which on baseview 0.4.2 means macOS
/// and not Windows.** The Windows backend hooks keyboard messages addressed to its own
/// windows, calls the window procedure, discards what it returns and blanks the message,
/// so no answer given here reaches the host — `set_key_capture` is dropped by the same
/// line. Kept because it is correct and costs nothing, not because it closes the Reaper
/// report, which it does not; the engineering log has the trace and what is left to decide.
///
/// The only widget here with a real claim on the keyboard is the knob's value field while
/// it is being typed into, and `TextEdit::load_state` is how that is recognised without
/// the panels having to report it: a focused id with text-edit state behind it is a text
/// field, and anything else is a control that merely happens to have been clicked.
///
/// Called from [`chrome`] so it covers every panel, including any added later.
fn release_the_keyboard(ctx: &egui::Context) {
    let Some(focused) = ctx.memory(|m| m.focused()) else {
        return;
    };
    if egui::TextEdit::load_state(ctx, focused).is_some() {
        return;
    }
    ctx.memory_mut(|m| m.surrender_focus(focused));
}

/// A front end's name, on a panel, with room beside it.
///
/// On a panel because the ground is a noise field: on the bare ground the title was the
/// least readable text in the editor, and anything standing next to it on the bare ground
/// has the same trouble — which is why `body` draws *inside* this panel rather than
/// alongside it. The Lab's own heading has shared a panel with its preset picker from the
/// start, for exactly this reason; this is that arrangement made available to the rest.
pub(crate) fn title(ui: &mut egui::Ui, text: &str, body: impl FnOnce(&mut egui::Ui)) {
    panel().show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.heading(text);
            ui.add_space(TITLE_GAP);
            body(ui);
        });
    });
}

/// The whole panel, as a function of the parameters and nothing else.
///
/// Split out of `LabApp::ui` so it can be drawn without a window. `ui` is handed
/// a `baseview::Frame` the layout never uses, and that signature was the only thing tying
/// the editor to a real window: with the frame gone, an `egui::Context` and a stub
/// `GuiContext` are enough, which is what `headless` provides and what lets a test check
/// the glyphs and `cargo xtask render` produce a picture. R48, and ADR-0021 for the tofu
/// bug that went unnoticed because nothing here could draw text outside a host.
pub(crate) fn layout(
    ui: &mut egui::Ui,
    params: &LabParams,
    presets: &[presets::Preset],
    last_preset: &mut Option<usize>,
    bank: &mut UserBank,
    setter: &ParamSetter,
) -> egui::Vec2 {
    // What the columns actually came to, measured rather than modelled. The arithmetic
    // model below still exists and still catches a row added without updating it, but it
    // was optimistic by about a row and said the layout fitted while the render clipped:
    // a guard that fails permissively is worse than none. A `Cell` because the scroll
    // area is several closures deep and cannot return through them.
    let content = std::cell::Cell::new(egui::Vec2::ZERO);
    // Read once per frame: every column and the preset menu ask what is on screen.
    let application = Application::from_u32(
        params
            .application
            .load(std::sync::atomic::Ordering::Relaxed),
    );
    let shown = application.columns();

    // The Lab draws its own heading rather than calling `title`, because here it
    // shares a panel with the preset picker: on this editor the chrome bar is the
    // title *and* the way in, and the three front ends have no picker to share with.
    chrome(ui, "bitshop-lab", egui::Vec2::new(420.0, 320.0), |ui| {
        let p: &LabParams = params;

        // The title and the preset picker share one panel: they are the
        // chrome above the controls, and on the bare ground the title was
        // the least readable text in the editor.
        panel().show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.heading(crate::TITLE);
            });
            ui.separator();

            // Starting points. The parameter space is continuous and mostly
            // unnamed, so without these the only way in is to guess.
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = ROW_SPACING;
                let start = secondary(ui, "Start from");
                ui.label(start);
                // Names the preset last applied, which is not a claim that the
                // parameters still match it: every control stays live afterwards,
                // and a preset here is a starting point rather than a mode. Hence
                // "Start from". Empty until one is chosen, including after
                // reopening the editor, because the plugin's state holds
                // parameter values and not where they came from.
                egui::ComboBox::from_id_salt("preset")
                    .selected_text(last_preset.map_or("", |i| presets[i].name))
                    .width(SLIDER_WIDTH)
                    .show_ui(ui, |ui| {
                        for (i, preset) in presets.iter().enumerate() {
                            if !lab::presets::offered(application, preset) {
                                continue;
                            }
                            if ui
                                .selectable_label(*last_preset == Some(i), preset.name)
                                .on_hover_text(preset.note)
                                .clicked()
                            {
                                lab::presets::apply(preset, p, setter);
                                *last_preset = Some(i);
                            }
                        }
                    });

                // The player's own presets, beside the ones that ship. The Lab's
                // whole parameter set is nested, so unlike the Reverb it has no
                // held groups to add here.
                ui.add_space(24.0);
                user_bank_row(ui, bank, &[p as &dyn Params], &[], setter);

                // Channel Mode lives here rather than in a panel of its
                // own: it is one drop-down, it is set once for a session
                // rather than played, and the title row had the width
                // spare. A section heading for a single row was the most
                // chrome in the editor per control it carried.
                ui.add_space(24.0);
                ui.label(secondary(ui, "Channels"));
                dropdown_compact(ui, &p.output.channel_mode, setter);

                // Which application is on screen. Beside the preset menu
                // because the two answer the same question from opposite
                // ends — what am I making, and where do I start — and
                // because an application decides what the preset menu
                // offers. Not a parameter: see `Application`.
                ui.add_space(24.0);
                ui.label(secondary(ui, "Application"));
                let mut chosen = application;
                egui::ComboBox::from_id_salt("application")
                    .selected_text(application.label())
                    .width(SLIDER_WIDTH)
                    .show_ui(ui, |ui| {
                        for option in Application::ALL {
                            ui.selectable_value(&mut chosen, option, option.label());
                        }
                    });
                if chosen != application {
                    p.application
                        .store(chosen.to_u32(), std::sync::atomic::Ordering::Relaxed);
                    // The preset that was last applied may not be in the new
                    // menu, and a name shown against a list that does not
                    // contain it is a name nobody can get back to.
                    *last_preset = None;
                }
            });
        });
        ui.add_space(PANEL_GAP);

        // The five controls that say what the plugin is doing, given the
        // weight to match (R40). Dogfooding put these above the three macros,
        // which is worth taking seriously because it came from using the
        // thing: the levels and the send are what tell you what is actually
        // happening, and R21's two feeds joined them because they are what
        // say whether the halves are in series or parallel.
        //
        // They are here *instead of* in their sections, not as well as. A
        // control in two places is a control whose value has to be checked
        // twice, and the sections keep the parameters these five subsume.
        // The band across the top: what the signal does on the way through,
        // and what happens to it on the way out. Both are set while listening
        // to the whole plugin rather than while working on one half, which is
        // the argument for them being above the columns instead of inside
        // one. Each panel is sized to its contents, since they sit side by
        // side (R40).
        ui.horizontal_top(|ui| {
            section(ui, "Signal path", None, |ui| {
                // The feed matrix, in one row, in signal order: the dry first
                // at the corner the signal enters, then each insert's feeds
                // followed by its own output level. Drawn as a triangle of
                // one row per destination it read better — the empty space
                // below the diagonal is the claim that no feed runs backwards
                // — but it cost three knob rows of band height, and the four
                // columns under it do not have that to give (R90).
                //
                // What the shape was saying is still true and still enforced:
                // a feed backwards would close a loop between two modules
                // that each hold delay, and nobody can guarantee the
                // stability of that. `no_feed_runs_backwards_through_the_chain`
                // is where that now lives, rather than in the arrangement.
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = ROW_SPACING;
                    knob(ui, "In -> Out", &p.routing.input_to_out, setter);
                    knob(ui, "In -> Trem", &p.routing.input_to_trem, setter);
                    knob(ui, "Trem -> Out", &p.trem.trem_level, setter);
                    knob(ui, "In -> Delay", &p.routing.input_to_delay, setter);
                    knob(ui, "Trem -> Delay", &p.routing.trem_to_delay, setter);
                    knob(ui, "Delay -> Out", &p.early_mix.delay_level, setter);
                    knob(ui, "In -> Reverb", &p.routing.input_to_reverb, setter);
                    knob(ui, "Trem -> Reverb", &p.routing.trem_to_reverb, setter);
                    knob(ui, "Delay -> Rev", &p.early_mix.delay_send, setter);
                    knob(ui, "Reverb -> Out", &p.late_mix.late_level, setter);

                    // The monitoring pair for each half, beside the levels
                    // they act on rather than buried in the sections:
                    // auditioning one half is something you do while
                    // looking at exactly these.
                    ui.add_space(ROW_SPACING * 2.0);
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 2.0;
                        monitor_row(ui, "Delay", &p.early.delay_mute, setter);
                        monitor_row(ui, "Reverb", &p.monitor.late_mute, setter);
                    });
                });
            });
            // One panel, because both are the same stage: everything here
            // happens after the wet sum, on the way out. They were two
            // headings for one row each, which spent a panel's chrome on
            // saying that a filter is not a gain.
            section(ui, "Output", None, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = ROW_SPACING;
                    knob(ui, "High-pass", &p.output.post_highpass, setter);
                    knob(ui, "Low-pass", &p.output.post_lowpass, setter);
                    knob(ui, "Mix", &p.output.mix, setter);
                    knob(ui, "Out Gain", &p.output.output_gain, setter);
                    knob(ui, "Ceiling", &p.limiter.output_ceiling, setter);
                });
            });
        });
        ui.add_space(PANEL_GAP);

        let scrolled = egui::ScrollArea::both().show(ui, |ui| {
            ui.horizontal_top(|ui| {
                column(ui, shown[0], |ui| {
                    section(ui, "Early Reflections (Delay)", Some(PANEL_WIDTH), |ui| {
                        dropdown(ui, "Range", &p.early.range, setter);
                        knobs(ui, |ui| {
                            // The caption carries the mode, so the knobs stay
                            // L and R in both: Time or Division is a fact
                            // about the pair, not about either side of it.
                            let synced = p.early.delay_sync.value();
                            group(ui, if synced { "Division" } else { "Time" }, 2, |ui| {
                                dual_knob(
                                    ui,
                                    "L",
                                    &p.early.delay_time_l,
                                    &p.early.delay_div_l,
                                    synced,
                                    setter,
                                );
                                dual_knob(
                                    ui,
                                    "R",
                                    &p.early.delay_time_r,
                                    &p.early.delay_div_r,
                                    synced,
                                    setter,
                                );
                            });
                            group(ui, "Offset", 2, |ui| {
                                knob(ui, "L", &p.early.delay_offset_l, setter);
                                knob(ui, "R", &p.early.delay_offset_r, setter);
                            });
                        });
                        toggle_pair(
                            ui,
                            ("Link R to L", &p.early.delay_link),
                            ("Tempo Sync", &p.early.delay_sync),
                            setter,
                        );
                        knobs(ui, |ui| {
                            group(ui, "Feedback", 2, |ui| {
                                knob(ui, "L", &p.early.delay_feedback, setter);
                                knob(ui, "R", &p.early.delay_feedback_r, setter);
                            });
                        });
                        knobs(ui, |ui| {
                            knob(ui, "Delay Input", &p.early.delay_input_focus, setter);
                            knob(ui, "Cross-feed", &p.early.delay_crossfeed, setter);
                            knob(ui, "Damping", &p.early.delay_damping, setter);
                            knob(ui, "Character", &p.early.delay_character, setter);
                        });
                        knobs(ui, |ui| {
                            group(ui, "Taps", 4, |ui| {
                                knob(ui, "Count", &p.early.delay_taps, setter);
                                knob(ui, "Spacing", &p.early.delay_tap_spacing, setter);
                                knob(ui, "Decay", &p.early.delay_tap_decay, setter);
                                knob(ui, "Spread", &p.early.delay_tap_spread, setter);
                            });
                        });
                        dropdown(ui, "Device", &p.early.delay_device, setter);
                        toggle_pair(
                            ui,
                            ("Feedback Link", &p.early.delay_fb_link),
                            ("Char In Loop", &p.early.delay_char_in_loop),
                            setter,
                        );
                        // The delay's own modulation, which is what makes
                        // chorus, flanging and vibrato positions of this
                        // panel rather than effects with panels of their
                        // own: each is this delay at a short time with the
                        // LFO running, and the thing that separates them is
                        // Time and Mix, both already here.
                        knobs(ui, |ui| {
                            group(ui, "Mod", 2, |ui| {
                                knob(ui, "Depth", &p.early.mod_depth, setter);
                                knob(ui, "Rate", &p.early.mod_rate, setter);
                            });
                            group(ui, "Stereo", 1, |ui| {
                                knob(ui, "Phase", &p.early.mod_stereo_phase, setter);
                            });
                            group(ui, "Skew", 1, |ui| {
                                knob(ui, "Amount", &p.early.mod_skew, setter);
                            });
                        });
                        dropdown(ui, "Shape", &p.early.mod_shape, setter);
                    });
                });

                column(ui, shown[1], |ui| {
                    section(ui, "Late Reflections (Reverb)", Some(PANEL_WIDTH), |ui| {
                        toggle(ui, "Freeze", &p.late.late_freeze, setter);
                        knobs(ui, |ui| {
                            knob(ui, "Density", &p.continuum.late_density, setter);
                            knob(ui, "Decay (T60)", &p.continuum.late_decay, setter);
                            knob(ui, "Size", &p.continuum.late_size, setter);
                            knob(ui, "Width", &p.late.late_width, setter);
                            knob(ui, "Pre-delay", &p.tail.late_predelay, setter);
                            knob(ui, "Tone", &p.continuum.late_tone, setter);
                        });
                        region_row(ui, p);
                        go_to_row(ui, p, setter);
                        // The reverb's own modulation, beside the decay it
                        // moves rather than in a panel collecting every
                        // modulator in the plugin. The matrix pair is the
                        // only modulation that reaches the mixing matrix at
                        // all, so there is nowhere else it could belong.
                        knobs(ui, |ui| {
                            group(ui, "Mod", 2, |ui| {
                                knob(ui, "Depth", &p.tail.late_mod_depth, setter);
                                knob(ui, "Rate", &p.tail.late_mod_rate, setter);
                            });
                            group(ui, "Matrix", 2, |ui| {
                                knob(ui, "Depth", &p.late.late_matrix_depth, setter);
                                knob(ui, "Rate", &p.late.late_matrix_rate, setter);
                            });
                        });
                        // The third modulator, and the only one aimed at
                        // where the input enters rather than at what the
                        // network does with it afterwards.
                        knobs(ui, |ui| {
                            group(ui, "Spread", 2, |ui| {
                                knob(ui, "Depth", &p.late.late_dist_depth, setter);
                                knob(ui, "Rate", &p.late.late_dist_rate, setter);
                            });
                            group(ui, "Shape", 2, |ui| {
                                knob(ui, "Shape", &p.tail.late_mod_shape, setter);
                                knob(ui, "Skew", &p.tail.late_mod_skew, setter);
                            });
                        });
                        knobs(ui, |ui| {
                            group(ui, "Shape", 2, |ui| {
                                knob(ui, "Bias", &p.tail.late_mod_bias, setter);
                                knob(ui, "Jitter", &p.tail.late_mod_jitter, setter);
                            });
                        });
                    });

                    // Every control here is a `late_*` one: this shapes the
                    // FDN and nothing else. Under its own generic heading in
                    // a column of its own it read as though it governed the
                    // delay as well, which it never did.
                });

                column(ui, shown[2], |ui| {
                    // Here rather than beside the rest of the network: these
                    // four are the group the Reverb front end holds, so the
                    // Lab is the only panel that draws them, and the column
                    // they came from has to carry the three modulators.
                    section(ui, "Structure", Some(PANEL_WIDTH), |ui| {
                        dropdown(ui, "Lines (Max)", &p.continuum.late_lines, setter);
                        dropdown(ui, "Mix Topology", &p.network_shape.late_topology, setter);
                        knobs(ui, |ui| {
                            // Grouped even though it is alone: a caption
                            // pushes its row down, so an uncaptioned knob
                            // beside a captioned pair sits a line higher.
                            group(ui, "Input", 1, |ui| {
                                knob(ui, "Focus", &p.network_shape.late_input_focus, setter);
                            });
                            group(ui, "Ring", 2, |ui| {
                                knob(ui, "Amount", &p.network_shape.late_ring_amount, setter);
                                knob(ui, "Sep", &p.network_shape.late_group_separation, setter);
                            });
                        });
                    });

                    // Its own panel because it is its own module: amplitude
                    // modulation of what enters the effects, and the one
                    // insert that moves a gain rather than a delay time (S5).
                    // Where it sits is the Signal path panel's business; what
                    // is here is its shape.
                    section(ui, "Tremolo", Some(PANEL_WIDTH), |ui| {
                        knobs(ui, |ui| {
                            knob(ui, "Depth", &p.trem.trem_depth, setter);
                            knob(ui, "Rate", &p.trem.trem_rate, setter);
                            knob(ui, "Phase", &p.trem.trem_stereo_phase, setter);
                        });
                        dropdown(ui, "Trem Shape", &p.trem.trem_shape, setter);
                    });

                    // A category of its own rather than a group under Tone:
                    // it runs on the summed wet, after the gate and ahead of
                    // the post filters, so it is neither an early effect nor
                    // a late one and belongs inside neither panel.
                    section(ui, "Micropitch", Some(PANEL_WIDTH), |ui| {
                        knobs(ui, |ui| {
                            knob(ui, "Cents", &p.micro.micropitch_cents, setter);
                            knob(ui, "Mix", &p.micro.micropitch_mix, setter);
                        });
                    });

                    // Keyed on the input and acting on the whole wet, delay
                    // included, so it holds no position in the chain and no
                    // parent panel can claim it. Duck and Swell sit beside
                    // the Threshold and Release they share, which is the
                    // panel saying what `dynamics` says.
                    section(ui, "Dynamics", Some(PANEL_WIDTH), |ui| {
                        knobs(ui, |ui| {
                            knob(ui, "Duck", &p.dynamics.duck_amount, setter);
                            knob(ui, "Swell", &p.dynamics.swell, setter);
                            knob(ui, "Threshold", &p.dynamics.duck_threshold, setter);
                            knob(ui, "Release", &p.dynamics.duck_release, setter);
                        });
                    });
                });

                column(ui, shown[3], |ui| {
                    section(ui, "Gate", Some(PANEL_WIDTH), |ui| {
                        dropdown(ui, "Position", &p.gate.gate_position, setter);
                        knobs(ui, |ui| {
                            knob(ui, "Threshold", &p.gate.gate_threshold, setter);
                            knob(ui, "Range", &p.gate.gate_range, setter);
                            knob(ui, "Ratio", &p.gate.gate_ratio, setter);
                            knob(ui, "Attack", &p.gate.gate_attack, setter);
                            knob(ui, "Hold", &p.gate.gate_hold, setter);
                            knob(ui, "Release", &p.gate.gate_release, setter);
                        });
                    });
                    section(ui, "Notes", Some(PANEL_WIDTH), |ui| {
                        let note = |ui: &mut egui::Ui, text: &str| {
                            ui.label(secondary(ui, text));
                            ui.add_space(8.0);
                        };
                        note(
                            ui,
                            "Hover any control to read what it does. \
                                 Double-click or Ctrl+click to reset it, \
                                 Shift+drag for fine adjustment, or click a \
                                 value to type one. Knobs also turn to the \
                                 wheel, without clicking them first.",
                        );
                    });
                });
            });
        });
        content.set(scrolled.content_size);
    });
    content.get()
}

impl NiceEguiApp for LabApp {
    fn build(
        &mut self,
        _egui_ctx: egui::Context,
        nice_gui_ctx: GuiContext,
        _frame: &mut Frame,
    ) -> Result<(), baseview::HandlerError> {
        // Kept because `ui` is given no context of its own, and every control needs a
        // setter to report its gesture to the host.
        self.gui = Some(nice_gui_ctx);
        Ok(())
    }

    fn editor_closed(&mut self) {
        self.gui = None;
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut Frame) {
        // Split borrows, so the preset list can stay put instead of being cloned once a
        // frame just to satisfy the borrow checker.
        let Self {
            params,
            presets,
            last_preset,
            bank,
            gui,
        } = self;
        let Some(gui) = gui.as_ref() else {
            return;
        };
        let setter = gui.param_setter();
        let setter = &setter;
        layout(ui, params, presets, last_preset, bank, setter);
    }
}

/// Where the late settings sit in the region space.
///
/// The brightness axis needs both filters: the tone macro sets the in-loop cutoff, the
/// post low-pass is its own parameter, and the darker of the two is what the space
/// measures. Shared by the map and the region row rather than built twice, because two
/// copies of this would disagree the first time tone changed shape.
fn late_coord(p: &LabParams) -> dsp_core::instrument::regions::Coord {
    dsp_core::instrument::regions::Coord::new(
        p.continuum.late_density.value(),
        p.continuum.late_size.value(),
        dsp_core::Tone::new(p.continuum.late_tone.value()).damping_hz(),
        p.output.post_lowpass.value(),
    )
}

/// Names the region the late settings land in, as the last row of the section that sets
/// them.
///
/// At the end of "Late Reflections (Reverb)" rather than beside Density, because the
/// function of four controls — density, size, the tone macro and the post low-pass — and
/// three are in that section. Beside Density it would read as though density decided it.
///
/// The map below says the same thing and more, including how far outside every landmark
/// you are. This row exists so that the answer is next to the controls that move it.
/// Jump the late section to a landmark's centre.
///
/// Beside the region row rather than beside Density, for the reason the row is there: the
/// position is a function of four controls, and this is the thing that writes it.
///
/// Sets the three axes a region names and nothing else, which is the restraint
/// `Region::apply_to` already shows about decay. One of the three reaches outside this
/// section — the post low-pass is in Output — so the hover text says so, since a
/// control that silently moves another column's slider is worse than no control.
fn go_to_row(ui: &mut egui::Ui, p: &LabParams, setter: &ParamSetter) {
    let row = ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = ROW_SPACING;
        ui.add_sized([LABEL_WIDTH, ROW_HEIGHT], egui::Label::new("Go to"));
        // Nothing selected, ever. Going to a landmark is an action, and the row above
        // already says where you are — a box claiming the same thing could contradict it
        // the moment a slider moved. Same argument as the preset dropdown's "Start from".
        egui::ComboBox::from_id_salt("region-go-to")
            .selected_text("")
            .width(SLIDER_WIDTH)
            .show_ui(ui, |ui| {
                for region in dsp_core::instrument::regions::REGIONS {
                    if ui
                        .selectable_label(false, region.name)
                        .on_hover_text(region.note)
                        .clicked()
                    {
                        jump_to(region, p, setter);
                    }
                }
            });
    });
    row.response.on_hover_text(
        "Moves Density, Size and the post low-pass — which is in the Output panel — \
         to a landmark's centre. Tone moves only when the loop has to open to reach it, \
         because below 7 kHz the post filter sets the top on its own and tone also \
         carries the bass character. Decay, width and pre-delay are left alone.",
    );
}

fn jump_to(region: &dsp_core::instrument::regions::Region, p: &LabParams, setter: &ParamSetter) {
    let set = |param: &FloatParam, value: f32| {
        setter.begin_set_parameter(param);
        setter.set_parameter(param, value);
        setter.end_set_parameter(param);
    };
    let controls = region.brightness_controls();
    set(&p.continuum.late_density, region.centre.density);
    set(&p.continuum.late_size, region.centre.size);
    set(&p.output.post_lowpass, controls.post_lowpass_hz);
    if let Some(tone) = controls.tone {
        set(&p.continuum.late_tone, tone);
    }
}

fn region_row(ui: &mut egui::Ui, p: &LabParams) {
    let at = late_coord(p);
    let row = ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = ROW_SPACING;
        ui.add_sized([LABEL_WIDTH, ROW_HEIGHT], egui::Label::new("Region"));
        let text = secondary(ui, &dsp_core::instrument::regions::notate(at));
        ui.label(text.strong());
    });
    row.response.on_hover_text(
        "Where Density, Size, Tone and the post low-pass put you in the notated region \
         space. Two names means you are inside both, which is a true statement about a \
         sound. Outside \
         every landmark it reports the two nearest and how far along you are between \
         them. The map at the bottom shows the same position, and whether you are \
         outside the volume those two span.",
    );
}

/// Explanatory text at a size and contrast that can actually be read. See SECONDARY_SIZE.
fn secondary(ui: &egui::Ui, text: &str) -> egui::RichText {
    egui::RichText::new(text)
        .size(SECONDARY_SIZE)
        .color(ui.visuals().text_color())
}

/// Build the editor.
///
/// `create_egui_editor` returns a concrete `EguiEditor<A>` now rather than a boxed trait
/// object, which is why `Plugin::Editor` exists as an associated type.
pub fn create(params: Arc<LabParams>) -> Option<EguiEditor<LabApp>> {
    create_egui_editor(
        params.editor_state.clone(),
        // The adapter no longer repaints every frame on its own. This is how a repaint is
        // asked for, and host-side parameter changes arrive through the poll timer, so an
        // idle editor is no longer burning a core redrawing an unchanged window.
        RepaintNotifier::new(),
        // Resizability has to be asked for now. The adapter defaults to
        // `ResizeHint::NON_RESIZABLE` to match the old fixed-size behaviour, which was
        // carried over unexamined during the nice-plug migration and left the window
        // unresizable — so a default size that is slightly wrong becomes a default size
        // nobody can correct. The `ResizableWindow` in `ui` only lays the contents out;
        // it is this hint that tells the host it may drag the frame.
        EguiNiceSettings::default().with_resize_hint(
            nice_plug::prelude::ResizeHint::resizable()
                .with_min_logical_size(LogicalSize::new(560.0, 400.0)),
        ),
        LabApp {
            params,
            presets: lab::presets::all(),
            bank: UserBank::new("lab"),
            last_preset: None,
            gui: None,
        },
    )
}

/// Attach a parameter's explanation to a whole control row (the R14 item).
///
/// On the row rather than on the label, so hovering the control explains it too — the
/// label is the smaller target and not the one the hand is already heading for.
///
/// Silent when a parameter has no entry. The test that would otherwise belong here lives
/// beside the table in `help`, where it can see every parameter the host knows about
/// rather than only the ones some call site happened to reach.
fn explain(response: egui::Response, name: &str) {
    if let Some(text) = crate::help::help(name) {
        // Both, because a greyed-out control is the one a reader most wants explained and
        // `on_hover_text` alone says nothing once a widget stops being interactive.
        response.on_hover_text(text).on_disabled_hover_text(text);
    }
}

#[cfg(test)]
mod tests {
    use super::knob::KNOBS_PER_ROW;
    use super::{
        chrome, measuring, while_measuring, COLUMN_GROUP_ROWS, COLUMN_HEADINGS, COLUMN_KNOB_ROWS,
        COLUMN_ROWS, COLUMN_WIDTH, PANEL_CHROME_X,
    };

    /// Counts the rows and headings each column actually lays out, by reading this file.
    ///
    /// The window height is derived from hand-written counts, and that figure has been
    /// wrong three times — each time because rows were added without re-counting, and
    /// once because the extra row moved which column was tallest. Nothing reads the
    /// columns at run time, so this reads the source instead.
    fn counted() -> (Vec<f32>, Vec<f32>, Vec<f32>, Vec<f32>) {
        let source = include_str!("mod.rs");
        let (mut rows, mut headings) = (Vec::new(), Vec::new());
        let mut knob_rows: Vec<f32> = Vec::new();
        let mut group_rows: Vec<f32> = Vec::new();
        let mut group = 0usize;
        let mut captioned = false;
        for line in source.lines() {
            let body = line.trim_start();
            // The call name and nothing more. Matching `row(ui, "` instead looks safer and
            // is not: rustfmt wraps a call that runs past `max_width`, and at this nesting
            // depth two of them do, so the fuller pattern counted one row fewer in two
            // columns and failed pointing at the layout when the formatting had moved.
            //
            // Definitions start with `fn ` and so cannot match. Doc comments are skipped
            // because they describe these very patterns.
            if line.starts_with("///") || body.starts_with("///") {
                continue;
            }
            if body.starts_with("column(") {
                if let Some(slot) = rows.len().checked_sub(1) {
                    flush(
                        &mut knob_rows,
                        &mut group_rows,
                        slot,
                        &mut group,
                        &mut captioned,
                    );
                }
                rows.push(0.0);
                knob_rows.push(0.0);
                group_rows.push(0.0);
                headings.push(0.0);
                continue;
            }
            let Some(slot) = rows.len().checked_sub(1) else {
                continue;
            };
            if body.starts_with("section(") {
                headings[slot] += 1.0;
            }
            let is_row = [
                "row(",
                "toggle(",
                "choice(",
                "dropdown(",
                "region_row(",
                "go_to_row(",
                "monitor_row(",
                "toggle_pair(",
            ]
            .iter()
            .any(|call| body.starts_with(call));
            if is_row {
                rows[slot] += 1.0;
            }
            // Each `knobs(` opens a group that wraps on its own, so the group's knobs
            // are tallied and turned into rows when the next group or column starts.
            // `monitor_row(` is matched above and `knobs(` below, so neither can be
            // taken for a `knob(`.
            if body.starts_with("knobs(") {
                flush(
                    &mut knob_rows,
                    &mut group_rows,
                    slot,
                    &mut group,
                    &mut captioned,
                );
            } else if body.starts_with("group(") {
                captioned = true;
            } else if body.starts_with("knob(") || body.starts_with("dual_knob(") {
                group += 1;
            }
        }
        if let Some(slot) = rows.len().checked_sub(1) {
            flush(
                &mut knob_rows,
                &mut group_rows,
                slot,
                &mut group,
                &mut captioned,
            );
        }
        (rows, knob_rows, group_rows, headings)
    }

    /// Turn a finished run of knobs into the rows it wraps into, counting it as
    /// captioned rows when the run held any `group`: those rows are taller.
    fn flush(
        knob_rows: &mut [f32],
        group_rows: &mut [f32],
        slot: usize,
        group: &mut usize,
        captioned: &mut bool,
    ) {
        if *group > 0 {
            let into = if *captioned { group_rows } else { knob_rows };
            into[slot] += group.div_ceil(KNOBS_PER_ROW) as f32;
            *group = 0;
        }
        *captioned = false;
    }

    #[test]
    fn the_column_counts_match_the_layout() {
        let (rows, knob_rows, group_rows, headings) = counted();
        assert_eq!(
            rows.len(),
            COLUMN_ROWS.len(),
            "found {} columns in the layout but {} are modelled",
            rows.len(),
            COLUMN_ROWS.len()
        );
        assert_eq!(
            rows.as_slice(),
            COLUMN_ROWS.as_slice(),
            "rows per column have changed: update COLUMN_ROWS, and check which column is \
             now tallest"
        );
        assert_eq!(
            knob_rows.as_slice(),
            COLUMN_KNOB_ROWS.as_slice(),
            "knob rows per column have changed: update COLUMN_KNOB_ROWS"
        );
        assert_eq!(
            group_rows.as_slice(),
            COLUMN_GROUP_ROWS.as_slice(),
            "captioned knob rows per column have changed: update COLUMN_GROUP_ROWS"
        );
        assert_eq!(
            headings.as_slice(),
            COLUMN_HEADINGS.as_slice(),
            "section headings per column have changed: update COLUMN_HEADINGS"
        );
    }

    /// The reason the counts matter: the window is sized from the tallest column, so a
    /// column being modelled short hides whatever sits at the bottom of it.
    #[test]
    fn the_window_is_sized_for_the_tallest_column() {
        let tallest = super::TALLEST_COLUMN;
        for (i, height) in [
            super::COLUMN_1,
            super::COLUMN_2,
            super::COLUMN_3,
            super::COLUMN_4,
        ]
        .iter()
        .enumerate()
        {
            assert!(
                *height <= tallest,
                "column {} needs {height} px but the window models {tallest}",
                i + 1
            );
        }
        assert!(
            super::CONTENT_HEIGHT as f32 >= tallest,
            "the content allowance is shorter than its tallest column"
        );
    }

    /// Every section's panel comes out the same width.
    ///
    /// Two failures in one check. A panel narrower than the rest means a section whose
    /// widest row is narrower than `PANEL_WIDTH` and which did not get stretched to match
    /// — ragged edges down a column, which is how this looked when the panels first went
    /// in and the dropdown-only sections came out 100 points short. A panel *wider* than
    /// the rest means a row outgrew `PANEL_WIDTH`: `ParamSlider` sizes its value box to
    /// the text in it, so a reworded unit or a longer number is all it takes, and nothing
    /// else in the project would notice.
    #[test]
    fn every_section_panel_is_the_same_width() {
        super::PANEL_WIDTHS.with(|w| w.borrow_mut().clear());

        let params = crate::LabParams::default();
        // Wider and taller than the window, so no panel is squeezed by the window rather
        // than by its own contents: the question is what each section *wants*.
        let (_ctx, out, _) = crate::headless::frame(&params, (2400.0, 1600.0));
        let mut textures = out.textures_delta;
        textures.clear();

        let panels = super::PANEL_WIDTHS.with(|w| w.borrow().clone());
        assert!(
            panels.len() >= 9,
            "only {} panels were laid out, so this test is checking almost nothing",
            panels.len()
        );

        let odd: Vec<_> = panels
            .iter()
            .filter(|(_, asked, got)| match asked {
                // A shrink-wrapped panel has no width to check against.
                None => false,
                Some(asked) => (got - asked - PANEL_CHROME_X).abs() > 0.5,
            })
            .collect();
        assert!(
            odd.is_empty(),
            "these panels did not come out at the width they asked for, plus {} points \
             of frame: {odd:?}. Wider means a row outgrew the width it was given; \
             narrower means the panel was not stretched to match.",
            PANEL_CHROME_X
        );
    }

    /// The layout fits the window, across and down, measured rather than modelled.
    ///
    /// It used to assert `TALLEST_COLUMN`, the arithmetic model's figure, and that is how
    /// it came to pass at 1672x1020 while the render clipped a toggle row off the delay
    /// column. The model said 774 where the columns actually lay out at 808.75 — short by
    /// 34.75, a little under one knob row. The model was not the whole of the mistake:
    /// `SLACK` exists because these are estimates and its own comment says the cost of
    /// being short is a hidden section, and this test compared the unslacked figure. A
    /// guard that fails permissively is worse than no guard, because it gets trusted.
    ///
    /// So the question is put to egui instead. `headless::frame` runs the real layout and
    /// reports what the scroll area's contents came to, which is not an estimate of
    /// anything. The model is still checked, by the test below, against this measurement.
    #[test]
    fn the_layout_fits_the_window() {
        let params = crate::LabParams::default();
        let (_ctx, mut out, content) =
            crate::headless::frame(&params, (super::WIDTH as f32, super::HEIGHT as f32));
        // epaint panics on a dropped unapplied delta, and nothing here rasterises.
        out.textures_delta.clear();

        assert!(
            content.x <= super::WIDTH as f32,
            "the columns lay out {} points across but the window is {}: nothing scrolls \
             sideways, so this is content drawn off the edge of the picture",
            content.x,
            super::WIDTH
        );

        let furniture =
            super::CHROME_HEIGHT + super::BAND_HEIGHT + 2.0 * super::WINDOW_MARGIN as f32;
        let room = super::HEIGHT as f32 - furniture;
        assert!(
            content.y <= room,
            "the columns lay out {} points down, and the chrome and band leave {room} of \
             {}: the bottom of the tallest column is off the window",
            content.y,
            super::HEIGHT
        );
    }

    /// The model is a lower bound on the measurement, and within `SLACK` of it.
    ///
    /// `TALLEST_COLUMN` no longer decides anything — nothing outside these tests reads it
    /// — but the counts that feed it are still the thing that notices a section added
    /// without updating the layout, so it is worth keeping honest. Two claims, and
    /// `SLACK`'s comment is what both of them are:
    ///
    /// * It never *over*-states what the columns need, or a layout that fits would be
    ///   reported as too tall.
    /// * It is short by no more than `SLACK`, which is the whole of what that constant
    ///   promises. The gap is 34.75 as this is written, against a slack of 40 — closer to
    ///   the limit than is comfortable, and if a layout change pushes it over, the answer
    ///   is to find what row type the model is undercounting and not to raise `SLACK`.
    #[test]
    fn the_height_model_stays_within_its_own_slack_of_the_measurement() {
        let params = crate::LabParams::default();
        let (_ctx, mut out, content) =
            crate::headless::frame(&params, (super::WIDTH as f32, super::HEIGHT as f32));
        // epaint panics on a dropped unapplied delta, and nothing here rasterises.
        out.textures_delta.clear();

        let modelled = super::TALLEST_COLUMN;
        assert!(
            modelled <= content.y,
            "the model says the columns need {modelled} points but they lay out in \
             {}: it is over-stating, so a layout that fits would be called too tall",
            content.y
        );
        assert!(
            content.y - modelled <= super::SLACK,
            "the model says {modelled} where the columns lay out {}, short by {}, which \
             is past the {} of slack it allows itself: find the row type it undercounts",
            content.y,
            content.y - modelled,
            super::SLACK
        );
    }

    /// The section titles, read from this file so the list cannot drift from the layout.
    fn headings_in_source() -> Vec<String> {
        include_str!("mod.rs")
            .lines()
            .map(str::trim_start)
            .filter(|body| !body.starts_with("///"))
            .filter_map(|body| body.strip_prefix("section(ui, "))
            .filter_map(|rest| rest.split('"').nth(1).map(str::to_owned))
            .collect()
    }

    /// Every section heading fits its column on one line.
    ///
    /// `ui.label` wraps rather than clips, so a heading a pixel too wide becomes two
    /// lines, the column grows, and `HEADING_HEIGHT` is quietly wrong — the same silent
    /// height error `COLUMN_ROWS` guards, arriving by a route that counting rows cannot
    /// see. R42 took two headings to 25 characters, which is what made this worth
    /// measuring rather than estimating.
    ///
    /// Measured with egui's own font stack, so it is the width that will actually be laid
    /// out. `strong()` sets a colour and not a font, so Body is the right style.
    #[test]
    fn every_section_heading_fits_on_one_line() {
        let found = headings_in_source();
        let modelled: f32 = COLUMN_HEADINGS.iter().sum::<f32>() + super::BAND_HEADINGS;
        // Ties this to the counted invariant: were rustfmt to wrap a `section(` call, the
        // title would move to its own line and the scan above would miss it. Without this
        // the test would then pass by measuring nothing.
        assert_eq!(
            found.len() as f32,
            modelled,
            "scanned {} section titles but {modelled} headings are modelled, so the scan \
             is missing some: check whether a `section(` call has been wrapped",
            found.len()
        );

        let ctx = egui::Context::default();
        // Fonts are not built until a pass has run: there is no pixels_per_point before.
        //
        // The pass output has to be taken apart rather than dropped. It carries texture
        // deltas a real backend would upload, and dropping them unapplied panics.
        let mut out = ctx.run_ui(egui::RawInput::default(), |_| {});
        out.textures_delta.clear();
        let font = egui::TextStyle::Body.resolve(&ctx.global_style());
        for title in found {
            let width = ctx.fonts_mut(|f| {
                f.layout_no_wrap(title.clone(), font.clone(), egui::Color32::WHITE)
                    .size()
                    .x
            });
            assert!(
                width <= COLUMN_WIDTH,
                "heading {title:?} lays out {width:.1} px wide against a {COLUMN_WIDTH} px \
                 column, so it will wrap onto a second line"
            );
        }
    }

    /// Measurement mode has to end with the layout that asked for it, panic included.
    ///
    /// A flag left set outlives the frame that set it: every panel laid out on that thread
    /// afterwards reports its minimum size, which is a window that works and is wrong.
    #[test]
    fn a_panic_while_measuring_does_not_leave_the_flag_set() {
        assert!(!measuring(), "the flag was set before the test began");

        let escaped = std::panic::catch_unwind(|| while_measuring(|| panic!("layout gave up")));

        assert!(escaped.is_err(), "the panic did not leave while_measuring");
        assert!(!measuring(), "the flag outlived the panic");
    }

    /// Runs one frame of `chrome` and reports what still holds focus after it.
    fn focus_after_chrome(mut body: impl FnMut(&mut egui::Ui)) -> Option<egui::Id> {
        let ctx = egui::Context::default();
        let mut out = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(400.0, 300.0),
                )),
                ..Default::default()
            },
            |ui| {
                chrome(ui, "focus-test", egui::Vec2::new(200.0, 150.0), &mut body);
            },
        );
        // The font atlas arrives as a texture delta and epaint panics on drop if one
        // goes unapplied. Nothing here rasterises, so it is dropped on purpose.
        out.textures_delta.clear();
        ctx.memory(|m| m.focused())
    }

    /// A clicked control gives the keyboard back, so the host still gets the spacebar.
    ///
    /// The editor keeps a key only when `egui_wants_keyboard_input` says so, and egui
    /// answers that from whether *any* widget holds focus. A clicked button or knob keeps
    /// focus in egui, so before this one click anywhere took the transport's spacebar
    /// until the window closed — reported from Reaper, where other plugins pass it on.
    #[test]
    fn a_clicked_control_hands_the_keyboard_back_to_the_host() {
        let left = focus_after_chrome(|ui| {
            let b = ui.button("a control");
            b.request_focus();
        });
        assert_eq!(
            left, None,
            "a control kept the keyboard, so the host never sees the spacebar"
        );
    }

    /// A value being typed keeps the keyboard, because it is genuinely using it.
    ///
    /// The other half of the claim, and the one that stops the fix from being "never
    /// accept a key": the knob's value field has to go on receiving digits. Without this
    /// a release that surrendered focus unconditionally would pass both tests above and
    /// still break typing.
    #[test]
    fn a_value_being_typed_keeps_the_keyboard() {
        let mut text = String::from("12");
        let left = focus_after_chrome(|ui| {
            let e = ui.add(egui::TextEdit::singleline(&mut text));
            e.request_focus();
        });
        assert!(
            left.is_some(),
            "the value field lost the keyboard, so a typed value cannot be entered"
        );
    }

    /// Modifiers do not depend on any of this.
    ///
    /// Recorded because it is the question the fix invites: if the editor stops keeping
    /// keys, does shift-drag still work? It does, and not by luck —
    /// `egui-baseview` calls `update_modifiers` at the top of its keyboard arm, before it
    /// decides whether the key was captured, so modifier state is tracked either way.
    /// A test cannot reach that code from here, so this one pins the part that is ours.
    /// It is not idle: egui clears every modifier on `WindowFocused(false)`, so a release
    /// that went about losing focus the wrong way would drop shift mid-drag.
    #[test]
    fn handing_the_keyboard_back_does_not_disturb_the_modifiers() {
        let ctx = egui::Context::default();
        let seen = std::cell::Cell::new(egui::Modifiers::NONE);
        let mut out = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(400.0, 300.0),
                )),
                // `ModifiersChanged`, not `Key`: egui takes its modifier state from the
                // former only, which is worth knowing before writing a test that sets
                // modifiers on a key event and watches it read back as none.
                events: vec![egui::Event::ModifiersChanged(egui::Modifiers::SHIFT)],
                ..Default::default()
            },
            |ui| {
                chrome(ui, "mod-test", egui::Vec2::new(200.0, 150.0), |ui| {
                    ui.button("a control").request_focus();
                });
                seen.set(ui.input(|i| i.modifiers));
            },
        );
        out.textures_delta.clear();
        assert!(seen.get().shift, "shift was lost with the focus");
    }
}
