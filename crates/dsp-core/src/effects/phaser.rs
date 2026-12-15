//! Phaser: a swept allpass cascade summed against the dry signal.
//!
//! ```text
//!              ┌─────────────────────────────────────────┐
//!              │        ┌──────┐   ┌──────┐              │
//!   in ──┬────►+───────►│ AP 1 │──►│ AP n │───┬──────────┘ × Feedback
//!        │               └──────┘   └──────┘  │
//!        │                  ▲  swept together │
//!        │               ┌──┴──┐              ▼
//!        │               │ LFO │         × Depth
//!        └──────────────────────────────────► + ──► out
//! ```
//!
//! **The notches are cancellations, not filters.** Nothing here removes a band. Each
//! [`LatticeAllpass`] turns the phase without touching the magnitude, and where the cascade
//! comes out half a turn behind, the dry sum destroys it. Two sections make one notch, so
//! the stage count is even and `n` stages give `n/2` notches. A phaser that passes only the
//! cascade is inaudible, which is why [`Phaser::set_depth`] sums against a dry path held at
//! unity rather than crossfading away from it.
//!
//! **Feedback is bounded by the cascade being allpass.** With `|H| = 1` at every frequency,
//! `W = X / (1 - g*H)` has `|1 - g*H| >= 1 - g`, so any `g < 1` is stable whatever the
//! stage count or sweep position — the same shape of argument as
//! [`crate::effects::stereo_delay`]'s cross-feed. What it costs is level: the resonant peak
//! reaches `1 / (1 - g)` where the cascade comes back in phase, so the top of the range is a
//! gain stage as well as a colour.
//!
//! **The coefficient glides, and in segments the host cannot resize.** The LFO is read at
//! the ends of each [`SWEEP_SEGMENT`] and the coefficient interpolated between, rather than
//! held for the block or recomputed per sample: held, it would step the notch position at
//! every boundary, which is the fault R19 is about; per sample it would spend a
//! transcendental on a control moving at a few hertz. Segmenting is what makes the output
//! independent of the block size the host happens to use. Interpolating across one block
//! instead reads the LFO twice however long the block is, so a block covering much of a
//! cycle flattens the sweep to the chord across it, and the two sides of an opposed stereo
//! pair collapse onto each other whenever a block lands a whole number of cycles long.

use crate::primitives::allpass::LatticeAllpass;
use crate::primitives::lfo::{Lfo, LfoShape};

/// Most sections the cascade will run, and so twice the most notches.
///
/// Twelve because the deepest classic unit is six notches and nothing above that reads as
/// more notches, only as comb.
pub const MAX_STAGES: usize = 12;

/// Samples between LFO readings. The sweep is sampled at `sample_rate / SWEEP_SEGMENT`
/// whatever block size the host asks for, and the coefficient glides between readings.
pub const SWEEP_SEGMENT: usize = 64;

/// Hard floor and ceiling on the swept break frequency, in hertz.
///
/// The sweep is placed as a centre and a span in octaves, so these bound what any
/// combination of the two can reach rather than being controls of their own.
pub const MIN_BREAK_HZ: f32 = 20.0;
pub const MAX_BREAK_HZ: f32 = 12_000.0;

/// Where the sweep has put the break, in hertz, for one bipolar LFO reading.
///
/// A free function for the reason [`swept_position`](crate::swept_position) is one: the
/// mapping is the whole of what the sweep *is*, and a panel drawing the cascade has to ask
/// it rather than write it out a second time. A picture built from its own idea of the
/// sweep is the convincing one the first time the two disagree.
///
/// Geometric, because hearing is: the span is in octaves and a reading of one walks half
/// of it, so the sweep covers `span_octaves` end to end about `centre_hz`. The clamp is
/// the component's, not the control's — a wide span around a low centre reaches the floor
/// and flattens against it, which is what a sweep running out of room does.
#[inline(always)]
pub fn swept_break_hz(centre_hz: f32, span_octaves: f32, lfo: f32) -> f32 {
    let octaves = lfo * span_octaves * 0.5;
    (centre_hz * octaves.exp2()).clamp(MIN_BREAK_HZ, MAX_BREAK_HZ)
}

pub struct Phaser {
    sample_rate: f32,
    /// One cascade per side. They share an LFO and differ only in where they read it.
    stages: [[LatticeAllpass; MAX_STAGES]; 2],
    used: usize,
    lfo: Lfo,
    rate_hz: f32,
    stereo_phase: f32,
    centre_hz: f32,
    span_octaves: f32,
    feedback: f32,
    depth: f32,
    /// Last cascade output per side: the unit delay that makes the loop computable.
    loop_state: [f32; 2],
}

impl Phaser {
    pub fn new(sample_rate: f32) -> Self {
        let seed = LatticeAllpass::new(500.0, sample_rate);
        Self {
            sample_rate,
            stages: [[seed; MAX_STAGES]; 2],
            used: 4,
            lfo: Lfo::new(0.3, sample_rate),
            rate_hz: 0.3,
            stereo_phase: 0.0,
            centre_hz: 500.0,
            span_octaves: 4.0,
            feedback: 0.0,
            depth: 1.0,
            loop_state: [0.0; 2],
        }
    }

    /// Re-derives the LFO increment rather than rebuilding the oscillator, so shape and
    /// skew survive a sample-rate change without being restated.
    pub fn prepare(&mut self, sample_rate: f32) {
        if sample_rate != self.sample_rate {
            self.sample_rate = sample_rate;
            self.lfo.set_rate(self.rate_hz, sample_rate);
        }
        self.reset();
    }

    pub fn reset(&mut self) {
        for side in &mut self.stages {
            for stage in side.iter_mut() {
                stage.reset();
            }
        }
        self.loop_state = [0.0; 2];
        self.lfo.reset();
    }

    /// Number of sections, rounded **down** to even and clamped to [`MAX_STAGES`].
    ///
    /// Down rather than to nearest, because an odd count is a request for a half-notch and
    /// rounding up would hand back more phaser than was asked for.
    pub fn set_stages(&mut self, stages: usize) {
        self.used = (stages & !1).clamp(2, MAX_STAGES);
    }

    pub fn stages(&self) -> usize {
        self.used
    }

    /// Where the sweep sits and how far it travels, as a centre and a span in octaves.
    ///
    /// Octaves rather than a second frequency because the sweep is geometric: a span that
    /// is right at 200 Hz is inaudible at 2 kHz when written in hertz.
    pub fn set_sweep(&mut self, centre_hz: f32, span_octaves: f32) {
        self.centre_hz = centre_hz.clamp(MIN_BREAK_HZ, MAX_BREAK_HZ);
        self.span_octaves = span_octaves.clamp(0.0, 8.0);
    }

    pub fn set_rate(&mut self, rate_hz: f32) {
        self.rate_hz = rate_hz.max(0.0);
        self.lfo.set_rate(self.rate_hz, self.sample_rate);
    }

    pub fn rate(&self) -> f32 {
        self.rate_hz
    }

    /// Stand on one of the three named shapes. Exactly [`Self::set_shape_axis`] at its
    /// position.
    pub fn set_shape(&mut self, shape: LfoShape) {
        self.lfo.set_shape(shape);
    }

    /// Move along the shape axis: `-1` triangle, `0` sine, `+1` square.
    pub fn set_shape_axis(&mut self, position: f32) {
        self.lfo.set_shape_axis(position);
    }

    pub fn shape_axis(&self) -> f32 {
        self.lfo.shape_axis()
    }

    pub fn set_skew(&mut self, skew: f32) {
        self.lfo.set_skew(skew);
    }

    /// Where the right side reads the LFO, in turns. Half a turn is the two sides opposed.
    pub fn set_stereo_phase(&mut self, turns: f32) {
        self.stereo_phase = turns;
    }

    /// Regeneration around the cascade. Stable below unity; clamped short of it, because
    /// the peak gain `1 / (1 - g)` is already eighteen-odd decibels at the top.
    pub fn set_feedback(&mut self, feedback: f32) {
        self.feedback = feedback.clamp(0.0, 0.875);
    }

    pub fn feedback(&self) -> f32 {
        self.feedback
    }

    /// How much of the cascade is summed against the dry path, `0.0..=1.0`.
    ///
    /// Not a dry/wet crossfade. The dry stays at unity and this is the other term, so zero
    /// is the input untouched and one is the deepest the notches go. There is nothing
    /// beyond one to reach for: a cascade on its own has no notches at all.
    pub fn set_depth(&mut self, depth: f32) {
        self.depth = depth.clamp(0.0, 1.0);
    }

    pub fn depth(&self) -> f32 {
        self.depth
    }

    /// Coefficient for one LFO reading, bipolar, walking `span_octaves` end to end.
    /// The oscillator as it stands, for a panel that draws the sweep without running
    /// audio through it.
    ///
    /// [`Lfo`] is `Copy`, so what a caller gets is a snapshot it may re-rate and advance as
    /// it likes. Exposed for the reason `Tremolo::lfo` is: the alternative is a second
    /// oscillator built to resemble this one. [`swept_break_hz`] is the other half of the
    /// same argument.
    pub fn lfo(&self) -> &Lfo {
        &self.lfo
    }

    fn coefficient_at(&self, lfo: f32) -> f32 {
        let hz = swept_break_hz(self.centre_hz, self.span_octaves, lfo);
        LatticeAllpass::coefficient_for(hz, self.sample_rate)
    }

    pub fn process_in_place(&mut self, left: &mut [f32], right: &mut [f32]) {
        let n = left.len().min(right.len());
        for start in (0..n).step_by(SWEEP_SEGMENT) {
            let end = (start + SWEEP_SEGMENT).min(n);
            self.segment(&mut left[start..end], &mut right[start..end]);
        }
    }

    /// One segment: two LFO readings, and the coefficient interpolated between them.
    fn segment(&mut self, left: &mut [f32], right: &mut [f32]) {
        let n = left.len();
        if n == 0 {
            return;
        }
        let ends = {
            let mut next = self.lfo;
            next.advance(n);
            next
        };
        let offsets = [0.0, self.stereo_phase];
        let from = offsets.map(|o| self.coefficient_at(self.lfo.value_offset(o)));
        let to = offsets.map(|o| self.coefficient_at(ends.value_offset(o)));
        let (used, step) = (self.used, n as f32);

        for i in 0..n {
            let t = i as f32 / step;
            for (side, sample) in [&mut left[i], &mut right[i]].into_iter().enumerate() {
                let a = from[side] + (to[side] - from[side]) * t;
                let dry = *sample;
                let mut w = dry + self.feedback * self.loop_state[side];
                for stage in self.stages[side][..used].iter_mut() {
                    stage.set_coefficient(a);
                    w = stage.process(w);
                }
                self.loop_state[side] = w;
                *sample = dry + self.depth * w;
            }
        }
        self.lfo = ends;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::f32::consts::TAU;

    const SR: f32 = 48_000.0;

    /// A phaser parked on `centre_hz`: no sweep, so the break sits exactly there.
    ///
    /// Both LFO shapes start at zero and rise, which is what makes a parked phaser a
    /// definite thing to measure rather than wherever the oscillator happened to be.
    fn parked(centre_hz: f32, stages: usize) -> Phaser {
        let mut p = Phaser::new(SR);
        p.set_rate(0.0);
        p.set_sweep(centre_hz, 0.0);
        p.set_stages(stages);
        p.set_depth(1.0);
        p
    }

    /// RMS ratio at `freq`, both sides driven with the same tone in blocks of `block`.
    ///
    /// Whole cycles taken from the index modulo one cycle, for the reason
    /// [`crate::primitives::allpass::lattice`]'s own probe gives, and the first half of the
    /// run discarded because the cascade starts at rest.
    fn magnitude_at(p: &mut Phaser, freq: f32, block: usize) -> f32 {
        let per_cycle = (SR / freq) as usize;
        assert_eq!(
            per_cycle as f32 * freq,
            SR,
            "{freq} Hz is not a whole divisor"
        );
        let total = per_cycle * 128;
        let tone = |k: usize| (TAU * (k % per_cycle) as f32 / per_cycle as f32).sin();
        let (mut in_sq, mut out_sq) = (0.0f64, 0.0f64);
        let (mut l, mut r) = (vec![0.0f32; block], vec![0.0f32; block]);
        let mut k = 0;
        while k < total {
            let n = block.min(total - k);
            for i in 0..n {
                l[i] = tone(k + i);
                r[i] = l[i];
            }
            p.process_in_place(&mut l[..n], &mut r[..n]);
            if k >= total / 2 {
                for (i, &y) in l[..n].iter().enumerate() {
                    let x = tone(k + i);
                    in_sq += f64::from(x) * f64::from(x);
                    out_sq += f64::from(y) * f64::from(y);
                }
            }
            k += n;
        }
        (out_sq / in_sq.max(1e-30)).sqrt() as f32
    }

    /// Depth is a sum against a dry path at unity, so zero is not "almost dry".
    #[test]
    fn zero_depth_is_the_input_bit_for_bit() {
        let mut p = parked(800.0, 8);
        p.set_depth(0.0);
        p.set_feedback(0.5);
        let (mut l, mut r) = ([0.0f32; 256], [0.0f32; 256]);
        for k in 0..256 {
            l[k] = (k as f32 * 0.37).sin();
            r[k] = (k as f32 * 0.11).cos();
        }
        let (want_l, want_r) = (l, r);
        p.process_in_place(&mut l, &mut r);
        assert_eq!(l, want_l, "left moved");
        assert_eq!(r, want_r, "right moved");
    }

    /// The claim the whole module rests on, and the reason the stage count is even.
    ///
    /// Two stages and not four, and the difference is not cosmetic. Each stage is a quarter
    /// turn at the break, so `n` stages are `n/4` whole turns there: the break is a notch
    /// only when `n` leaves two, and at four or twelve it is a *peak* with the notches
    /// either side of it. A version of this generalised to more stages measures the
    /// opposite of what it says.
    #[test]
    fn two_stages_null_the_tone_the_sweep_is_parked_on() {
        const BREAK: f32 = 1_000.0;
        let at = |freq: f32| magnitude_at(&mut parked(BREAK, 2), freq, 64);
        let (below, at_break, above) = (at(250.0), at(BREAK), at(4_000.0));
        println!("parked at {BREAK} Hz: 250 Hz {below:.3}, break {at_break:.4}, 4 kHz {above:.3}");
        assert!(at_break < 0.02, "no null at the break: {at_break}");
        assert!(
            below > 1.5 && above > 1.5,
            "off-notch bands dipped: {below}, {above}"
        );
    }

    /// Rounding up would hand back a notch nobody asked for; rounding to nearest would do
    /// it half the time.
    #[test]
    fn an_odd_stage_count_rounds_down_rather_than_up() {
        let mut p = Phaser::new(SR);
        for (asked, want) in [(0, 2), (1, 2), (2, 2), (5, 4), (12, 12), (13, 12), (99, 12)] {
            p.set_stages(asked);
            assert_eq!(p.stages(), want, "asked for {asked}");
        }
    }

    /// `|H| = 1` makes any feedback below unity stable, so what is left to check is the
    /// level the top of the range costs: the resonant peak is `1 / (1 - g)` where the
    /// cascade comes back in phase, and nothing should exceed it.
    #[test]
    fn the_resonance_stays_bounded_at_the_top_of_the_feedback_range() {
        /// Whole divisors of the sample rate, spanning where twelve stages put their peaks.
        const SCAN: [f32; 20] = [
            100.0, 125.0, 150.0, 200.0, 250.0, 300.0, 400.0, 500.0, 600.0, 750.0, 800.0, 1_000.0,
            1_200.0, 1_500.0, 2_000.0, 2_400.0, 3_000.0, 4_000.0, 6_000.0, 8_000.0,
        ];
        let mut p = parked(1_000.0, MAX_STAGES);
        p.set_feedback(1.0);
        let bound = 1.0 / (1.0 - p.feedback());

        let mut worst = (0.0f32, 0.0f32);
        for freq in SCAN {
            let mut at = parked(1_000.0, MAX_STAGES);
            at.set_feedback(1.0);
            let gain = magnitude_at(&mut at, freq, 64);
            if gain > worst.1 {
                worst = (freq, gain);
            }
        }

        let (mut l, mut r) = (vec![0.0f32; 1 << 15], vec![0.0f32; 1 << 15]);
        l[0] = 1.0;
        r[0] = 1.0;
        p.process_in_place(&mut l, &mut r);
        let tail = l[l.len() - 1_000..]
            .iter()
            .fold(0.0f32, |m, y| m.max(y.abs()));

        println!(
            "feedback {:.3}: loudest {:.3} at {} Hz, bound {bound:.3}, tail {tail:.2e}",
            p.feedback(),
            worst.1,
            worst.0
        );
        assert!(
            worst.1 <= bound,
            "{} Hz reached {} against {bound}",
            worst.0,
            worst.1
        );
        assert!(
            worst.1 > 2.0,
            "the scan never found a peak at all: {}",
            worst.1
        );
        assert!(tail < 1e-4, "still ringing after 32k samples: {tail}");
    }

    /// Segmenting means the host's block size is not part of the sound.
    ///
    /// Bit-exact and not merely close: a long call is cut into the same segments a run of
    /// short calls would be, reads the LFO at the same places, and arrives at the same
    /// coefficients. Interpolating across the host's block instead reads the LFO twice
    /// however long the block is, and this is the test that catches it.
    #[test]
    fn the_block_size_the_host_chooses_cannot_be_heard() {
        let voice = |block: usize| {
            let mut p = Phaser::new(SR);
            p.set_rate(4.0);
            p.set_sweep(600.0, 6.0);
            p.set_stages(8);
            p.set_depth(1.0);
            p.set_feedback(0.7);
            p.set_stereo_phase(0.25);
            let total = 1 << 14;
            let (mut l, mut r) = (vec![0.0f32; total], vec![0.0f32; total]);
            for k in 0..total {
                l[k] = (TAU * (k % 48) as f32 / 48.0).sin();
                r[k] = (TAU * (k % 64) as f32 / 64.0).sin();
            }
            for start in (0..total).step_by(block) {
                let end = (start + block).min(total);
                let (a, b) = (&mut l[start..end], &mut r[start..end]);
                p.process_in_place(a, b);
            }
            (l, r)
        };
        let whole = voice(1 << 14);
        for block in [SWEEP_SEGMENT, 128, 512, 1024] {
            assert_eq!(
                voice(block),
                whole,
                "block of {block} differs from one long call"
            );
        }
    }

    #[test]
    fn the_sides_part_company_at_half_a_turn() {
        let mut p = Phaser::new(SR);
        p.set_rate(2.0);
        p.set_sweep(600.0, 5.0);
        p.set_stages(4);
        p.set_depth(1.0);
        p.set_stereo_phase(0.5);
        let (mut l, mut r) = (vec![0.0f32; 24_000], vec![0.0f32; 24_000]);
        for k in 0..l.len() {
            l[k] = (TAU * (k % 48) as f32 / 48.0).sin();
            r[k] = l[k];
        }
        p.process_in_place(&mut l, &mut r);
        let diff: f64 = l
            .iter()
            .zip(&r)
            .map(|(a, b)| f64::from(a - b) * f64::from(a - b))
            .sum();
        let common: f64 = l.iter().map(|a| f64::from(*a) * f64::from(*a)).sum();
        let ratio = (diff / common).sqrt();
        println!("side difference against side level: {ratio:.3}");
        assert!(ratio > 0.3, "the two sides barely differ: {ratio}");
    }

    /// The span is in octaves end to end, half of it either side of the centre.
    ///
    /// Written as a doubling rather than as a figure, so the test says what the mapping
    /// means rather than restating its arithmetic: four octaves of span is two up and two
    /// down, which is sixteen times the frequency across the sweep.
    #[test]
    fn a_span_in_octaves_is_half_of_it_either_side_of_the_centre() {
        const CENTRE: f32 = 500.0;
        for span in [0.0, 1.0, 4.0, 8.0] {
            let low = swept_break_hz(CENTRE, span, -1.0);
            let high = swept_break_hz(CENTRE, span, 1.0);
            let want = (span * 0.5).exp2();
            assert!(
                (high / CENTRE - want).abs() < 1e-3,
                "span {span}: the top reached {high} Hz, not {} Hz",
                CENTRE * want
            );
            assert!(
                (CENTRE / low - want).abs() < 1e-3,
                "span {span}: the bottom reached {low} Hz, not {} Hz",
                CENTRE / want
            );
        }
        assert_eq!(
            swept_break_hz(CENTRE, 0.0, 1.0),
            CENTRE,
            "no span still moved the break"
        );
    }

    /// A sweep with more room than the component has flattens against the bound.
    ///
    /// The clamp belongs to the cascade and not to the controls, so the panel is free to
    /// offer a span the centre cannot carry; what that costs is sweep that stops moving at
    /// the end, which is audible as a pause and is the honest outcome rather than a
    /// silently narrowed span.
    #[test]
    fn a_sweep_wider_than_the_cascade_allows_stops_at_the_bound() {
        let low = swept_break_hz(MIN_BREAK_HZ * 1.5, 8.0, -1.0);
        assert_eq!(low, MIN_BREAK_HZ, "the floor did not hold");

        let high = swept_break_hz(MAX_BREAK_HZ * 0.75, 8.0, 1.0);
        assert_eq!(high, MAX_BREAK_HZ, "the ceiling did not hold");
    }
}
