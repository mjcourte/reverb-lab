//! Tape: a nonlinearity with memory, which is the one thing a waveshaper cannot be.
//!
//! # Why this is not Jiles-Atherton
//!
//! The honest magnetic model is Jiles-Atherton: an anhysteretic Langevin curve plus a
//! differential equation for the irreversible part, solved per sample. It is the model
//! every tape paper cites and it is the one this started out aiming at. It needs a
//! Newton or fourth-order Runge-Kutta step per sample to stay stable at audio rates,
//! and this block runs inside a per-sample feedback loop, twice per frame, under a
//! contract that forbids an unbounded iteration count in `process` (`README.md`).
//!
//! The model here is the other standard one. A **Prandtl-Ishlinskii** operator is a
//! weighted sum of elementary hysterons — backlash, or *play* — and it is what control
//! engineering uses when a Preisach or Jiles-Atherton model is too expensive to invert
//! in the loop. A play operator is two compares: the output is dragged along by the
//! input and stands still inside a band of width `r`. Superposing a few of them with
//! different widths gives genuine nested minor loops, which is the property being
//! bought, for a fixed and countable cost.
//!
//! # Why the width follows the signal
//!
//! A fixed band is a gate: a signal smaller than `r` never moves the output at all, and
//! a reverb tail that walks into one simply stops, which is the quantiser's deadband
//! again and worse. Real media do not do that, because they are AC-biased precisely so
//! that the origin is not a coercive threshold.
//!
//! The band here is a fraction of the signal's own recent excursion, so the loops are
//! self-similar: halve the input and the loop halves with it rather than swallowing it.
//! That is also what a Preisach medium does under nested minor loops, so the shortcut and
//! the physics agree on this point even though they disagree on the mechanism.

use crate::primitives::envelope::Envelope;

/// Elementary hysterons in the superposition.
///
/// Three, because that is where the loop stops changing shape: two gives a visible
/// corner where the wider operator breaks away, and four measures the same loop area as
/// three to within the figure the `character` bin prints. `README.md`.
const PLAY: usize = 3;

/// The widest band, as a fraction of the local excursion.
///
/// At 0.2 a settled sine loses 1.2 dB to the lag, which [`Hysteresis::process`]
/// normalises back out; more than that and the normalisation starts to matter more than
/// the hysteresis.
const MAX_WIDTH: f32 = 0.2;

/// How fast the local excursion lets go.
///
/// The band has to follow a decaying tail down or the tail walks into a gate, and it has
/// to do that slower than the audio or the band tracks the waveform instead of its
/// envelope. 120 ms is between a syllable and a reverb tail.
const ENV_ATTACK: f32 = 5.0e-3;
const ENV_RELEASE: f32 = 120e-3;

/// A Prandtl-Ishlinskii superposition of play operators.
///
/// Small-signal gain is 1 and the block is exactly a wire at zero amount, both of which
/// the delay's decay time depends on.
#[derive(Clone, Debug)]
pub struct Hysteresis {
    amount: f32,
    state: [[f32; PLAY]; 2],
    env: [Envelope; 2],
}

impl Default for Hysteresis {
    fn default() -> Self {
        Self::new(48_000.0)
    }
}

/// Relative band width of hysteron `i`, and its share of the output.
///
/// Equal weights with evenly spaced widths: the widths are what make the loops nest, and
/// weighting them as well is a second free parameter with nothing measured to pin it.
#[inline]
fn hysteron(i: usize) -> f32 {
    (i + 1) as f32 / PLAY as f32
}

/// Mean relative width, which is what the output normalisation has to undo.
const MEAN_WIDTH: f32 = (PLAY + 1) as f32 / (2.0 * PLAY as f32);

/// What fraction of the nominal band a settled signal actually loses.
///
/// Each operator trails the input by its own band while the input is moving, but near a
/// reversal the input slows and the operator catches part of that back, so a settled sine
/// loses about half of `width * MEAN_WIDTH` rather than all of it. Measured: normalising by
/// the whole figure overshoots by 0.68 dB at full amount and normalising by none of it
/// undershoots by 0.56 dB, which on a loop at 0.9 feedback is a third of the decay time
/// either way — so this is not a rounding detail.
///
/// Fitted to a sine, and waveform-dependent by construction: a triangle holds a constant
/// slope and so recovers nothing, which is the residual
/// `a_settled_sine_comes_out_at_the_level_it_went_in` does not cover.
const RECOVERED: f32 = 0.5;

impl Hysteresis {
    pub fn new(sample_rate: f32) -> Self {
        Self {
            amount: 0.0,
            state: [[0.0; PLAY]; 2],
            env: std::array::from_fn(|_| Envelope::new(ENV_ATTACK, ENV_RELEASE, sample_rate)),
        }
    }

    pub fn set_sample_rate(&mut self, sample_rate: f32) {
        for e in &mut self.env {
            e.set_times(ENV_ATTACK, ENV_RELEASE, sample_rate);
        }
    }

    /// `0` is a wire, `1` is the widest loop the normalisation can carry.
    pub fn set_amount(&mut self, amount: f32) {
        self.amount = amount.clamp(0.0, 1.0);
    }

    pub fn amount(&self) -> f32 {
        self.amount
    }

    pub fn is_bypassed(&self) -> bool {
        self.amount <= 0.0
    }

    pub fn reset(&mut self) {
        self.state = [[0.0; PLAY]; 2];
        for e in &mut self.env {
            e.reset();
        }
    }

    #[inline]
    pub fn process(&mut self, ch: usize, x: f32) -> f32 {
        if self.amount <= 0.0 {
            return x;
        }
        let width = MAX_WIDTH * self.amount;
        let band = width * self.env[ch].follow(x);
        let mut sum = 0.0f32;
        for i in 0..PLAY {
            let r = band * hysteron(i);
            // The play operator: the state is dragged to stay within `r` of the input and
            // otherwise stands exactly still. Two compares, no branch worth predicting,
            // and the standing still is the memory.
            let s = &mut self.state[ch][i];
            // `max`/`min` rather than `clamp`, which carries a panic on a reversed
            // range and this block runs inside `process`.
            *s = s.max(x - r).min(x + r);
            sum += *s;
        }
        // While the input is moving, each operator trails it by its own band, so the
        // superposition is `x - mean_width * band * sign`. Dividing that back out keeps a
        // settled sine at the level it came in at, which is what the decay time needs;
        // the lag at the reversals, which is the hysteresis, survives it.
        (sum / PLAY as f32) / (1.0 - RECOVERED * width * MEAN_WIDTH)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SR: f32 = 48_000.0;

    /// The signed area the transfer curve encloses over one cycle, normalised by the
    /// square of the amplitude so loops at different levels are comparable.
    ///
    /// Zero for anything memoryless, whatever its shape: a curve that is a function of
    /// the input alone retraces itself and encloses nothing. That is the whole test.
    ///
    /// **Trapezoidal, and that is not a nicety.** The rectangle rule `y * (x - x_prev)`
    /// has a discretisation bias of `N A^2 (1 - cos w) / 2`, which for a 100 Hz cycle at
    /// 48 kHz is 0.021 per unit amplitude squared — a reading a wire produces, in the
    /// same direction and a third of the size of the effect being measured. The
    /// trapezoid's `(y + y_prev)/2` telescopes to zero over a closed loop for any
    /// single-valued curve, so what is left is the hysteresis alone.
    fn loop_area(h: &mut Hysteresis, amplitude: f32, hz: f32) -> f32 {
        let period = (SR / hz) as usize;
        // Three cycles in, so the envelope and the operators have settled.
        let (mut prev_x, mut prev_y) = (0.0f32, 0.0f32);
        let mut area = 0.0f32;
        for k in 0..period * 4 {
            let x = amplitude * (std::f32::consts::TAU * hz * k as f32 / SR).sin();
            let y = h.process(0, x);
            if k >= period * 3 {
                area += 0.5 * (y + prev_y) * (x - prev_x);
            }
            prev_x = x;
            prev_y = y;
        }
        area / (amplitude * amplitude)
    }

    #[test]
    fn the_transfer_curve_encloses_an_area_which_no_waveshaper_can() {
        // The claim that makes this hysteresis and not another saturator. `README.md`.
        let mut off = Hysteresis::new(SR);
        off.set_amount(0.0);
        let bypassed = loop_area(&mut off, 0.5, 100.0);
        assert!(
            bypassed.abs() < 1e-4,
            "a wire enclosed {bypassed:.5}, so the measurement is reading something else"
        );
        let mut on = Hysteresis::new(SR);
        on.set_amount(1.0);
        let area = loop_area(&mut on, 0.5, 100.0);
        println!("  loop area: bypassed {bypassed:.5}, full {area:.5}");
        assert!(
            area.abs() > 0.05,
            "full hysteresis enclosed only {area:.5}, which is a waveshaper in costume"
        );
    }

    #[test]
    fn the_loops_are_self_similar_so_a_decaying_tail_is_never_gated() {
        // Why the band follows the signal. A fixed band is a gate at low level, which is
        // the quantiser's deadband again; a proportional one keeps the same loop shape
        // all the way down, so the area per unit amplitude squared barely moves.
        let mut areas = Vec::new();
        for amplitude in [0.8f32, 0.2, 0.05, 0.01] {
            let mut h = Hysteresis::new(SR);
            h.set_amount(1.0);
            let a = loop_area(&mut h, amplitude, 100.0);
            println!("  amplitude {amplitude:.3}: normalised area {a:.5}");
            areas.push(a);
        }
        let (lo, hi) = areas.iter().fold((f32::MAX, 0.0f32), |(l, h), a| {
            (l.min(a.abs()), h.max(a.abs()))
        });
        assert!(
            hi < lo * 1.5,
            "normalised loop area ranged {lo:.5}..{hi:.5} over a 38 dB span, so the loop \
             is not self-similar and a tail will walk into a gate"
        );
    }

    #[test]
    fn a_settled_sine_comes_out_at_the_level_it_went_in() {
        // Hysteresis must not be a decay control. The operators trail the input by their
        // own band while it moves, and the normalisation is what takes that back out.
        for amount in [0.25f32, 0.5, 1.0] {
            let mut h = Hysteresis::new(SR);
            h.set_amount(amount);
            let (mut si, mut so) = (0.0f32, 0.0f32);
            let n = SR as usize / 10;
            for k in 0..n {
                let x = 0.5 * (std::f32::consts::TAU * 220.0 * k as f32 / SR).sin();
                let y = h.process(0, x);
                if k > n / 2 {
                    si += x * x;
                    so += y * y;
                }
            }
            let db = 10.0 * (so / si).log10();
            assert!(
                db.abs() < 0.25,
                "amount {amount} changed a settled sine by {db:.2} dB"
            );
        }
    }

    #[test]
    fn zero_amount_is_exactly_a_wire() {
        let mut h = Hysteresis::new(SR);
        assert!(h.is_bypassed());
        for x in [-0.9f32, -1e-7, 0.0, 0.31, 1.0] {
            assert_eq!(h.process(0, x), x);
        }
    }

    #[test]
    fn the_two_channels_remember_separately() {
        let mut a = Hysteresis::new(SR);
        a.set_amount(1.0);
        let alone: Vec<f32> = (0..64)
            .map(|k| a.process(0, (std::f32::consts::TAU * k as f32 / 32.0).sin()))
            .collect();
        let mut b = Hysteresis::new(SR);
        b.set_amount(1.0);
        let interleaved: Vec<f32> = (0..64)
            .map(|k| {
                let v = b.process(0, (std::f32::consts::TAU * k as f32 / 32.0).sin());
                b.process(1, -0.9);
                v
            })
            .collect();
        assert_eq!(alone, interleaved, "channel 1 disturbed channel 0");
    }
}
