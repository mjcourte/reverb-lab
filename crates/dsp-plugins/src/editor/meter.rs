//! The meter: a bar for a number the audio thread is moving.
//!
//! Its own file for the knob's reason and the scope's. It is painted rather than assembled,
//! has no parameter behind it, and is handed what it draws, so there is nothing here but
//! drawing, and the ballistics that decide how it moves are in [`crate::meters`], where the
//! thread that knows how much time has passed can run them.
//!
//! The cell is a knob's cell exactly: a bar where the dial would be, the scale where the
//! knob's ends are, the label where the knob's label is. A meter can then stand in a row of
//! knobs without a layout of its own, and a panel that gains one gains a knob's worth of
//! width and nothing else.

use super::metrics::END_SIZE;
use super::widgets::secondary;
use super::widgets::{KNOB_CELL_HEIGHT, KNOB_DIAMETER, KNOB_TEXT_HEIGHT, KNOB_WIDTH};

/// How wide the bar itself is.
///
/// Narrower than the dial it stands in place of, because a bar reads by its height and the
/// width is only there to be seen: the cell is a knob's width either way, so this is a
/// drawing decision and not a layout one.
const BAR_WIDTH: f32 = 22.0;

/// Which end of the bar the fill grows from.
///
/// A level fills upwards from silence, which is the bottom. A gain reduction hangs
/// downwards from nothing, which is the top: that is the convention every compressor
/// draws, and it is the honest one: reduction is what is being taken away, so it should
/// eat into the bar rather than build it up.
///
/// A difference grows from the middle, in whichever direction it went. Nothing is the
/// centre and not an end, because the reading has two signs and the thing a player wants
/// at a glance is which one: a bar that drew over and under from the same end would need
/// to be read before it could be seen.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum MeterOrigin {
    Bottom,
    Top,
    Centre,
}

/// One bar: a value in decibels inside a window of them, with its scale and its label.
///
/// The window is the caller's, as the scope's is, and for the same reason, a bar that
/// ranged itself to its own contents would make every reading look the same, which is the
/// one thing a meter must not do.
pub(crate) fn meter(
    ui: &mut egui::Ui,
    label: &str,
    value_db: f32,
    range: (f32, f32),
    origin: MeterOrigin,
) {
    // A bar is the one thing on these panels that moves without anybody touching it, so
    // it is also the one thing that has to ask for the next frame: egui redraws on input
    // and nothing else, and a meter that only moved when the mouse did would read as a
    // broken meter rather than as a still one. Thirty a second is smooth enough for a
    // level and cheap enough to leave running while the editor is open.
    ui.ctx()
        .request_repaint_after(std::time::Duration::from_millis(33));

    let cell = egui::vec2(KNOB_WIDTH, KNOB_CELL_HEIGHT);
    ui.allocate_ui_with_layout(cell, egui::Layout::top_down(egui::Align::Center), |ui| {
        ui.set_min_width(KNOB_WIDTH);
        ui.set_max_width(KNOB_WIDTH);

        let (rect, _) =
            ui.allocate_exact_size(egui::vec2(BAR_WIDTH, KNOB_DIAMETER), egui::Sense::hover());
        paint_bar(ui, rect, value_db, range, origin);

        ui.add_sized(
            [KNOB_WIDTH, KNOB_TEXT_HEIGHT],
            egui::Label::new(secondary(ui, label)).truncate(),
        );
        ui.add_sized(
            [KNOB_WIDTH, KNOB_TEXT_HEIGHT],
            egui::Label::new(
                egui::RichText::new(reading(value_db, range, origin))
                    .size(END_SIZE)
                    .color(ui.visuals().weak_text_color()),
            ),
        );
    });
}

/// What the figure under the bar says.
///
/// Reduction is written as the amount taken off rather than as the signed number the
/// compressor reports, because "6.0 dB of reduction" is what an engineer says out loud and
/// a minus sign on a bar that already points downwards is the same fact twice. The floor
/// reads as silence rather than as its own number: `-60.0 dB` is a scale end, not a
/// measurement, and printing it would claim a precision the bottom of the bar does not
/// have.
///
/// A difference keeps its sign, because that is the whole content of it, and reads as
/// nothing at all until something has been measured: a balance of `0.0 dB` says the plugin
/// is passing the level through, which is a finding and not a starting position.
fn reading(value_db: f32, range: (f32, f32), origin: MeterOrigin) -> String {
    match origin {
        MeterOrigin::Top => format!("{:.1} dB", value_db.abs()),
        MeterOrigin::Centre if !value_db.is_finite() => "--".to_string(),
        MeterOrigin::Centre => format!("{value_db:+.1} dB"),
        MeterOrigin::Bottom if value_db <= range.0 => "--".to_string(),
        MeterOrigin::Bottom => format!("{value_db:.1} dB"),
    }
}

fn paint_bar(
    ui: &egui::Ui,
    rect: egui::Rect,
    value_db: f32,
    range: (f32, f32),
    origin: MeterOrigin,
) {
    let painter = ui.painter_at(rect);
    let visuals = ui.visuals();

    painter.rect_filled(rect, 2.0, visuals.extreme_bg_color);
    painter.rect_stroke(
        rect,
        2.0,
        egui::Stroke::new(1.0, visuals.widgets.inactive.bg_fill),
        egui::StrokeKind::Inside,
    );

    let (lo, hi) = range;
    let span = hi - lo;
    if !span.is_finite() || span <= 0.0 {
        return;
    }

    // Zero decibels, when the window reaches it: on a level bar it is where clipping
    // starts, and on a difference it is the whole point of the picture, since the reading
    // is which side of it the plugin has landed. The one place on the scale worth marking.
    let zero_y = rect.bottom() - (-lo) / span * rect.height();
    if origin != MeterOrigin::Top && (lo..=hi).contains(&0.0) {
        painter.hline(
            rect.x_range(),
            zero_y,
            egui::Stroke::new(1.0, visuals.weak_text_color().gamma_multiply(0.5)),
        );
    }

    // A reading that is not a number is a measurement that has not happened, so the track
    // is drawn and nothing is drawn in it. Returning here is also what keeps a NaN out of
    // the geometry, which tessellates to vertices no renderer can place.
    if !value_db.is_finite() {
        scale(ui, rect, range, origin);
        return;
    }
    let share = ((value_db - lo) / span).clamp(0.0, 1.0);

    let fill = match origin {
        MeterOrigin::Bottom => egui::Rect::from_min_max(
            egui::pos2(rect.left(), rect.bottom() - share * rect.height()),
            rect.right_bottom(),
        ),
        // Hanging from the top, and empty when there is nothing to report: the bar is the
        // reduction itself rather than what survives it, so a compressor that is not
        // working shows a bar that is not there. A full bar at rest would be drawing
        // attention to the one state that has nothing to say.
        MeterOrigin::Top => egui::Rect::from_min_max(
            rect.left_top(),
            egui::pos2(rect.right(), rect.top() + (1.0 - share) * rect.height()),
        ),
        // Between nothing and the reading, whichever way that went, so the bar is the
        // correction itself: its length is how much and its side is which way.
        MeterOrigin::Centre => {
            let value_y = rect.bottom() - share * rect.height();
            egui::Rect::from_min_max(
                egui::pos2(rect.left(), value_y.min(zero_y)),
                egui::pos2(rect.right(), value_y.max(zero_y)),
            )
        }
    };
    if fill.height() >= 1.0 {
        painter.rect_filled(fill.shrink(1.0), 1.0, visuals.selection.bg_fill);
    }

    scale(ui, rect, range, origin);
}

/// Both ends of the scale, beside the bar in the knob-end style, so the bar carries its own
/// scale the way the scope and the knobs do.
///
/// A difference signs both ends, because on that bar the numbers are directions and an
/// unsigned `12` at the top would read as a level.
fn scale(ui: &egui::Ui, rect: egui::Rect, range: (f32, f32), origin: MeterOrigin) {
    let (lo, hi) = range;
    let ends = egui::Rect::from_min_max(
        egui::pos2(rect.right(), rect.top()),
        egui::pos2(rect.right() + (KNOB_WIDTH - BAR_WIDTH) * 0.5, rect.bottom()),
    );
    let end = |pos: egui::Pos2, align: egui::Align2, text: String| {
        ui.painter().text(
            pos,
            align,
            text,
            egui::FontId::proportional(END_SIZE),
            ui.visuals().weak_text_color(),
        );
    };
    let (top, bottom) = match origin {
        MeterOrigin::Centre => (format!("{hi:+.0}"), format!("{lo:+.0}")),
        _ => (format!("{hi:.0}"), format!("{lo:.0}")),
    };
    end(
        ends.left_top() + egui::vec2(2.0, 0.0),
        egui::Align2::LEFT_TOP,
        top,
    );
    end(
        ends.left_bottom() + egui::vec2(2.0, 0.0),
        egui::Align2::LEFT_BOTTOM,
        bottom,
    );
}
