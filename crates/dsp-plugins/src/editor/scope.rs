//! The scope: a trace of a value against time, with the ends of both axes beside it.
//!
//! Its own file for the reason the knob has one. It is painted rather than assembled, has
//! no parameter behind it, and is handed what it draws — so there is nothing here but
//! drawing, and tuning how it looks touches nothing else.

use super::END_SIZE;

/// How many points a caller draws per cycle of whatever it is tracing.
///
/// Enough that a square edge is a step rather than a ramp, and few enough that the whole
/// curve is rebuilt every frame without anyone noticing. It lives beside the widget rather
/// than beside any one trace because every panel that draws a cycle wants the same answer,
/// and two copies of it were two chances to drift.
pub(crate) const SCOPE_POINTS: usize = 192;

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
///
/// `y_unit` is written after both of the y ends, and `baseline` is a reference line drawn
/// across the box when it falls inside them. What either means is the caller's: one panel
/// here draws a delay in milliseconds against the time it rests at, another a gain against
/// the average of its own cycle. Both are a value against time, which is all this knows.
pub(crate) fn scope(
    ui: &mut egui::Ui,
    size: egui::Vec2,
    traces: &[Trace<'_>],
    y_range: (f32, f32),
    baseline: f32,
    x_span: f32,
    y_unit: &str,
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

    // The caller's reference line: where the delay sits with the sweep stopped, or what a
    // gain averages over its cycle. The asymmetry a clock-space sweep has, and the level a
    // biased tremolo costs, are each only visible against one, so it is drawn even though
    // it is not a trace.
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
        format!("{hi:.1}{y_unit}"),
    );
    corner(
        rect.left_bottom() + egui::vec2(pad, -pad),
        egui::Align2::LEFT_BOTTOM,
        format!("{lo:.1}{y_unit}"),
    );
    corner(
        rect.right_bottom() + egui::vec2(-pad, -pad),
        egui::Align2::RIGHT_BOTTOM,
        format!("{x_span:.0} ms"),
    );
}
