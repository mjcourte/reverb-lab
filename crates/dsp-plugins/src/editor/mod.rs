//! The plugin editor.
//!
//! Laid out by signal flow rather than parameter id. `nice_plug_egui` ships only
//! `ParamSlider`, so every primitive here is written here: `knob` for anything
//! continuous, `toggle` for a bool, `choice` for an enum of exactly two, `dropdown` for
//! three or more. All of them make the host's begin/set/end gesture calls, so automation
//! records every control, painted or not. `README.md` is the folder's reasoning.
//!
//! Density and Decay sit side by side deliberately: Density drives six internal settings
//! and Decay is pointedly not one of them, so the independence is visible.
//!
//! ## Sizing
//!
//! Labels are added with `add_sized` at a fixed `LABEL_WIDTH` and every column is the same
//! computed `COLUMN_WIDTH`. `set_min_width` on an inner column cannot widen the window, so
//! a width picked by eye clips its contents rather than growing the frame.

// No `use egui`: the extern prelude already resolves `egui::`. The crate stays a direct
// dependency for its `default_fonts` feature, which nothing else in the graph turns on.
// See the note in Cargo.toml, and ADR-0021 for what its absence looks like.
use nice_plug::context::gui::GuiContext;
use nice_plug::editor::dpi::LogicalSize;
use nice_plug::prelude::*;
use nice_plug_egui::{
    baseview, create_egui_editor, resizable_window::ResizableWindow, EguiEditor, EguiEditorState,
    EguiNiceSettings, Frame, NiceEguiApp, RepaintNotifier,
};
use std::sync::Arc;

use crate::front::lab;
use crate::{presets, LabParams};

/// The knob and the scope, each in its own file; what is left here is layout.
///
/// Those two are drawing, with their own geometry and no stake in the height model, and
/// they are what gets tuned by hand.
mod knob;
mod meter;
mod scope;
mod sweep;
mod userbank;

pub(crate) use knob::{
    knob, knob_enabled, knob_linked, knob_switched, knobs, KNOB_CELL_HEIGHT, KNOB_WIDTH,
};
pub(crate) use meter::{meter, MeterOrigin};
pub(crate) use scope::{lfo_cycle, scope, Trace, SCOPE_POINTS};
pub(crate) use sweep::{sweep_picture, SweepVoice};
pub(crate) use userbank::user_bank_row;
pub use userbank::UserBank;

/// How wide and tall the tail-modulation picture is drawn.
pub(crate) const SCOPE_WIDTH: f32 = 300.0;
pub(crate) const SCOPE_HEIGHT: f32 = 128.0;
/// The picture is a box with a border; the knobs below want to be clear of it.
pub(crate) const SCOPE_KNOB_GAP: f32 = 10.0;

use crate::params::{LateGroup, TailGroup};
use dsp_core::Lfo;

/// Widest label is "Bass Crossover"; this leaves room for it without wrapping.
const LABEL_WIDTH: f32 = 116.0;
const SLIDER_WIDTH: f32 = 150.0;

/// How wide a captioned button group may grow before it wraps.
///
/// The slider width a selector stands in place of. Narrower stacks the Lab's
/// "Scatter (continuous)" into three lines.
pub(crate) const CHOICE_WIDTH: f32 = SLIDER_WIDTH;
/// The switch pill. Narrow, because its whole job is to not look like a slider.
const TOGGLE_WIDTH: f32 = 36.0;
/// Explanatory text: the notes, the subtitle, the map axis labels.
///
/// Full text colour, separated by size alone. egui's `.weak()` is about 45 % of the text
/// colour, which on this ground is grey on grey, and `.small()` is about 9 pt: both suit a
/// desktop app read up close rather than a plugin window across a desk.
const SECONDARY_SIZE: f32 = 11.5;
/// Inset between the window frame and anything drawn in it.
///
/// `i8` because that is what `egui::Margin` takes.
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
/// Enough to read as two things, and not so much that a narrow front end's header
/// stretches past its widest section.
const TITLE_GAP: f32 = 14.0;
const PANEL_STROKE: f32 = 1.0;

/// The caption over a group of knobs inside a panel.
const GROUP_CAPTION_HEIGHT: f32 = 13.0;

/// Size of the end labels under a knob and of the scope's axis figures.
///
/// Smaller than `SECONDARY_SIZE`: two numbers under every knob is a lot of text, and they
/// are a scale rather than a value. Here rather than in `knob` because the scope wants it
/// too.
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

/// The three columns side by side, which is how wide the editor really is. The region map
/// is capped to it so the whole thing reads as one block rather than a wide strip under a
/// narrow one. It was four until Notes went under Structure: a column holding one
/// paragraph spent a quarter of the window on it.
const COLUMNS: f32 = 3.0;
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
/// The artwork once decided this, because a photograph cannot be resized without either
/// softening it or leaving the window partly uncovered. With the ground generated rather
/// than photographed, and painted rather than decoded, there is no artwork left to have an
/// opinion: this is simply the size the columns want. `README.md`. It came down from 1080 when the Lab became
/// a dual delay and a reverb: the tremolo, the micropitch and the gate took three
/// panels with them, and the tap train a row. 780 is the first height that fits, so
/// this keeps a row of headroom rather than sitting on the limit.
///
/// `every_computed_window_is_a_fixed_point` is what holds it to that, the layout's own
/// measurement has to come back to these two numbers.
pub(crate) const WINDOW: (u32, u32) = (1260, 940);
const WIDTH: u32 = WINDOW.0;
const HEIGHT: u32 = WINDOW.1;

/// One section heading: a label plus its spacing.
const HEADING_HEIGHT: f32 = 26.0;
/// The Notes block, one wrapped paragraph, the other two sitting on the controls they
/// describe. At SECONDARY_SIZE rather than egui's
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

/// Every column is modelled and the window takes the tallest, so a row moving between
/// columns cannot silently pick the wrong one. `README.md` is why all three.
///
/// `the_column_counts_match_the_layout` reads this file and recounts them, so a row added
/// without updating these fails the suite rather than quietly resizing the window.
///
/// Knob rows count as rows of up to `KNOBS_PER_ROW`, one group at a time, because each
/// `knobs` block wraps on its own: two groups of two are two rows, not one. Only the last
/// column carries the Notes block, and every selector is one row.
const COLUMN_ROWS: [f32; 3] = [1.0, 4.0, 0.0];
const COLUMN_KNOB_ROWS: [f32; 3] = [3.0, 2.0, 0.0];
const COLUMN_GROUP_ROWS: [f32; 3] = [2.0, 1.0, 4.0];
const COLUMN_HEADINGS: [f32; 3] = [2.0, 3.0, 1.0];
/// The band across the top, which the section scan sees but no column holds.
#[cfg(test)]
const BAND_HEADINGS: f32 = 2.0;
/// The band: a heading, its knob rows, and the panel around them. One row, because the
/// feed matrix is drawn as a single run of knobs.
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
const COLUMN_2: f32 = modelled(1, NOTES_HEIGHT);
// The modulation picture, which is not a row of any kind the counter knows: it is
// drawn straight into the panel between the early sweep and the three late pairs.
const COLUMN_3: f32 = modelled(2, SCOPE_HEIGHT + SCOPE_KNOB_GAP);
const TALLEST_COLUMN: f32 = taller(taller(COLUMN_1, COLUMN_2), COLUMN_3);
/// The title row and the three pickers that share it: one row and no rule.
///
/// The window margin is counted in `CONTENT_HEIGHT` rather than here, and `SLACK` absorbs
/// what the title row itself comes to.
const CHROME_HEIGHT: f32 = 22.0 + PANEL_CHROME;
/// Slack, these being estimates of what egui will lay out. Too tall costs nothing and too
/// short hides a section.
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
/// It saves height rather than costing it, which is not obvious: a group wraps whole, so
/// three pairs fit two per row where six loose knobs wrapped four and two. `README.md` has
/// the case that asks for it.
///
/// `wide` is the group's width in knobs, stated rather than measured because
/// `horizontal_wrapped` has to know how much room the group needs before its contents are
/// drawn, which is also why `knob` allocates an exact cell.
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
/// egui selectable labels driven through `ParamSetter`, with the begin/set/end gesture
/// calls the host needs in order to record the change as automation. `Enum::variants`
/// supplies the names and `from_index` the values, so this works for any enum parameter
/// without naming its variants here.
///
/// The caption sits **above** the buttons rather than in a column beside them, so a
/// selector does not widen the panel it sits in by a whole `LABEL_WIDTH`.
///
/// Used where seeing every option at once beats opening a list. Long lists go to
/// `dropdown`, because these buttons wrap and a wrapped selector can push a section off
/// the bottom of the window.
pub(crate) fn choice<T>(ui: &mut egui::Ui, label: &str, param: &EnumParam<T>, setter: &ParamSetter)
where
    T: Enum + PartialEq + Copy + 'static,
{
    let group = ui.vertical(|ui| {
        // Bounded so a long variant name wraps instead of widening the panel, and narrow
        // enough that four short names stack two by two.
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
/// A two-variant switch under `choice`'s width cap spends a whole row on the wrap and buys
/// nothing by it.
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
/// For a chooser whose variants are a *mode* rather than a voicing: read once when setting
/// the patch up, so one line of height rather than four. `choice` stays for the ones a hand
/// moves about while listening.
pub(crate) fn picker<T>(ui: &mut egui::Ui, label: &str, param: &EnumParam<T>, setter: &ParamSetter)
where
    T: Enum + PartialEq + Copy + 'static,
{
    // Horizontal, so a header grows sideways rather than taller: a caption stacked above
    // its own control is a second row, and in a title bar that pushes every panel down.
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
/// A count is a choice and not a quantity you aim at, and `knob` maps the whole travel onto
/// the range, so four values sit a third of a travel apart and reading the next one takes a
/// deliberate pull: a knob that sticks.
///
/// Captioned above like `choice`, for the same reason.
pub(crate) fn steps(ui: &mut egui::Ui, label: &str, param: &IntParam, setter: &ParamSetter) {
    let group = ui.vertical(|ui| {
        ui.label(secondary(ui, label));
        // One row, and no `CHOICE_WIDTH` cap on it. A count is a ruler, so the gap between
        // two values is a distance and a wrap puts the last mark under the first, saying
        // the scale restarts there. Named choices wrap into a tidy grid instead.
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
/// [`knobs`] wraps at four, which two callers cannot have: the voice grid is five columns
/// wide and every column has to stay under its own heading, and a row centred beneath a
/// scope has no way to say where it should start. `lead` is that blank space, in points.
pub(crate) fn grid_row(ui: &mut egui::Ui, lead: f32, body: impl FnOnce(&mut egui::Ui)) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        if lead > 0.0 {
            ui.add_space(lead);
        }
        body(ui);
    });
}

/// A bool parameter as a switch: a pill with a knob that slides, so a glance tells it from
/// the continuous controls around it.
///
/// Painted rather than assembled from widgets, egui having no switch, but the gesture
/// plumbing is begin, set, end as everywhere else, so the host records the change as
/// automation.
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

/// An enum parameter as a drop-down.
///
/// One row whatever the count, and unlike a slider it shows the options without dragging
/// through them. The segmented buttons below are fine for two options and bad for more;
/// `README.md` has the row counts that decided it.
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
/// The panel is not decoration: the ground has a lot of local contrast and a label drawn
/// straight onto it loses wherever it crosses a bright patch. Translucent rather than
/// opaque, so at `PANEL_ALPHA` the ground still reads through and a panel is a recess in it
/// rather than a rectangle laid on top; a shadow separates the two. `README.md` is the
/// record.
///
/// `width` is the panel's inner width, or `None` to shrink-wrap its contents. Every section
/// in a column passes `PANEL_WIDTH`, which is what keeps a column's edges straight. The
/// band across the top passes `None`, its panels sitting side by side, so a stated width
/// there would be hand-added from five knobs, two gaps and a monitor pair.
pub(crate) fn section(
    ui: &mut egui::Ui,
    title: &str,
    width: Option<f32>,
    body: impl FnOnce(&mut egui::Ui),
) {
    let drawn = panel().show(ui, |ui| {
        // Top-down explicitly: a frame's contents inherit the layout around it, so without
        // this a section placed in a `horizontal_top` row puts its heading to the left of
        // its contents and lays every row out side by side.
        ui.vertical(|ui| {
            // Both bounds, so a short section's panel is as wide as a tall one's rather
            // than shrinking to its widest row.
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
/// Compiled out entirely when not testing.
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
/// the rendered picture breaks the first time the finish changes. Measured rather than
/// modelled, which is the rule `the_layout_fits_the_window` follows.
#[cfg(test)]
pub(crate) fn panel_widths() -> Vec<(String, Option<f32>, f32)> {
    PANEL_WIDTHS.with(|w| w.borrow().clone())
}

/// The frame every section sits in.
///
/// Darker than the ground by an alpha rather than by a colour, so the panel reads as a
/// recess in it. One finish, which `chrome` pins the visuals to.
fn panel() -> egui::Frame {
    let fill = egui::Color32::from_black_alpha(PANEL_ALPHA);
    egui::Frame::new()
        .fill(fill)
        .inner_margin(PANEL_MARGIN)
        .corner_radius(PANEL_RADIUS)
        // A hairline of the opposite tone, which stops two stacked panels reading as one
        // tall one where their shadows overlap.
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
/// In the title row there is no column to line up with, so `dropdown`'s `LABEL_WIDTH`
/// would be a gap rather than an alignment.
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
/// The flag is a parameter rather than an `if` around the call so that the layout scanner
/// in this file's tests still sees one `column(` per column.
fn column(ui: &mut egui::Ui, body: impl FnOnce(&mut egui::Ui)) {
    ui.vertical(|ui| {
        // Both bounds: the maximum stops a wrapped paragraph pushing a column wider than
        // its share and clipping a neighbour.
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
    /// The player's own presets, as files rather than a table. Editor state, as
    /// `last_preset` is.
    bank: UserBank,
    gui: Option<GuiContext>,
}

thread_local! {
    /// Set while a panel is being laid out only so that it can be measured.
    ///
    /// A front end's window size is computed by laying its panel out, and the parameters a
    /// layout needs carry the window size with them, so without this a measurement would
    /// ask for the number it is producing. The editor state does not affect layout, so any
    /// size will do while this is set, and the ground is skipped because generating a noise
    /// field costs real time and cannot move a control.
    static MEASURING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Whether the frame being laid out is a measurement rather than a picture.
pub(crate) fn measuring() -> bool {
    MEASURING.with(|m| m.get())
}

/// Lay something out as a measurement. Not re-entrant, and does not need to be.
///
/// The flag is cleared by a guard rather than after the call: a panic in the layout would
/// otherwise leave it set for the life of the thread, and every panel drawn afterwards
/// would report its minimum size instead of the size it wants, which is a working layout at
/// the wrong dimensions and indistinguishable downstream from the real thing.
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
/// the Lab and the twelve front ends share it.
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
        // Dark whatever the host asked for: the panels, their hairlines and the text are
        // all built for a dark ground, and a host reporting a light theme would otherwise
        // put light panels and dark text over this.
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
/// anywhere takes the spacebar from the transport until the editor closes.
///
/// **This works only where the backend reads that status, which on baseview 0.4.2 means
/// macOS and not Windows**, whose backend blanks the message after discarding what the
/// window procedure returns. Kept because it is correct and costs nothing.
/// `DEAD-ENDS.md` has the trace.
///
/// The only widget here with a real claim on the keyboard is the knob's value field while
/// it is being typed into, which `TextEdit::load_state` recognises without the panels
/// having to report it: a focused id with text-edit state behind it is a text field, and
/// anything else is a control that happens to have been clicked.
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
/// On a panel because the ground is a noise field, against which bare title text is the
/// least readable in the editor. `body` draws *inside* this panel for the same reason,
/// which is the arrangement the Lab's heading and preset picker have always had.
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
/// Separate from `LabApp::ui` so it can be drawn without a window: `ui` takes a
/// `baseview::Frame` the layout never uses, and with the frame gone an `egui::Context` and
/// a stub `GuiContext` are enough. That is what `headless` provides, what lets a test check
/// the glyphs, and what `cargo xtask render` draws. ADR-0021 is the tofu bug that went
/// unnoticed while nothing here could draw text outside a host.
pub(crate) fn layout(
    ui: &mut egui::Ui,
    params: &LabParams,
    presets: &[presets::Preset],
    last_preset: &mut Option<usize>,
    bank: &mut UserBank,
    setter: &ParamSetter,
) -> egui::Vec2 {
    // What the columns actually came to, measured rather than modelled. The arithmetic
    // model below still catches a row added without updating it, but it is optimistic by
    // about a row, and a guard that fails permissively is worse than none. A `Cell`
    // because the scroll area is several closures deep and cannot return through them.
    let content = std::cell::Cell::new(egui::Vec2::ZERO);

    // The Lab draws its own heading rather than calling `title`: here it shares a panel
    // with the preset picker, which no other front end has.
    chrome(ui, "bitshop-lab", egui::Vec2::new(420.0, 320.0), |ui| {
        let p: &LabParams = params;

        // The title and the preset picker share one panel, the chrome above
        // the controls.
        panel().show(ui, |ui| {
            // Title and the three pickers on one row. Starting points: the
            // parameter space is continuous and mostly unnamed, so without
            // these the only way in is to guess.
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = ROW_SPACING;
                ui.heading(crate::TITLE);
                ui.add_space(24.0);
                let start = secondary(ui, "Start from");
                ui.label(start);
                // Names the preset last applied, which is not a claim that the
                // parameters still match it: every control stays live, and a
                // preset here is a starting point rather than a mode. Empty
                // until one is chosen, reopening included, because the plugin's
                // state holds parameter values and not where they came from.
                egui::ComboBox::from_id_salt("preset")
                    .selected_text(last_preset.map_or("", |i| presets[i].name))
                    .width(SLIDER_WIDTH)
                    .show_ui(ui, |ui| {
                        for (i, preset) in presets.iter().enumerate() {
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

                // The player's own presets, beside the ones that ship. The
                // Lab's whole parameter set is nested, so it has no held
                // groups to add here.
                ui.add_space(24.0);
                user_bank_row(ui, bank, &[p as &dyn Params], &[], setter);

                // Channel Mode lives here rather than in a panel of its own:
                // one drop-down, set once for a session, and the title row
                // had the width spare.
                ui.add_space(24.0);
                ui.label(secondary(ui, "Channels"));
                dropdown_compact(ui, &p.output.channel_mode, setter);
            });
        });
        ui.add_space(PANEL_GAP);

        // The band across the top: what the signal does on the way through,
        // and what happens to it on the way out. Both are set while listening
        // to the whole plugin rather than to one half of it, which is why they
        // sit above the columns. Here *instead of* in their sections, never as
        // well as, a control in two places being a value to check twice. Each
        // panel is sized to its contents, since they sit side by side.
        ui.horizontal_top(|ui| {
            section(ui, "Signal path", None, |ui| {
                // The feed matrix, in one row, in signal order: the dry first
                // at the corner the signal enters, then each insert's feeds
                // followed by its own output level. No feed runs backwards,
                // which would close a loop between two modules that each hold
                // delay and whose stability nobody can guarantee;
                // `no_feed_runs_backwards_through_the_chain` enforces it.
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = ROW_SPACING;
                    knob(ui, "In -> Early", &p.routing.input_to_delay, setter);
                    knob(ui, "In -> Late", &p.routing.input_to_reverb, setter);
                    // Pre-fader, which is the one fact about this knob that the
                    // name cannot carry: muting the early stage to listen to the
                    // tail must not also stop feeding the tail.
                    knob(ui, "Early -> Late", &p.early_mix.delay_send, setter);
                    knob(ui, "Early -> Out", &p.early_mix.delay_level, setter);
                    knob(ui, "Late -> Out", &p.late_mix.late_level, setter);
                    // The dry path, last because it is the one feed that
                    // touches neither stage, and named for where it goes.
                    knob(ui, "In -> Out", &p.routing.input_to_out, setter);

                    // No mutes: a feed turned to zero is the same silence, and
                    // the row costs more than the click saves. They are still
                    // parameters and the host can still automate them.
                });
            });
            // One panel, because both are the same stage: everything here
            // happens after the wet sum, on the way out.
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
                column(ui, |ui| {
                    // Above the delay rather than away in the last column: ducking is
                    // set against the dry signal going in, which is what the panel
                    // under it is the start of.
                    section(ui, "Ducking", Some(PANEL_WIDTH), |ui| {
                        knobs(ui, |ui| {
                            knob(ui, "Duck", &p.dynamics.duck_amount, setter);
                            knob(ui, "Swell", &p.dynamics.swell, setter);
                            knob(ui, "Threshold", &p.dynamics.duck_threshold, setter);
                            knob(ui, "Release", &p.dynamics.duck_release, setter);
                        });
                    });

                    section(ui, "Early Reflections (Delay)", Some(PANEL_WIDTH), |ui| {
                        // Every switch in the corner of the knob it governs,
                        // which is how the Delay front end draws the same
                        // three. The dial is a circle in a square cell, so its
                        // corners are space the layout has already paid for.
                        knobs(ui, |ui| {
                            // The caption carries the mode, so the knobs stay
                            // L and R in both: Time or Division is a fact
                            // about the pair, not about either side of it.
                            let synced = p.early.delay_sync.value();
                            group(ui, if synced { "Division" } else { "Time" }, 2, |ui| {
                                knob_switched(
                                    ui,
                                    "L",
                                    &p.early.delay_time_l,
                                    &p.early.delay_div_l,
                                    &p.early.delay_sync,
                                    setter,
                                );
                                // Linked as well as switched: R follows L when
                                // the link holds, and the dial greys out
                                // because the number it shows is then computed.
                                if p.early.delay_link.value() {
                                    knob_linked(
                                        ui,
                                        "R",
                                        &p.early.delay_time_r,
                                        &p.early.delay_link,
                                        setter,
                                    );
                                } else {
                                    knob_switched(
                                        ui,
                                        "R",
                                        &p.early.delay_time_r,
                                        &p.early.delay_div_r,
                                        &p.early.delay_link,
                                        setter,
                                    );
                                }
                            });
                            group(ui, "Offset", 2, |ui| {
                                knob(ui, "L", &p.early.delay_offset_l, setter);
                                knob(ui, "R", &p.early.delay_offset_r, setter);
                            });
                        });
                        knobs(ui, |ui| {
                            group(ui, "Feedback", 2, |ui| {
                                knob(ui, "L", &p.early.delay_feedback, setter);
                                knob_linked(
                                    ui,
                                    "R",
                                    &p.early.delay_feedback_r,
                                    &p.early.delay_fb_link,
                                    setter,
                                );
                            });
                        });
                        knobs(ui, |ui| {
                            knob(ui, "Delay Input", &p.early.delay_input_focus, setter);
                            knob(ui, "Cross-feed", &p.early.delay_crossfeed, setter);
                            knob(ui, "Damping", &p.early.delay_damping, setter);
                            knob(ui, "Character", &p.early.delay_character, setter);
                            knob(ui, "Sweep Phase", &p.early.mod_stereo_phase, setter);
                        });
                        // No tap train: one tap a side is what a dual delay is,
                        // and the trains are the Multitap's and the Mega's
                        // subject (`../front/README.md`).
                        dropdown(ui, "Device", &p.early.delay_device, setter);
                    });
                });

                column(ui, |ui| {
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
                    });

                    // Under the reverb it shapes: every control on it is a
                    // late_* one.
                    section(ui, "Structure", Some(PANEL_WIDTH), |ui| {
                        dropdown(ui, "Lines (Max)", &p.continuum.late_lines, setter);
                        // No topology menu and no ring controls: what this panel
                        // is is a delay into a reverb, and a reverb here
                        // scatters, as the Reverb front end's does. The core
                        // keeps both walks and `dsp-measure --bin topology`
                        // measures them.
                        knobs(ui, |ui| {
                            group(ui, "Input", 1, |ui| {
                                knob(ui, "Focus", &p.network_shape.late_input_focus, setter);
                            });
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

                    // Every control here is a `late_*` one: this shapes the
                    // FDN and nothing else.
                });

                column(ui, |ui| {
                    // Here rather than beside the rest of the network: these
                    // four are the group the Reverb front end holds, so the Lab
                    // is the only panel that draws them. Both modulators under
                    // one heading, the delay's sweep and the reverb's being the
                    // same kind of control over two stages, and each keeps its
                    // stage's name because "Depth" alone would be four knobs
                    // with one word between them.
                    section(ui, "Modulation", Some(PANEL_WIDTH), |ui| {
                        knobs(ui, |ui| {
                            group(ui, "Early Sweep", 2, |ui| {
                                knob(ui, "Depth", &p.early.mod_depth, setter);
                                knob(ui, "Rate", &p.early.mod_rate, setter);
                            });
                            // Shape beside Skew, as the late sweep draws its own
                            // wave. The sweep's stereo phase sits with the delay's
                            // own stereo controls.
                            group(ui, "Early Wave", 2, |ui| {
                                knob(ui, "Shape", &p.early.mod_shape, setter);
                                knob(ui, "Skew", &p.early.mod_skew, setter);
                            });
                        });
                        // The picture of the three late modulators, above the
                        // three pairs that set them and below the early sweep
                        // it does not show. Without it nothing says that line
                        // length, matrix and spread are the same kind of thing.
                        let (rows, window_ms) = late_mod_traces(&p.tail, &p.late);
                        let traces: Vec<Trace<'_>> = rows
                            .iter()
                            .map(|points| Trace {
                                points,
                                weight: 1.0,
                            })
                            .collect();
                        // Given the knob row's exact width rather than the
                        // available one: a layout that centres by filling what
                        // it is offered measures four thousand points wide
                        // during the headless pass, where nothing bounds it.
                        let row_width = 4.0 * KNOB_WIDTH + 3.0 * ROW_SPACING;
                        ui.allocate_ui_with_layout(
                            egui::vec2(row_width, SCOPE_HEIGHT),
                            egui::Layout::top_down(egui::Align::Center),
                            |ui| {
                                scope(
                                    ui,
                                    egui::vec2(SCOPE_WIDTH, SCOPE_HEIGHT),
                                    &traces,
                                    (-1.0, 1.0),
                                    0.0,
                                    window_ms,
                                    "",
                                );
                            },
                        );
                        ui.add_space(SCOPE_KNOB_GAP);
                        knobs(ui, |ui| {
                            group(ui, "Line Length", 2, |ui| {
                                knob(ui, "Depth", &p.tail.late_mod_depth, setter);
                                knob(ui, "Rate", &p.tail.late_mod_rate, setter);
                            });
                            group(ui, "Feedback Matrix", 2, |ui| {
                                knob(ui, "Depth", &p.late.late_matrix_depth, setter);
                                knob(ui, "Rate", &p.late.late_matrix_rate, setter);
                            });
                        });
                        knobs(ui, |ui| {
                            group(ui, "Input Spread", 2, |ui| {
                                knob(ui, "Depth", &p.late.late_dist_depth, setter);
                                knob(ui, "Rate", &p.late.late_dist_rate, setter);
                            });
                        });
                        // Two captions rather than one repeated: these four
                        // shape one oscillator, but Wave is what the cycle
                        // looks like and Drift is where it sits and how
                        // steadily it keeps time.
                        knobs(ui, |ui| {
                            group(ui, "Late Wave", 2, |ui| {
                                knob(ui, "Shape", &p.tail.late_mod_shape, setter);
                                knob(ui, "Skew", &p.tail.late_mod_skew, setter);
                            });
                            group(ui, "Late Drift", 2, |ui| {
                                knob(ui, "Bias", &p.tail.late_mod_bias, setter);
                                knob(ui, "Jitter", &p.tail.late_mod_jitter, setter);
                            });
                        });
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
/// measures. Shared by the map and the region row rather than built twice.
fn late_coord(p: &LabParams) -> dsp_core::instrument::regions::Coord {
    dsp_core::instrument::regions::Coord::new(
        p.continuum.late_density.value(),
        p.continuum.late_size.value(),
        dsp_core::Tone::new(p.continuum.late_tone.value()).damping_hz(),
        p.output.post_lowpass.value(),
    )
}

/// Jump the late section to a landmark's centre.
///
/// Beside the region row rather than beside Density, for the reason the row is there: the
/// position is a function of four controls, and this is the thing that writes it.
///
/// Sets the three axes a region names and nothing else, which is the restraint
/// `Region::apply_to` already shows about decay. One of the three reaches outside this
/// section, the post low-pass is in Output, so the hover text says so, since a
/// control that silently moves another column's slider is worse than no control.
fn go_to_row(ui: &mut egui::Ui, p: &LabParams, setter: &ParamSetter) {
    let row = ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = ROW_SPACING;
        ui.add_sized([LABEL_WIDTH, ROW_HEIGHT], egui::Label::new("Go to"));
        // Nothing selected, ever. Going to a landmark is an action, and the row above
        // already says where you are, so a box claiming the same thing could contradict
        // it the moment a slider moved.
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

/// Names the region the late settings land in, as the last row of the section that sets
/// them.
///
/// At the end of "Late Reflections (Reverb)" rather than beside Density: the position is a
/// function of four controls, density, size, the tone macro and the post low-pass, and
/// three of them are in that section. Beside Density it would read as though density
/// decided it. The map below says the same and more; this row exists so that the answer is
/// next to the controls that move it.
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
        // unresizable, so a default size that is slightly wrong becomes a default size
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

/// Attach a parameter's explanation to a whole control row.
///
/// On the row rather than on the label, so hovering the control explains it too, the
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

/// The three late modulators as one picture: line length, feedback matrix, input spread.
///
/// Shared, because the Lab and the Reverb draw the same three over the same two groups
/// and a second copy of this is a second thing to keep true.
pub(crate) fn late_mod_traces(tail: &TailGroup, late: &LateGroup) -> (Vec<Vec<f32>>, f32) {
    let rates = [
        tail.late_mod_rate.value(),
        late.late_matrix_rate.value(),
        late.late_dist_rate.value(),
    ];
    let depths = [
        tail.late_mod_depth.value(),
        late.late_matrix_depth.value(),
        late.late_dist_depth.value(),
    ];
    // The slowest rate sets the window. A modulator at zero depth is not drawn and so has
    // no say in it; with all three silent any window will do.
    let slowest = rates
        .iter()
        .zip(depths.iter())
        .filter(|(_, d)| **d > 0.0)
        .map(|(r, _)| r.max(1e-4))
        .fold(f32::INFINITY, f32::min);
    let window_secs = if slowest.is_finite() {
        1.0 / slowest
    } else {
        1.0
    };

    let mut rows = Vec::with_capacity(3);
    for (i, (rate, depth)) in rates.iter().zip(depths.iter()).enumerate() {
        let rate = rate.max(1e-4);
        // One sample per scope point across the whole window, whatever the rate, so a fast
        // modulator draws its several cycles inside it.
        let mut lfo = Lfo::new(rate, SCOPE_POINTS as f32 / window_secs);
        if i == 0 {
            lfo.set_shape_axis(tail.late_mod_shape.value());
            lfo.set_skew(tail.late_mod_skew.value());
            lfo.set_bias(tail.late_mod_bias.value());
            lfo.set_jitter(tail.late_mod_jitter.value());
        }
        // Scaled by its own depth against the largest in play, so a modulator turned down
        // draws smaller than one turned up and one at zero draws flat.
        let reach = depths.iter().cloned().fold(0.0f32, f32::max).max(1e-6);
        let scale = depth / reach;
        let mut row = Vec::with_capacity(SCOPE_POINTS + 1);
        for _ in 0..=SCOPE_POINTS {
            // The spread sweep is unipolar in the network, so it is unipolar here too.
            let v = if i == 2 {
                0.5 + 0.5 * lfo.value()
            } else {
                lfo.value()
            };
            row.push(v * scale);
            lfo.advance(1);
        }
        rows.push(row);
    }
    (rows, window_secs * 1000.0)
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
    /// The window height is derived from hand-written counts, and nothing reads the columns
    /// at run time, so this reads the source instead.
    fn counted() -> (Vec<f32>, Vec<f32>, Vec<f32>, Vec<f32>) {
        let source = include_str!("mod.rs");
        let (mut rows, mut headings) = (Vec::new(), Vec::new());
        let mut knob_rows: Vec<f32> = Vec::new();
        let mut group_rows: Vec<f32> = Vec::new();
        let mut group = 0usize;
        let mut captioned = false;
        for line in source.lines() {
            let body = line.trim_start();
            // The call name and nothing more. `row(ui, "` looks safer and is not: rustfmt
            // wraps a call that runs past `max_width`, so the fuller pattern counts one
            // row fewer and fails pointing at the layout when the formatting moved.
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
        for (i, height) in [super::COLUMN_1, super::COLUMN_2, super::COLUMN_3]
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
    /// Two failures in one check. Narrower than the rest is a section whose widest row is
    /// under `PANEL_WIDTH` and which did not get stretched to match, which reads as ragged
    /// edges down a column. *Wider* is a row that outgrew `PANEL_WIDTH`: `ParamSlider`
    /// sizes its value box to the text in it, so a reworded unit or a longer number is all
    /// it takes, and nothing else in the project would notice.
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
    /// The question is put to egui: `headless::frame` runs the real layout and reports what
    /// the scroll area's contents came to, which is not an estimate of anything. The model
    /// is checked against this measurement by the test below, never the other way round,
    /// for the reason in `DEAD-ENDS.md`.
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
    /// Nothing outside these tests reads `TALLEST_COLUMN`, but the counts that feed it are
    /// what notice a section added without updating the layout. Two claims:
    ///
    /// * It never *over*-states what the columns need, or a layout that fits would be
    ///   reported as too tall.
    /// * It is short by no more than `SLACK`, which is the whole of what that constant
    ///   promises. The gap is 34.75 against a slack of 40, so if a layout change pushes it
    ///   over, the answer is to find the row type the model undercounts rather than to
    ///   raise `SLACK`.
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
    /// lines, the column grows, and `HEADING_HEIGHT` is quietly wrong, the same silent
    /// height error `COLUMN_ROWS` guards, arriving by a route that counting rows cannot
    /// see. Two headings at 25 characters is what makes this worth measuring rather than
    /// estimating.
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
    /// until the window closed, reported from Reaper, where other plugins pass it on.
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
    /// keys, does shift-drag still work? It does, and not by luck:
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
