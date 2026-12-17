//! The scope: a trace of a value against time, with the ends of both axes beside it.
//!
//! Its own file for the reason the knob has one. It is painted rather than assembled, has
//! no parameter behind it, and is handed what it draws, so there is nothing here but
//! drawing, and tuning how it looks touches nothing else.

use super::metrics::END_SIZE;
use super::theme::Tint;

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
    /// How strongly to draw it, `0.0..=1.0`. A trace drawn under another fades, so a
    /// picture reads as one shape with shadows rather than as curves competing to be the
    /// subject.
    pub weight: f32,
    /// Which voice it is, or `None` for a picture whose curves are not voices: the
    /// tremolo's two bands, a carrier against what it rides on.
    pub tint: Option<Tint>,
}

/// How much dimmer each voice is drawn than the one before it.
///
/// One law rather than a figure per panel: a set of traces says which voice is which by
/// how strongly it is drawn, and two panels answering that differently is two pictures
/// that cannot be read against each other. Four voices is the most any panel draws, and
/// the fourth lands at 0.4, well clear of the floor [`scope`] clamps to.
const TRACE_FADE: f32 = 0.2;

impl<'a> Trace<'a> {
    /// A curve on its own: full weight, no voice to name.
    pub fn plain(points: &'a [f32]) -> Self {
        Trace {
            points,
            weight: 1.0,
            tint: None,
        }
    }

    /// The `i`th curve of a set, faded so the first reads as the subject.
    ///
    /// Untinted. A picture whose curves are voices wants [`Trace::voice`] instead, which is
    /// the same curve saying which knobs move it.
    pub fn fading(points: &'a [f32], i: usize) -> Self {
        Trace {
            points,
            weight: 1.0 - TRACE_FADE * i as f32,
            tint: None,
        }
    }

    /// The `i`th voice of a set: faded as above, and carrying that voice's colour.
    ///
    /// The fade and the colour both say the same thing, which is deliberate. Colour alone
    /// is the one channel some readers do not have, and that is the whole argument for the
    /// palette this draws from: `theme.rs`.
    pub fn voice(points: &'a [f32], i: usize) -> Self {
        Trace {
            tint: Some(Tint::voice(i)),
            ..Trace::fading(points, i)
        }
    }
}

/// The box a [`scope`] draws its traces in: how big, what the axes span, and what the y
/// values are called.
///
/// One argument rather than five positional floats and a string. Ten call sites pass these
/// and three of them differ only in the unit, which is where a transposed pair of bounds
/// would go unnoticed.
pub(crate) struct Scope<'a> {
    pub size: egui::Vec2,
    /// The y window, low then high. The caller's, never fitted to the traces: a box that
    /// auto-ranged would hide the one thing a depth control is for.
    pub y_range: (f32, f32),
    /// A reference line drawn across the box where it falls inside `y_range`.
    pub baseline: f32,
    /// How long the window is, in milliseconds, written in the corner.
    pub x_span: f32,
    /// Written after both y ends. What it means is the caller's: a delay in milliseconds,
    /// a gain, a detune in cents.
    pub y_unit: &'a str,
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
/// One panel here draws a delay in milliseconds against the time it rests at, another a
/// gain against the average of its own cycle. Both are a value against time, which is all
/// this knows; [`Scope`] is where a caller says which.
pub(crate) fn scope(ui: &mut egui::Ui, traces: &[Trace<'_>], spec: &Scope<'_>) {
    let &Scope {
        size,
        y_range,
        baseline,
        x_span,
        y_unit,
    } = spec;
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
        // as a filled square over the whole widget. A flat trace is the ordinary case here,
        // it is what zero depth looks like, so this is reached rather than merely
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
                trace
                    .tint
                    .map_or(visuals.selection.bg_fill, |t| t.lead())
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

/// One cycle of an oscillator, as the panels that draw one all want it.
///
/// Beside [`SCOPE_POINTS`] and for its reason: three panels draw a cycle of the same
/// oscillator through three different laws, a threshold in decibels, a carrier's gain, the
/// bare wave, and the walk itself was the part they would each have written out again.
/// What a caller does with the points is its own; getting the same curve the audio would
/// run is not.
///
/// The sample rate is `SCOPE_POINTS` a cycle whatever the rate is, so exactly one cycle is
/// drawn and the jitter's corner keeps the same number of wobbles per cycle it has at audio
/// rate, the corner and the rate scaling together. The oscillator is fresh every call, so a
/// jittered cycle is a fixed picture of what jitter does rather than a live trace of what it
/// is doing this second.
///
/// Returns the points, one more than [`SCOPE_POINTS`] so the cycle closes, and how long the
/// window is in milliseconds.
pub(crate) fn lfo_cycle(
    rate_hz: f32,
    shape: f32,
    skew: f32,
    bias: f32,
    jitter: f32,
) -> (Vec<f32>, f32) {
    let rate = rate_hz.max(1e-4);
    let window_secs = 1.0 / rate;
    let mut lfo = dsp_core::Lfo::new(rate, SCOPE_POINTS as f32 / window_secs);
    lfo.set_shape_axis(shape);
    lfo.set_skew(skew);
    lfo.set_bias(bias);
    lfo.set_jitter(jitter);

    let mut points = Vec::with_capacity(SCOPE_POINTS + 1);
    for _ in 0..=SCOPE_POINTS {
        points.push(lfo.value());
        lfo.advance(1);
    }
    (points, window_secs * 1000.0)
}
