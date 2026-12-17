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
//! has. The reasoning is `README.md`, the sound it exists for is R72, and the price is
//! that the base read gives up part of its share, so a sending pattern has a quieter
//! first repeat.
//!
//! Positions are multiples of the base delay time, not milliseconds. A tap at 2.0 sits
//! one delay behind the first repeat whatever the base time is, so the pattern survives
//! a Range change and follows tempo sync without knowing either exists.
//!
//! **Spacing is signed, and the negative half is where the loop is the whole pattern**
//! (`README.md`). Forwards, the taps fill the time after the first repeat and the loop is
//! the step between repeats. Backwards, they fill the time before it: the base read is
//! the end of the pattern rather than its start, so the lap is the pattern and repeating
//! the lap repeats the figure instead of averaging it into a wash. That is the PCM70's
//! Circular Delays, and it is one axis rather than a second layout, because the only
//! difference between a train and a circle is which side of the base read the pickups
//! sit on. R72 has the measurement.
//!
//! **A tap may sweep on its own, and that changes what a tap is.** `depth_scale` and
//! `phase_turns` give each pickup its own excursion and its own place in the oscillator's
//! cycle, which is what a tri-chorus is described by: three voices at 120 degrees, each
//! with its own depth trimmer, and no device has ever had a mix control for them.
//!
//! One bucket-brigade line cannot do that. Its taps are positions along one chain driven
//! by one clock, so modulating the clock scales every tap's delay by the same factor and
//! they can no more disagree about depth than two marks on a ruler can disagree about
//! length. A Dytronics-style tri-chorus has *three* BBDs, each with its own clock. So
//! giving the taps their own sweeps stops modelling pickups on one machine and starts
//! modelling several machines fed from one input — which is exactly what those units are,
//! and is why reading them off one delay line costs nothing in fidelity: parallel devices
//! given the same input have the same history to read from, and a buffer is that history.
//!
//! The sweep is an output-side property. A tap's **send** reads at the base sweep however
//! this tap is set, because the feedback bus carries what circulates, and what circulates
//! must not depend on how deep a voice happens to be swinging. That boundary is what lets
//! a voice be added without reopening the bus's stability argument.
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
    /// How much of this tap leaves its own delay entirely, for a caller holding more than
    /// one to put somewhere else.
    ///
    /// Normalised against [`Tap::send`] and the base read in the same sum, so this is a
    /// **share of the same budget** rather than a gain on top of it: raising it takes
    /// from what circulates here and gives it to whoever reads the cross bus. That is the
    /// whole of why two delays wired to each other's cross bus cannot run away where two
    /// wired output-to-input can — the column sums of the pair's feedback matrix are still
    /// the Feedback value, so the round trip is too (`README.md`).
    ///
    /// Zero, and the delay is exactly the one it was before this field existed.
    pub cross: f32,
    /// How deep this tap's own sweep is, as a share of the delay's modulation depth.
    ///
    /// One is the depth the delay was given, and is what every tap used to get. Zero is a
    /// pickup that does not move while the others do.
    pub depth_scale: f32,
    /// Where this tap reads the shared oscillator, in turns, on top of its channel's own
    /// offset. A third of a turn is the tri-chorus relationship.
    pub phase_turns: f32,
}

impl Default for Tap {
    fn default() -> Self {
        Self {
            spacing: 0.0,
            gain: 1.0,
            pan: 0.0,
            send: 0.0,
            cross: 0.0,
            depth_scale: 1.0,
            phase_turns: 0.0,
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

/// The tap pattern one axis at a time: how many, how far apart (signed), how fast they
/// fall away.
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
    /// `spacing` is signed: positive fills the time after the first repeat, negative
    /// fills the time before it, and the pattern is the lap (`README.md`).
    pub fn new(count: usize, spacing: f32, decay_db: f32) -> Self {
        Self {
            count: count.clamp(1, MAX_TAPS),
            spacing,
            decay_db: decay_db.max(0.0),
        }
    }

    pub fn count(&self) -> usize {
        self.count
    }

    /// Where tap `k` faces.
    ///
    /// Forwards, the taps alternate from tap zero, which faces left: the train bounces
    /// from the first repeat onward. Backwards, the alternation is in the order the taps
    /// are *heard* — which is reverse index order — and tap zero sits in the centre,
    /// because backwards it is the last arrival of the lap rather than the first. A lap
    /// that ends in the middle is what makes the pattern read as a circle instead of as a
    /// train that happens to be reversed.
    ///
    /// Guarded arithmetic because `taps` fills the whole array whatever the count is,
    /// and the caller slices: a tap past the count has no place in the order.
    fn pan_of(&self, k: usize) -> f32 {
        if self.spacing >= 0.0 {
            if k % 2 == 0 {
                -1.0
            } else {
                1.0
            }
        } else if k == 0 {
            0.0
        } else if (self.count.saturating_sub(1).saturating_sub(k)) % 2 == 0 {
            1.0
        } else {
            -1.0
        }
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
                pan: self.pan_of(k),
                // The spine sends nothing. A sending tap changes what circulates, and
                // the patterns worth reaching that way are layouts rather than trains —
                // the PCM70's two-into-the-bus among them — so they are set tap by tap.
                // R72 has the measurement; this keeps the spine's trains as they were.
                send: 0.0,
                // And it sweeps every tap alike, for the same reason: this spine lays out
                // a repeat train, where one medium carries every echo and they cannot
                // disagree about depth. Voices are the case that can, and they are set
                // tap by tap too.
                ..Tap::default()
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

    /// Backwards, the pattern fills the time before the first repeat, so the base read is
    /// the end of the lap. The figures are the PCM70's, as three taps 292 ms apart on an
    /// 876 ms base: the arrivals have to be the multiples of a third, counted back.
    #[test]
    fn a_backward_spacing_puts_the_pattern_before_the_base_read() {
        let taps = TapSpine::new(3, -1.0 / 3.0, 0.0).taps();
        let positions: Vec<f32> = taps[..3].iter().map(|t| 1.0 + t.spacing).collect();
        for (got, want) in positions.iter().zip([1.0, 2.0 / 3.0, 1.0 / 3.0]) {
            assert!((got - want).abs() < 1e-6, "{positions:?}");
        }
    }

    /// The lap has to end in the middle, or a repeat of it is a train that bounces back
    /// rather than a figure that comes round.
    #[test]
    fn a_backward_pattern_bounces_in_the_order_it_is_heard_and_lands_centre() {
        let taps = TapSpine::new(3, -1.0 / 3.0, 0.0).taps();
        // Heard as 1/3, 2/3, then the base read: right, left, centre.
        assert_eq!(taps[2].pan, 1.0, "the first arrival is not hard right");
        assert_eq!(taps[1].pan, -1.0, "the second arrival is not hard left");
        assert_eq!(taps[0].pan, 0.0, "the lap does not end in the centre");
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
