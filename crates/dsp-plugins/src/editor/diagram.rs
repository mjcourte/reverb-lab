//! A delay line as a picture: where each arrival lands, how loud it is, where it sits in
//! the image, and what the loop does with it.
//!
//! Its own file for the reason `scope.rs` has one. It is painted rather than assembled, has
//! no parameter behind it, and is handed everything it draws, so tuning how it looks touches
//! nothing else.
//!
//! Which of a tap's two quantities gets the vertical axis is the open question, and [`Axis`]
//! is it: a mark can sit where it is heard, with its level as its weight, or stand as tall as
//! it is loud and lean to the side it sits on. One box is wide enough for one of them. The
//! answer comes from `cargo xtask render swatch:diagram`, which draws the worst case the
//! suite holds, two lines of four taps with their repeats behind them.

use super::metrics::END_SIZE;
use super::theme::Tint;

/// One arrival: when it is heard, how loud, where it sits, and whose column moves it.
pub(crate) struct Mark<'a> {
    /// When it arrives, in milliseconds after the dry hit.
    pub at_ms: f32,
    /// How loud it is heard, `0.0..=1.0`.
    pub level: f32,
    /// Where it sits once Spread is up, `-1.0` left to `1.0` right.
    pub pan: f32,
    /// The voice whose knobs move it, so a mark and the column under it are one colour.
    pub tint: Tint,
    /// What the picture calls it where it names its marks: `T1`, or `D1T1`.
    pub label: &'a str,
}

/// One line's arrivals, and what its loop does with them.
pub(crate) struct Line<'a> {
    /// What the legend calls it: `D1`.
    pub name: &'a str,
    pub marks: &'a [Mark<'a>],
    /// The loop gain, `0.0..=1.0`. Each lap arrives at this much of the one before it.
    pub feedback: f32,
    /// How far a lap carries the whole pattern, in milliseconds.
    pub lap_ms: f32,
}

/// Which of a tap's two quantities gets the vertical axis.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Axis {
    /// The image. A mark sits where it is heard, and its level is its size and its weight.
    Pan,
    /// The level. A mark stands as tall as it is loud, and leans to the side it sits on.
    Level,
}

/// The box a [`delay_line`] draws in: how big, how long, and how much it says.
pub(crate) struct Diagram {
    pub size: egui::Vec2,
    /// How much time the box covers, in milliseconds. The caller's, as the scope's window
    /// is: a box fitted to its own marks would redraw the same rhythm at every time, and
    /// two lines drawn in separate boxes would each get an axis of their own.
    pub span_ms: f32,
    pub axis: Axis,
    /// How many laps to draw behind the first.
    pub laps: usize,
    /// Whether the first lap's marks carry their names.
    pub labels: bool,
}

/// One mark heard once: which mark, which lap, when it lands and at what level.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) struct Echo {
    pub mark: usize,
    pub lap: usize,
    pub at_ms: f32,
    pub level: f32,
}

/// How far inside the box a mark sits at the ends of either axis, so the frame clips none
/// of one drawn at full level.
const INSET: f32 = 8.0;

/// A mark's radius at silence and at unity.
///
/// The floor is not zero: a tap at no level that still feeds the loop is an arrival, and one
/// drawn as nothing would say the pattern had fewer places in it than it has.
const MARK_MIN: f32 = 1.5;
const MARK_MAX: f32 = 5.5;

/// How far a mark leans to its side under [`Axis::Level`], at hard left or hard right.
const LEAN: f32 = 13.0;

/// The faintest a ghost is drawn, so a late lap recedes without vanishing.
const GHOST_FLOOR: f32 = 0.2;

/// Every arrival a line makes inside the window, the first lap and the ghosts behind it.
///
/// Pure, so what matters about a repeat, that it lands a lap further on and quieter by the
/// loop gain, is checked without a window; `sweep.rs` splits along the same line. The laps
/// come back outermost first, so a caller painting them in order leaves the first on top.
///
/// A lap the loop has silenced is dropped rather than drawn at the floor, which is what
/// makes a line at no feedback a pattern heard once. A gain past unity is not held down
/// here: the level comes back as it is and the painter clamps what it draws, so a loop that
/// is allowed past one reads as a train that sits at the top rather than as one that fades.
pub(crate) fn echoes(line: &Line<'_>, laps: usize, span_ms: f32) -> Vec<Echo> {
    let gain = line.feedback.max(0.0);
    let mut out = Vec::new();
    for lap in (0..=laps).rev() {
        let decay = gain.powi(lap as i32);
        for (mark, m) in line.marks.iter().enumerate() {
            let at_ms = m.at_ms + lap as f32 * line.lap_ms;
            let level = m.level * decay;
            if !at_ms.is_finite() || !level.is_finite() || !(0.0..=span_ms).contains(&at_ms) {
                continue;
            }
            if lap > 0 && level <= 0.0 {
                continue;
            }
            out.push(Echo {
                mark,
                lap,
                at_ms,
                level,
            });
        }
    }
    out
}

/// Where each arrival lands, how loud it is and where it sits, over one window of time.
///
/// The marks are the panel's, because what an arrival is differs between a line, a tap and
/// a read, and the panel is where `live_taps` and `engine_time` already resolve the figures
/// one needs. Everything after them is here.
///
/// A line past the first is drawn as rings rather than discs. The colour is the tap's, since
/// a mark and the column that moves it have to be one voice, and two engines hand their four
/// columns the same four voices, so colour cannot also say which line a mark came off.
pub(crate) fn delay_line(ui: &mut egui::Ui, lines: &[Line<'_>], spec: &Diagram) {
    let (rect, _) = ui.allocate_exact_size(spec.size, egui::Sense::hover());
    let painter = ui.painter_at(rect);
    let visuals = ui.visuals();

    painter.rect_filled(rect, 2.0, visuals.extreme_bg_color);
    painter.rect_stroke(
        rect,
        2.0,
        egui::Stroke::new(1.0, visuals.widgets.inactive.bg_fill),
        egui::StrokeKind::Inside,
    );

    if !spec.span_ms.is_finite() || spec.span_ms <= 0.0 {
        return;
    }

    let weak = visuals.weak_text_color();
    let x_at = |ms: f32| rect.left() + INSET + ms / spec.span_ms * (rect.width() - 2.0 * INSET);
    // Where a mark is measured from, and how far it travels at the end of its range. The
    // level's reach is negative because its axis runs up from the floor, where the image's
    // runs down from the centre, and one sign is the whole of the difference in the
    // arithmetic below.
    let (base_y, reach) = match spec.axis {
        Axis::Pan => (rect.center().y, rect.height() / 2.0 - INSET),
        Axis::Level => (rect.bottom() - INSET, -(rect.height() - 2.0 * INSET)),
    };
    // The centre of the image, or the floor a level stands on. Drawn because an arrival is
    // only read against one: a mark says which side it is on by how far it is from this.
    painter.hline(
        rect.x_range(),
        base_y,
        egui::Stroke::new(1.0, weak.gamma_multiply(0.5)),
    );

    for (index, line) in lines.iter().enumerate() {
        for echo in echoes(line, spec.laps, spec.span_ms) {
            let mark = &line.marks[echo.mark];
            let pan = mark.pan.clamp(-1.0, 1.0);
            let level = echo.level.clamp(0.0, 1.0);
            if !pan.is_finite() {
                continue;
            }
            let x = x_at(echo.at_ms);
            let y = base_y
                + reach
                    * match spec.axis {
                        Axis::Pan => pan,
                        Axis::Level => level,
                    };
            let at = egui::pos2(x, y);
            // Level is the weight on either axis, so a quiet arrival recedes whether or not
            // it is also drawn short. The colour and the fade say one thing twice, which is
            // the rule `scope.rs` already draws its voices under.
            let colour = mark.tint.lead().gamma_multiply(level.max(GHOST_FLOOR));
            let radius = MARK_MIN + level * (MARK_MAX - MARK_MIN);

            // The stem, which is what ties a mark to the axis it is read against: without
            // one a disc near the centre line and a disc near the edge are two dots.
            painter.line_segment(
                [egui::pos2(x, base_y), at],
                egui::Stroke::new(1.0, colour.gamma_multiply(0.45)),
            );
            if index == 0 {
                painter.circle_filled(at, radius, colour);
            } else {
                painter.circle_stroke(at, radius, egui::Stroke::new(1.5, colour));
            }
            // Where the level has the axis, the image has nowhere to go but a lean off the
            // mark, which is the half of this arrangement that has to be judged by eye.
            if spec.axis == Axis::Level {
                painter.line_segment(
                    [at, at + egui::vec2(pan * LEAN, 0.0)],
                    egui::Stroke::new(1.5, colour),
                );
            }
            if spec.labels && echo.lap == 0 {
                // Above the mark, or under it where there is no room above: a name clipped
                // by the top of the box is the one thing a label cannot be.
                let above = y - radius - 1.0;
                let (pos, align) = if above - END_SIZE < rect.top() {
                    (egui::pos2(x, y + radius + 1.0), egui::Align2::CENTER_TOP)
                } else {
                    (egui::pos2(x, above), egui::Align2::CENTER_BOTTOM)
                };
                painter.text(
                    pos,
                    align,
                    mark.label,
                    egui::FontId::proportional(END_SIZE),
                    weak,
                );
            }
        }
    }

    legend(&painter, rect, lines, weak);
    ends(&painter, rect, spec, weak);
}

/// Which line is which register, written where a line's own marks are not.
///
/// A legend rather than a title: with one box holding two lines there is no row to name
/// either of them in, and a disc beside a ring is the only place the rule is stated.
fn legend(painter: &egui::Painter, rect: egui::Rect, lines: &[Line<'_>], weak: egui::Color32) {
    let mut top = rect.top() + 2.0;
    for (index, line) in lines.iter().enumerate() {
        let drawn = painter.text(
            egui::pos2(rect.right() - 4.0, top),
            egui::Align2::RIGHT_TOP,
            line.name,
            egui::FontId::proportional(END_SIZE),
            weak,
        );
        let at = drawn.left_center() - egui::vec2(6.0, 0.0);
        if index == 0 {
            painter.circle_filled(at, 3.0, weak);
        } else {
            painter.circle_stroke(at, 3.0, egui::Stroke::new(1.0, weak));
        }
        top = drawn.bottom();
    }
}

/// Both ends of the vertical axis and how long the window is, in the knob-end style.
///
/// The same three corners the scope writes in, so a picture carries its own scale and a
/// panel needs no legend beside it.
fn ends(painter: &egui::Painter, rect: egui::Rect, spec: &Diagram, weak: egui::Color32) {
    let (high, low) = match spec.axis {
        Axis::Pan => ("L", "R"),
        Axis::Level => ("100 %", "0 %"),
    };
    let corner = |pos: egui::Pos2, align: egui::Align2, text: &str| {
        painter.text(pos, align, text, egui::FontId::proportional(END_SIZE), weak);
    };
    let pad = 3.0;
    corner(
        rect.left_top() + egui::vec2(pad, pad),
        egui::Align2::LEFT_TOP,
        high,
    );
    corner(
        rect.left_bottom() + egui::vec2(pad, -pad),
        egui::Align2::LEFT_BOTTOM,
        low,
    );
    corner(
        rect.right_bottom() + egui::vec2(-pad, -pad),
        egui::Align2::RIGHT_BOTTOM,
        &format!("{:.0} ms", spec.span_ms),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    fn marks() -> Vec<Mark<'static>> {
        vec![
            Mark {
                at_ms: 100.0,
                level: 1.0,
                pan: -1.0,
                tint: Tint::voice(0),
                label: "T1",
            },
            Mark {
                at_ms: 250.0,
                level: 0.5,
                pan: 1.0,
                tint: Tint::voice(1),
                label: "T2",
            },
        ]
    }

    fn line<'a>(marks: &'a [Mark<'a>], feedback: f32) -> Line<'a> {
        Line {
            name: "D1",
            marks,
            feedback,
            lap_ms: 100.0,
        }
    }

    /// A lap lands a lap further on, quieter by the loop gain.
    #[test]
    fn a_repeat_arrives_later_and_quieter_by_the_loop_gain() {
        let marks = marks();
        let echoes = echoes(&line(&marks, 0.5), 2, 1000.0);
        let first = echoes.iter().find(|e| e.mark == 0 && e.lap == 0).unwrap();
        let second = echoes.iter().find(|e| e.mark == 0 && e.lap == 1).unwrap();
        let third = echoes.iter().find(|e| e.mark == 0 && e.lap == 2).unwrap();
        assert_eq!(
            (second.at_ms - first.at_ms, third.at_ms - second.at_ms),
            (100.0, 100.0)
        );
        assert_eq!((first.level, second.level, third.level), (1.0, 0.5, 0.25));
    }

    /// A line that feeds itself nothing is a pattern heard once.
    ///
    /// Mutation-prone: without the guard the silenced laps are still drawn, at the floor a
    /// mark's radius has, so a delay at no feedback shows a train of repeats.
    #[test]
    fn no_feedback_draws_one_lap_however_many_are_asked_for() {
        let marks = marks();
        let echoes = echoes(&line(&marks, 0.0), 4, 1000.0);
        assert!(echoes.iter().all(|e| e.lap == 0), "{echoes:?}");
        assert_eq!(echoes.len(), marks.len());
    }

    /// A repeat past the end of the window is dropped rather than drawn on the edge.
    #[test]
    fn an_arrival_past_the_window_is_not_drawn_at_its_end() {
        let marks = marks();
        let echoes = echoes(&line(&marks, 0.9), 8, 300.0);
        assert!(echoes.iter().all(|e| e.at_ms <= 300.0), "{echoes:?}");
        assert!(
            echoes.iter().any(|e| e.lap > 0),
            "every repeat was dropped, so this is checking nothing"
        );
    }
}
