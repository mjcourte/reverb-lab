//! A row of reduction bars, one a band: what a per-band device is doing, across frequency.
//!
//! The meter beside this one draws a device's reduction as one bar, which is the right
//! picture for a compressor and the wrong one for a suppressor: a single figure for a
//! thing whose whole point is moving a different gain at every frequency would be the
//! average of exactly what it exists to avoid doing.
//!
//! So one bar a band, hanging from the top as a reduction does, laid out on a **log
//! frequency** axis rather than evenly, because the bands themselves are spaced by the
//! ear's bandwidth and an even row would crowd the bottom three octaves into a corner.
//! It is painted and handed what it draws, as `meter` is, and the ballistics are in
//! [`crate::meters`] where the thread that knows how much time has passed can run them.
//!
//! This is the prototype of a spectrum display and not the finished one: it says how much
//! and where, and nothing about what the detector found or what the composite curve looks
//! like. `README.md` has what is missing.

use super::metrics::END_SIZE;
use super::widgets::{secondary, KNOB_TEXT_HEIGHT};

/// How tall the strip is drawn.
///
/// Two knob diameters rather than one. A bar a band is narrow enough that its height is
/// the only thing carrying the reading, and the strip stands on its own row rather than
/// in a cell beside a dial, so it is not bound to a knob's geometry the way `meter` is.
const STRIP_HEIGHT: f32 = 96.0;

/// The gap left between neighbouring bars, in points.
///
/// Enough to read them apart and no more: at forty-odd bands across a panel the bars are
/// a few points wide, and a gap of two would leave more air than bar.
const BAR_GAP: f32 = 1.0;

/// The frequencies the strip marks, and what each is called.
///
/// Decades and their halves, which is as much as fits across a few hundred points without
/// the labels running together. A mark outside the bands that exist is skipped rather than
/// clamped to the edge, where it would be pointing at the wrong frequency.
const DECADES: [(f32, &str); 5] = [
    (100.0, "100"),
    (500.0, "500"),
    (1_000.0, "1k"),
    (5_000.0, "5k"),
    (10_000.0, "10k"),
];

/// What a row of band meters draws.
///
/// The window is the caller's, as every other bar's is here, because what a cut can reach
/// is a fact about the device: `DEPTH_MAX_DB` for a suppressor and nothing else.
pub(crate) struct BandMeters<'a> {
    pub label: &'a str,
    /// Centre in hertz and cut in decibels, one a band, rising in frequency.
    pub bands: &'a [(f32, f32)],
    /// How deep the bars read before they pin, as (floor, 0).
    pub window: (f32, f32),
    /// The band being acted on, marked on the axis. Outside it nothing can move.
    pub acting_hz: (f32, f32),
    /// How wide to draw. A panel decides this, because it is the only thing that knows
    /// what else is in the row.
    pub width: f32,
}

/// Draw the row: a strip of bars, the acted band marked under it, and the deepest reading.
pub(crate) fn band_meters(ui: &mut egui::Ui, m: &BandMeters) {
    // A bar moves without anybody touching it, so it has to ask for the next frame: egui
    // redraws on input and nothing else. The same thirty a second `meter` asks for.
    ui.ctx()
        .request_repaint_after(std::time::Duration::from_millis(33));

    let deepest = m.bands.iter().map(|&(_, db)| db).fold(0.0f32, f32::min);
    let reading = if deepest > -0.05 {
        "resting".to_string()
    } else {
        format!("{deepest:.1} dB deepest")
    };

    ui.allocate_ui_with_layout(
        egui::vec2(m.width, STRIP_HEIGHT + 2.0 * KNOB_TEXT_HEIGHT),
        egui::Layout::top_down(egui::Align::Center),
        |ui| {
            ui.set_min_width(m.width);
            ui.set_max_width(m.width);
            let (strip, _) =
                ui.allocate_exact_size(egui::vec2(m.width, STRIP_HEIGHT), egui::Sense::hover());
            paint(ui, strip, m);
            ui.add_sized(
                [m.width, KNOB_TEXT_HEIGHT],
                egui::Label::new(secondary(ui, m.label)).truncate(),
            );
            ui.add_sized(
                [m.width, KNOB_TEXT_HEIGHT],
                egui::Label::new(
                    egui::RichText::new(reading)
                        .size(END_SIZE)
                        .color(ui.visuals().weak_text_color()),
                ),
            );
        },
    );
}

fn paint(ui: &egui::Ui, rect: egui::Rect, m: &BandMeters) {
    let painter = ui.painter_at(rect);
    let visuals = ui.visuals();
    painter.rect_filled(rect, 2.0, visuals.extreme_bg_color);
    painter.rect_stroke(
        rect,
        2.0,
        egui::Stroke::new(1.0, visuals.widgets.inactive.bg_fill),
        egui::StrokeKind::Inside,
    );

    let Some((&(low_hz, _), &(high_hz, _))) = m.bands.first().zip(m.bands.last()) else {
        return;
    };
    let (floor, top) = m.window;
    let span = top - floor;
    if !(span.is_finite() && span > 0.0 && high_hz > low_hz) {
        return;
    }

    // Log frequency, so a band's place in the picture matches its place in the ear. The
    // axis runs over the bands that exist rather than over the analysis span, because a
    // bar outside the picture would be a reading nobody could see.
    let decades = (high_hz / low_hz).ln();
    let x_of = |hz: f32| rect.left() + (hz / low_hz).ln() / decades * rect.width();

    // The acted band, behind the bars. Outside it a bar can only be at rest, so marking it
    // is what tells a resting bar from a muted one.
    let (lo, hi) = m.acting_hz;
    let inside = egui::Rect::from_min_max(
        egui::pos2(x_of(lo.max(low_hz)), rect.top()),
        egui::pos2(x_of(hi.min(high_hz)), rect.bottom()),
    );
    if inside.width() >= 1.0 {
        painter.rect_filled(
            inside.shrink(1.0),
            1.0,
            visuals.widgets.inactive.bg_fill.gamma_multiply(0.4),
        );
    }

    // Decade marks, so a bar says where as well as how much. Behind the bars and at the
    // weakest text colour the theme has: this is a reference and the reading is the
    // subject, and a grid competing with the bars would make an empty strip look busy.
    let painter = ui.painter_at(rect);
    for &(hz, label) in &DECADES {
        if hz <= low_hz || hz >= high_hz {
            continue;
        }
        let x = x_of(hz);
        painter.vline(
            x,
            rect.y_range(),
            egui::Stroke::new(1.0, visuals.weak_text_color().gamma_multiply(0.25)),
        );
        painter.text(
            egui::pos2(x + 2.0, rect.bottom() - 2.0),
            egui::Align2::LEFT_BOTTOM,
            label,
            egui::FontId::proportional(END_SIZE),
            visuals.weak_text_color().gamma_multiply(0.6),
        );
    }

    let bar_width = (rect.width() / m.bands.len() as f32 - BAR_GAP).max(1.0);
    for &(hz, cut_db) in m.bands {
        if !cut_db.is_finite() {
            continue;
        }
        let share = ((cut_db - floor) / span).clamp(0.0, 1.0);
        let height = (1.0 - share) * rect.height();
        if height < 1.0 {
            continue;
        }
        let centre = x_of(hz);
        // Hanging from the top, as a reduction bar does: the bar is the cut itself, so a
        // suppressor that has found nothing shows a strip that is empty rather than full.
        let bar = egui::Rect::from_min_max(
            egui::pos2(centre - bar_width * 0.5, rect.top() + 1.0),
            egui::pos2(centre + bar_width * 0.5, rect.top() + height),
        );
        painter.rect_filled(bar.intersect(rect), 1.0, visuals.selection.bg_fill);
    }
}
