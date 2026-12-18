//! Two things the source does to the wet, from one follower on the input.
//!
//! Ducking steps the wet back while the source plays. Swell shortens the decay while it
//! plays, so the tail opens out after the note instead of arriving at full length. They
//! were filed as separate tickets and are separate effects — one moves level and leaves
//! the tail alone, the other moves the tail and leaves level alone — but they ask the
//! input exactly the same question, so they share the detector, the threshold and the
//! release, and this module is named for the question rather than for either answer.
//!
//! The second is called Swell rather than bloom, because `regions`
//! already has a landmark named Bloom — "sparse early, dense late: the wash arrives
//! after the first echoes". That is a fixed shape in the density space and this is an
//! envelope following the input, so a window showing both would be offering one word
//! for two things, one of which the map can navigate to and the other of which it
//! cannot.
//!
//! The case dogfooding made is that the larger reverbs take over. A tail long enough to
//! be worth having is long enough to sit on top of the next phrase, and the usual fix —
//! turning the reverb down — buys the phrase back by giving up the tail that was the
//! point. Ducking separates the two: full wet in the gaps, less of it while the source is
//! there.
//!
//! The key is the dry input, not the wet. This is the same choice the gate makes, and for
//! the same reason: keyed on itself, a ducker follows the tail's own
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

use crate::primitives::envelope::Envelope;
use crate::util::{db_to_lin, lin_to_db};

/// The shortest release on offer, in milliseconds.
///
/// A floor rather than a taste. The detector is a rectified peak follower, so a release
/// shorter than a cycle of the lowest key content lets the envelope ripple at the key's
/// own frequency; the gain then follows the waveform instead of the level, which is
/// distortion rather than ducking. Twenty milliseconds is eight cycles of 400 Hz and one
/// of 50 Hz.
pub const MIN_RELEASE_MS: f32 = 20.0;

/// The amount at and below which ducking does nothing at all, in decibels.
pub const BYPASS_AMOUNT_DB: f32 = 0.0;

/// How far over the threshold the key must sit for swell to reach its full depth.
///
/// Fixed, where the duck's equivalent span is its own Amount. The duck can borrow its
/// amount as the span because both are levels in decibels; swell's amount is a
/// proportion of the decay, which is not a distance above a threshold and so cannot
/// also be one.
pub const SWELL_SPAN_DB: f32 = 12.0;

/// The shortest the decay can be scaled to, as a fraction of the setting.
///
/// A decay of zero is not a reverb with a short tail, it is no reverb: the network stops
/// ringing and the swell has nothing to open out into.
pub const MIN_DECAY_SCALE: f32 = 0.1;

#[derive(Clone, Debug)]
pub struct Dynamics {
    detector: Envelope,
    threshold_db: f32,
    amount_db: f32,
    swell: f32,
    gain: f32,
    decay_scale: f32,
}

impl Dynamics {
    pub fn new(sample_rate: f32) -> Self {
        Self {
            // Instant attack: see the module header.
            detector: Envelope::new(0.0, MIN_RELEASE_MS * 1e-3, sample_rate),
            threshold_db: -30.0,
            amount_db: BYPASS_AMOUNT_DB,
            swell: 0.0,
            gain: 1.0,
            decay_scale: 1.0,
        }
    }

    pub fn prepare(&mut self, sample_rate: f32) {
        self.set_release_ms(MIN_RELEASE_MS, sample_rate);
        self.reset();
    }

    pub fn reset(&mut self) {
        self.detector.reset();
        self.gain = 1.0;
        self.decay_scale = 1.0;
    }

    pub fn set_threshold_db(&mut self, db: f32) {
        self.threshold_db = db;
    }

    pub fn set_amount_db(&mut self, db: f32) {
        self.amount_db = db.max(BYPASS_AMOUNT_DB);
    }

    /// How much of the decay the source takes away, from 0 (none) to 1.
    pub fn set_swell(&mut self, swell: f32) {
        self.swell = swell.clamp(0.0, 1.0);
    }

    /// What to multiply the decay setting by, this block.
    ///
    /// One while the source is quiet, so a swell of any depth leaves the tail exactly as
    /// set once the note has gone — which is the point of it.
    pub fn decay_scale(&self) -> f32 {
        self.decay_scale
    }

    pub fn set_release_ms(&mut self, ms: f32, sample_rate: f32) {
        self.detector
            .set_times(0.0, ms.max(MIN_RELEASE_MS) * 1e-3, sample_rate);
    }

    /// The gain currently applied to the wet, for a meter. One, when nothing is ducked.
    pub fn gain(&self) -> f32 {
        self.gain
    }

    /// What the detector is hearing, as a linear amplitude, for a meter.
    ///
    /// The key the threshold is compared against, so a panel drawing this beside the
    /// threshold is showing the comparison the ducker itself makes.
    #[inline]
    pub fn key_level(&self) -> f32 {
        self.detector.value()
    }

    /// Duck one stereo sample of wet, keyed on one stereo sample of dry.
    ///
    /// The detector is the key pair's peak and the gain is shared, as everywhere else
    /// here: a per-channel duck would move the image whenever one side of the source was
    /// louder.
    #[inline]
    pub fn process_sample(&mut self, l: f32, r: f32, key_l: f32, key_r: f32) -> (f32, f32) {
        let env = self.detector.follow(key_l.abs().max(key_r.abs()));

        // The bypass stops at the gain, not at the detector, as the gate's does and for
        // the reason given there: the key is what a threshold is set against.
        if self.amount_db <= BYPASS_AMOUNT_DB && self.swell <= 0.0 {
            self.gain = 1.0;
            self.decay_scale = 1.0;
            return (l, r);
        }
        let over = lin_to_db(env) - self.threshold_db;

        // Clamped at both ends: below the threshold there is nothing to duck, and above
        // Amount the reduction stops rather than running away with a loud source.
        let reduction = over.clamp(0.0, self.amount_db);
        self.gain = db_to_lin(-reduction);

        // The same distance over the threshold, read against a fixed span rather than
        // against Amount, and floored so the network never stops ringing.
        let open = (over / SWELL_SPAN_DB).clamp(0.0, 1.0);
        self.decay_scale = (1.0 - self.swell * open).max(MIN_DECAY_SCALE);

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
    fn settled_gain(ducker: &mut Dynamics, key_db: f32) -> f32 {
        let key = db_to_lin(key_db);
        for _ in 0..(SR as usize / 2) {
            ducker.process_sample(1.0, 1.0, key, key);
        }
        ducker.gain()
    }

    fn ducker(threshold_db: f32, amount_db: f32) -> Dynamics {
        let mut d = Dynamics::new(SR);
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
    /// A bypassed ducker still hears, for the gate's reason and tested the gate's way.
    #[test]
    fn the_key_still_reads_while_the_ducker_is_bypassed() {
        let mut d = ducker(-30.0, BYPASS_AMOUNT_DB);
        let level = db_to_lin(-12.0);
        for k in 0..(SR as usize / 10) {
            let s = if k % 2 == 0 { level } else { -level };
            let (l, r) = d.process_sample(s, -s, s, -s);
            assert_eq!((l, r), (s, -s), "a bypassed ducker touched the wet");
        }
        let key_db = lin_to_db(d.key_level());
        assert!(
            (key_db + 12.0).abs() < 0.5,
            "the key read {key_db} dB where the source was at -12 dB"
        );
        assert_eq!(d.gain(), 1.0);
        assert_eq!(d.decay_scale(), 1.0);
    }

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

    /// Swell takes the decay away while the source plays, by the depth asked for.
    #[test]
    fn swell_shortens_the_decay_while_the_source_plays() {
        for depth in [0.25f32, 0.5, 0.75] {
            let mut d = ducker(-40.0, BYPASS_AMOUNT_DB);
            d.set_swell(depth);
            // A key the full span over the threshold, which is where swell is full.
            settled_gain(&mut d, -40.0 + SWELL_SPAN_DB);
            assert!(
                (d.decay_scale() - (1.0 - depth)).abs() < 0.01,
                "a swell of {depth} scaled the decay to {}, not {}",
                d.decay_scale(),
                1.0 - depth
            );
        }
    }

    /// Half way up the span is half the swell, as for the duck.
    #[test]
    fn swell_tracks_the_key_across_its_span() {
        let mut d = ducker(-40.0, BYPASS_AMOUNT_DB);
        d.set_swell(1.0);
        settled_gain(&mut d, -40.0 + SWELL_SPAN_DB / 2.0);
        assert!(
            (d.decay_scale() - 0.5).abs() < 0.01,
            "half the span scaled the decay to {}, not 0.5",
            d.decay_scale()
        );
    }

    /// The whole point: the tail comes back to its full length after the note.
    #[test]
    fn the_decay_returns_to_its_setting_once_the_source_stops() {
        let mut d = ducker(-40.0, BYPASS_AMOUNT_DB);
        d.set_swell(0.8);
        settled_gain(&mut d, 0.0);
        assert!(d.decay_scale() < 0.25, "loud key left {}", d.decay_scale());

        for _ in 0..(SR as usize / 2) {
            d.process_sample(1.0, 1.0, 0.0, 0.0);
        }
        assert!(
            d.decay_scale() > 0.999,
            "half a second of silence left the decay at {}",
            d.decay_scale()
        );
    }

    /// However deep the swell and however loud the key, the network keeps ringing.
    #[test]
    fn the_decay_scale_never_falls_below_the_floor() {
        let mut d = ducker(-60.0, BYPASS_AMOUNT_DB);
        d.set_swell(1.0);
        settled_gain(&mut d, 0.0);
        assert!(
            (d.decay_scale() - MIN_DECAY_SCALE).abs() < 1e-6,
            "a full swell on a full-scale key scaled the decay to {}",
            d.decay_scale()
        );
    }

    /// They share a detector but not an effect, which is what makes them two controls.
    ///
    /// Without this, moving either law into the other would still pass everything above:
    /// each of those tests sets the control it is about and leaves the other at zero.
    #[test]
    fn ducking_moves_level_without_the_decay_and_swell_the_reverse() {
        let mut only_duck = ducker(-40.0, 12.0);
        settled_gain(&mut only_duck, 0.0);
        assert!(only_duck.gain() < 0.3, "the duck did nothing");
        assert_eq!(
            only_duck.decay_scale(),
            1.0,
            "ducking moved the decay as well as the level"
        );

        let mut only_swell = ducker(-40.0, BYPASS_AMOUNT_DB);
        only_swell.set_swell(0.9);
        settled_gain(&mut only_swell, 0.0);
        assert!(only_swell.decay_scale() < 0.2, "the swell did nothing");
        assert_eq!(
            only_swell.gain(),
            1.0,
            "swell moved the level as well as the decay"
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
