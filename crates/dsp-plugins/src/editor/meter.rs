//! The meter: a bar for a number the audio thread is moving, and a pair of them.
//!
//! Its own file for the knob's reason and the scope's. It is painted rather than assembled,
//! has no parameter behind it, and is handed what it draws, so there is nothing here but
//! drawing, and the ballistics that decide how it moves are in [`crate::meters`], where the
//! thread that knows how much time has passed can run them.
//!
//! The cell is a knob's cell exactly: a bar where the dial would be, the scale where the
//! knob's ends are, the label where the knob's label is. A meter can then stand in a row of
//! knobs without a layout of its own, and a panel that gains one gains a knob's worth of
//! width and nothing else. [`meter_pair`] fills the same cell with two narrower bars, for
//! a device whose two readings are one picture.

use super::metrics::END_SIZE;
use super::widgets::secondary;
use super::widgets::{KNOB_CELL_HEIGHT, KNOB_DIAMETER, KNOB_TEXT_HEIGHT, KNOB_WIDTH};

/// How wide the bar itself is.
///
/// Narrower than the dial it stands in place of, because a bar reads by its height and the
/// width is only there to be seen: the cell is a knob's width either way, so this is a
/// drawing decision and not a layout one.
const BAR_WIDTH: f32 = 22.0;

/// The column beside a bar that carries its scale.
///
/// What is left of the cell on one side of a centred bar, so a pair that reserves this
/// much on its right carries its numbers where a single bar carries them and a row holding
/// both lines up.
const SCALE_WIDTH: f32 = (KNOB_WIDTH - BAR_WIDTH) * 0.5;

/// Between the two bars of a pair. Enough to read as two tracks rather than one divided.
const PAIR_GAP: f32 = 4.0;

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
    cell(ui, label, reading(value_db, range, origin), |ui, row| {
        // Centred in the cell, which is where a dial sits, leaving the scale its column.
        let rect = egui::Rect::from_center_size(row.center(), egui::vec2(BAR_WIDTH, row.height()));
        paint_bar(ui, rect, value_db, range, origin, 0.0);
        scale(ui, rect, range, origin);
    });
}

/// What one linked detector is reporting: the key it heard, where its threshold sits on
/// that scale, and the reduction it decided on.
///
/// Both windows are the caller's, as every other bar's is, because what a reduction can
/// reach is a fact about the device and not about the drawing: a gate's Range goes to
/// 80 dB and a ducker's Amount stops at 24.
pub(crate) struct Detector<'a> {
    pub label: &'a str,
    pub key_db: f32,
    pub key_window: (f32, f32),
    pub threshold_db: f32,
    pub reduction_db: f32,
    pub gr_window: (f32, f32),
}

/// A gate or a ducker in one knob cell: what it hears, and what it is doing about it.
///
/// Two bars rather than two cells. The readings are one picture, a key crossing a
/// threshold and the reduction that follows from it, and a detector here is linked anyway,
/// one envelope over the pair and one gain applied to both channels, so there is one of
/// each to show. Two cells would also cost every dynamics box a knob of width, which the
/// Lab does not have.
pub(crate) fn meter_pair(ui: &mut egui::Ui, d: &Detector) {
    cell(ui, d.label, pair_reading(d), |ui, row| {
        // The scale column stays where a single bar leaves it, so the numbers in a row
        // holding both line up. What is left is split in two.
        let bars = egui::Rect::from_min_max(
            row.left_top(),
            egui::pos2(row.right() - SCALE_WIDTH, row.bottom()),
        );
        let width = (bars.width() - PAIR_GAP) * 0.5;
        let key = egui::Rect::from_min_max(
            bars.left_top(),
            egui::pos2(bars.left() + width, bars.bottom()),
        );
        let reduction = egui::Rect::from_min_max(
            egui::pos2(bars.right() - width, bars.top()),
            bars.right_bottom(),
        );

        // The key is marked with the threshold rather than with zero: full scale is not
        // what a gate is set against, and the comparison the device makes is the one thing
        // the picture is for.
        paint_bar(
            ui,
            key,
            d.key_db,
            d.key_window,
            MeterOrigin::Bottom,
            d.threshold_db,
        );
        paint_bar(
            ui,
            reduction,
            d.reduction_db,
            d.gr_window,
            MeterOrigin::Top,
            0.0,
        );
        // Beside the bar they belong to. The key's own figures are in the reading under
        // the cell, and the tick is what the key is actually read against.
        scale(ui, reduction, d.gr_window, MeterOrigin::Top);
    });
}

/// The cell both of them are drawn in, and the two rows of text under it.
///
/// `paint` is handed the whole width where a dial would be and places its own tracks in
/// it, which is the only thing the two differ in above the bar.
fn cell(
    ui: &mut egui::Ui,
    label: &str,
    reading: String,
    paint: impl FnOnce(&egui::Ui, egui::Rect),
) {
    // A bar is the one thing on these panels that moves without anybody touching it, so
    // it is also the one thing that has to ask for the next frame: egui redraws on input
    // and nothing else, and a meter that only moved when the mouse did would read as a
    // broken meter rather than as a still one. Thirty a second is smooth enough for a
    // level and cheap enough to leave running while the editor is open.
    ui.ctx()
        .request_repaint_after(std::time::Duration::from_millis(33));

    let size = egui::vec2(KNOB_WIDTH, KNOB_CELL_HEIGHT);
    ui.allocate_ui_with_layout(size, egui::Layout::top_down(egui::Align::Center), |ui| {
        ui.set_min_width(KNOB_WIDTH);
        ui.set_max_width(KNOB_WIDTH);

        let (row, _) =
            ui.allocate_exact_size(egui::vec2(KNOB_WIDTH, KNOB_DIAMETER), egui::Sense::hover());
        paint(ui, row);

        ui.add_sized(
            [KNOB_WIDTH, KNOB_TEXT_HEIGHT],
            egui::Label::new(secondary(ui, label)).truncate(),
        );
        ui.add_sized(
            [KNOB_WIDTH, KNOB_TEXT_HEIGHT],
            egui::Label::new(
                egui::RichText::new(reading)
                    .size(END_SIZE)
                    .color(ui.visuals().weak_text_color()),
            ),
        );
    });
}

/// Both of a pair's figures, the key first and the reduction after it.
///
/// Whole decibels, where a single bar prints a tenth: two numbers share this line, and a
/// tenth of a decibel of key level is under what either bar can show. The reduction is
/// unsigned for `reading`'s reason, and the key reads as silence at the floor for its.
fn pair_reading(d: &Detector) -> String {
    let key = if d.key_db <= d.key_window.0 {
        "--".to_string()
    } else {
        format!("{:.0}", d.key_db)
    };
    format!("{key} / {:.0} dB", d.reduction_db.abs())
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

/// One track and what is in it, plus the one level on its scale worth marking.
///
/// `mark` is zero decibels on a level or a difference, where it is the point clipping
/// starts and the point a balance is read either side of, and the threshold on a key bar,
/// where it is what the device is comparing against. Drawn only when the window holds it,
/// so a threshold below the floor shows no tick rather than one pinned to the bottom, and
/// never on a reduction, whose nothing is the top of the track by construction.
fn paint_bar(
    ui: &egui::Ui,
    rect: egui::Rect,
    value_db: f32,
    range: (f32, f32),
    origin: MeterOrigin,
    mark: f32,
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

    let mark_y = rect.bottom() - (mark - lo) / span * rect.height();

    // A reading that is not a number is a measurement that has not happened, so the track
    // is drawn and nothing is drawn in it. Skipping the fill is also what keeps a NaN out
    // of the geometry, which tessellates to vertices no renderer can place.
    if value_db.is_finite() {
        fill(ui, rect, value_db, range, origin, mark_y);
    }

    // Last, so a reading sitting over the mark does not hide it: a key over its threshold
    // is the state the tick is there for, and a fill drawn on top of it would leave the
    // line visible in every state but that one.
    if origin != MeterOrigin::Top && (lo..=hi).contains(&mark) {
        painter.hline(
            rect.x_range(),
            mark_y,
            egui::Stroke::new(1.0, visuals.weak_text_color().gamma_multiply(0.5)),
        );
    }
}

/// What is in the track: from one end, or from the mark, depending on what is being read.
fn fill(
    ui: &egui::Ui,
    rect: egui::Rect,
    value_db: f32,
    range: (f32, f32),
    origin: MeterOrigin,
    mark_y: f32,
) {
    let (lo, hi) = range;
    let share = ((value_db - lo) / (hi - lo)).clamp(0.0, 1.0);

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
                egui::pos2(rect.left(), value_y.min(mark_y)),
                egui::pos2(rect.right(), value_y.max(mark_y)),
            )
        }
    };
    if fill.height() >= 1.0 {
        ui.painter_at(rect)
            .rect_filled(fill.shrink(1.0), 1.0, ui.visuals().selection.bg_fill);
    }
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
        egui::pos2(rect.right() + SCALE_WIDTH, rect.bottom()),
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
