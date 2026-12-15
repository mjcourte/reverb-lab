//! Low-frequency oscillator for delay modulation.
//!
//! One oscillator serves both channels: the second reads the same phase accumulator at
//! an offset, so the stereo relationship cannot drift the way two independent
//! oscillators would.
//!
//! At the neutral settings — shape at the sine landmark, no skew, no bias, no jitter —
//! the output starts at zero and rises, so enabling modulation never steps the delay.
//! Bias and jitter are the two controls that deliberately break that, because moving the
//! baseline is the whole of what they do.
//!
//! **Shape is an axis, not a table.** Triangle, sine and square are three landmarks on one
//! control, reached by crossfade, and the crossfade is exact at each end. All three share
//! their zero crossings and all three peak at one, so moving along the axis changes the
//! path between those points and nothing else — no setting steps the delay, and none of
//! them loses sweep depth to the blend. ADR-0029's preferred shape for a control: a knob
//! along an axis with the named shapes as places to stand on it.
//!
//! **The square end is `tanh`-shaped, which is what makes it usable.** A true square steps
//! the delay time, and a step in a delay line is a click rather than a modulation. Running
//! the sine through [`SQUARE_EDGE`] of `tanh` gain gives a shape that is flat at both
//! extremes and steep but finite between them, so the vibrato trill a square LFO is wanted
//! for arrives as a fast glide. The edge costs pitch: a sweep that crosses in a quarter of
//! the time deviates four times as far, which is a figure for `--bin lfo` and not for this
//! comment.
//!
//! **Skew is a warp of the phase, not a fourth shape.** The analogue choruses worth
//! copying are "asymmetric sine-ish" — a sine that rises and falls at different rates,
//! because the circuit charging the sweep is not the circuit discharging it — and that is
//! not an entry in a table of waveforms. One control over the shapes that exist reaches
//! them continuously, with the centre being exactly the shape there was. R78.

use core::f32::consts::TAU;

/// `tanh` gain at the square end of the shape axis.
///
/// Sets how square the square is, and with it how steep the edge gets: the slope at the
/// zero crossing is this multiple of a sine's, because `d/dx tanh(kx) = k` at zero and the
/// normalisation divides by `tanh(k)`, which is already within a thousandth of one here.
/// Four reads as a square and crosses in a quarter of the time; the pitch that costs is
/// measured rather than assumed.
pub const SQUARE_EDGE: f32 = 4.0;

/// Corner of the lowpass the jitter noise is heard through, in hertz.
///
/// Wow and flutter territory. White noise straight into a read position is broadband
/// modulation, which is a cloud of sidebands and reads as hiss rather than as a wobbling
/// transport; rolling it off here puts the movement where a mechanism would put it.
pub const JITTER_CORNER_HZ: f32 = 8.0;

/// Named positions on the shape axis.
///
/// Kept as a type because a preset and a host menu both want to say "sine" without
/// quoting a number, and because the callers that only ever wanted one of these should
/// not have to care that the control underneath is continuous. See [`LfoShape::position`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LfoShape {
    /// Smooth. The default for chorus and for tape-style wow.
    #[default]
    Sine,
    /// Linear sweep in time, which is how most classic flangers move.
    Triangle,
    /// Flat at both extremes: a vibrato trill rather than a sweep.
    Square,
}

impl LfoShape {
    /// Where this landmark sits on the shape axis.
    pub const fn position(self) -> f32 {
        match self {
            Self::Triangle => -1.0,
            Self::Sine => 0.0,
            Self::Square => 1.0,
        }
    }

    /// The nearest landmark to an axis position, for a menu that has to show something.
    pub fn nearest(position: f32) -> Self {
        if position < -0.5 {
            Self::Triangle
        } else if position > 0.5 {
            Self::Square
        } else {
            Self::Sine
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Lfo {
    /// Normalised phase in turns, `0.0..1.0`.
    phase: f32,
    /// Phase increment per sample, in turns.
    inc: f32,
    /// Position on the shape axis: `-1` triangle, `0` sine, `+1` square.
    shape: f32,
    /// How much of the cycle is spent rising, as a signed departure from half.
    skew: f32,
    /// Where the baseline sits, as a signed share of the excursion.
    bias: f32,
    /// What [`Self::bias`] has to be divided by to stay inside one. Precomputed because
    /// it is a maximisation over the cycle and does not belong in the sample loop.
    bias_norm: f32,
    /// How much of the output is noise rather than oscillator, `0.0..=1.0`.
    jitter: f32,
    /// Xorshift state. Seeded off zero because a zero state is a fixed point.
    noise_state: u32,
    /// Two cascaded one-poles, which is what makes the noise a wobble rather than hiss.
    noise_lp: [f32; 2],
    /// Smoothing coefficient for those, derived from [`JITTER_CORNER_HZ`].
    noise_coeff: f32,
}

impl Default for Lfo {
    fn default() -> Self {
        Self {
            phase: 0.0,
            inc: 0.0,
            shape: 0.0,
            skew: 0.0,
            bias: 0.0,
            bias_norm: 1.0,
            jitter: 0.0,
            noise_state: 0x2545_F491,
            noise_lp: [0.0; 2],
            noise_coeff: 0.0,
        }
    }
}

impl Lfo {
    pub fn new(rate_hz: f32, sample_rate: f32) -> Self {
        let mut lfo = Self::default();
        lfo.set_rate(rate_hz, sample_rate);
        lfo
    }

    pub fn set_rate(&mut self, rate_hz: f32, sample_rate: f32) {
        self.inc = (rate_hz.max(0.0) / sample_rate).min(0.5);
        // One-pole at a fixed corner: `exp(-2 pi fc / fs)`. Tied to the sample rate and
        // not to the block size, so a host changing its buffer length cannot change what
        // the jitter sounds like.
        let fs = sample_rate.max(1.0);
        self.noise_coeff = 1.0 - (-TAU * JITTER_CORNER_HZ / fs).exp();
    }

    /// How asymmetric the sweep is, `-1.0` to `1.0`.
    ///
    /// Positive rises quickly and falls slowly; negative does the reverse. Zero is the
    /// shape as it was, to the last bit of the arithmetic.
    pub fn set_skew(&mut self, skew: f32) {
        self.skew = skew.clamp(-1.0, 1.0);
    }

    pub fn skew(&self) -> f32 {
        self.skew
    }

    /// Move along the shape axis: `-1` triangle, `0` sine, `+1` square.
    pub fn set_shape_axis(&mut self, position: f32) {
        self.shape = position.clamp(-1.0, 1.0);
    }

    pub fn shape_axis(&self) -> f32 {
        self.shape
    }

    /// Stand on a named landmark. Exactly [`Self::set_shape_axis`] at its position.
    pub fn set_shape(&mut self, shape: LfoShape) {
        self.set_shape_axis(shape.position());
    }

    /// Shift the baseline off centre, `-1.0` to `1.0`, without leaving the excursion.
    ///
    /// The sweep is normally symmetric about the delay time it is set to. Bias moves the
    /// part of the cycle the sweep spends most of its time in towards one end, which is
    /// what gives an asymmetric chorus its character, and it does so **without widening the
    /// excursion**: whatever the bias, the output still fits inside `-1..=1`, so a depth
    /// chosen to keep the read pointer off the floor keeps it off the floor.
    ///
    /// The shift is `m + b(1 - m^2)`, which pins both peaks — at `m = +-1` the correction
    /// vanishes — and is a polynomial, so it cannot put a corner in the sweep the way a
    /// clamped sum would. Past a half the shift does overshoot one, so the result is
    /// divided by the cycle's own maximum; see [`bias_norm`].
    pub fn set_bias(&mut self, bias: f32) {
        self.bias = bias.clamp(-1.0, 1.0);
        self.bias_norm = bias_norm(self.bias);
    }

    pub fn bias(&self) -> f32 {
        self.bias
    }

    /// Mix filtered noise into the output, `0.0..=1.0`.
    ///
    /// A blend and not a sum, so the bound holds: both the oscillator and the noise are
    /// inside `-1..=1`, so any mixture of them is too. At zero the oscillator is untouched
    /// bit for bit; at one there is no oscillator left and the delay wanders.
    ///
    /// One noise source feeds both channels, as one phase accumulator does. A transport
    /// slipping moves everything it carries, so the wobble is common to the two sides
    /// rather than decorrelating them.
    pub fn set_jitter(&mut self, jitter: f32) {
        self.jitter = jitter.clamp(0.0, 1.0);
    }

    pub fn jitter(&self) -> f32 {
        self.jitter
    }

    pub fn reset(&mut self) {
        self.phase = 0.0;
        self.noise_lp = [0.0; 2];
        self.noise_state = 0x2545_F491;
    }

    /// The phase a skewed oscillator is really at.
    ///
    /// A smooth distortion of the phase rather than a piecewise one: `p` becomes
    /// `p + k sin(2 pi p) / 2 pi`, which is analytic everywhere, so no setting can put a
    /// corner in the sweep — and a corner is a click in the delay. The obvious
    /// alternative, two linear rates meeting at a breakpoint, has to put that breakpoint
    /// either at the peak (where it moves the zero crossings, so changing skew steps the
    /// delay time) or at a zero crossing (where the slope is largest and the corner is
    /// worst).
    ///
    /// This one holds both ends still: phase 0 and phase 1/2 are fixed points whatever
    /// the skew, because `sin` vanishes at both. So the sweep still starts at zero and
    /// rises, and only the peak between them moves. `k` stays below 1 so the warped
    /// phase never runs backwards.
    #[inline(always)]
    fn warp(&self, p: f32) -> f32 {
        if self.skew == 0.0 {
            return p;
        }
        let k = 0.9 * self.skew;
        (p + k * (TAU * p).sin() / TAU).rem_euclid(1.0)
    }

    /// The shape axis evaluated at a warped phase, before bias and jitter.
    #[inline(always)]
    fn waveform(&self, p: f32) -> f32 {
        let sine = (p * TAU).sin();
        if self.shape == 0.0 {
            return sine;
        }
        if self.shape < 0.0 {
            // Rises 0 -> 1 -> 0 -> -1 -> 0 across the cycle.
            let triangle = if p < 0.25 {
                4.0 * p
            } else if p < 0.75 {
                2.0 - 4.0 * p
            } else {
                4.0 * p - 4.0
            };
            let t = -self.shape;
            sine + (triangle - sine) * t
        } else {
            let square = (SQUARE_EDGE * sine).tanh() / SQUARE_EDGE.tanh();
            sine + (square - sine) * self.shape
        }
    }

    /// Bipolar output in `-1.0..=1.0` at the current phase plus `offset_turns`.
    #[inline(always)]
    pub fn value_offset(&self, offset_turns: f32) -> f32 {
        let p = self.warp((self.phase + offset_turns).rem_euclid(1.0));
        let mut v = self.waveform(p);
        if self.jitter > 0.0 {
            v += (self.noise_lp[1] - v) * self.jitter;
        }
        if self.bias != 0.0 {
            v = (v + self.bias * (1.0 - v * v)) / self.bias_norm;
        }
        v
    }

    /// Bipolar output at the current phase.
    #[inline(always)]
    pub fn value(&self) -> f32 {
        self.value_offset(0.0)
    }

    /// Advance by `samples`.
    ///
    /// The noise is stepped once per sample even though it is only read at the block
    /// edges, because a source whose state depended on how often it was asked would sound
    /// different at every buffer length.
    #[inline]
    pub fn advance(&mut self, samples: usize) {
        self.phase = (self.phase + self.inc * samples as f32).fract();
        if self.jitter > 0.0 {
            for _ in 0..samples {
                // Xorshift32, then mapped to -1..1. Deterministic, allocation free, and
                // nothing to do with audio quality: what is wanted is an uncorrelated
                // sequence, not a good one.
                let mut x = self.noise_state;
                x ^= x << 13;
                x ^= x >> 17;
                x ^= x << 5;
                self.noise_state = x;
                let white = (x >> 8) as f32 * (2.0 / 16_777_216.0) - 1.0;
                // Two one-poles, each with a DC gain of exactly one, so a source bounded
                // by one stays bounded by one and the blend in `value_offset` cannot
                // widen the excursion. Normalising for the energy the rolloff costs would
                // break that bound, so the amount is calibrated against what it does
                // rather than against its variance.
                self.noise_lp[0] += (white - self.noise_lp[0]) * self.noise_coeff;
                self.noise_lp[1] += (self.noise_lp[0] - self.noise_lp[1]) * self.noise_coeff;
            }
        }
    }
}

/// What a biased cycle has to be divided by to stay inside one.
///
/// `m + b(1 - m^2)` has its stationary point at `m = 1/2b`, which only enters the cycle's
/// own range once `|b|` passes a half; below that the largest the expression gets is one,
/// at the peak it pins. Above it the maximum is `1/4b + b`, and the two agree at a half,
/// so the divisor is continuous and a bias sweep has no step in it.
///
/// A free function so the maximisation can be checked against a search over the cycle
/// without building an oscillator.
pub fn bias_norm(bias: f32) -> f32 {
    let b = bias.abs();
    if b <= 0.5 {
        1.0
    } else {
        1.0 / (4.0 * b) + b
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LANDMARKS: [LfoShape; 3] = [LfoShape::Sine, LfoShape::Triangle, LfoShape::Square];

    /// The centre of the control is the oscillator there was, or every patch moves.
    #[test]
    fn no_skew_is_the_shape_it_always_was() {
        for shape in LANDMARKS {
            let mut plain = Lfo::new(1.0, 48_000.0);
            plain.set_shape(shape);
            let mut skewed = plain;
            skewed.set_skew(0.0);
            for k in 0..256 {
                let p = k as f32 / 256.0;
                assert_eq!(
                    plain.value_offset(p),
                    skewed.value_offset(p),
                    "{shape:?} moved at phase {p}"
                );
            }
        }
    }

    /// What skew is for: the sweep takes longer one way than the other. Measured as
    /// where the peak falls between the two zero crossings, which is the only thing
    /// "asymmetric" can mean for a shape that still goes up once and down once.
    #[test]
    fn skew_moves_the_peak_and_leaves_the_crossings_alone() {
        let peak_at = |skew: f32| {
            let mut lfo = Lfo::new(1.0, 48_000.0);
            lfo.set_skew(skew);
            let steps = 8192;
            let mut best = (0.0f32, f32::MIN);
            for k in 0..steps {
                let p = k as f32 / steps as f32;
                let v = lfo.value_offset(p);
                if v > best.1 {
                    best = (p, v);
                }
            }
            best
        };
        let (centre, height) = peak_at(0.0);
        assert!(
            (centre - 0.25).abs() < 0.01,
            "the plain peak is at {centre}"
        );
        assert!((height - 1.0).abs() < 1e-3);

        // A warp of time, not of level: the peak moves and keeps its height.
        let (early, tall) = peak_at(1.0);
        assert!(
            early < 0.15,
            "a fast rise should put the peak early, not at {early}"
        );
        assert!((tall - 1.0).abs() < 1e-3, "the peak lost height: {tall}");
        let (late, tall) = peak_at(-1.0);
        assert!(
            late > 0.35,
            "a slow rise should put the peak late, not at {late}"
        );
        assert!((tall - 1.0).abs() < 1e-3, "the peak lost height: {tall}");

        // The ends are fixed, which is what lets skew be turned while a note is playing:
        // the oscillator still starts at zero and still crosses back at the half.
        for skew in [-1.0f32, -0.4, 0.4, 1.0] {
            let mut lfo = Lfo::new(1.0, 48_000.0);
            lfo.set_skew(skew);
            assert!(lfo.value_offset(0.0).abs() < 1e-6, "skew {skew} steps at 0");
            assert!(
                lfo.value_offset(0.5).abs() < 1e-5,
                "skew {skew} steps at 1/2"
            );
        }
    }

    /// A corner in the sweep is a click in the delay. The warp breaks at the peak, where
    /// the slope is zero, so the worst skew must still be smooth there.
    #[test]
    fn the_skewed_sweep_has_no_corner_in_it() {
        let steps = 20_000;
        for skew in [-1.0f32, -0.5, 0.5, 1.0] {
            let mut lfo = Lfo::new(1.0, 48_000.0);
            lfo.set_skew(skew);
            let values: Vec<f32> = (0..steps)
                .map(|k| lfo.value_offset(k as f32 / steps as f32))
                .collect();
            // Second difference: a kink shows up here as a spike against its neighbours.
            let mut worst = 0.0f32;
            for w in values.windows(3) {
                worst = worst.max((w[0] - 2.0 * w[1] + w[2]).abs());
            }
            // A sine's own curvature at this step size, with room for the warp's two
            // different rates meeting. A corner would be orders of magnitude larger.
            assert!(
                worst < 1e-5,
                "skew {skew} puts a corner in the sweep: {worst:e}"
            );
        }
    }

    #[test]
    fn every_shape_starts_at_zero_and_stays_bounded() {
        for shape in LANDMARKS {
            let mut lfo = Lfo::new(1.0, 48_000.0);
            lfo.set_shape(shape);
            assert!(lfo.value().abs() < 1e-6, "{shape:?} does not start at zero");
            for _ in 0..48_000 * 3 {
                let v = lfo.value();
                assert!((-1.0..=1.0).contains(&v), "{shape:?} out of range: {v}");
                lfo.advance(1);
            }
        }
    }

    #[test]
    fn completes_one_cycle_per_period() {
        let fs = 48_000.0;
        let mut lfo = Lfo::new(2.0, fs);
        lfo.set_shape(LfoShape::Triangle);
        // A quarter period in should be at the positive peak.
        lfo.advance((fs / 2.0 / 4.0) as usize);
        assert!(
            (lfo.value() - 1.0).abs() < 1e-3,
            "quarter-cycle value {}",
            lfo.value()
        );
        // Three quarters in, the negative peak.
        lfo.advance((fs / 2.0 / 2.0) as usize);
        assert!(
            (lfo.value() + 1.0).abs() < 1e-3,
            "three-quarter value {}",
            lfo.value()
        );
    }

    #[test]
    fn phase_offset_gives_quadrature() {
        let mut lfo = Lfo::new(1.0, 48_000.0);
        lfo.advance(12_000); // quarter cycle at 1 Hz
        assert!((lfo.value_offset(0.0) - 1.0).abs() < 1e-3);
        // A quarter turn behind is back at zero crossing.
        assert!(lfo.value_offset(0.75).abs() < 1e-3);
    }

    /// The landmarks are places on the axis and not special cases beside it: standing on
    /// one must give what the named shape gave, or a preset that says "triangle" and a
    /// knob turned fully down are two different sounds.
    #[test]
    fn standing_on_a_landmark_is_exactly_the_shape_it_names() {
        for shape in LANDMARKS {
            let mut named = Lfo::new(1.0, 48_000.0);
            named.set_shape(shape);
            let mut axis = Lfo::new(1.0, 48_000.0);
            axis.set_shape_axis(shape.position());
            for k in 0..512 {
                let p = k as f32 / 512.0;
                assert_eq!(
                    named.value_offset(p),
                    axis.value_offset(p),
                    "{shape:?} at phase {p}"
                );
            }
            assert_eq!(LfoShape::nearest(shape.position()), shape);
        }
    }

    /// Nowhere on the axis may the sweep lose its depth or exceed it. A crossfade between
    /// shapes that did not share their peaks would do both — quieter in the middle of the
    /// control than at either end — and a depth knob that means a different number of
    /// milliseconds at each shape is not a depth knob.
    #[test]
    fn the_shape_axis_keeps_its_peak_and_its_crossings_everywhere() {
        for step in -20..=20 {
            let position = step as f32 / 20.0;
            let mut lfo = Lfo::new(1.0, 48_000.0);
            lfo.set_shape_axis(position);
            let mut peak = f32::MIN;
            let mut trough = f32::MAX;
            for k in 0..4096 {
                let v = lfo.value_offset(k as f32 / 4096.0);
                peak = peak.max(v);
                trough = trough.min(v);
            }
            assert!(
                (peak - 1.0).abs() < 1e-3,
                "axis {position} peaks at {peak}, not one"
            );
            assert!(
                (trough + 1.0).abs() < 1e-3,
                "axis {position} troughs at {trough}, not minus one"
            );
            assert!(
                lfo.value_offset(0.0).abs() < 1e-6,
                "axis {position} does not start at zero"
            );
            assert!(
                lfo.value_offset(0.5).abs() < 1e-5,
                "axis {position} does not cross at a half"
            );
        }
    }

    /// The square end is a fast glide and not a step, and the edge is the one this
    /// constant asks for rather than whatever the arithmetic happened to give.
    #[test]
    fn the_square_end_crosses_at_the_edge_it_is_named_for() {
        let slope = |position: f32| {
            let mut lfo = Lfo::new(1.0, 48_000.0);
            lfo.set_shape_axis(position);
            let h = 1e-5;
            (lfo.value_offset(h) - lfo.value_offset(-h)) / (2.0 * h)
        };
        let sine = slope(0.0);
        let square = slope(1.0);
        assert!(
            (square / sine - SQUARE_EDGE).abs() < 0.05,
            "the square edge is {:.3} sines, not {SQUARE_EDGE}",
            square / sine
        );
        // Finite, which is the whole reason it is `tanh` and not a comparison.
        assert!(square.is_finite() && square > 0.0);
    }

    /// Bias moves where the sweep sits and never how far it reaches. This is the property
    /// the delay depends on: a depth chosen so the read pointer clears the floor has to
    /// still clear it at every bias.
    #[test]
    fn bias_moves_the_baseline_without_widening_the_excursion() {
        for step in -10..=10 {
            let bias = step as f32 / 10.0;
            for shape in LANDMARKS {
                let mut lfo = Lfo::new(1.0, 48_000.0);
                lfo.set_shape(shape);
                lfo.set_bias(bias);
                for k in 0..4096 {
                    let v = lfo.value_offset(k as f32 / 4096.0);
                    assert!(
                        (-1.0 - 1e-5..=1.0 + 1e-5).contains(&v),
                        "{shape:?} at bias {bias} reaches {v}"
                    );
                }
            }
        }

        // And it does move it: the baseline is where the unbiased shape read zero.
        let mut lfo = Lfo::new(1.0, 48_000.0);
        lfo.set_bias(0.8);
        assert!(
            lfo.value_offset(0.0) > 0.5,
            "a positive bias should lift the baseline, not leave it at {}",
            lfo.value_offset(0.0)
        );
        lfo.set_bias(-0.8);
        assert!(lfo.value_offset(0.0) < -0.5);
    }

    /// Zero bias is the oscillator untouched, so a patch that says nothing about bias
    /// sounds as it did.
    #[test]
    fn zero_bias_and_zero_jitter_are_the_oscillator_untouched() {
        for shape in LANDMARKS {
            let mut plain = Lfo::new(1.0, 48_000.0);
            plain.set_shape(shape);
            let mut set = plain;
            set.set_bias(0.0);
            set.set_jitter(0.0);
            for k in 0..256 {
                let p = k as f32 / 256.0;
                assert_eq!(plain.value_offset(p), set.value_offset(p), "{shape:?}");
            }
        }
    }

    /// The divisor is derived rather than fitted, so it is checked against a search over
    /// the cycle it is supposed to bound.
    #[test]
    fn the_bias_divisor_is_the_cycles_own_maximum() {
        for step in 0..=40 {
            let bias = step as f32 / 40.0;
            let mut worst = 0.0f32;
            for k in 0..=8192 {
                let m = -1.0 + 2.0 * k as f32 / 8192.0;
                worst = worst.max((m + bias * (1.0 - m * m)).abs());
            }
            let claimed = bias_norm(bias);
            assert!(
                (claimed - worst).abs() < 1e-3,
                "bias {bias}: claimed {claimed}, searched {worst}"
            );
        }
        // Continuous where the two branches meet, or a bias sweep steps the delay.
        assert!((bias_norm(0.5 - 1e-4) - bias_norm(0.5 + 1e-4)).abs() < 1e-3);
    }

    /// Jitter stays inside the excursion too, for the same reason the delay needs.
    #[test]
    fn jitter_wanders_and_stays_inside_the_excursion() {
        let mut lfo = Lfo::new(0.5, 48_000.0);
        lfo.set_jitter(1.0);
        let mut moved = 0.0f32;
        for _ in 0..48_000 * 4 {
            let v = lfo.value();
            assert!((-1.0..=1.0).contains(&v), "jitter reached {v}");
            moved = moved.max(v.abs());
            lfo.advance(1);
        }
        assert!(
            moved > 0.01,
            "a full jitter should wander, but reached {moved}"
        );
    }

    /// A source whose state depended on how often it was asked would sound different at
    /// every buffer length, which is a bug a host finds and a test rarely does.
    ///
    /// Held at a standstill, because the phase accumulator is not the claim: adding an
    /// increment five hundred times and multiplying it once differ in the last bit, and
    /// they differed in the last bit before there was any noise to blame. Rate zero leaves
    /// the noise as the only thing moving.
    #[test]
    fn the_jitter_does_not_depend_on_the_block_size() {
        let mut one = Lfo::new(0.0, 48_000.0);
        one.set_jitter(1.0);
        let mut many = one;
        for _ in 0..512 {
            one.advance(1);
        }
        many.advance(512);
        assert_eq!(
            one.value(),
            many.value(),
            "512 blocks of one against one of 512"
        );
        assert!(one.value() != 0.0, "the noise did not move at all");
    }
}
