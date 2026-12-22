//! A bool as a switch: the pill in a row, and the small one in a dial's corner.
//!
//! Painted rather than assembled from widgets, egui having no switch, but the gesture
//! plumbing is begin, set, end as everywhere else, so the host records the change as
//! automation.

use nice_plug::prelude::*;

use super::super::metrics::*;
use super::text::{explain, secondary};

/// The corner switch's size and how far left of the dial it sits.
///
/// Small on purpose: it is a state marker that happens to be clickable, not a control
/// competing with the dial it sits on. The lift puts most of it in the cell margin beside
/// the dial rather than over the arc.
const SWITCH_SIZE: f32 = 12.0;
const SWITCH_LIFT: f32 = 9.0;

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
pub(crate) fn corner_switch(
    ui: &egui::Ui,
    dial: egui::Rect,
    dial_id: egui::Id,
    param: &BoolParam,
    setter: &ParamSetter,
) {
    let rect = egui::Rect::from_min_size(
        dial.left_top() + egui::vec2(-SWITCH_LIFT, 0.0),
        egui::Vec2::splat(SWITCH_SIZE),
    );
    // The dial's own id and not the parameter's name: two dials in one row can be
    // handed the same switch, which the swatch does to draw it off beside on, and a name
    // would make them one widget.
    let id = dial_id.with("corner-switch");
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
