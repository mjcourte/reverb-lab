//! The knob: the one continuous control this editor paints itself.
//!
//! Its own file because it is what gets reached for by hand. Everything the knob's size,
//! feel and finish depend on is here — the geometry, the gesture travel, the painting — so
//! tuning it means opening one file instead of finding seven functions spread through a
//! two-thousand-line layout. Nothing in here knows what a panel or a column is.
//!
//! What a knob answers to, and why each gesture is the way it is, is on [`knob`].

use nice_plug::prelude::*;

use super::{explain, secondary, tertiary, ROW_SPACING};

/// Close to `KNOB_WIDTH` on purpose. The end labels sit at the two ends of the arc, so a
/// dial much narrower than its cell puts them out past the dial where they read as the
/// neighbouring knob's rather than this one's.
const KNOB_DIAMETER: f32 = 52.0;

/// The cell a knob occupies across, which is wider than the dial: the labels under it are
/// what set this, not the dial.
pub(crate) const KNOB_WIDTH: f32 = 78.0;

/// How much narrower the value readout is than the cell it sits in.
///
/// The readout is a filled pill, so two of them in neighbouring cells touch unless
/// something holds them apart, and a pill that runs cell edge to cell edge reads as one
/// long bar across a row rather than as one value per knob. Taken off the readout rather
/// than added to the cell: widening the cell widens the pill with it and changes nothing.
const KNOB_PILL_INSET: f32 = 12.0;

/// The value readout's own width.
const KNOB_PILL_WIDTH: f32 = KNOB_WIDTH - KNOB_PILL_INSET;

/// The label and the value readout. Shorter than `ROW_HEIGHT`: a knob cell stacks four
/// things, so a couple of points each is a row of knobs per column.
const KNOB_TEXT_HEIGHT: f32 = 16.0;

/// How thick the track and the filled arc are drawn.
const KNOB_TRACK: f32 = 4.0;

/// The row of end labels under the dial.
const END_HEIGHT: f32 = 12.0;

/// The corner switch, and how far left of the dial it sits.
///
/// Small on purpose: it is a state marker that happens to be clickable, not a control
/// competing with the dial it sits on. The lift puts most of it in the cell margin beside
/// the dial rather than over the arc.
const SWITCH_SIZE: f32 = 12.0;
const SWITCH_LIFT: f32 = 9.0;

/// How many knobs fit across a panel: `KNOBS_PER_ROW * KNOB_WIDTH` plus the spacing
/// between them must stay inside `PANEL_WIDTH`, which the layout test checks.
pub(crate) const KNOBS_PER_ROW: usize = 4;

/// The gap `knobs` leaves under each wrapped row.
const KNOB_ROW_GAP: f32 = 4.0;

const KNOBS_ROW_WIDTH: f32 =
    KNOBS_PER_ROW as f32 * KNOB_WIDTH + (KNOBS_PER_ROW as f32 - 1.0) * ROW_SPACING;

/// The fraction of a turn left open at the bottom of the dial.
const KNOB_GAP_TURNS: f32 = 0.28;

/// Pixels of vertical travel for the full range, so a bigger number is a slower control.
const COARSE_DRAG: f32 = 200.0;
const FINE_DRAG: f32 = 1600.0;

/// Wheel travel for the full range, in scroll units. One notch is about 50 of them, so
/// coarse is roughly forty notches end to end and fine is eight times slower.
const COARSE_WHEEL: f32 = 2000.0;
const FINE_WHEEL: f32 = 16000.0;

/// How far the end labels are lifted into the dial's own lower corners.
///
/// The arc leaves `KNOB_GAP_TURNS` of a turn open at the bottom, so its two ends stop
/// short of the dial's lowest point and the space below them is empty. The scale sits in
/// that space rather than under the whole dial.
///
/// Written out rather than computed because the height model is a `const fn` and `cos` is
/// not available at compile time. It is `KNOB_DIAMETER / 2` less the height of an arc end
/// above the centre, and `the_lift_is_the_arc_s_own_geometry` does that arithmetic and
/// checks this against it — so the figure cannot drift from the shape it describes.
///
/// It has to be one fact: `knob_ends` moves the labels by it and the height model takes
/// the same amount off every knob row. Lift the labels without telling the model and it
/// over-states each row by ten points, which is a window declared taller than it lays out.
const END_LIFT: f32 = 10.7;

/// One row of knobs: the dial, its end labels, its name and its value, plus the gap
/// `knobs` leaves under each wrapped row.
///
/// Public because the editor's height model is a sum over rows and this is one of the
/// terms. That is the only thing outside this file that has any business knowing a knob's
/// dimensions, which is why it is the only one exported.
pub(crate) const KNOB_CELL_HEIGHT: f32 =
    KNOB_DIAMETER + END_HEIGHT + 2.0 * KNOB_TEXT_HEIGHT + 3.0 * KNOB_ROW_GAP - END_LIFT;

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
///   id *and its parameter's name*, so two knobs cannot share one. See `entry_id`: the
///   id alone was not enough and a whole row of readouts shared one buffer.
///
/// R39.
pub(crate) fn knob<P: Param>(ui: &mut egui::Ui, label: &str, param: &P, setter: &ParamSetter) {
    knob_enabled(ui, label, param, setter, true);
}

/// A knob that is greyed out and will not move when `enabled` is false.
///
/// For a control that is genuinely not in the signal path at the current setting of some
/// other control — Character with the flavour on Clean, which has no medium for it to
/// drive. The same argument as `dual_knob`: a control that turns and does nothing, saying
/// nothing about why, is worse than one that visibly cannot turn. ADR-0029 is untouched by
/// this, since nothing here changes what the signal path is; the editor is reporting a
/// branch that the audio code already has.
pub(crate) fn knob_enabled<P: Param>(
    ui: &mut egui::Ui,
    label: &str,
    param: &P,
    setter: &ParamSetter,
    enabled: bool,
) {
    knob_inner(ui, label, param, setter, enabled, None);
}

/// One cell holding two parameters and the switch that picks between them.
///
/// [`dual_knob`] with the switch brought inside the cell it governs. The delay's Sync is a
/// row of its own because it speaks for two knobs at once; a sweep has one rate, so the
/// switch has exactly one knob to talk about and a row for it says otherwise — and puts
/// the cause a column away from the effect.
///
/// It costs no height. The dial is a circle in a square cell, so its upper corners are
/// empty space the layout has already paid for; [`knob_ends`] takes the lower two for the
/// same reason. Nothing here is allocated, so the height model is untouched.
pub(crate) fn knob_switched<A: Param, B: Param>(
    ui: &mut egui::Ui,
    label: &str,
    off: &A,
    on: &B,
    switch: &BoolParam,
    setter: &ParamSetter,
) {
    if switch.value() {
        knob_inner(ui, label, on, setter, true, Some(switch));
    } else {
        knob_inner(ui, label, off, setter, true, Some(switch));
    }
}

/// A knob with a link in its corner, greyed out while the link holds it.
///
/// For the right-hand half of a pair whose left half can drive it: the switch is on the
/// knob it governs rather than on a row of its own, so the cause is in the same cell as the
/// effect and the panel is two rows shorter. [`knob_switched`] is the same corner for a
/// different job — there the switch picks which of two parameters the dial shows, here it
/// decides whether the dial is in charge at all.
///
/// The dial is disabled while linked because the value it shows is then computed, and a
/// knob that can be turned to a number the next repaint overwrites is worse than one that
/// visibly cannot turn. The switch stays live, which is the whole reason `knob_inner`
/// dims the cell *after* drawing it.
pub(crate) fn knob_linked<P: Param>(
    ui: &mut egui::Ui,
    label: &str,
    param: &P,
    link: &BoolParam,
    setter: &ParamSetter,
) {
    knob_inner(ui, label, param, setter, !link.value(), Some(link));
}

fn knob_inner<P: Param>(
    ui: &mut egui::Ui,
    label: &str,
    param: &P,
    setter: &ParamSetter,
    enabled: bool,
    switch: Option<&BoolParam>,
) {
    // A cell of exactly the size it will occupy, rather than a `vertical` that reports
    // its width only once its contents are in. `horizontal_wrapped` decides whether the
    // next widget fits before drawing it, so a container that cannot say how wide it is
    // never wraps: six knobs ran a 378-point panel out to 480 before this.
    let cell = egui::vec2(KNOB_WIDTH, KNOB_CELL_HEIGHT);
    let layout = egui::Layout::top_down(egui::Align::Center);
    ui.allocate_ui_with_layout(cell, layout, |ui| {
        // Inside the cell, never around it. `add_enabled_ui` is a container that cannot
        // say how wide it is until its contents are in, and `horizontal_wrapped` decides
        // whether the next widget fits before drawing it — so wrapping stops happening
        // and a four-knob row runs on to six. That is the same failure this cell was
        // introduced to fix, and `every_section_panel_is_the_same_width` caught it again.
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

        // Before the cell is dimmed, and the reason the dimming moved down here: the switch
        // is often the control that would *undo* the dimming, so a disabled cell that
        // included it would be a knob greyed out by a link with no way to unlink it.
        if let Some(switch) = switch {
            corner_switch(ui, rect, switch, setter);
        }
        if !enabled {
            ui.disable();
        }

        let mut normalized = param.modulated_normalized_value();

        // The wheel turns the knob under the pointer, with no click first. Taken before
        // the drag arm because the two are independent: you can wheel a knob you are not
        // holding, which is the point of it.
        //
        // The delta is zeroed once used, or the `ScrollArea` around the columns takes it
        // as well and the whole panel slides while the knob turns.
        // `enabled` has to gate these by hand: the response was taken when the cell was
        // allocated, which is before `ui.disable()` above, so a disabled dial would still
        // report a drag and move.
        let wheel = if enabled && response.hovered() {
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

        if !enabled {
            // Nothing to apply.
        } else if wheel != 0.0 {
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
pub(crate) fn dual_knob<A: Param, B: Param>(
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

/// The switch, in the dial's upper-left corner.
///
/// `interact` and not `allocate`: the cell's height is a sum of named terms that the
/// layout tests check, and anything allocated here would add to it. The corner is empty
/// because a circle does not reach the corners of its own square, and the cell is wider
/// than the dial besides, so the switch sits in space that is already paid for.
///
/// Left rather than right. The value readout below is centred and the pointer at the top
/// of its travel points straight up, so the right corner is the one the eye crosses when
/// it reads the dial; the left is the quiet one.
fn corner_switch(ui: &egui::Ui, dial: egui::Rect, param: &BoolParam, setter: &ParamSetter) {
    let rect = egui::Rect::from_min_size(
        dial.left_top() + egui::vec2(-SWITCH_LIFT, 0.0),
        egui::Vec2::splat(SWITCH_SIZE),
    );
    let id = ui.scope_id().with(("corner-switch", param.name()));
    let response = ui.interact(rect, id, egui::Sense::click());

    if response.clicked() {
        let on = param.value();
        setter.begin_set_parameter(param);
        setter.set_parameter(param, !on);
        setter.end_set_parameter(param);
    }

    let on = param.value();
    let visuals = ui.style().interact(&response);
    let painter = ui.painter_at(rect.expand(2.0));
    let fill = if on {
        ui.style().visuals.selection.bg_fill
    } else {
        egui::Color32::TRANSPARENT
    };
    painter.rect(
        rect,
        egui::CornerRadius::same(3),
        fill,
        egui::Stroke::new(1.0, visuals.fg_stroke.color),
        egui::StrokeKind::Inside,
    );

    explain(response, param.name());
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
    // Up into the dial's own lower corners, which the arc's gap leaves empty. Below the
    // whole dial the scale read as detached from it and made the column taller for
    // nothing. `end_lift` is shared with the height model, which has to agree.
    let lift = END_LIFT;

    let lo = param.normalized_value_to_string(0.0, false);
    let hi = param.normalized_value_to_string(1.0, false);
    // `100.0` and `0.0` on a scale are two characters of precision nobody asked for; the
    // readout below keeps its decimal because that one is a value.
    let lo = lo.strip_suffix(".0").unwrap_or(&lo);
    let hi = hi.strip_suffix(".0").unwrap_or(&hi);
    ui.add_space(-lift);
    // A parameter whose ends format the same way has nothing to say here. Freeze and the
    // mutes are the obvious case, but a percentage rounded to no decimals can do it too.
    // The space is still taken, so a row of knobs keeps one baseline.
    if lo == hi {
        ui.add_space(END_HEIGHT);
        return;
    }
    // Each label **centred in its own half**, rather than pushed out to the half's outer
    // edge. Flush ends look right only while both strings are the same length: "0" against
    // "100" puts one glyph at the far left and three at the far right, and the pair reads
    // as sitting off to one side of the knob it belongs to. Centred, the anchor is the
    // same two points whatever the strings are — and those two points land within a point
    // of where the arc ends, which is the place the eye expects a scale to start and stop.
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        let half = egui::vec2(KNOB_WIDTH * 0.5, END_HEIGHT);
        let centred = egui::Layout::top_down(egui::Align::Center);
        for text in [lo, hi] {
            ui.allocate_ui_with_layout(half, centred, |ui| {
                ui.label(tertiary(ui, text));
            });
        }
    });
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

/// Where one knob's entry buffer lives in egui memory.
///
/// The scope id alone is not enough, and the comment on `knob` said for a long time that
/// it was. Sibling knobs drawn in one row can land on the same scope id, and then every
/// readout in the row shares one buffer: clicking one readout put all of them into entry
/// at once, showing the same text, so a panel of cents and milliseconds and bipolar pans
/// all read "100 %" together. The parameter's own name is what makes it one knob's,
/// since a panel cannot hold two parameters of one name — the labels repeat ("V1" sits
/// under Detune, Delay, Level and Pan) but the names do not.
fn entry_id(scope: egui::Id, name: &str) -> egui::Id {
    scope.with(("entry", name))
}

/// The knob's value, as a label that becomes a text field when clicked.
///
/// Separate from `knob` because the entry state machine is the whole of it: the buffer
/// has to survive between frames, be addressed by this widget and no other, and be
/// abandoned on Escape without writing anything.
fn knob_value<P: Param>(ui: &mut egui::Ui, param: &P, setter: &ParamSetter) {
    let id = entry_id(ui.scope_id(), param.name());
    let editing: Option<String> = ui.memory(|m| m.data.get_temp(id));

    match editing {
        Some(mut text) => {
            let edit = ui.add_sized(
                [KNOB_PILL_WIDTH, KNOB_TEXT_HEIGHT],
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
                [KNOB_PILL_WIDTH, KNOB_TEXT_HEIGHT],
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
        // The one colour here that is not already a widget visual, so it is the one that
        // has to be greyed by hand: `interact` hands back the disabled set for everything
        // else, and an accent arc at full strength over a greyed dial reads as enabled.
        let accent = ui.visuals().selection.bg_fill;
        let accent = if ui.is_enabled() {
            accent
        } else {
            ui.visuals().gray_out(accent)
        };
        arc(start, end, KNOB_TRACK, accent);
    }

    // The pointer stops short of the track so the two do not merge into a blob at the
    // small end of the size range.
    let tip = centre + egui::vec2(end.cos(), end.sin()) * (radius - KNOB_TRACK);
    painter.line_segment(
        [centre + (tip - centre) * 0.35, tip],
        egui::Stroke::new(2.0, visuals.fg_stroke.color),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A knob cannot be driven past its own ends.
    ///
    /// Both the wheel and the drag go through `knob_step`, so this covers both. The
    /// clamp matters beyond tidiness: a normalized value outside 0..1 is clamped by the
    /// host, silently, and not necessarily where the editor drew the pointer.
    #[test]
    fn a_knob_stops_at_both_ends_however_hard_it_is_pushed() {
        for travel in [COARSE_DRAG, FINE_DRAG, COARSE_WHEEL] {
            assert_eq!(knob_step(1.0, 10.0 * travel, travel), 1.0);
            assert_eq!(knob_step(0.0, -10.0 * travel, travel), 0.0);
            // Half the travel moves half the range, which is the claim the constants
            // are named for.
            let half = knob_step(0.0, travel * 0.5, travel);
            assert!((half - 0.5).abs() < 1e-6, "half the travel moved to {half}");
        }
        // Fine is slower than coarse, in both gestures. If these ever swap, shift-drag
        // becomes the fast one and nothing else notices. A const block, so this is the
        // compiler rather than the test suite: the constants are known at compile time
        // and there is no reason to wait for a run to hear about it.
        const {
            assert!(FINE_DRAG > COARSE_DRAG);
            assert!(FINE_WHEEL > COARSE_WHEEL);
        }
    }

    /// The lift is the arc's own geometry, not a number that looked right.
    ///
    /// `END_LIFT` is written out because the height model is a `const fn`, so nothing in
    /// the build connects it to the shape it describes. This does: change the gap or the
    /// dial's size and the scale moves, so the constant has to move with them — and if it
    /// does not, the height model is quietly wrong about every knob row in the editor.
    #[test]
    fn the_lift_is_the_arc_s_own_geometry() {
        use std::f32::consts::TAU;
        let radius = KNOB_DIAMETER * 0.5 - 2.0;
        // Each end of the arc sits half the gap either side of straight down; this is how
        // far it is above the dial's lowest point.
        let from_geometry = KNOB_DIAMETER * 0.5 - radius * (TAU * KNOB_GAP_TURNS * 0.5).cos();
        assert!(
            (END_LIFT - from_geometry).abs() < 0.05,
            "END_LIFT is {END_LIFT} where the arc puts it at {from_geometry}"
        );
        // And the labels stay inside the dial: a lift past the arc's end would put the
        // scale over the stroke rather than in the gap under it.
        const { assert!(END_LIFT > 0.0 && END_LIFT < KNOB_DIAMETER * 0.5) };
    }
}

#[cfg(test)]
mod entry_tests {
    use super::*;

    /// Two knobs in one row address different entry buffers.
    ///
    /// The failure this is written against shipped: the buffer was keyed by the scope id
    /// alone, sibling knobs in a row share one, and clicking any readout put the whole row
    /// into entry against a single buffer — a panel of cents, milliseconds and bipolar pans
    /// all reading "100 %" at once. The same scope is the case that matters, since a
    /// differing scope was never the problem.
    #[test]
    fn two_knobs_in_one_scope_do_not_share_an_entry_buffer() {
        let scope = egui::Id::NULL.with("a row of knobs");
        let ids: Vec<egui::Id> = ["V1 Cents", "V1 Delay", "V1 Level", "V1 Pan"]
            .into_iter()
            .map(|name| entry_id(scope, name))
            .collect();

        for (i, a) in ids.iter().enumerate() {
            for (j, b) in ids.iter().enumerate() {
                assert!(
                    i == j || a != b,
                    "two parameters in one scope address the same buffer"
                );
            }
        }

        // And one knob keeps its own buffer between frames, which is the other half: an
        // id that varied per frame would drop the text the moment it was typed.
        assert_eq!(entry_id(scope, "V1 Cents"), entry_id(scope, "V1 Cents"));
    }
}
