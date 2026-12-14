//! Extra output pickups on a delay line, and the pattern that places them.
//!
//! A tap here is a read position that is **heard and never recirculated**. The delay
//! already had one of these: `set_offsets_ms` moves the output tap away from the
//! feedback tap, which is why offsetting a channel shifts the whole repeat train later
//! without changing its spacing. Multi-tap is that mechanism repeated rather than a new
//! one, and the distinction is what keeps it cheap: the feedback tap stays where it was,
//! the loop length is unchanged, and nothing about stability is in question. A tap
//! matrix where every tap also fed back would be a different network with a different
//! stability criterion — see R75, which is deliberately not this.
//!
//! **A tap may be given a share of the feedback bus** (`Tap::send`), which is the one
//! exception and the reason the sentence above says heard rather than only heard. The
//! shares are normalised against the base read, so a round trip still sums to the
//! Feedback value however many taps send and whatever they are set to: the stability
//! criterion is the one the delay always had. That is what separates this from R75 —
//! not the number of taps in the bus, but that nobody can ask the bus for more than it
//! has. The reasoning is ADR-0043, the sound it exists for is R72, and the price is
//! that the base read gives up part of its share, so a sending pattern has a quieter
//! first repeat.
//!
//! Positions are multiples of the base delay time, not milliseconds. A tap at 2.0 sits
//! one delay behind the first repeat whatever the base time is, so the pattern survives
//! a Range change and follows tempo sync without knowing either exists.
//!
//! Taps are not level-normalised, and the FDN's lines are. The difference is what the
//! sum means: the network's lines overlap into one wash, so adding a line and keeping
//! the loudness the same is right, while taps are discrete echoes, and adding an echo
//! should add an echo rather than quieten the first one. `Decay` is what keeps the train
//! in proportion.

use crate::util::db_to_lin;

/// The most taps a line can have.
///
/// Four, and the cost is the reason: every tap is a cubic read, so a stereo delay at the
/// maximum does eight of them a sample on top of the two the feedback needs. Dogfooding
/// asked for four a side and four is also where a train stops reading as echoes.
pub const MAX_TAPS: usize = 4;

/// One output pickup.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tap {
    /// Where to read, as a multiple of the base delay time added to the output tap.
    /// Zero is the tap the delay has always had.
    pub spacing: f32,
    /// Linear gain for this tap.
    pub gain: f32,
    /// Where it sits when the image is made by the taps: -1 hard left, +1 hard right.
    /// What a tap does with this depends on Spread — see `StereoDelay::set_tap_spread`.
    pub pan: f32,
    /// How much of this tap goes back into the feedback bus, rather than only to the
    /// output. Zero is a tap in the sense above, heard and never recirculated.
    ///
    /// Independent of `gain`, which is this tap's output level: the PCM70 trims its
    /// first tap at the output and still feeds it back whole, so one number cannot serve
    /// both. The sends are shares rather than gains — see `StereoDelay::set_taps` for
    /// what they are normalised against and why the loop length does not move.
    pub send: f32,
}

impl Default for Tap {
    fn default() -> Self {
        Self {
            spacing: 0.0,
            gain: 1.0,
            pan: 0.0,
            send: 0.0,
        }
    }
}

/// Equal-power pan gains for a position in `-1..=1`.
///
/// Equal power rather than linear, so a tap walking across the field keeps its loudness
/// instead of dipping in the middle.
#[inline]
pub fn pan_gains(pan: f32) -> (f32, f32) {
    let angle = (pan.clamp(-1.0, 1.0) + 1.0) * std::f32::consts::FRAC_PI_4;
    (angle.cos(), angle.sin())
}

/// The tap pattern one axis at a time: how many, how far apart, how fast they fall away.
///
/// A spine rather than three independent settings exposed raw, for the reason the other
/// macros here give: the interesting patterns are a curve through this space, and a user
/// asked for four times three numbers will mostly produce patterns that are not.
#[derive(Clone, Copy, Debug)]
pub struct TapSpine {
    count: usize,
    spacing: f32,
    decay_db: f32,
}

impl Default for TapSpine {
    fn default() -> Self {
        Self {
            count: 1,
            spacing: 1.0,
            decay_db: 3.0,
        }
    }
}

impl TapSpine {
    pub fn new(count: usize, spacing: f32, decay_db: f32) -> Self {
        Self {
            count: count.clamp(1, MAX_TAPS),
            spacing: spacing.max(0.0),
            decay_db: decay_db.max(0.0),
        }
    }

    pub fn count(&self) -> usize {
        self.count
    }

    /// The taps this spine describes, lowest index first.
    ///
    /// Tap zero is always at spacing zero and unity gain, so a count of one is exactly
    /// the delay as it was before taps existed — the whole pattern grows out of the tap
    /// that was already there rather than replacing it.
    ///
    /// Pans alternate because that is the multi-tap sound worth having by default: a
    /// train that bounces. They are a plain `-1`/`+1` rather than a rotation through the
    /// field, so a pattern that wants a centre tap sets `Tap::pan` itself; the spine is
    /// the common case, not the only reachable one. The PCM70 layout R72 is after wants
    /// exactly that — two hard taps and a centre one — which is why `Tap` is public and
    /// `set_taps` takes a slice rather than a spine.
    pub fn taps(&self) -> [Tap; MAX_TAPS] {
        let mut out = [Tap::default(); MAX_TAPS];
        for (k, tap) in out.iter_mut().enumerate() {
            *tap = Tap {
                spacing: k as f32 * self.spacing,
                gain: db_to_lin(-self.decay_db * k as f32),
                pan: if k % 2 == 0 { -1.0 } else { 1.0 },
                // The spine sends nothing. A sending tap changes what circulates, and
                // the patterns worth reaching that way are layouts rather than trains —
                // the PCM70's two-into-the-bus among them — so they are set tap by tap.
                // R72 has the measurement; this keeps the spine's trains as they were.
                send: 0.0,
            };
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::util::lin_to_db;

    /// The property the whole design rests on: adding taps cannot change what the delay
    /// already did, because tap zero is the tap that was always there.
    #[test]
    fn tap_zero_is_the_tap_the_delay_already_had() {
        for count in 1..=MAX_TAPS {
            for decay in [0.0, 3.0, 12.0] {
                let taps = TapSpine::new(count, 1.0, decay).taps();
                assert_eq!(taps[0].spacing, 0.0);
                assert_eq!(taps[0].gain, 1.0);
            }
        }
    }

    /// Spacing is a multiple of the base time, and the train is even.
    #[test]
    fn the_train_is_evenly_spaced_in_multiples_of_the_base_time() {
        let taps = TapSpine::new(4, 1.5, 0.0).taps();
        let spacings: Vec<f32> = taps.iter().map(|t| t.spacing).collect();
        assert_eq!(spacings, vec![0.0, 1.5, 3.0, 4.5]);
    }

    /// Each tap is Decay below the one before it, which is what keeps a long train in
    /// proportion without a level control per tap.
    #[test]
    fn each_tap_falls_the_same_number_of_decibels_below_the_last() {
        let taps = TapSpine::new(4, 1.0, 4.0).taps();
        for k in 1..MAX_TAPS {
            let step = lin_to_db(taps[k - 1].gain) - lin_to_db(taps[k].gain);
            assert!(
                (step - 4.0).abs() < 1e-4,
                "tap {k} sits {step} dB below tap {}, not 4",
                k - 1
            );
        }
    }

    /// Alternating, so the default pattern bounces rather than piling up on one side.
    #[test]
    fn successive_taps_face_opposite_sides() {
        let taps = TapSpine::new(4, 1.0, 0.0).taps();
        for k in 1..MAX_TAPS {
            assert_eq!(
                taps[k].pan,
                -taps[k - 1].pan,
                "tap {k} faces the same side as tap {}",
                k - 1
            );
        }
    }

    /// Equal power: a tap keeps its loudness as it crosses, and the ends are hard.
    #[test]
    fn panning_a_tap_across_the_field_holds_its_loudness() {
        assert_eq!(pan_gains(-1.0), (1.0, 0.0));
        let (l, r) = pan_gains(1.0);
        assert!(l.abs() < 1e-6 && (r - 1.0).abs() < 1e-6);
        for step in 0..=20 {
            let (l, r) = pan_gains(-1.0 + step as f32 / 10.0);
            let power = l * l + r * r;
            assert!((power - 1.0).abs() < 1e-5, "power was {power}");
        }
    }

    /// A count outside the range is clamped, not wrapped or panicked on.
    #[test]
    fn the_count_is_clamped_to_what_a_line_can_carry() {
        assert_eq!(TapSpine::new(0, 1.0, 0.0).count(), 1);
        assert_eq!(TapSpine::new(99, 1.0, 0.0).count(), MAX_TAPS);
    }
}
