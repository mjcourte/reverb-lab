//! A brickwall peak limiter for the very end of the chain.
//!
//! This is insurance, not a sound. Nothing else here bounds the output: Output Gain is a
//! plain multiply, feedback with Character driving a saturator can push the wet well past
//! unity, and Freeze bypasses the loop's losses on purpose. The job is to make those
//! settings survivable, not to add density or loudness.
//!
//! That decision is what fixes the shape. A limiter whose threshold sits below its
//! ceiling is a compressor doing a limiter's job and is heard on everything; one whose
//! only level is the ceiling does nothing at all until the output would have clipped.
//! This is the second kind, so it has one control and no bypass — a ceiling at 0 dBFS is
//! already the "off" setting, because the only thing it then catches is a sample that
//! would have clipped anyway.
//!
//! **There is no lookahead, and the attack is therefore instant.** Gain reduction is
//! computed from the sample it is applied to, so the output cannot exceed the ceiling at
//! all, ever — which is the guarantee wanted from insurance, and
//! `the_output_never_exceeds_the_ceiling` is the test of it. The price is honest: an
//! instant attack distorts a sustained overload rather than ducking it smoothly, because
//! the gain is following the waveform instead of its envelope. A lookahead buffer would
//! buy transparency and cost reported latency on a plugin that today has none; that is a
//! separate decision and `README.md` records it as one.

use crate::primitives::envelope::coefficient;
use crate::util::db_to_lin;

/// How fast the gain walks back to unity once the peak has passed.
///
/// Fixed rather than a control. Too fast and the gain follows the waveform of a sustained
/// overload, which is distortion; too slow and one loud sample ducks the next syllable.
/// A setting here would mostly be a way to choose one of those, and the ceiling is the
/// control that matters.
pub const RELEASE_MS: f32 = 50.0;

/// The loudest ceiling on offer, in dBFS: the setting at which this does nothing but
/// catch samples that would have clipped.
pub const MAX_CEILING_DB: f32 = 0.0;

#[derive(Clone, Debug)]
pub struct Limiter {
    ceiling: f32,
    release: f32,
    gain: f32,
}

impl Limiter {
    pub fn new(sample_rate: f32) -> Self {
        Self {
            ceiling: db_to_lin(-0.3),
            release: coefficient(RELEASE_MS * 1e-3, sample_rate),
            gain: 1.0,
        }
    }

    pub fn prepare(&mut self, sample_rate: f32) {
        self.release = coefficient(RELEASE_MS * 1e-3, sample_rate);
        self.reset();
    }

    pub fn reset(&mut self) {
        self.gain = 1.0;
    }

    pub fn set_ceiling_db(&mut self, db: f32) {
        self.ceiling = db_to_lin(db.min(MAX_CEILING_DB));
    }

    /// The gain currently applied, for a meter. One, when nothing is being held back.
    pub fn gain(&self) -> f32 {
        self.gain
    }

    /// One stereo sample, bounded.
    ///
    /// The detector is the pair's peak and the gain is shared, for the reason the gate
    /// gives: a per-channel gain moves the image every time one side is louder, and a
    /// limiter that pans the mix on transients is worse than one that is heard.
    #[inline]
    pub fn process_sample(&mut self, l: f32, r: f32) -> (f32, f32) {
        let peak = l.abs().max(r.abs());
        // Reduction is taken from this sample and applied to this sample, so the product
        // is the ceiling exactly rather than approximately. Recovery is smoothed; only
        // the downward move has to be instant for the bound to hold.
        let needed = if peak > self.ceiling {
            self.ceiling / peak
        } else {
            1.0
        };
        if needed < self.gain {
            self.gain = needed;
        } else {
            self.gain += (needed - self.gain) * self.release;
        }
        (l * self.gain, r * self.gain)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::util::lin_to_db;

    const SR: f32 = 48_000.0;

    /// Pseudo-random, deterministic, and nothing to do with audio: the point is to hit
    /// the limiter with samples it cannot anticipate, including sign changes between
    /// adjacent samples, which is where a follower with any attack time overshoots.
    fn noise(seed: u32) -> impl FnMut() -> f32 {
        let mut state = seed | 1;
        move || {
            state ^= state << 13;
            state ^= state >> 17;
            state ^= state << 5;
            (state as f32 / u32::MAX as f32) * 2.0 - 1.0
        }
    }

    /// The guarantee the whole module exists for.
    ///
    /// Checked at several ceilings and against input far above them, because a limiter
    /// that holds at 2x over and fails at 50x over is not a brickwall. The tolerance is
    /// one part in a million for the multiply, not a margin for overshoot: there is no
    /// overshoot, by construction.
    #[test]
    fn the_output_never_exceeds_the_ceiling() {
        for ceiling_db in [-12.0, -6.0, -0.3, 0.0] {
            let mut limiter = Limiter::new(SR);
            limiter.set_ceiling_db(ceiling_db);
            let ceiling = db_to_lin(ceiling_db);
            let mut rng = noise(0x5EED);

            let mut worst = 0.0f32;
            for i in 0..20_000 {
                // Rising drive, up to fifty times the ceiling.
                let drive = 1.0 + 49.0 * (i as f32 / 20_000.0);
                let (l, r) = limiter.process_sample(rng() * drive, rng() * drive);
                worst = worst.max(l.abs()).max(r.abs());
            }
            assert!(
                worst <= ceiling * (1.0 + 1e-6),
                "at a {ceiling_db} dB ceiling the output reached {} dB",
                lin_to_db(worst)
            );
        }
    }

    /// Insurance that is heard when it is not needed is not insurance.
    #[test]
    fn a_signal_under_the_ceiling_comes_out_bit_for_bit() {
        let mut limiter = Limiter::new(SR);
        limiter.set_ceiling_db(-0.3);
        let mut rng = noise(0xC0FFEE);

        for _ in 0..10_000 {
            let (l, r) = (rng() * 0.5, rng() * 0.5);
            let (out_l, out_r) = limiter.process_sample(l, r);
            assert_eq!((out_l, out_r), (l, r));
        }
        assert_eq!(limiter.gain(), 1.0);
    }

    /// After a peak the gain walks back, rather than staying down or jumping back.
    ///
    /// The figure is the time constant, so one of them recovers about 63 % of the way:
    /// the test asserts the shape and the order of magnitude, not a precise curve, since
    /// the curve is `coefficient`'s and is tested there.
    #[test]
    fn the_gain_walks_back_to_unity_after_a_peak() {
        let mut limiter = Limiter::new(SR);
        limiter.set_ceiling_db(-6.0);

        // One sample twenty times over the ceiling.
        limiter.process_sample(10.0, 10.0);
        let held = limiter.gain();
        assert!(held < 0.1, "a 20x overload only pulled the gain to {held}");

        // Silence for one time constant.
        let samples = (RELEASE_MS * 1e-3 * SR) as usize;
        for _ in 0..samples {
            limiter.process_sample(0.0, 0.0);
        }
        let recovered = limiter.gain();
        assert!(
            (0.5..0.75).contains(&recovered),
            "one time constant recovered to {recovered}, not about 0.63"
        );

        for _ in 0..samples * 8 {
            limiter.process_sample(0.0, 0.0);
        }
        assert!(
            limiter.gain() > 0.999,
            "nine time constants left the gain at {}",
            limiter.gain()
        );
    }

    /// The ceiling cannot be set somewhere that lets the output through unbounded.
    #[test]
    fn the_ceiling_is_capped_at_full_scale() {
        let mut limiter = Limiter::new(SR);
        limiter.set_ceiling_db(24.0);
        let (l, _) = limiter.process_sample(4.0, 4.0);
        assert!(
            l <= db_to_lin(MAX_CEILING_DB) * (1.0 + 1e-6),
            "a 24 dB ceiling let {l} through"
        );
    }
}
