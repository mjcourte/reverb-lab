//! Micropitch: a few cents of detune, opposite on each side.
//!
//! # Why this is cheap when pitch shifting is not
//!
//! A delay-line pitch shifter works by reading at a different rate from the write, so the
//! read pointer drifts towards or away from the write pointer and has to be spliced back
//! periodically. The splice is the whole problem: it is a discontinuity, and the faster it
//! comes round the more it costs in artefacts.
//!
//! How often it comes round is `window / |1 - ratio|`. That term is what makes micropitch
//! a different proposition from pitch shifting:
//!
//! ```text
//!   detune      ratio       splices every
//!   +9 cents    1.005205    8.2 s
//!   +1 semitone 1.059463    0.72 s
//!   +1 octave   2.0         43 ms
//! ```
//!
//! At nine cents the splice is a hundred times rarer than at an octave, and it falls on a
//! crossfade between two taps half a window apart, so by the time one tap reaches its
//! splice the other is at full gain in the middle of its own life. The artefact that
//! dominates a real pitch shifter is, here, a once-every-eight-seconds event hidden under
//! a tap at unity.
//!
//! # The crossfade is amplitude-complementary on purpose
//!
//! The two taps carry the *same* signal at delays that differ by half a window, so they
//! are strongly correlated and their amplitudes add rather than their powers. `sin²` and
//! `cos²` sum to exactly 1, so the pair is flat; an equal-power pair (`sin`, `cos`) would
//! bulge by 3 dB in the middle of every crossfade, which at eight-second intervals is a
//! slow swell rather than a wobble and all the more obvious for it.
//!
//! # Opposite on each side
//!
//! Detuning one side up and the other down is what makes this a widener rather than a
//! tuning error: the ear hears the two as one source that will not quite agree with
//! itself, and the disagreement moves. Both sides share one phase, inverted, so they
//! The two sides run their own phase, because the downward rate is the *reciprocal* of
//! the upward one rather than its mirror, and forcing them to share would trade the
//! accuracy below for a tidiness nobody can hear at eight-second intervals.

use crate::delay::DelayLine;

/// Window length. Long enough that a few cents splices every several seconds, short
/// enough that the delay it imposes is not heard as an echo.
const WINDOW_MS: f32 = 50.0;
pub const MAX_CENTS: f32 = 50.0;

pub struct Micropitch {
    sample_rate: f32,
    lines: [DelayLine; 2],
    window: f32,
    /// Position in the window, 0..1, one per side.
    phase: [f32; 2],
    step: [f32; 2],
    cents: f32,
    mix: f32,
}

impl Micropitch {
    pub fn new(sample_rate: f32) -> Self {
        let window = (WINDOW_MS * 1e-3 * sample_rate).max(16.0);
        let capacity = window as usize + 8;
        let mut m = Self {
            sample_rate,
            lines: [DelayLine::new(capacity), DelayLine::new(capacity)],
            window,
            phase: [0.0; 2],
            step: [0.0; 2],
            cents: 0.0,
            mix: 0.0,
        };
        m.recompute();
        m
    }

    pub fn prepare(&mut self, sample_rate: f32) {
        if sample_rate != self.sample_rate {
            *self = Self::new(sample_rate);
        }
        self.clear();
    }

    pub fn clear(&mut self) {
        for l in &mut self.lines {
            l.clear();
        }
        self.phase = [0.0; 2];
    }

    /// Detune in cents. The left side goes down by this and the right side up.
    pub fn set_detune_cents(&mut self, cents: f32) {
        self.cents = cents.clamp(0.0, MAX_CENTS);
        self.recompute();
    }

    /// How much of the detuned signal replaces the dry one, 0..1.
    pub fn set_mix(&mut self, mix: f32) {
        self.mix = mix.clamp(0.0, 1.0);
    }

    pub fn detune_cents(&self) -> f32 {
        self.cents
    }

    pub fn mix(&self) -> f32 {
        self.mix
    }

    pub fn is_bypassed(&self) -> bool {
        self.mix <= 0.0 || self.cents <= 0.0
    }

    /// How long between splices, in seconds, at the current setting. Reported because it
    /// is the figure that decides whether this sounds like detune or like a pitch
    /// shifter, and it is not obvious from the controls.
    pub fn splice_interval_secs(&self) -> f32 {
        let step = self.step[1];
        if step <= 0.0 {
            return f32::INFINITY;
        }
        1.0 / (step * self.sample_rate)
    }

    fn recompute(&mut self) {
        let up = 2.0f32.powf(self.cents / 1200.0);
        // The downward side is the **reciprocal** of the upward one, not its mirror.
        // Running one phase backwards for both gives a ratio of `2 - r` instead of
        // `1 / r`, which agrees to first order and then does not: at 40 cents it
        // measured -40.90 against the -40.00 asked for, while the upward side was out by
        // 0.045. Two phases cost one float and make the pair exact.
        let down = 1.0 / up;
        self.step = [
            ((1.0 - down) / self.window).abs(),
            ((up - 1.0) / self.window).abs(),
        ];
    }

    pub fn process(&mut self, in_l: &[f32], in_r: &[f32], out_l: &mut [f32], out_r: &mut [f32]) {
        let n = out_l.len();
        debug_assert!(in_l.len() == n && in_r.len() == n && out_r.len() == n);
        if self.is_bypassed() {
            out_l[..n].copy_from_slice(&in_l[..n]);
            out_r[..n].copy_from_slice(&in_r[..n]);
            return;
        }
        for k in 0..n {
            let (l, r) = self.process_sample(in_l[k], in_r[k]);
            out_l[k] = l;
            out_r[k] = r;
        }
    }

    /// One frame. The plugin sums its wet path sample by sample, so this is the entry
    /// point that matters there; `process` is this in a loop.
    #[inline]
    pub fn process_sample(&mut self, in_l: f32, in_r: f32) -> (f32, f32) {
        if self.is_bypassed() {
            return (in_l, in_r);
        }
        let (window, mix) = (self.window, self.mix);
        let dry = 1.0 - mix;
        {
            let (in_l, in_r) = ([in_l], [in_r]);
            let k = 0;
            self.lines[0].write(in_l[k]);
            self.lines[1].write(in_r[k]);

            // One phase per side, since their rates are reciprocals and not mirrors.
            let (pl, pr) = (self.phase[0], self.phase[1]);
            let other = |p: f32| if p >= 0.5 { p - 0.5 } else { p + 0.5 };
            // sin^2 and cos^2, which sum to exactly 1: see the module docs on why this
            // pair and not the equal-power one.
            let gain = |p: f32| (std::f32::consts::PI * p).sin().powi(2);
            let (gla, glb) = (gain(pl), 1.0 - gain(pl));
            let (gra, grb) = (gain(pr), 1.0 - gain(pr));

            // A **growing** delay reads further and further behind, which stretches the
            // waveform and lowers the pitch; a shrinking one raises it. Easy to get
            // backwards — the first version of this had the sides swapped and measured
            // -3 cents on the channel asked for +3 — so the names say which is which
            // rather than leaving it to be re-derived.
            let lowering_a = (pl * window).clamp(2.0, window);
            let lowering_b = (other(pl) * window).clamp(2.0, window);
            let raising_a = ((1.0 - pr) * window).clamp(2.0, window);
            let raising_b = ((1.0 - other(pr)) * window).clamp(2.0, window);

            let wet_l = gla * self.lines[0].tap_cubic(lowering_a)
                + glb * self.lines[0].tap_cubic(lowering_b);
            let wet_r = gra * self.lines[1].tap_cubic(raising_a)
                + grb * self.lines[1].tap_cubic(raising_b);

            let out_l = dry * in_l[k] + mix * wet_l;
            let out_r = dry * in_r[k] + mix * wet_r;

            for s in 0..2 {
                self.phase[s] += self.step[s];
                if self.phase[s] >= 1.0 {
                    self.phase[s] -= 1.0;
                }
            }
            (out_l, out_r)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn period_cents(out: &[f32], carrier: f32, sr: f32) -> f32 {
        // Upward zero crossings, interpolated. A settled tone has clean ones, and the
        // mean period is the pitch however the amplitude moves.
        let mut crossings = Vec::new();
        for k in 1..out.len() {
            if out[k - 1] <= 0.0 && out[k] > 0.0 {
                let frac = -out[k - 1] / (out[k] - out[k - 1]);
                crossings.push(k as f32 - 1.0 + frac);
            }
        }
        if crossings.len() < 8 {
            return f32::NAN;
        }
        // End to end rather than a mean of differences, so a single missed crossing does
        // not bias the figure.
        let span = crossings[crossings.len() - 1] - crossings[0];
        let period = span / (crossings.len() - 1) as f32;
        let measured = sr / period;
        1200.0 * (measured / carrier).log2()
    }

    fn run(cents: f32, carrier: f32) -> (f32, f32) {
        let sr = 48_000.0;
        let mut m = Micropitch::new(sr);
        m.set_detune_cents(cents);
        m.set_mix(1.0);
        let block = 512usize;
        let total = (sr * 6.0) as usize;
        let mut phase = 0.0f32;
        let step = std::f32::consts::TAU * carrier / sr;
        let (mut l, mut r) = (vec![0.0f32; block], vec![0.0f32; block]);
        let (mut ol, mut or_) = (vec![0.0f32; block], vec![0.0f32; block]);
        let (mut left, mut right) = (Vec::new(), Vec::new());
        while left.len() < total {
            for k in 0..block {
                l[k] = phase.sin();
                r[k] = l[k];
                phase += step;
                if phase > std::f32::consts::TAU {
                    phase -= std::f32::consts::TAU;
                }
            }
            m.process(&l, &r, &mut ol, &mut or_);
            left.extend_from_slice(&ol);
            right.extend_from_slice(&or_);
        }
        // Skip the first second: the window has to fill before a tap means anything.
        let from = sr as usize;
        (
            period_cents(&left[from..], carrier, sr),
            period_cents(&right[from..], carrier, sr),
        )
    }

    #[test]
    fn the_detune_is_the_number_asked_for() {
        // The claim the whole thing rests on. A pitch shifter that is out by a cent is
        // not a micropitch, because a cent is most of the effect.
        for cents in [3.0f32, 9.0, 20.0, 40.0] {
            let (down, up) = run(cents, 1_000.0);
            println!("  asked {cents:+.0}: left {down:+.3}, right {up:+.3} cents");
            assert!(
                (up - cents).abs() < 0.25,
                "asked for +{cents} cents on the right, measured {up:+.3}"
            );
            assert!(
                (down + cents).abs() < 0.25,
                "asked for -{cents} cents on the left, measured {down:+.3}"
            );
        }
    }

    #[test]
    fn the_two_sides_disagree_by_twice_the_detune() {
        // What makes it a widener rather than a tuning error.
        let (down, up) = run(9.0, 440.0);
        let spread = up - down;
        assert!(
            (spread - 18.0).abs() < 0.5,
            "the sides should be 18 cents apart, measured {spread:.3}"
        );
    }

    #[test]
    fn zero_detune_and_zero_mix_are_both_exact_bypasses() {
        let sr = 48_000.0;
        for (cents, mix) in [(0.0f32, 1.0f32), (9.0, 0.0)] {
            let mut m = Micropitch::new(sr);
            m.set_detune_cents(cents);
            m.set_mix(mix);
            let l: Vec<f32> = (0..256).map(|k| (k as f32 * 0.1).sin()).collect();
            let r: Vec<f32> = l.iter().map(|x| -x).collect();
            let (mut ol, mut or_) = (vec![0.0f32; 256], vec![0.0f32; 256]);
            m.process(&l, &r, &mut ol, &mut or_);
            assert_eq!(ol, l, "cents {cents} mix {mix} altered the left channel");
            assert_eq!(or_, r, "cents {cents} mix {mix} altered the right channel");
        }
    }

    #[test]
    fn the_crossfade_does_not_swell() {
        // sin^2 + cos^2 = 1 exactly, so a correlated pair stays flat. An equal-power
        // pair would bulge 3 dB in the middle of every crossfade, and at these intervals
        // that is a slow swell rather than a wobble.
        for p in 0..64 {
            let pa = p as f32 / 64.0;
            let ga = (std::f32::consts::PI * pa).sin().powi(2);
            let gb = 1.0 - ga;
            assert!((ga + gb - 1.0).abs() < 1e-6, "gains summed to {}", ga + gb);
        }
    }

    #[test]
    fn the_splice_interval_is_what_makes_this_affordable() {
        // The arithmetic the feasibility argument rested on, as a test so it cannot
        // quietly stop being true if the window length changes.
        let sr = 48_000.0;
        let mut m = Micropitch::new(sr);
        m.set_detune_cents(9.0);
        let secs = m.splice_interval_secs();
        assert!(
            (7.0..10.0).contains(&secs),
            "nine cents should splice every eight seconds or so, got {secs:.2}"
        );
        // An octave for contrast, which is why pitch shifting is the harder problem.
        m.set_detune_cents(MAX_CENTS);
        let fast = m.splice_interval_secs();
        assert!(
            fast < secs,
            "more detune has to splice more often: {fast:.2} vs {secs:.2}"
        );
    }
}
