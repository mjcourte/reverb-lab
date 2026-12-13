//! Ducking: the wet steps back while the source plays and returns when it stops.
//!
//! The case dogfooding made is that the larger reverbs take over. A tail long enough to
//! be worth having is long enough to sit on top of the next phrase, and the usual fix —
//! turning the reverb down — buys the phrase back by giving up the tail that was the
//! point. Ducking separates the two: full wet in the gaps, less of it while the source is
//! there.
//!
//! The key is the dry input, not the wet. This is the same choice the gate makes at
//! `WetOutput` and for the same reason: keyed on itself, a ducker follows the tail's own
//! smooth decay and merely shortens it, which is a decay control written the hard way.
//! Keyed on the dry, it opens when the source stops, which is the whole effect. Taking
//! the key from the input rather than from the dry *output* also means it still works at
//! a mix of 100 %, on a send, where there is no dry to be heard but there is still a
//! source.
//!
//! Three controls, and the law is picked so they describe each other: reduction is the
//! number of decibels the key sits above the threshold, capped at the amount. So the duck
//! reaches its full depth exactly when the key is Amount above Threshold, which is a
//! sentence a user can hold, and it needs no ratio control to say it.
//!
//! Attack is not a control. The purpose is to clear room at the instant the source
//! arrives, and a slow attack leaves the wet loudest during precisely the transient that
//! needed the room — the setting would exist only to switch the effect off during the
//! part that matters. The detector's attack is therefore instant, as the gate's is, and
//! Release is the musical control: it sets whether the reverb blooms between words or
//! stays down across a phrase.

use crate::envelope::Envelope;
use crate::util::{db_to_lin, lin_to_db};

/// The shortest release on offer, in milliseconds.
///
/// A floor rather than a taste. The detector is a rectified peak follower, so a release
/// shorter than a cycle of the lowest key content lets the envelope ripple at the key's
/// own frequency; the gain then follows the waveform instead of the level, which is
/// distortion rather than ducking. Twenty milliseconds is eight cycles of 400 Hz and one
/// of 50 Hz.
pub const MIN_RELEASE_MS: f32 = 20.0;

/// The amount at and below which the ducker does nothing at all, in decibels.
pub const BYPASS_AMOUNT_DB: f32 = 0.0;

#[derive(Clone, Debug)]
pub struct Ducker {
    detector: Envelope,
    threshold_db: f32,
    amount_db: f32,
    gain: f32,
}

impl Ducker {
    pub fn new(sample_rate: f32) -> Self {
        Self {
            // Instant attack: see the module header.
            detector: Envelope::new(0.0, MIN_RELEASE_MS * 1e-3, sample_rate),
            threshold_db: -30.0,
            amount_db: BYPASS_AMOUNT_DB,
            gain: 1.0,
        }
    }

    pub fn prepare(&mut self, sample_rate: f32) {
        self.set_release_ms(MIN_RELEASE_MS, sample_rate);
        self.reset();
    }

    pub fn reset(&mut self) {
        self.detector.reset();
        self.gain = 1.0;
    }

    pub fn set_threshold_db(&mut self, db: f32) {
        self.threshold_db = db;
    }

    pub fn set_amount_db(&mut self, db: f32) {
        self.amount_db = db.max(BYPASS_AMOUNT_DB);
    }

    pub fn set_release_ms(&mut self, ms: f32, sample_rate: f32) {
        self.detector
            .set_times(0.0, ms.max(MIN_RELEASE_MS) * 1e-3, sample_rate);
    }

    /// The gain currently applied to the wet, for a meter. One, when nothing is ducked.
    pub fn gain(&self) -> f32 {
        self.gain
    }

    /// Duck one stereo sample of wet, keyed on one stereo sample of dry.
    ///
    /// The detector is the key pair's peak and the gain is shared, as everywhere else
    /// here: a per-channel duck would move the image whenever one side of the source was
    /// louder.
    #[inline]
    pub fn process_sample(&mut self, l: f32, r: f32, key_l: f32, key_r: f32) -> (f32, f32) {
        if self.amount_db <= BYPASS_AMOUNT_DB {
            self.gain = 1.0;
            return (l, r);
        }
        let env = self.detector.follow(key_l.abs().max(key_r.abs()));
        let over = lin_to_db(env) - self.threshold_db;
        // Clamped at both ends: below the threshold there is nothing to duck, and above
        // Amount the reduction stops rather than running away with a loud source.
        let reduction = over.clamp(0.0, self.amount_db);
        self.gain = db_to_lin(-reduction);
        (l * self.gain, r * self.gain)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SR: f32 = 48_000.0;

    /// Feed a steady key until the detector has settled, and return the wet gain.
    ///
    /// Settling matters: the detector is a one-pole, so reading it after one sample
    /// measures the coefficient rather than the law being tested.
    fn settled_gain(ducker: &mut Ducker, key_db: f32) -> f32 {
        let key = db_to_lin(key_db);
        for _ in 0..(SR as usize / 2) {
            ducker.process_sample(1.0, 1.0, key, key);
        }
        ducker.gain()
    }

    fn ducker(threshold_db: f32, amount_db: f32) -> Ducker {
        let mut d = Ducker::new(SR);
        d.set_threshold_db(threshold_db);
        d.set_amount_db(amount_db);
        d
    }

    /// The law the module header promises, at the one point that defines it.
    #[test]
    fn the_duck_is_full_when_the_key_is_amount_above_the_threshold() {
        for (threshold, amount) in [(-40.0, 6.0), (-30.0, 12.0), (-20.0, 3.0)] {
            let mut d = ducker(threshold, amount);
            let gain = settled_gain(&mut d, threshold + amount);
            let reduction = -lin_to_db(gain);
            assert!(
                (reduction - amount).abs() < 0.2,
                "a key {amount} dB over a {threshold} dB threshold reduced by {reduction}, \
                 not {amount}"
            );
        }
    }

    /// Half way up is half the duck, which is what makes the control predictable.
    #[test]
    fn the_duck_tracks_the_key_between_the_threshold_and_full_depth() {
        let mut d = ducker(-40.0, 12.0);
        let reduction = -lin_to_db(settled_gain(&mut d, -34.0));
        assert!(
            (reduction - 6.0).abs() < 0.2,
            "a key 6 dB over the threshold reduced by {reduction}, not 6"
        );
    }

    /// Below the threshold the wet is untouched, bit for bit.
    #[test]
    fn a_key_under_the_threshold_leaves_the_wet_alone() {
        let mut d = ducker(-30.0, 12.0);
        let key = db_to_lin(-50.0);
        for _ in 0..1000 {
            assert_eq!(d.process_sample(0.7, -0.4, key, key), (0.7, -0.4));
        }
    }

    /// However loud the source, the wet never falls further than the amount asked for.
    #[test]
    fn the_duck_never_goes_deeper_than_the_amount() {
        let mut d = ducker(-40.0, 6.0);
        let reduction = -lin_to_db(settled_gain(&mut d, 0.0));
        assert!(
            (reduction - 6.0).abs() < 0.01,
            "a full-scale key over a -40 dB threshold reduced by {reduction}, not 6"
        );
    }

    /// Zero amount is the off switch, so there is no separate bypass.
    #[test]
    fn an_amount_of_zero_passes_the_wet_through_untouched() {
        let mut d = ducker(-60.0, BYPASS_AMOUNT_DB);
        for _ in 0..1000 {
            assert_eq!(d.process_sample(0.7, -0.4, 1.0, 1.0), (0.7, -0.4));
        }
        assert_eq!(d.gain(), 1.0);
    }

    /// The point of the whole module: the wet comes back when the source stops.
    #[test]
    fn the_wet_returns_once_the_key_stops() {
        let mut d = ducker(-40.0, 12.0);
        d.set_release_ms(100.0, SR);
        let ducked = settled_gain(&mut d, 0.0);
        assert!(ducked < 0.3, "a full-scale key only ducked to {ducked}");

        for _ in 0..(SR as usize / 2) {
            d.process_sample(1.0, 1.0, 0.0, 0.0);
        }
        assert!(
            d.gain() > 0.999,
            "half a second of silence left the wet at {}",
            d.gain()
        );
    }

    /// The attack is instant, which is a decision rather than an accident.
    ///
    /// Without this the module header claims an instant attack and nothing checks it:
    /// giving the detector a 5 ms attack left every other test here passing, because they
    /// all let the detector settle first. The room has to be cleared by the transient
    /// that needs it, so the duck must be at full depth on the sample the source arrives.
    #[test]
    fn the_duck_engages_on_the_very_first_sample_of_the_source() {
        let mut d = ducker(-40.0, 12.0);
        let (l, r) = d.process_sample(1.0, 1.0, 1.0, 1.0);
        let reduction = -lin_to_db(d.gain());
        assert!(
            (reduction - 12.0).abs() < 0.01,
            "one full-scale sample reduced by {reduction}, not the full 12"
        );
        assert_eq!((l, r), (d.gain(), d.gain()));
    }

    /// A release shorter than the floor is clamped, not honoured.
    #[test]
    fn the_release_cannot_be_set_short_enough_to_follow_the_waveform() {
        let mut fast = ducker(-40.0, 12.0);
        fast.set_release_ms(0.0, SR);
        let mut floored = ducker(-40.0, 12.0);
        floored.set_release_ms(MIN_RELEASE_MS, SR);

        // A 50 Hz key: the case the floor exists for. With the same release the two
        // detectors must agree exactly.
        let mut worst: f32 = 0.0;
        for i in 0..SR as usize / 10 {
            let key = (i as f32 * std::f32::consts::TAU * 50.0 / SR).sin();
            let (a, _) = fast.process_sample(1.0, 1.0, key, key);
            let (b, _) = floored.process_sample(1.0, 1.0, key, key);
            worst = worst.max((a - b).abs());
        }
        assert!(
            worst < 1e-6,
            "a zero release differed from the floor by {worst}"
        );
    }
}
