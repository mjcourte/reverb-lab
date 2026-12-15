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

use crate::assets;
use crate::{presets, Application, LabParams};

/// Widest label is "Bass Crossover"; this leaves room for it without wrapping.
const LABEL_WIDTH: f32 = 116.0;
const SLIDER_WIDTH: f32 = 150.0;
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
const ROW_SPACING: f32 = 6.0;

/// The section panels: how far the rows sit inside one, how round its corners are, how
/// much of the ground shows through it, and the gap to the next panel down.
const PANEL_MARGIN: f32 = 8.0;
const PANEL_RADIUS: u8 = 6;
const PANEL_ALPHA: u8 = 150;
const PANEL_GAP: f32 = 10.0;
const PANEL_STROKE: f32 = 1.0;

/// The knob primitive (R39). `COARSE_DRAG` and `FINE_DRAG` are the pixels of vertical
/// travel for the full range, so a bigger number is a slower control.
/// Close to `KNOB_WIDTH` on purpose. The end labels sit at the two ends of the arc, so a
/// dial much narrower than its cell puts them out past the dial where they read as the
/// neighbouring knob's rather than this one's.
const KNOB_DIAMETER: f32 = 52.0;
const MONITOR_LABEL_WIDTH: f32 = 54.0;
const MONITOR_BUTTON_WIDTH: f32 = 48.0;
const KNOB_WIDTH: f32 = 78.0;
/// The label and the value readout. Shorter than `ROW_HEIGHT`: a knob cell stacks four
/// things, so a couple of points each is a row of knobs per column.
const KNOB_TEXT_HEIGHT: f32 = 16.0;
const KNOB_TRACK: f32 = 4.0;
const END_HEIGHT: f32 = 12.0;
const END_SIZE: f32 = 9.5;
/// How many knobs fit across a panel: `KNOBS_PER_ROW * KNOB_WIDTH` plus the spacing
/// between them must stay inside `PANEL_WIDTH`, which the layout test checks.
const KNOBS_PER_ROW: usize = 4;
const KNOB_ROW_GAP: f32 = 4.0;
const GROUP_CAPTION_HEIGHT: f32 = 13.0;
const KNOBS_ROW_WIDTH: f32 =
    KNOBS_PER_ROW as f32 * KNOB_WIDTH + (KNOBS_PER_ROW as f32 - 1.0) * ROW_SPACING;
const KNOB_GAP_TURNS: f32 = 0.28;
const COARSE_DRAG: f32 = 200.0;
const FINE_DRAG: f32 = 1600.0;
/// Wheel travel for the full range, in scroll units. One notch is about 50 of them, so
/// coarse is roughly forty notches end to end and fine is eight times slower.
const COARSE_WHEEL: f32 = 2000.0;
const FINE_WHEEL: f32 = 16000.0;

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
/// This sizes the window no longer. The artwork does, and this is what gets checked
/// against it: a layout that outgrows the background has content off the edge of the
/// picture, which `the_layout_fits_the_artwork` fails on.
/// Nothing draws from these two: they are the layout model, and their only consumer is
/// the test that checks it fits the artwork. Keeping them out of `cfg(test)` keeps the
/// arithmetic beside the constants it is made of.
#[allow(dead_code)]
const CONTENT_WIDTH: u32 = (COLUMNS_WIDTH + 2.0 * WINDOW_MARGIN as f32) as u32;

/// The window, which is the background artwork at one pixel per point.
///
/// ADR-0032 made the artwork decide this, because a photograph cannot be resized without
/// either softening it or leaving the window partly uncovered. ADR-0052 turns that back
/// around: the background is generated, so its size is an argument and the layout asks for
/// the height it needs. `assets::SIZE` is still what the window is — `cargo xtask
/// background` is how it changes, and the two have to be edited together.
const WIDTH: u32 = crate::assets::SIZE.0;
const HEIGHT: u32 = crate::assets::SIZE.1;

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

/// One row of knobs: the dial, its end labels, its name and its value, plus the gap
/// `knobs` leaves under each wrapped row.
const KNOB_CELL_HEIGHT: f32 =
    KNOB_DIAMETER + END_HEIGHT + 2.0 * KNOB_TEXT_HEIGHT + 3.0 * KNOB_ROW_GAP;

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
const COLUMN_ROWS: [f32; 4] = [5.0, 5.0, 1.0, 1.0];
const COLUMN_KNOB_ROWS: [f32; 4] = [1.0, 2.0, 3.0, 2.0];
const COLUMN_GROUP_ROWS: [f32; 4] = [4.0, 2.0, 0.0, 0.0];
const COLUMN_HEADINGS: [f32; 4] = [1.0, 2.0, 3.0, 2.0];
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

/// A run of knobs, flowing into as many rows as they need.
///
/// `horizontal_wrapped` rather than a hand-rolled grid: each knob allocates a fixed
/// `KNOB_WIDTH`, so egui's own wrapping puts `KNOBS_PER_ROW` of them in a panel and the
/// count never has to be written down twice. A section can hold several of these, and
/// each wraps on its own — which is what keeps a group of two from being pulled onto the
/// end of a group of four and reading as one run of six.
pub(crate) fn knobs(ui: &mut egui::Ui, body: impl FnOnce(&mut egui::Ui)) {
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = egui::vec2(ROW_SPACING, KNOB_ROW_GAP);
        // Wrapping at a stated width rather than at whatever the panel happens to be:
        // the height model counts knob rows as groups of `KNOBS_PER_ROW`, and that count
        // is only true if the layout cannot fit a fifth one in when a panel is roomy.
        ui.set_max_width(KNOBS_ROW_WIDTH);
        body(ui);
    });
    ui.add_space(KNOB_ROW_GAP);
}

/// A knob, as the sixth primitive beside `row`, `toggle`, `choice`, `dropdown` and
/// `monitor_row`.
///
/// Written rather than taken from a crate, and that was measured rather than assumed:
/// `egui_knob` 0.6.5 needs rustc 1.95 against this project's 1.80, and the version that
/// does resolve wants egui ^0.35 while the editor is on 0.37 — a different crate with the
/// same name, which is the trap the `egui` dependency comment in `Cargo.toml` already
/// describes. What a crate would have saved is the arc; what it could not supply is
/// everything below, because none of it is about drawing.
///
/// The bar is `ParamSlider`, not a circle. A control that looks better and does less is a
/// downgrade, so this carries the same gestures:
///
/// * **begin / set / end** around every change, which is what lets a host record it as
///   automation. A control that omits them works under the mouse and is invisible to
///   automation, which is a bug this project has had.
/// * **the wheel**, on hover and without clicking first, which is what this project
///   asked for and what most plugin knobs do.
/// * **drag** to change, vertically — a circular drag is harder to aim and no more
///   expressive at this size.
/// * **shift-drag** for fine adjustment, at `FINE_DRAG`.
/// * **double-click or ctrl-click** to reset to the default.
/// * **click the value to type one**, which is the expensive one and the reason this is
///   not thirty lines. The entry buffer lives in egui memory keyed by the widget's own
///   id, so two knobs cannot share one.
///
/// R39.
pub(crate) fn knob<P: Param>(ui: &mut egui::Ui, label: &str, param: &P, setter: &ParamSetter) {
    // A cell of exactly the size it will occupy, rather than a `vertical` that reports
    // its width only once its contents are in. `horizontal_wrapped` decides whether the
    // next widget fits before drawing it, so a container that cannot say how wide it is
    // never wraps: six knobs ran a 378-point panel out to 480 before this.
    let cell = egui::vec2(KNOB_WIDTH, KNOB_CELL_HEIGHT);
    let layout = egui::Layout::top_down(egui::Align::Center);
    ui.allocate_ui_with_layout(cell, layout, |ui| {
        ui.spacing_mut().item_spacing.y = 2.0;
        ui.set_min_width(KNOB_WIDTH);
        ui.set_max_width(KNOB_WIDTH);

        let (rect, response) = ui.allocate_exact_size(
            egui::Vec2::splat(KNOB_DIAMETER),
            egui::Sense::click_and_drag(),
        );
        // Centred in the column rather than left-aligned: a row of knobs reads as a row
        // only if their centres line up with their labels.
        let rect = egui::Rect::from_center_size(
            egui::pos2(ui.min_rect().center().x, rect.center().y),
            rect.size(),
        );

        let mut normalized = param.modulated_normalized_value();

        // The wheel turns the knob under the pointer, with no click first. Taken before
        // the drag arm because the two are independent: you can wheel a knob you are not
        // holding, which is the point of it.
        //
        // The delta is zeroed once used, or the `ScrollArea` around the columns takes it
        // as well and the whole panel slides while the knob turns.
        let wheel = if response.hovered() {
            ui.ctx().input_mut(|i| {
                let d = i.smooth_scroll_delta.y;
                if d != 0.0 {
                    i.smooth_scroll_delta.y = 0.0;
                }
                d
            })
        } else {
            0.0
        };

        if wheel != 0.0 {
            let fine = ui.input(|i| i.modifiers.shift_only());
            let travel = if fine { FINE_WHEEL } else { COARSE_WHEEL };
            normalized = knob_step(normalized, wheel, travel);
            // A wheel notch is a complete gesture rather than the middle of one: the
            // host gets a begin and an end around each, which is what makes it record
            // as a value change instead of as a drag that never finishes.
            setter.begin_set_parameter(param);
            setter.set_parameter_normalized(param, normalized);
            setter.end_set_parameter(param);
        } else if response.double_clicked()
            || (response.clicked() && ui.input(|i| i.modifiers.command))
        {
            setter.begin_set_parameter(param);
            setter.set_parameter_normalized(param, param.default_normalized_value());
            setter.end_set_parameter(param);
        } else if response.drag_started() {
            setter.begin_set_parameter(param);
        } else if response.dragged() {
            // Vertical and inverted: up is more, which is what a physical knob does
            // under a finger even though it is rotating.
            let fine = ui.input(|i| i.modifiers.shift_only());
            let travel = if fine { FINE_DRAG } else { COARSE_DRAG };
            normalized = knob_step(normalized, -response.drag_delta().y, travel);
            setter.set_parameter_normalized(param, normalized);
        } else if response.drag_stopped() {
            setter.end_set_parameter(param);
        }

        paint_knob(ui, rect, normalized, &response);
        explain(response, param.name());

        knob_ends(ui, param);
        ui.add_sized(
            [KNOB_WIDTH, KNOB_TEXT_HEIGHT],
            egui::Label::new(secondary(ui, label)).truncate(),
        );
        knob_value(ui, param, setter);
    });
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
fn group(ui: &mut egui::Ui, title: &str, wide: usize, body: impl FnOnce(&mut egui::Ui)) {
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

/// One cell shared by two parameters, showing whichever of them is live.
///
/// Not a space saving, though it is one. `process` picks the delay time from either the
/// Time parameters or the Div ones depending on Tempo Sync, and the other pair then
/// contributes nothing at all — so a panel that shows both is showing two controls that
/// do not reach the audio. Turning one of them does nothing and says nothing about why,
/// which is worse than it not being there.
///
/// This is not the kind of mode ADR-0029 refuses. That rule is about the signal path,
/// where a second structure has to earn itself; here there is one structure, one live
/// parameter, and a cell that shows which. The obstruction is real and already in the
/// code: the `if p.early.delay_sync.value()` in `process` is the mode, and the editor was
/// simply not reflecting it.
///
/// A third source is coming — tap tempo (R62) — so the switch is a `bool` the caller
/// computes rather than anything this function knows about sync.
fn dual_knob<A: Param, B: Param>(
    ui: &mut egui::Ui,
    label: &str,
    first: &A,
    second: &B,
    show_second: bool,
    setter: &ParamSetter,
) {
    if show_second {
        knob(ui, label, second, setter);
    } else {
        knob(ui, label, first, setter);
    }
}

/// The two end values, under the knob and flanking it.
///
/// Formatted through the parameter's own `normalized_value_to_string` at 0 and 1 rather
/// than read off a `FloatRange`, which is what makes a dynamic end work: the delay times
/// are a plain 0..1 parameter whose formatter runs the value through `DelayRange`, so
/// these follow the Range drop-down from Flange's 0.1-20 to Long's 100-2000 without
/// knowing that any of that exists. A parameter whose range really is fixed gets the
/// fixed numbers from the same call.
///
/// The unit is left off. It is on the value readout directly below, and twice in a
/// 72-point column is noise rather than information.
fn knob_ends<P: Param>(ui: &mut egui::Ui, param: &P) {
    let lo = param.normalized_value_to_string(0.0, false);
    let hi = param.normalized_value_to_string(1.0, false);
    // `100.0` and `0.0` on a scale are two characters of precision nobody asked for; the
    // readout below keeps its decimal because that one is a value.
    let lo = lo.strip_suffix(".0").unwrap_or(&lo);
    let hi = hi.strip_suffix(".0").unwrap_or(&hi);
    // A parameter whose ends format the same way has nothing to say here. Freeze and the
    // mutes are the obvious case, but a percentage rounded to no decimals can do it too.
    if lo == hi {
        ui.add_space(END_HEIGHT);
        return;
    }
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        let half = egui::vec2(KNOB_WIDTH * 0.5, END_HEIGHT);
        let mid = egui::Align::Center;
        ui.allocate_ui_with_layout(half, egui::Layout::left_to_right(mid), |ui| {
            ui.label(tertiary(ui, lo));
        });
        ui.allocate_ui_with_layout(half, egui::Layout::right_to_left(mid), |ui| {
            ui.label(tertiary(ui, hi));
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

/// One nudge of a knob, as a normalized position.
///
/// Shared by the wheel and the drag so the two cannot drift apart, and a free function so
/// the clamping is testable: a knob that runs past its own ends feeds the host a value
/// outside 0..1, which it will clamp silently and differently from how the editor drew
/// it.
fn knob_step(normalized: f32, delta: f32, travel: f32) -> f32 {
    (normalized + delta / travel).clamp(0.0, 1.0)
}

/// The knob's value, as a label that becomes a text field when clicked.
///
/// Separate from `knob` because the entry state machine is the whole of it: the buffer
/// has to survive between frames, be addressed by this widget and no other, and be
/// abandoned on Escape without writing anything.
fn knob_value<P: Param>(ui: &mut egui::Ui, param: &P, setter: &ParamSetter) {
    let id = ui.scope_id().with("entry");
    let editing: Option<String> = ui.memory(|m| m.data.get_temp(id));

    match editing {
        Some(mut text) => {
            let edit = ui.add_sized(
                [KNOB_WIDTH, KNOB_TEXT_HEIGHT],
                egui::TextEdit::singleline(&mut text)
                    .font(egui::TextStyle::Monospace)
                    .align(egui::Align2::CENTER_CENTER),
            );
            edit.request_focus();

            if ui.input(|i| i.key_pressed(egui::Key::Escape)) || edit.lost_focus() {
                let committed = ui.input(|i| i.key_pressed(egui::Key::Enter));
                if committed {
                    if let Some(v) = param.string_to_normalized_value(&text) {
                        setter.begin_set_parameter(param);
                        setter.set_parameter_normalized(param, v);
                        setter.end_set_parameter(param);
                    }
                }
                ui.memory_mut(|m| m.data.remove::<String>(id));
            } else {
                ui.memory_mut(|m| m.data.insert_temp(id, text));
            }
        }
        None => {
            let shown = param.normalized_value_to_string(param.modulated_normalized_value(), true);
            // Truncated rather than wrapped. A value that wraps makes its cell taller
            // than the others in the row, and the whole row of knobs stops lining up:
            // the offsets read "0.0 % of time", which is two lines at this width.
            let label = ui.add_sized(
                [KNOB_WIDTH, KNOB_TEXT_HEIGHT],
                egui::Button::new(secondary(ui, &shown)).truncate(),
            );
            if label.clicked() {
                ui.memory_mut(|m| m.data.insert_temp(id, shown));
            }
        }
    }
}

/// Clearspace, a track, a filled arc and a pointer.
///
/// The gap at the bottom is deliberate and is what makes a knob readable at a glance:
/// with a full circle there is no "off", and the eye has nothing to measure the pointer
/// against. `KNOB_GAP_TURNS` is the fraction of a turn left open.
fn paint_knob(ui: &egui::Ui, rect: egui::Rect, normalized: f32, response: &egui::Response) {
    use std::f32::consts::TAU;

    let painter = ui.painter_at(rect.expand(2.0));
    let visuals = ui.style().interact(response);
    let centre = rect.center();
    let radius = rect.width() * 0.5 - 2.0;

    // Straight down is TAU/4 in egui's y-down coordinates; the sweep is symmetric
    // about straight up.
    let sweep = TAU * (1.0 - KNOB_GAP_TURNS);
    let start = TAU * 0.25 + (TAU - sweep) * 0.5;

    let arc = |from: f32, to: f32, width: f32, colour: egui::Color32| {
        let steps = 48;
        let points: Vec<egui::Pos2> = (0..=steps)
            .map(|i| {
                let a = from + (to - from) * i as f32 / steps as f32;
                centre + egui::vec2(a.cos(), a.sin()) * radius
            })
            .collect();
        painter.add(egui::Shape::line(points, egui::Stroke::new(width, colour)));
    };

    let filled = normalized.clamp(0.0, 1.0);
    let end = start + sweep * filled;
    arc(
        start,
        start + sweep,
        KNOB_TRACK,
        ui.visuals().widgets.inactive.bg_fill,
    );
    // Not at zero. A polyline whose points are all the same has zero-length segments,
    // and epaint takes a normal from each one: the normals come out NaN and the shape
    // rasterises as a filled square over the whole knob. Every knob at its minimum was
    // a black box until this guard went in.
    if filled > 1e-4 {
        arc(start, end, KNOB_TRACK, ui.visuals().selection.bg_fill);
    }

    // The pointer stops short of the track so the two do not merge into a blob at the
    // small end of the size range.
    let tip = centre + egui::vec2(end.cos(), end.sin()) * (radius - KNOB_TRACK);
    painter.line_segment(
        [centre + (tip - centre) * 0.35, tip],
        egui::Stroke::new(2.0, visuals.fg_stroke.color),
    );
}

/// One curve the [`scope`] draws: a y value per point, evenly spaced across the window.
pub(crate) struct Trace<'a> {
    pub points: &'a [f32],
    /// How strongly to draw it, `0.0..=1.0`. The first voice is drawn at one and the rest
    /// fade, so a four-voice picture reads as one shape with three shadows rather than as
    /// four curves competing to be the subject.
    pub weight: f32,
}

/// A trace of a value against time, with the ends of both axes written beside it.
///
/// The curve is given rather than computed, because what makes this honest is that the
/// caller produces it from the same code the audio runs through: a widget that drew its
/// own idea of a waveform would be a second implementation, and the first time the two
/// disagreed the picture would be the convincing one.
///
/// The window is the caller's too. A box that auto-ranged to its own contents would hide
/// the one thing a depth control is for, since every depth would fill it equally.
pub(crate) fn scope(
    ui: &mut egui::Ui,
    size: egui::Vec2,
    traces: &[Trace<'_>],
    y_range: (f32, f32),
    baseline: f32,
    x_span: f32,
) {
    let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
    let painter = ui.painter_at(rect);
    let visuals = ui.visuals();

    painter.rect_filled(rect, 2.0, visuals.extreme_bg_color);
    painter.rect_stroke(
        rect,
        2.0,
        egui::Stroke::new(1.0, visuals.widgets.inactive.bg_fill),
        egui::StrokeKind::Inside,
    );

    let (lo, hi) = y_range;
    let span = hi - lo;
    if !span.is_finite() || span <= 0.0 {
        return;
    }
    let y_at = |v: f32| rect.bottom() - (v - lo) / span * rect.height();

    // Where the delay sits with the sweep stopped. The asymmetry a clock-space sweep has
    // is only visible against this, so it is drawn even though it is not a trace.
    if (lo..=hi).contains(&baseline) {
        painter.hline(
            rect.x_range(),
            y_at(baseline),
            egui::Stroke::new(1.0, visuals.weak_text_color().gamma_multiply(0.5)),
        );
    }

    for trace in traces {
        if trace.points.len() < 2 {
            continue;
        }
        let last = (trace.points.len() - 1) as f32;
        let points: Vec<egui::Pos2> = trace
            .points
            .iter()
            .enumerate()
            .map(|(i, &v)| egui::pos2(rect.left() + rect.width() * i as f32 / last, y_at(v)))
            .collect();
        // The same guard `paint_knob` carries, for the same reason: epaint takes a normal
        // from every segment, and a run of identical points gives it NaN, which rasterises
        // as a filled square over the whole widget. A flat trace is the ordinary case here
        // — it is what zero depth looks like — so this is reached rather than merely
        // possible.
        if !points.iter().all(|p| p.x.is_finite() && p.y.is_finite())
            || points.windows(2).all(|w| w[0] == w[1])
        {
            continue;
        }
        painter.add(egui::Shape::line(
            points,
            egui::Stroke::new(
                1.5,
                visuals
                    .selection
                    .bg_fill
                    .gamma_multiply(trace.weight.clamp(0.15, 1.0)),
            ),
        ));
    }

    // Both ends of both axes, in the knob-end style, so the picture carries its own scale
    // and the panel needs no separate legend.
    let corner = |pos: egui::Pos2, align: egui::Align2, text: String| {
        painter.text(
            pos,
            align,
            text,
            egui::FontId::proportional(END_SIZE),
            ui.visuals().weak_text_color(),
        );
    };
    let pad = 3.0;
    corner(
        rect.left_top() + egui::vec2(pad, pad),
        egui::Align2::LEFT_TOP,
        format!("{hi:.1} ms"),
    );
    corner(
        rect.left_bottom() + egui::vec2(pad, -pad),
        egui::Align2::LEFT_BOTTOM,
        format!("{lo:.1} ms"),
    );
    corner(
        rect.right_bottom() + egui::vec2(-pad, -pad),
        egui::Align2::RIGHT_BOTTOM,
        format!("{x_span:.0} ms"),
    );
}

/// A row of segmented buttons for an enum parameter.
///
/// `nice_plug_egui` ships only `ParamSlider`, and a slider is a poor fit for a handful of
/// named choices: you cannot see the options without dragging through them. These are
/// ordinary egui selectable labels driven through `ParamSetter`, with the begin/set/end
/// gesture calls the host needs in order to record the change as automation.
/// `Enum::variants` supplies the names and `from_index` the values, so this works for any
/// enum parameter without naming its variants here.
///
/// Used only where there are **two** options, where seeing both at once beats opening a
/// list to pick between them. Three or more go to `dropdown`: segmented buttons wrap, and
/// a wrapped selector is what pushed a section off the bottom of the window once already.
pub(crate) fn choice<T>(ui: &mut egui::Ui, label: &str, param: &EnumParam<T>, setter: &ParamSetter)
where
    T: Enum + PartialEq + Copy + 'static,
{
    let row = ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = ROW_SPACING;
        ui.add_sized([LABEL_WIDTH, ROW_HEIGHT], egui::Label::new(label));
        ui.vertical(|ui| {
            // Bounded so a long variant name wraps instead of widening the column.
            ui.set_max_width(SLIDER_WIDTH);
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
    });
    explain(row.response, param.name());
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
/// Translucent rather than opaque on purpose: at `PANEL_ALPHA` the ground is still visible
/// through the panel, so the finish survives. Raising it to 255 would solve legibility by
/// hiding the thing the artwork is for.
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
        // Both bounds, so a short section's panel is as wide as a tall one's rather than
        // shrinking to its widest row. Ragged panel edges down a column read as a mistake.
        if let Some(width) = width {
            ui.set_min_width(width);
            ui.set_max_width(width);
        }

        ui.label(egui::RichText::new(title).strong());
        ui.add_space(2.0);
        body(ui);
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

/// The frame every section sits in.
///
/// Darker than the ground it sits on, by an alpha rather than by a colour, so the panel
/// reads as a recess in the artwork instead of as a rectangle painted over it. This used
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
    gui: Option<GuiContext>,
    /// Held here rather than rebuilt per frame: see [`assets::Background`].
    background: assets::Background,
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
pub(crate) fn while_measuring<R>(f: impl FnOnce() -> R) -> R {
    MEASURING.with(|m| m.set(true));
    let out = f();
    MEASURING.with(|m| m.set(false));
    out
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
    background: &mut assets::Background,
    contents: impl FnOnce(&mut egui::Ui),
) -> egui::Vec2 {
    let content = std::cell::Cell::new(egui::Vec2::ZERO);

    ResizableWindow::new(id).min_size(min_size).show(ui, |ui| {
        // Inside the window rather than before it, because `ResizableWindow` is a
        // `CentralPanel` and a central panel fills its rect with `panel_fill` before
        // the closure runs. Painted before any widget, so everything lands on top.
        // Dark, whatever the host asked for. There is one artwork and it is a dark
        // ground; a host that reports a light theme would otherwise get light panels and
        // dark text over it, which is the one combination that cannot be read.
        ui.visuals_mut().dark_mode = true;
        background.paint(ui);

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

    content.get()
}

/// A front end's name, on a panel.
///
/// On a panel because the ground is a noise field: on the bare ground the title was the
/// least readable text in the editor, which is the same reason the Lab's own heading shares
/// a panel with its preset picker rather than standing on its own.
pub(crate) fn title(ui: &mut egui::Ui, text: &str) {
    panel().show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.heading(text);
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
    setter: &ParamSetter,
    background: &mut assets::Background,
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
    chrome(
        ui,
        "bitshop-lab",
        egui::Vec2::new(420.0, 320.0),
        background,
        |ui| {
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
                                if !application.shows(preset.family) {
                                    continue;
                                }
                                if ui
                                    .selectable_label(*last_preset == Some(i), preset.name)
                                    .on_hover_text(preset.note)
                                    .clicked()
                                {
                                    preset.apply(p, setter);
                                    *last_preset = Some(i);
                                }
                            }
                        });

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
                        knob(ui, "Reverb -> Out", &p.continuum.late_level, setter);

                        // The monitoring pair for each half, beside the levels
                        // they act on rather than buried in the sections:
                        // auditioning one half is something you do while
                        // looking at exactly these.
                        ui.add_space(ROW_SPACING * 2.0);
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = 2.0;
                            monitor_row(ui, "Delay", &p.early.delay_mute, setter);
                            monitor_row(ui, "Reverb", &p.late.late_mute, setter);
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
                        knob(ui, "Ceiling", &p.output.output_ceiling, setter);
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
                            dropdown(ui, "Flavour", &p.early.delay_flavour, setter);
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
                        });

                        // Every control here is a `late_*` one: this shapes the
                        // FDN and nothing else. Under its own generic heading in
                        // a column of its own it read as though it governed the
                        // delay as well, which it never did.
                        section(ui, "Structure", Some(PANEL_WIDTH), |ui| {
                            dropdown(ui, "Lines (Max)", &p.continuum.late_lines, setter);
                            dropdown(ui, "Mix Topology", &p.continuum.late_topology, setter);
                            knobs(ui, |ui| {
                                // Grouped even though it is alone: a caption
                                // pushes its row down, so an uncaptioned knob
                                // beside a captioned pair sits a line higher.
                                group(ui, "Input", 1, |ui| {
                                    knob(ui, "Focus", &p.tail.late_input_focus, setter);
                                });
                                group(ui, "Ring", 2, |ui| {
                                    knob(ui, "Amount", &p.late.late_ring_amount, setter);
                                    knob(ui, "Sep", &p.tail.late_group_separation, setter);
                                });
                            });
                        });
                    });

                    column(ui, shown[2], |ui| {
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
        },
    );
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
            gui,
            background,
        } = self;
        let Some(gui) = gui.as_ref() else {
            return;
        };
        let setter = gui.param_setter();
        let setter = &setter;
        layout(ui, params, presets, last_preset, setter, background);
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
            presets: presets::all(),
            last_preset: None,
            gui: None,
            background: assets::Background::default(),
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
        response.on_hover_text(text);
    }
}

#[cfg(test)]
mod tests {
    use super::{
        COLUMN_GROUP_ROWS, COLUMN_HEADINGS, COLUMN_KNOB_ROWS, COLUMN_ROWS, COLUMN_WIDTH,
        KNOBS_PER_ROW, PANEL_CHROME_X,
    };

    /// Counts the rows and headings each column actually lays out, by reading this file.
    ///
    /// The window height is derived from hand-written counts, and that figure has been
    /// wrong three times — each time because rows were added without re-counting, and
    /// once because the extra row moved which column was tallest. Nothing reads the
    /// columns at run time, so this reads the source instead.
    fn counted() -> (Vec<f32>, Vec<f32>, Vec<f32>, Vec<f32>) {
        let source = include_str!("editor.rs");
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

    /// A knob cannot be driven past its own ends.
    ///
    /// Both the wheel and the drag go through `knob_step`, so this covers both. The
    /// clamp matters beyond tidiness: a normalized value outside 0..1 is clamped by the
    /// host, silently, and not necessarily where the editor drew the pointer.
    #[test]
    fn a_knob_stops_at_both_ends_however_hard_it_is_pushed() {
        for travel in [super::COARSE_DRAG, super::FINE_DRAG, super::COARSE_WHEEL] {
            assert_eq!(super::knob_step(1.0, 10.0 * travel, travel), 1.0);
            assert_eq!(super::knob_step(0.0, -10.0 * travel, travel), 0.0);
            // Half the travel moves half the range, which is the claim the constants
            // are named for.
            let half = super::knob_step(0.0, travel * 0.5, travel);
            assert!((half - 0.5).abs() < 1e-6, "half the travel moved to {half}");
        }
        // Fine is slower than coarse, in both gestures. If these ever swap, shift-drag
        // becomes the fast one and nothing else notices. A const block, so this is the
        // compiler rather than the test suite: the constants are known at compile time
        // and there is no reason to wait for a run to hear about it.
        const {
            assert!(super::FINE_DRAG > super::COARSE_DRAG);
            assert!(super::FINE_WHEEL > super::COARSE_WHEEL);
        }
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

    /// The layout fits the artwork, across and down, measured rather than modelled.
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
    fn the_layout_fits_the_artwork() {
        let params = crate::LabParams::default();
        let (_ctx, mut out, content) =
            crate::headless::frame(&params, (super::WIDTH as f32, super::HEIGHT as f32));
        // epaint panics on a dropped unapplied delta, and nothing here rasterises.
        out.textures_delta.clear();

        assert!(
            content.x <= super::WIDTH as f32,
            "the columns lay out {} points across but the artwork is {}: nothing scrolls \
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
             {}: the bottom of the tallest column is off the artwork",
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
        include_str!("editor.rs")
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
}
