//! One control for the decay's colour: how decay time varies with frequency.
//!
//! The three settings it replaces — loop damping, bass multiply and its crossover — are
//! not independent in practice and answer one question between them: does the tail darken,
//! and does the bottom hang over? One axis, warm at 0 to even at 1, as [`DensitySpine`]
//! is one axis of the six that decide density. `README.md`.
//!
//! [`DensitySpine`]: crate::DensitySpine
//!
//! # Why the dark end is not darker
//!
//! Along the axis loop damping stops at 7 kHz and never goes below, which looks timid for a darkness
//! control and is deliberate. Damping inside the loop shortens the HF decay, so what is
//! still sounding after a second is narrowband — and a narrowband envelope fluctuates far
//! more than a broadband one, because a short window of it holds fewer independent
//! samples. Heavy loop damping is therefore how a tail comes to throb, and the presets
//! that reached for it are the ones that were reported as throbbing. The `throb` bin
//! measures the relationship.
//!
//! Darkness taken *outside* the loop costs nothing, since a post filter changes timbre and
//! leaves the decaying band as wide as it was. So this axis shapes the decay's colour and
//! stays in the safe band, while plain brightness stays the post low-pass's job. Two
//! different things, which is why they stay two controls.
//!
//! # Where the curve comes from
//!
//! Fitted through what the presets already asked for, so the landmarks keep their
//! character — the same principle as the density spine passing through the regions. Every
//! leg is geometric, because all three quantities are ratios: a factor matters, an offset
//! does not.

use crate::Fdn;

/// Loop damping at the warm end. Not lower, for the reason in the module docs.
///
/// Public because `regions` has to know where the loop stops being able to darken, so it
/// can put the rest of a landmark's darkness outside the loop. See `README.md`.
pub const DAMPING_WARM_HZ: f32 = 7_000.0;
pub const DAMPING_EVEN_HZ: f32 = 18_000.0;
/// Bass decays nearly twice as long as the rest at the warm end, slightly less at the
/// even end — which thins the tail rather than merely leaving it alone.
const BASS_WARM: f32 = 1.8;
const BASS_EVEN: f32 = 0.9;
/// The crossover rises with brightness, so "warm" means a wider bottom as well as a
/// longer one.
const CROSSOVER_WARM_HZ: f32 = 240.0;
const CROSSOVER_EVEN_HZ: f32 = 450.0;

/// Geometric interpolation: `a` at 0, `b` at 1.
fn geometric(a: f32, b: f32, t: f32) -> f32 {
    a * (b / a).powf(t)
}

/// The tone amount whose loop damping is `hz`, clamped to the macro's reach.
///
/// The inverse of `geometric` on the damping leg, for going from a region's centre back
/// to a control value. Below [`DAMPING_WARM_HZ`] every tone gives the same answer,
/// 0, because the loop stops there — a caller wanting a darker result than that has to
/// use the post filter, which is what `README.md`'s brightness axis is about.
pub fn tone_for_damping_hz(hz: f32) -> f32 {
    let (warm, even) = (DAMPING_WARM_HZ, DAMPING_EVEN_HZ);
    ((hz / warm).ln() / (even / warm).ln()).clamp(0.0, 1.0)
}

/// How far the low trim reaches either way, as a factor on what the tone asks for.
pub const LOW_DECAY_RANGE: (f32, f32) = (0.15, 2.0);
/// The high trim only shortens. At its bottom the loop damps well inside the band that
/// throbs, which is the price of it and is stated on the panel.
pub const HIGH_DECAY_RANGE: (f32, f32) = (0.25, 1.0);

/// The decay-colour macro. 0 is warm, 1 is even.
///
/// The axis lengthens one end of the spectrum as it shortens the other, so a tail that is
/// short at both is off it. The two trims are how to get there, and at 1.0 each is absent.
#[derive(Clone, Copy, Debug)]
pub struct Tone {
    tone: f32,
    low: f32,
    high: f32,
}

impl Default for Tone {
    fn default() -> Self {
        Self::new(0.35)
    }
}

impl Tone {
    pub fn new(tone: f32) -> Self {
        Self {
            tone: tone.clamp(0.0, 1.0),
            low: 1.0,
            high: 1.0,
        }
    }

    /// Factors on the bass multiply and on the damping cutoff, clamped to
    /// [`LOW_DECAY_RANGE`] and [`HIGH_DECAY_RANGE`].
    pub fn with_trims(mut self, low: f32, high: f32) -> Self {
        self.low = low.clamp(LOW_DECAY_RANGE.0, LOW_DECAY_RANGE.1);
        self.high = high.clamp(HIGH_DECAY_RANGE.0, HIGH_DECAY_RANGE.1);
        self
    }

    pub fn set_tone(&mut self, tone: f32) {
        self.tone = tone.clamp(0.0, 1.0);
    }

    pub fn tone(&self) -> f32 {
        self.tone
    }

    /// Loop damping cutoff, in Hz. Below [`DAMPING_WARM_HZ`] only by the high trim.
    pub fn damping_hz(&self) -> f32 {
        self.high * geometric(DAMPING_WARM_HZ, DAMPING_EVEN_HZ, self.tone)
    }

    /// How much longer the bottom decays than the rest.
    pub fn bass_multiply(&self) -> f32 {
        self.low * geometric(BASS_WARM, BASS_EVEN, self.tone)
    }

    /// Where the bass shelf takes over, in Hz.
    pub fn lf_crossover_hz(&self) -> f32 {
        geometric(CROSSOVER_WARM_HZ, CROSSOVER_EVEN_HZ, self.tone)
    }

    pub fn apply_to(&self, fdn: &mut Fdn) {
        fdn.set_damping_hz(self.damping_hz());
        fdn.set_bass_multiply(self.bass_multiply());
        fdn.set_lf_crossover_hz(self.lf_crossover_hz());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_damping_leg_inverts() {
        for step in 0..=20 {
            let tone = step as f32 / 20.0;
            let hz = Tone::new(tone).damping_hz();
            let back = tone_for_damping_hz(hz);
            assert!(
                (back - tone).abs() < 1e-4,
                "tone {tone} gives {hz} Hz, which reads back as {back}"
            );
        }
        // Outside the macro's reach it saturates rather than extrapolating, since a
        // region darker than the loop goes can only be met outside the loop.
        assert_eq!(tone_for_damping_hz(2_500.0), 0.0);
        assert_eq!(tone_for_damping_hz(40_000.0), 1.0);
    }

    #[test]
    fn the_ends_are_what_they_claim() {
        let warm = Tone::new(0.0);
        assert!((warm.damping_hz() - DAMPING_WARM_HZ).abs() < 1.0);
        assert!((warm.bass_multiply() - BASS_WARM).abs() < 1e-5);
        assert!((warm.lf_crossover_hz() - CROSSOVER_WARM_HZ).abs() < 1.0);

        let even = Tone::new(1.0);
        assert!((even.damping_hz() - DAMPING_EVEN_HZ).abs() < 1.0);
        assert!((even.bass_multiply() - BASS_EVEN).abs() < 1e-5);
        assert!((even.lf_crossover_hz() - CROSSOVER_EVEN_HZ).abs() < 1.0);
    }
    /// Every output of the macro, named, in one place: both checks below read it, so a
    /// new leg is covered by both the moment it is added here.
    fn legs(amount: f32) -> crate::controls::checks::Legs {
        let t = Tone::new(amount);
        vec![
            ("damping_hz", t.damping_hz()),
            ("bass_multiply", t.bass_multiply()),
            ("lf_crossover_hz", t.lf_crossover_hz()),
        ]
    }

    /// Short at both ends is off the axis at every tone, and the trims reach it.
    #[test]
    fn the_trims_shorten_both_ends_where_no_tone_can() {
        use crate::StereoProcessor;
        // How long a band rings, as the level left in it late against early.
        let falls = |tone: Tone, hz: f32| -> f32 {
            let mut fdn = Fdn::new(48_000.0);
            fdn.set_t60(4.0);
            tone.apply_to(&mut fdn);
            let mut input = vec![0.0f32; 48_000];
            input[0] = 1.0;
            let (mut l, mut r) = (vec![0.0f32; 48_000], vec![0.0f32; 48_000]);
            fdn.process(&input, &input, &mut l, &mut r);
            let mut band = [crate::Biquad::bandpass(hz, 2.0, 48_000.0); 2];
            for x in &mut l {
                let once = band[0].process(*x);
                *x = band[1].process(once);
            }
            let energy = |at: usize| l[at..at + 12_000].iter().map(|x| x * x).sum::<f32>();
            10.0 * (energy(6_000) / energy(36_000)).log10()
        };
        // Decibels lost at each end beyond what the middle lost over the same time.
        let ends = |tone: Tone| {
            let middle = falls(tone, 1_000.0);
            (falls(tone, 80.0) - middle, falls(tone, 6_000.0) - middle)
        };
        for tone in [0.0, 0.5, 1.0] {
            let (low, high) = ends(Tone::new(tone));
            assert!(
                low < 6.0 || high < 6.0,
                "tone {tone} alone: {low:.1} and {high:.1} dB"
            );
        }
        let (low, high) = ends(Tone::new(0.0).with_trims(0.15, 0.6));
        assert!(
            low > 6.0 && high > 6.0,
            "trimmed: {low:.1} and {high:.1} dB"
        );
        let (_, untrimmed) = ends(Tone::new(0.0).with_trims(0.15, 1.0));
        assert!(
            high > untrimmed + 3.0,
            "the high trim moved the top from {untrimmed:.1} to {high:.1} dB"
        );
    }

    #[test]
    fn every_leg_is_monotonic() {
        // A macro whose parts double back is unusable: moving it has to mean one thing.
        use crate::controls::checks::{each_leg_moves_as_declared, Dir};
        each_leg_moves_as_declared(
            "tone",
            100,
            &[
                ("damping_hz", Dir::Up),
                ("bass_multiply", Dir::Down),
                ("lf_crossover_hz", Dir::Up),
            ],
            legs,
        );
    }

    #[test]
    fn damping_never_enters_the_throb_prone_band() {
        // The whole reason the warm end stops where it does. Heavy loop damping leaves a
        // narrowband tail whose envelope fluctuates; 7 kHz measured 11 % against 17 % at
        // 2.5 kHz. If this ever fails, the throbbing reports will come back.
        for step in 0..=100 {
            let t = Tone::new(step as f32 / 100.0);
            assert!(
                t.damping_hz() >= DAMPING_WARM_HZ - 1.0,
                "tone {} damps at {} Hz, inside the band that throbs",
                t.tone(),
                t.damping_hz()
            );
        }
    }

    #[test]
    fn every_value_stays_inside_the_engine_s_limits() {
        // The ranges Fdn and the plugin accept.
        crate::controls::checks::every_leg_stays_within(
            "tone",
            100,
            &[
                ("damping_hz", 200.0, 20_000.0),
                ("bass_multiply", 0.25, 4.0),
                ("lf_crossover_hz", 40.0, 2_000.0),
            ],
            legs,
        );
    }

    #[test]
    fn the_curve_passes_through_cathedral() {
        // Fitted through the landmarks, so a preset that had its own values keeps its
        // character rather than being dragged onto a curve that ignores it.
        let t = Tone::new(0.17);
        println!(
            "  tone 0.17 -> damping {:.0} Hz, bass {:.2}x, crossover {:.0} Hz",
            t.damping_hz(),
            t.bass_multiply(),
            t.lf_crossover_hz()
        );
        assert!(
            (t.bass_multiply() - 1.6).abs() < 0.02,
            "bass multiply {} is not Cathedral's 1.6",
            t.bass_multiply()
        );
        // Damping and crossover were 9000 and 300; within 15 % keeps the character.
        assert!((t.damping_hz() / 9_000.0 - 1.0).abs() < 0.15);
        assert!((t.lf_crossover_hz() / 300.0 - 1.0).abs() < 0.15);
    }

    #[test]
    fn clamping_holds() {
        assert_eq!(Tone::new(-1.0).tone(), 0.0);
        assert_eq!(Tone::new(2.0).tone(), 1.0);
    }
}
