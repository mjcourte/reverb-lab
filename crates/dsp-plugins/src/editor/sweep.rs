//! What a delay's sweep does, as points a [`scope`](super::scope) can draw.
//!
//! Built from [`Lfo`] and [`swept_position`], the same two pieces `StereoDelay` runs,
//! rather than from a formula written out again here. A picture drawn from its own idea of
//! the waveform is a second implementation of it, and the first time the two disagree the
//! picture is the one that convinces.
//!
//! **The curve is deviation from each voice's own resting time, not absolute milliseconds.**
//! That is the one thing this does differently from the Modulation front end's own trace,
//! and the reason is a delay with two lines: a left side at 40 ms and a right at 900 ms
//! share no useful absolute window, so a box that held both would show two flat lines at
//! opposite edges. Deviation puts them on one axis about a zero baseline, where the question
//! a stereo sweep actually raises, whether the two sides swing together or against each
//! other and by the same amount, is the thing the picture answers.
//!
//! It also makes the mapping visible. Under [`ModMapping::Linear`] two voices at different
//! resting times draw the same curve, offset only by phase, because the depth is in
//! milliseconds and milliseconds is what is added. Under [`ModMapping::Clock`] they do not:
//! the reciprocal reaches further out than in, and further still from a longer resting time,
//! so the curves separate, which is a real difference between a digital chorus and a
//! bucket-brigade one.

use dsp_core::{swept_position, Lfo, ModMapping};

use super::scope::{scope, Scope, Trace, SCOPE_POINTS};

/// One thing that sweeps: a line, or a tap on one.
pub(crate) struct SweepVoice {
    /// Where it rests, in milliseconds. The curve is drawn about this.
    pub centre_ms: f32,
    /// Its share of the depth. One is the depth the delay was given.
    pub depth_scale: f32,
    /// Where it reads the shared oscillator, in turns.
    pub phase_turns: f32,
}

/// Every voice's excursion over one cycle, in milliseconds about its own resting time.
pub(crate) struct SweepPicture {
    /// One row per voice, `SCOPE_POINTS + 1` points, so the curve closes where it started.
    pub rows: Vec<Vec<f32>>,
    /// Half the window the rows need, in milliseconds. Symmetric about zero even when the
    /// sweep is not, so a clock-space excursion reaching further out than in reads as a
    /// curve sitting high in its box rather than as one the box has quietly recentred.
    pub half_ms: f32,
    pub cycle_ms: f32,
}

/// How much of the box an undeflected trace is given, as a share of the full window.
///
/// Without a floor, depth zero would be a flat line through a window of zero height and the
/// scope would divide by it. With one, turning Depth up grows the curve inside a box that
/// was already there, which is also what makes the first few percent of the control visible.
const MIN_HALF_MS: f32 = 0.05;

/// What a sweep is set to, as the figures a picture of it needs.
///
/// One argument rather than seven, because seven positional floats in a row is where a
/// transposed pair goes unnoticed and three panels pass the same seven.
pub(crate) struct Sweep {
    pub depth_ms: f32,
    pub rate_hz: f32,
    pub shape: f32,
    pub skew: f32,
    pub bias: f32,
    pub jitter: f32,
    pub mapping: ModMapping,
}

/// The picture every delay panel draws of its own sweep: each voice's excursion in
/// milliseconds about where it rests, over one cycle.
///
/// The voices are the panel's, since what a voice is differs between a line, a tap and a
/// read; everything after them is not, which is why it is here. The window is symmetric
/// about zero and the baseline is zero, for the reason this module's header gives.
pub(crate) fn sweep_view(
    ui: &mut egui::Ui,
    size: egui::Vec2,
    voices: &[SweepVoice],
    sweep: &Sweep,
) {
    let picture = sweep_picture(voices, sweep);
    let traces: Vec<Trace<'_>> = picture
        .rows
        .iter()
        .enumerate()
        .map(|(i, points)| Trace::fading(points, i))
        .collect();
    scope(
        ui,
        &traces,
        &Scope {
            size,
            y_range: (-picture.half_ms, picture.half_ms),
            baseline: 0.0,
            x_span: picture.cycle_ms,
            y_unit: " ms",
        },
    );
}

/// Walk the sweep for one cycle and report where each voice goes.
///
/// One channel's worth. A caller with two lines passes both as voices, since what separates
/// them is a phase offset and a resting time, and both are per-voice here.
///
/// Jitter is drawn from a fresh oscillator every call, so the wobble is a fixed picture of
/// what jitter does rather than a live trace of what it is doing. The oscillator's sample
/// rate here is `SCOPE_POINTS` per cycle, which leaves the jitter's corner the same number
/// of wobbles per cycle as it has at audio rate, since the corner and the rate scale
/// together.
pub(crate) fn sweep_picture(voices: &[SweepVoice], s: &Sweep) -> SweepPicture {
    let rate = s.rate_hz.max(1e-4);
    let mut lfo = Lfo::new(rate, SCOPE_POINTS as f32 * rate);
    lfo.set_shape_axis(s.shape);
    lfo.set_skew(s.skew);
    lfo.set_bias(s.bias);
    lfo.set_jitter(s.jitter);

    let mut rows: Vec<Vec<f32>> = voices
        .iter()
        .map(|_| Vec::with_capacity(SCOPE_POINTS + 1))
        .collect();

    for _ in 0..=SCOPE_POINTS {
        for (row, voice) in rows.iter_mut().zip(voices.iter()) {
            let m = lfo.value_offset(voice.phase_turns);
            let pos = swept_position(
                s.mapping,
                voice.centre_ms,
                s.depth_ms * voice.depth_scale,
                m,
            );
            row.push(pos - voice.centre_ms);
        }
        lfo.advance(1);
    }

    let mut half = MIN_HALF_MS;
    for row in &rows {
        for &v in row {
            if v.is_finite() {
                half = half.max(v.abs());
            }
        }
    }
    SweepPicture {
        rows,
        half_ms: half,
        cycle_ms: 1000.0 / rate,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn one(centre_ms: f32) -> SweepVoice {
        SweepVoice {
            centre_ms,
            depth_scale: 1.0,
            phase_turns: 0.0,
        }
    }

    /// A sweep at one depth and rate, with the shaping left flat.
    fn plain(depth_ms: f32, mapping: ModMapping) -> Sweep {
        Sweep {
            depth_ms,
            rate_hz: 0.5,
            shape: 0.0,
            skew: 0.0,
            bias: 0.0,
            jitter: 0.0,
            mapping,
        }
    }

    /// Under the linear mapping two resting times sweep identically.
    ///
    /// The claim the single Depth control rests on, and the answer to the question a delay
    /// with two lines raises: a depth in milliseconds is the same number of milliseconds
    /// wherever it is added, so both sides deviate by the same amount and therefore by the
    /// same interval. Nothing has to be said per side.
    #[test]
    fn a_linear_sweep_is_the_same_excursion_from_either_resting_time() {
        let p = sweep_picture(&[one(40.0), one(900.0)], &plain(3.0, ModMapping::Linear));
        let worst = p.rows[0]
            .iter()
            .zip(p.rows[1].iter())
            .fold(0.0f32, |acc, (a, b)| acc.max((a - b).abs()));
        // A thousandth of a millisecond, not a millionth: these are differences of numbers
        // near 900, where one f32 step is already 6e-5 ms. The claim is that a 3 ms depth
        // is 3 ms on both lines, and a tolerance below the type's own resolution would be
        // testing the arithmetic rather than the mapping.
        assert!(worst < 1e-3, "the two lines differ by {worst} ms");
    }

    /// Under the clock mapping the sweep is lopsided, and more so on a short line.
    ///
    /// Not that one line swings further: `base / (1 - delta * m)` with `delta = depth / base`
    /// gives both lines very nearly the stated depth, because `delta * base` is the depth by
    /// construction. What the reciprocal changes is the *shape*, the rise away from the
    /// resting time is longer than the fall towards it, and by a margin that grows with the
    /// depth as a fraction of the time. A 3 ms depth is a fifteenth of 40 ms and a three
    /// hundredth of 900 ms, so the short line is visibly asymmetric where the long one is
    /// not. This is what the picture exists to show, and why a row is drawn per voice rather
    /// than one row for the pair.
    #[test]
    fn a_clock_sweep_is_lopsided_and_more_so_on_a_short_line() {
        let lopsidedness = |mapping, centre| {
            let p = sweep_picture(&[one(centre)], &plain(3.0, mapping));
            let up = p.rows[0].iter().fold(0.0f32, |a, &v| a.max(v));
            let down = p.rows[0].iter().fold(0.0f32, |a, &v| a.max(-v));
            up / down
        };

        let short = lopsidedness(ModMapping::Clock, 40.0);
        let long = lopsidedness(ModMapping::Clock, 900.0);
        assert!(short > 1.1, "the short line is symmetric: {short}");
        assert!(long < 1.02, "the long line is lopsided too: {long}");
        assert!(short > long * 1.1, "{short} against {long}");

        // Linear is even either way, which is the contrast.
        for centre in [40.0, 900.0] {
            let r = lopsidedness(ModMapping::Linear, centre);
            assert!(
                (r - 1.0).abs() < 1e-3,
                "linear at {centre} is lopsided: {r}"
            );
        }
    }

    /// A sweep with no depth still has a box to be drawn in.
    ///
    /// Mutation-prone: without the floor this is a window of zero height, and the scope
    /// divides by it.
    #[test]
    fn a_sweep_with_no_depth_still_has_a_window() {
        let p = sweep_picture(&[one(100.0)], &plain(0.0, ModMapping::Linear));
        assert!(p.half_ms > 0.0, "the window has no height");
        assert!(p.rows[0].iter().all(|v| v.abs() < 1e-6), "it is not flat");
    }

    /// The curve closes, so the picture has no seam.
    #[test]
    fn the_curve_closes_where_it_started() {
        let p = sweep_picture(&[one(100.0)], &plain(5.0, ModMapping::Linear));
        let row = &p.rows[0];
        assert_eq!(row.len(), SCOPE_POINTS + 1);
        assert!(
            (row[0] - row[SCOPE_POINTS]).abs() < 1e-3,
            "the ends differ by {}",
            (row[0] - row[SCOPE_POINTS]).abs()
        );
    }
}
