//! The amplifier stage the character axis offers in two devices.
//!
//! One drive control, one moving operating point, and a knee. Which device it is decides
//! three things and nothing else: the softness of the knee, how asymmetric the two halves
//! are, and how long the operating point takes to come back. [`tube`] and [`solid_state`]
//! hold those numbers and the physics behind them; what both share is here.
//!
//! **Small-signal gain is 1 at every setting and the ceiling is full scale at every
//! setting.** A loop this sits in therefore keeps the decay time it was given and is still
//! bounded, which is what lets the delay lift its feedback ceiling past unity at all.
//!
//! **Drive is a threshold coming down to meet the signal**, not an input gain into a fixed
//! curve. The latter is how an amplifier is actually built, and `README.md` records what it
//! did here: its ceiling is `1/gain`, so at a drive of 12 nothing in the loop could exceed
//! 0.083 and the measurement showed a crushed echo rather than a bounded one.
//!
//! On the flavour axis for the same reason the other devices are: a choice of medium and
//! one amount, clean at zero, so no second control appears and no second signal path
//! exists (ADR-0029). `README.md`.

use super::{solid_state, tube};
use crate::primitives::envelope::Envelope;
use crate::primitives::magnitude::DcBlocker;

/// The house saturator: linear below `threshold`, compressing above it, ceiling at 1.
///
/// Odd-symmetric, so a caller may hand it a negative value and get the mirror back.
///
/// The obvious `tanh(g*x)/g` has unity small-signal gain too, and a ceiling of `1/g`: at
/// a drive of 12 nothing in the loop could exceed 0.083, which measured as a crushed echo
/// rather than a bounded one. Lowering a threshold keeps both ends right, gain exactly 1
/// for quiet signals so the requested decay survives, and a ceiling of exactly 1 so the
/// loop has headroom. At a threshold of zero the shaper is plain `tanh`.
#[inline]
pub(super) fn soft_knee(x: f32, threshold: f32) -> f32 {
    let t = threshold.clamp(0.0, 1.0);
    let a = x.abs();
    if a <= t {
        return x;
    }
    let over = if t >= 1.0 { 0.0 } else { (a - t) / (1.0 - t) };
    x.signum() * (t + (1.0 - t) * over.tanh())
}

/// Which amplifier.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ValveKind {
    /// Single-ended triode: asymmetric, soft, and it blocks.
    Tube,
    /// Push-pull transistor: symmetric, hard, and it does not.
    SolidState,
}

impl ValveKind {
    /// The knee and the asymmetry.
    fn shape(self) -> (f32, f32) {
        match self {
            ValveKind::Tube => (tube::KNEE, tube::ASYMMETRY),
            ValveKind::SolidState => (solid_state::KNEE, solid_state::ASYMMETRY),
        }
    }

    /// How far the operating point moves under conduction, and the capacitor's charge and
    /// drain times.
    fn bias_shift(self) -> (f32, f32, f32) {
        match self {
            ValveKind::Tube => (tube::BIAS_DEPTH, tube::CHARGE_SECS, tube::DRAIN_SECS),
            ValveKind::SolidState => (
                solid_state::BIAS_DEPTH,
                solid_state::CHARGE_SECS,
                solid_state::DRAIN_SECS,
            ),
        }
    }
}

/// Drive with a moving operating point.
#[derive(Clone, Debug)]
pub struct Valve {
    kind: ValveKind,
    drive: f32,
    sample_rate: f32,
    bias: [Envelope; 2],
    /// The coupling capacitor, which is both why the operating point moves and why the
    /// move does not reach the output as DC. A standing offset inside a feedback loop is
    /// a headroom leak, and an asymmetric shaper makes one on every sample.
    coupling: [DcBlocker; 2],
}

impl Default for Valve {
    fn default() -> Self {
        Self::new(48_000.0)
    }
}

impl Valve {
    pub fn new(sample_rate: f32) -> Self {
        let (_, attack, release) = ValveKind::Tube.bias_shift();
        Self {
            kind: ValveKind::Tube,
            drive: 0.0,
            sample_rate,
            bias: std::array::from_fn(|_| Envelope::new(attack, release, sample_rate)),
            coupling: [DcBlocker::new(sample_rate); 2],
        }
    }

    pub fn set_sample_rate(&mut self, sample_rate: f32) {
        self.sample_rate = sample_rate;
        let (_, attack, release) = self.kind.bias_shift();
        for ch in 0..2 {
            self.bias[ch].set_times(attack, release, sample_rate);
            self.coupling[ch].set_sample_rate(sample_rate);
        }
    }

    pub fn set_kind(&mut self, kind: ValveKind) {
        if kind == self.kind {
            return;
        }
        self.kind = kind;
        let (_, attack, release) = kind.bias_shift();
        for ch in 0..2 {
            self.bias[ch].set_times(attack, release, self.sample_rate);
        }
    }

    pub fn kind(&self) -> ValveKind {
        self.kind
    }

    /// `0` is a wire, `1` brings the threshold all the way down.
    pub fn set_drive(&mut self, drive: f32) {
        self.drive = drive.clamp(0.0, 1.0);
    }

    pub fn drive(&self) -> f32 {
        self.drive
    }

    pub fn is_bypassed(&self) -> bool {
        self.drive <= 0.0
    }

    pub fn reset(&mut self) {
        for ch in 0..2 {
            self.bias[ch].reset();
            self.coupling[ch].reset();
        }
    }

    #[inline]
    pub fn process(&mut self, ch: usize, x: f32) -> f32 {
        if self.drive <= 0.0 {
            return x;
        }
        let (knee, asym) = self.kind.shape();
        let threshold = (1.0 - knee * self.drive).clamp(0.0, 1.0);
        let (depth, ..) = self.kind.bias_shift();
        // Conduction starts where the stage stops being linear, which saves a constant
        // nothing has been measured to pin. Driven from the signal arriving rather than
        // from the shifted one: the other way round is a feedback path with no physical
        // counterpart, and it latches.
        let excess = (x.abs() - threshold).max(0.0);
        // One-sided, as a charged capacitor is. The shift pushes the operating point into
        // the compressing half, so what follows a loud passage is a *reduced* gain for
        // small signals — which is blocking distortion and not a louder output.
        let biased = x - self.bias[ch].follow(excess) * depth;
        // `soft_knee` is odd, so one branch per half is the whole asymmetry: the negative
        // half is driven `asym` times harder and scaled back, which leaves its small-
        // signal gain at 1 and its ceiling at `1/asym`.
        let shaped = if biased >= 0.0 {
            soft_knee(biased, threshold)
        } else {
            soft_knee(biased * asym, threshold) / asym
        };
        self.coupling[ch].process(shaped)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SR: f32 = 48_000.0;

    /// Second and third harmonic of a driven sine, relative to the fundamental, in dB.
    ///
    /// The coupling capacitor removes DC but not the second harmonic, so this reads the
    /// asymmetry the shaper has rather than the offset it leaves behind.
    fn harmonics(kind: ValveKind, drive: f32, level: f32) -> (f32, f32) {
        let mut v = Valve::new(SR);
        v.set_kind(kind);
        v.set_drive(drive);
        let hz = 220.0f32;
        let n = 1 << 15;
        let out: Vec<f32> = (0..n)
            .map(|k| {
                v.process(
                    0,
                    level * (std::f32::consts::TAU * hz * k as f32 / SR).sin(),
                )
            })
            .collect();
        let settled = &out[4096..];
        let bin = |mult: f32| -> f32 {
            let w = std::f32::consts::TAU * hz * mult / SR;
            let (mut re, mut im) = (0.0f32, 0.0f32);
            for (k, &s) in settled.iter().enumerate() {
                re += s * (w * k as f32).cos();
                im += s * (w * k as f32).sin();
            }
            (re * re + im * im).sqrt() / settled.len() as f32
        };
        let f1 = bin(1.0).max(1e-30);
        (
            20.0 * (bin(2.0) / f1).max(1e-12).log10(),
            20.0 * (bin(3.0) / f1).max(1e-12).log10(),
        )
    }

    #[test]
    fn a_tube_is_second_order_and_a_transistor_is_not() {
        // The symmetry claim, as the two numbers it comes from. A single-ended stage's
        // halves differ, so the even orders survive; a push-pull one's cancel.
        let (tube2, tube3) = harmonics(ValveKind::Tube, 0.7, 0.9);
        let (ss2, ss3) = harmonics(ValveKind::SolidState, 0.7, 0.9);
        println!("  tube:        2nd {tube2:6.1} dBc   3rd {tube3:6.1} dBc");
        println!("  solid state: 2nd {ss2:6.1} dBc   3rd {ss3:6.1} dBc");
        assert!(
            tube2 > tube3,
            "a tube should lead on the second harmonic: 2nd {tube2:.1}, 3rd {tube3:.1}"
        );
        assert!(
            ss3 > ss2 + 10.0,
            "a transistor stage should be odd-order: 2nd {ss2:.1}, 3rd {ss3:.1}"
        );
        assert!(
            tube2 > ss2 + 10.0,
            "the two stages have the same second harmonic ({tube2:.1} against {ss2:.1}), \
             so the symmetry is not what distinguishes them"
        );

        // **Two mechanisms make the second harmonic and this test accepts either.** The
        // per-half gain is one; the one-sided bias shift is the other, and it is strong
        // enough on its own that setting the asymmetry to 1 leaves the figures above
        // intact. That is right for a claim about the stage, but it leaves the asymmetry
        // parameter itself unchecked, so it is checked here directly: the two halves
        // saturate at different levels, read before the coupling capacitor can take the
        // offset back out.
        for (kind, least) in [(ValveKind::Tube, 3.0f32), (ValveKind::SolidState, -0.1)] {
            let (knee, asym) = kind.shape();
            let threshold = 1.0 - knee;
            let top = soft_knee(20.0, threshold);
            let bottom = -soft_knee(-20.0 * asym, threshold) / asym;
            let db = 20.0 * (top / bottom).log10();
            println!("  {kind:?}: halves saturate at {top:.3} and {bottom:.3}, {db:.1} dB apart");
            assert!(
                db >= least,
                "{kind:?}'s halves are {db:.1} dB apart, not {least:.1}"
            );
            if kind == ValveKind::SolidState {
                assert!(
                    db < 0.1,
                    "a push-pull stage should be symmetric, not {db:.1} dB"
                );
            }
        }
    }

    /// How long a stage stays more than a decibel down on a quiet probe after a loud
    /// passage, in milliseconds.
    ///
    /// **Twice rendered, and the difference is the answer.** Two things come out of the
    /// stage after the burst and only one of them is the probe: the coupling capacitor is
    /// also draining the offset the burst left in it, and that transient is fifteen times
    /// the probe and lasts about as long. Reading `y / x` directly therefore measured the
    /// capacitor rather than the gain, in both directions in turn — 250 ms for both kinds
    /// when the ratio was taken per sample, and 0 ms for both when it was taken per window.
    ///
    /// Rendering the same burst twice, once with the probe after it and once with silence,
    /// and subtracting, leaves the stage's *incremental* response to the probe — which is
    /// what a small-signal gain is, and the only part of the output the probe caused.
    fn blocking_ms(kind: ValveKind) -> f32 {
        let probe = 0.02f32;
        let tail = (SR * 0.25) as usize;
        let render = |level: f32| -> Vec<f32> {
            let mut v = Valve::new(SR);
            v.set_kind(kind);
            v.set_drive(1.0);
            for k in 0..(SR * 0.05) as usize {
                v.process(
                    0,
                    0.9 * (std::f32::consts::TAU * 400.0 * k as f32 / SR).sin(),
                );
            }
            (0..tail)
                .map(|k| {
                    v.process(
                        0,
                        level * (std::f32::consts::TAU * 400.0 * k as f32 / SR).sin(),
                    )
                })
                .collect()
        };
        let with = render(probe);
        let without = render(0.0);
        let window = (SR * 0.002) as usize;
        let mut last_down = 0usize;
        let (mut si, mut so) = (0.0f32, 0.0f32);
        for k in 0..tail {
            let x = probe * (std::f32::consts::TAU * 400.0 * k as f32 / SR).sin();
            si += x * x;
            so += (with[k] - without[k]) * (with[k] - without[k]);
            if k % window == window - 1 {
                if 20.0 * (so / si).max(1e-24).sqrt().log10() < -1.0 {
                    last_down = k;
                }
                si = 0.0;
                so = 0.0;
            }
        }
        last_down as f32 / SR * 1000.0
    }

    #[test]
    fn a_tube_goes_on_blocking_for_tens_of_milliseconds_and_a_transistor_does_not() {
        // Blocking distortion, measured as the thing itself: the gain the stage has for a
        // quiet signal immediately after a loud one, and how long that takes to come back.
        let tube = blocking_ms(ValveKind::Tube);
        let solid = blocking_ms(ValveKind::SolidState);
        println!("  more than 1 dB down for: tube {tube:.1} ms, solid state {solid:.1} ms");
        assert!(
            tube > 15.0,
            "a tube should still be blocking tens of milliseconds later, not {tube:.1} ms"
        );
        assert!(
            solid < 6.0 && solid < tube * 0.33,
            "a transistor stage was still down after {solid:.1} ms against the tube's \
             {tube:.1}, which is not the order-of-magnitude difference being claimed"
        );
    }

    #[test]
    fn drive_is_not_a_decay_control_at_any_setting() {
        // The property every stage in this module has to have: a quiet signal passes at
        // unity, so engaging the flavour cannot change the tail length of a loop.
        for kind in [ValveKind::Tube, ValveKind::SolidState] {
            for drive in [0.1f32, 0.5, 1.0] {
                let mut v = Valve::new(SR);
                v.set_kind(kind);
                v.set_drive(drive);
                let x = 1e-4;
                let g = v.process(0, x) / x;
                assert!(
                    (g - 1.0).abs() < 1e-2,
                    "{kind:?} at drive {drive} has small-signal gain {g}"
                );
            }
        }
    }

    #[test]
    fn neither_kind_can_exceed_full_scale_however_hard_it_is_hit() {
        // A loop with this in it is allowed past unity feedback only because the stage
        // bounds it, so the bound has to be real. This is the measurement the README's
        // crushed-echo retraction turns on: bounded, and bounded *at* full scale.
        for kind in [ValveKind::Tube, ValveKind::SolidState] {
            for drive in [0.2f32, 1.0] {
                let mut v = Valve::new(SR);
                v.set_kind(kind);
                v.set_drive(drive);
                let mut peak = 0.0f32;
                for k in 0..4096 {
                    let y = v.process(0, 20.0 * (std::f32::consts::TAU * k as f32 / 97.0).sin());
                    peak = peak.max(y.abs());
                }
                assert!(
                    peak <= 1.05,
                    "{kind:?} at drive {drive} reached {peak:.3} from a signal 26 dB over"
                );
                assert!(
                    peak > 0.3,
                    "{kind:?} at drive {drive} only reached {peak:.3}, which is the \
                     crushed echo and not a bounded one"
                );
            }
        }
    }

    #[test]
    fn zero_drive_is_exactly_a_wire() {
        for kind in [ValveKind::Tube, ValveKind::SolidState] {
            let mut v = Valve::new(SR);
            v.set_kind(kind);
            assert!(v.is_bypassed());
            for x in [-0.9f32, -1e-7, 0.0, 0.31, 1.0] {
                assert_eq!(v.process(0, x), x, "{kind:?} altered {x} at zero drive");
            }
        }
    }

    #[test]
    fn the_two_channels_bias_separately() {
        let mut a = Valve::new(SR);
        a.set_drive(1.0);
        let alone: Vec<f32> = (0..512)
            .map(|k| a.process(0, 0.6 * (std::f32::consts::TAU * k as f32 / 64.0).sin()))
            .collect();
        let mut b = Valve::new(SR);
        b.set_drive(1.0);
        let interleaved: Vec<f32> = (0..512)
            .map(|k| {
                let v = b.process(0, 0.6 * (std::f32::consts::TAU * k as f32 / 64.0).sin());
                b.process(1, -0.95);
                v
            })
            .collect();
        assert_eq!(alone, interleaved, "channel 1 disturbed channel 0");
    }

    #[test]
    fn the_saturator_is_a_wire_below_its_threshold_and_bounded_above_it() {
        // `soft_knee` is used by the plain drive stage and by both amplifiers, so its two
        // properties are worth one test rather than three.
        for t in [0.0f32, 0.2, 0.75, 1.0] {
            // Several points below the knee, not one: a single probe at half the
            // threshold cannot tell a knee at `t` from a knee at `t / 2`, because the
            // probe sits exactly on the second one.
            for frac in [0.05f32, 0.3, 0.6, 0.95] {
                let x = t * frac;
                assert_eq!(
                    soft_knee(x, t),
                    x,
                    "bent below threshold {t} at {frac} of it"
                );
                assert_eq!(soft_knee(-x, t), -x, "asymmetric at {t}");
            }
            let slammed = soft_knee(50.0, t);
            assert!(
                slammed <= 1.0 && slammed >= t.max(0.5),
                "threshold {t} has a ceiling of {slammed}"
            );
            assert_eq!(soft_knee(-50.0, t), -slammed, "not odd at threshold {t}");
        }
    }
}
