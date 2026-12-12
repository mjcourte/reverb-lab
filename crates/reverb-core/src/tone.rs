//! One control for the decay's colour: how decay time varies with frequency.
//!
//! The three settings this replaces — loop damping, bass multiply and its crossover —
//! were not independent in practice, and reading them individually told you little. They
//! answer one question between them: does the tail darken and does the bottom hang over?
//! So they become one axis, from warm at 0 to even at 1, the same way [`DensitySpine`] made one
//! axis of the six that decide density.
//!
//! [`DensitySpine`]: crate::DensitySpine
//!
//! # Why the dark end is not darker
//!
//! Loop damping stops at 7 kHz and never goes below it, which looks timid for a control
//! whose job is darkness. It is deliberate. Damping inside the feedback loop shortens the
//! HF decay, so what is still sounding after a second is narrowband — and a narrowband
//! signal's envelope fluctuates far more than a broadband one, because a short window of
//! it holds far fewer independent samples. Measured as envelope throb on a six-second
//! tail:
//!
//! ```text
//!   damping    throb
//!      2500    17.3 %
//!      5000    13.5 %
//!      9000    10.7 %
//!     18000     7.4 %
//! ```
//!
//! Heavy loop damping is how a tail comes to throb, and the presets that reached for it
//! are exactly the ones that were reported as throbbing. Darkness taken *outside* the
//! loop costs nothing: a post filter changes the timbre and leaves the decaying band as
//! wide as it was. So this axis shapes the decay's colour and stays in the safe band,
//! while plain brightness remains the post low-pass's job. Two different things, which is
//! why they stay two controls.
//!
//! # Where the curve comes from
//!
//! It is fitted through what the presets already asked for, so the landmarks keep their
//! character — the same principle as the density spine passing through the regions.
//! Cathedral wanted bass multiply 1.6 with a 300 Hz crossover, and that lands at tone
//! 0.17 with a crossover of 267 Hz. Every leg is geometric, because all three quantities
//! are ratios: a factor matters, an offset does not.

use crate::Fdn;

/// Loop damping at the warm end. Not lower, for the reason in the module docs.
const DAMPING_WARM_HZ: f32 = 7_000.0;
const DAMPING_EVEN_HZ: f32 = 18_000.0;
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

/// The decay-colour macro. 0 is warm, 1 is even.
#[derive(Clone, Copy, Debug)]
pub struct Tone {
    tone: f32,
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
        }
    }

    pub fn set_tone(&mut self, tone: f32) {
        self.tone = tone.clamp(0.0, 1.0);
    }

    pub fn tone(&self) -> f32 {
        self.tone
    }

    /// Loop damping cutoff, in Hz. Never below [`DAMPING_WARM_HZ`].
    pub fn damping_hz(&self) -> f32 {
        geometric(DAMPING_WARM_HZ, DAMPING_EVEN_HZ, self.tone)
    }

    /// How much longer the bottom decays than the rest.
    pub fn bass_multiply(&self) -> f32 {
        geometric(BASS_WARM, BASS_EVEN, self.tone)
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
    fn legs(amount: f32) -> crate::macro_checks::Legs {
        let t = Tone::new(amount);
        vec![
            ("damping_hz", t.damping_hz()),
            ("bass_multiply", t.bass_multiply()),
            ("lf_crossover_hz", t.lf_crossover_hz()),
        ]
    }

    #[test]
    fn every_leg_is_monotonic() {
        // A macro whose parts double back is unusable: moving it has to mean one thing.
        use crate::macro_checks::{each_leg_moves_as_declared, Dir};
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
        crate::macro_checks::every_leg_stays_within(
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
