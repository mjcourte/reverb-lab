//! Multiplication by a carrier: tremolo, amplitude modulation and ring modulation as one
//! control.
//!
//! The three are the same arithmetic at different carrier offsets, and the offset is
//! [`RingMod::set_depth`]:
//!
//! ```text
//!     y = x * g,        g = (1 - depth) + depth * c,        c in -1 ..= 1
//! ```
//!
//! so the gain's mean over a cycle is `1 - depth` and its minimum is `1 - 2 depth`. That
//! makes the two landmarks arithmetic rather than taste. **The mean is the input that
//! survives**: at `depth = 1` the carrier is suppressed and nothing of the input tone is
//! left, only the pair of sidebands, which is ring modulation; below one the tone is still
//! there with sidebands around it, which is amplitude modulation. **The minimum is where
//! the carrier starts crossing zero**: `1 - 2 depth` changes sign at exactly
//! [`SIGN_CHANGE_DEPTH`], so below that the gain is an envelope and above it the signal
//! inverts for part of every cycle. One axis, two boundaries that fall out of the
//! expression, and no mode switch (ADR-0029, `README.md`).
//!
//! Which of the three names a setting has earned is [`region`], and it takes the rate as
//! well, because the first boundary is a rate and not a depth: an envelope moving below
//! [`PITCH_FLOOR_HZ`] is heard as the level changing, and the same envelope above it is
//! heard as new partials. `--bin sidebands` is where that is measured rather than asserted.
//!
//! **The carrier is read once per sample, and that is why this is a second block rather
//! than a wider range on [`crate::Tremolo`].** `README.md` carries the argument; the short
//! form is that the tremolo reads its oscillator four times a block and interpolates
//! between, which is right for a rate whose cycle is hundreds of blocks long and nonsense
//! for one whose cycle is shorter than a block, and that its shipped `set_depth` promises
//! a gain inside `1 - depth ..= 1` — a promise a carrier through zero exists to break.
//!
//! **Nothing here band-limits the product.** Multiplying two signals puts energy at the
//! sum of their frequencies, and a sum above Nyquist folds back as a partial that is not
//! related to either. That is inherent to the structure and is left in rather than
//! oversampled away, because at the settings this is played at the folded energy stays
//! far enough down to be the sound rather than a fault; where it stops doing so is a
//! table in `--bin sidebands` and not a sentence here.

use crate::primitives::lfo::{Lfo, LfoShape};

/// Fastest carrier the control offers, in hertz.
///
/// The clangorous end. Past a few kilohertz the sum component folds for any input with
/// top on it, so the extra range would buy settings that are mostly their own aliasing;
/// `--bin sidebands` is the figure that put the ceiling here.
pub const MAX_CARRIER_HZ: f32 = 4_000.0;

/// Where the gain stops being an envelope and starts changing sign.
///
/// `g` bottoms out at `1 - 2 depth`, so this is the depth at which it first reaches zero,
/// and it is a half rather than a tuned number. Below it the carrier never inverts the
/// signal and the effect is an envelope however fast it runs; above it the signal is
/// turned over for part of every cycle, which is what the ear calls ring modulation.
pub const SIGN_CHANGE_DEPTH: f32 = 0.5;

/// Where a rate stops being heard as movement and starts being heard as pitch, in hertz.
///
/// The bottom of hearing, and the same figure as [`crate::effects::tremolo::MAX_RATE_HZ`]
/// for the same reason rather than by coincidence: below it the two sidebands sit so close
/// to the input that no ear separates them from it, so what is left to hear is the
/// envelope. The constant is repeated rather than shared because the two blocks are
/// siblings and neither is built on the other.
pub const PITCH_FLOOR_HZ: f32 = 20.0;

/// Which of the three names a carrier setting has earned.
///
/// Volumes in the `(rate, depth)` plane rather than settings, the way
/// [`crate::instrument::regions`] treats the network's named rooms: the control is
/// continuous and these are places on it. A name is only worth printing if it measures
/// differently from its neighbours, which is `--bin sidebands`'s first table.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Region {
    /// Below the pitch floor: the gain is heard as the level moving.
    Tremolo,
    /// Above it, and the gain never changes sign: the input tone with sidebands around it.
    Amplitude,
    /// Above it, and the gain changes sign: the input tone gone, the sidebands left.
    Ring,
}

impl Region {
    /// What a panel prints.
    pub const fn label(self) -> &'static str {
        match self {
            Self::Tremolo => "Tremolo",
            Self::Amplitude => "AM",
            Self::Ring => "Ring",
        }
    }
}

/// The region a carrier rate and depth stand in.
///
/// The rate is asked first, because a depth past [`SIGN_CHANGE_DEPTH`] at two hertz is a
/// tremolo that flips polarity on the way past silence, and calling that ring modulation
/// would be naming the arithmetic instead of the sound.
pub fn region(carrier_hz: f32, depth: f32) -> Region {
    if carrier_hz < PITCH_FLOOR_HZ {
        Region::Tremolo
    } else if depth <= SIGN_CHANGE_DEPTH {
        Region::Amplitude
    } else {
        Region::Ring
    }
}

/// A carrier on the signal's gain, stereo-linked except for a phase offset.
#[derive(Clone, Debug)]
pub struct RingMod {
    lfo: Lfo,
    depth: f32,
    stereo_phase_turns: f32,
    carrier_hz: f32,
    sample_rate: f32,
}

impl RingMod {
    pub fn new(sample_rate: f32) -> Self {
        Self {
            lfo: Lfo::new(0.0, sample_rate),
            depth: 0.0,
            stereo_phase_turns: 0.0,
            carrier_hz: 0.0,
            sample_rate,
        }
    }

    pub fn prepare(&mut self, sample_rate: f32) {
        self.sample_rate = sample_rate;
        self.lfo.set_rate(self.carrier_hz, sample_rate);
    }

    pub fn reset(&mut self) {
        self.lfo.reset();
    }

    /// How far along the axis the carrier sits, `0` to `1`.
    ///
    /// Zero is a wire — [`Self::process_in_place`] returns without touching the buffers.
    /// [`SIGN_CHANGE_DEPTH`] is where the gain first reaches zero, and one is a carrier
    /// swinging the whole way through it with none of the input tone left.
    ///
    /// There is no separate dry/wet blend, and there is no room for one: blending `x`
    /// against `x * g` at `m` gives `(1 - m depth) + m depth * c`, which is this control
    /// again at `m * depth`. A Mix knob here would be a second copy of this one, which is
    /// what `a_blend_against_the_dry_is_this_control_again` holds it to.
    pub fn set_depth(&mut self, depth: f32) {
        self.depth = depth.clamp(0.0, 1.0);
    }

    pub fn depth(&self) -> f32 {
        self.depth
    }

    /// The carrier frequency, in hertz. Clamped to [`MAX_CARRIER_HZ`].
    pub fn set_carrier_hz(&mut self, hz: f32) {
        self.carrier_hz = hz.clamp(0.0, MAX_CARRIER_HZ);
        self.lfo.set_rate(self.carrier_hz, self.sample_rate);
    }

    pub fn carrier_hz(&self) -> f32 {
        self.carrier_hz
    }

    /// Which of the three names this setting has earned. See [`region`].
    pub fn region(&self) -> Region {
        region(self.carrier_hz, self.depth)
    }

    /// Stand on one of the three named carrier shapes.
    pub fn set_shape(&mut self, shape: LfoShape) {
        self.lfo.set_shape(shape);
    }

    /// Move along the shape axis: `-1` triangle, `0` sine, `+1` square.
    ///
    /// At audio rate this is a timbre control and not a sweep shape. A sine carrier puts
    /// energy at the sum and the difference and nowhere else; everything to either side of
    /// it has harmonics of its own, and each of those brings a sideband pair with it. It
    /// is also what decides when the folding starts, since the harmonics reach Nyquist
    /// long before the fundamental does.
    pub fn set_shape_axis(&mut self, position: f32) {
        self.lfo.set_shape_axis(position);
    }

    pub fn shape_axis(&self) -> f32 {
        self.lfo.shape_axis()
    }

    /// How asymmetric the carrier's cycle is, `-1` to `1`.
    pub fn set_skew(&mut self, skew: f32) {
        self.lfo.set_skew(skew);
    }

    /// Move the carrier's baseline without widening its excursion, `-1` to `1`.
    ///
    /// Not a second copy of [`Self::set_depth`], though both move the gain's mean. Depth
    /// scales the whole carrier about the dry signal and so decides how much of the input
    /// tone survives; bias leans the carrier's dwell towards one end while pinning both of
    /// its peaks, so the tone survives as much as it did and the sidebands change their
    /// balance instead.
    pub fn set_bias(&mut self, bias: f32) {
        self.lfo.set_bias(bias);
    }

    /// Blend filtered noise into the carrier, `0` to `1`.
    ///
    /// The noise is wow-and-flutter slow whatever the carrier is doing, so at audio rate
    /// this is not a detune: it is a carrier whose amplitude collapses and recovers at
    /// random, which is an oscillator on a failing supply. A blend and not a sum, so the
    /// bound on the gain survives it.
    pub fn set_jitter(&mut self, jitter: f32) {
        self.lfo.set_jitter(jitter);
    }

    /// Phase offset of the right channel's carrier, in turns.
    ///
    /// At audio rate this reads as width rather than as placement: the two channels get
    /// the same sidebands with different phases, which is what decorrelates them. Half a
    /// turn is the two carriers in opposition, and with a symmetric carrier that is the
    /// two wet signals inverted against each other — so a mono sum cancels the sidebands
    /// outright. That is a real setting with a real cost, and
    /// `half_a_turn_of_carrier_phase_cancels_in_mono` is where the cost is written down.
    pub fn set_stereo_phase(&mut self, turns: f32) {
        self.stereo_phase_turns = turns.rem_euclid(1.0);
    }

    pub fn stereo_phase(&self) -> f32 {
        self.stereo_phase_turns
    }

    /// The oscillator itself, for a caller that has to walk the carrier without running
    /// audio through it. [`crate::Tremolo::lfo`] is exposed for the same reason.
    pub fn lfo(&self) -> &Lfo {
        &self.lfo
    }

    /// Gain for a bipolar carrier reading.
    ///
    /// Public because a panel drawing the carrier has to ask the law rather than write it
    /// out again, and a picture built from its own idea of the law is the convincing one
    /// the first time the two disagree.
    #[inline(always)]
    pub fn gain_for(&self, carrier: f32) -> f32 {
        (1.0 - self.depth) + self.depth * carrier
    }

    /// Apply the carrier to one block, in place.
    ///
    /// At zero depth this returns without touching the buffers. That is a cost saving and
    /// nothing more: the gain law already reads exactly one there, so the loop would leave
    /// every sample alone to the last bit anyway. The promise worth making is the one in
    /// `zero_depth_leaves_every_sample_exactly_alone`, which holds down either path.
    pub fn process_in_place(&mut self, left: &mut [f32], right: &mut [f32]) {
        let n = left.len().min(right.len());
        if self.depth <= 0.0 || n == 0 {
            self.lfo.advance(n);
            return;
        }

        // Sides together is one evaluation rather than two, which is worth a branch here
        // because the carrier is the expensive part of the block — two transcendentals a
        // sample at the sine landmark and four at the square one — and an offset of zero
        // is where most settings sit. Cost only: `value_offset` is pure, so the general
        // path below would hand the two sides the same number at this setting anyway.
        if self.stereo_phase_turns == 0.0 {
            for k in 0..n {
                let g = self.gain_for(self.lfo.value());
                left[k] *= g;
                right[k] *= g;
                self.lfo.advance(1);
            }
            return;
        }

        let offset = self.stereo_phase_turns;
        for k in 0..n {
            left[k] *= self.gain_for(self.lfo.value());
            right[k] *= self.gain_for(self.lfo.value_offset(offset));
            self.lfo.advance(1);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::f32::consts::TAU;

    const SR: f32 = 48_000.0;

    /// A settled stretch of a tone through a carrier, both channels.
    fn run(ring: &mut RingMod, tone_hz: f32, n: usize) -> (Vec<f32>, Vec<f32>) {
        let mut l: Vec<f32> = (0..n)
            .map(|k| (TAU * tone_hz * k as f32 / SR).sin())
            .collect();
        let mut r = l.clone();
        ring.process_in_place(&mut l, &mut r);
        (l, r)
    }

    /// The gain this carrier produces over one cycle, sampled finely.
    fn gains(ring: &RingMod, steps: usize) -> Vec<f32> {
        (0..steps)
            .map(|k| ring.gain_for(ring.lfo().value_offset(k as f32 / steps as f32)))
            .collect()
    }

    fn setup(carrier_hz: f32, depth: f32) -> RingMod {
        let mut ring = RingMod::new(SR);
        ring.set_carrier_hz(carrier_hz);
        ring.set_depth(depth);
        ring
    }

    /// Off is off, to the last bit, so a session that never reaches the knob is a wire.
    #[test]
    fn zero_depth_leaves_every_sample_exactly_alone() {
        let mut ring = setup(400.0, 0.0);
        for _ in 0..16 {
            let (l, r) = run(&mut ring, 1_000.0, 128);
            let want: Vec<f32> = (0..128)
                .map(|k| (TAU * 1_000.0 * k as f32 / SR).sin())
                .collect();
            assert_eq!(l, want);
            assert_eq!(r, want);
        }
    }

    /// The two landmarks are the expression's own, not tuned numbers.
    ///
    /// `g` has mean `1 - depth` and minimum `1 - 2 depth`, so the depth at which it first
    /// reaches zero is exactly [`SIGN_CHANGE_DEPTH`] and the depth at which the input tone
    /// is wholly gone is exactly one. Both are read off the gain itself rather than
    /// assumed, because the whole design claim rests on them.
    #[test]
    fn the_gains_mean_and_floor_are_what_the_expression_says() {
        for depth in [0.0f32, 0.25, SIGN_CHANGE_DEPTH, 0.75, 1.0] {
            let ring = setup(400.0, depth);
            let g = gains(&ring, 4096);
            let mean = g.iter().sum::<f32>() / g.len() as f32;
            let floor = g.iter().copied().fold(f32::MAX, f32::min);
            assert!(
                (mean - (1.0 - depth)).abs() < 1e-3,
                "depth {depth} left a mean gain of {mean}, not {}",
                1.0 - depth
            );
            assert!(
                (floor - (1.0 - 2.0 * depth)).abs() < 1e-3,
                "depth {depth} bottomed at {floor}, not {}",
                1.0 - 2.0 * depth
            );
        }
    }

    /// Below the sign-change depth the gain is an envelope; above it the signal inverts.
    ///
    /// This is the AM/ring boundary stated as the thing that is audibly different, and it
    /// is checked either side of the constant rather than at it: at the constant itself
    /// the gain touches zero without passing it, which is the boundary and not either of
    /// the two things it divides.
    #[test]
    fn the_carrier_starts_changing_sign_at_exactly_half_depth() {
        let below = gains(&setup(400.0, SIGN_CHANGE_DEPTH - 0.01), 4096);
        assert!(
            below.iter().all(|&g| g >= 0.0),
            "the gain went negative below the sign-change depth"
        );
        let above = gains(&setup(400.0, SIGN_CHANGE_DEPTH + 0.01), 4096);
        assert!(
            above.iter().any(|&g| g < 0.0),
            "the gain never went negative above the sign-change depth"
        );
    }

    /// A dry/wet blend would be this control again, so there is not one.
    ///
    /// `x (1 - m) + m x g` with `g = (1 - d) + d c` is `x` times `(1 - m d) + m d c`,
    /// which is the gain law at depth `m d`. Checked over the cycle rather than argued,
    /// because the argument is what decides there is no Mix knob on the panel.
    #[test]
    fn a_blend_against_the_dry_is_this_control_again() {
        for (mix, depth) in [(0.5f32, 1.0f32), (0.25, 0.8), (0.75, 0.4)] {
            let blended = setup(400.0, depth);
            let shallower = setup(400.0, mix * depth);
            let steps = 1024;
            for k in 0..steps {
                let c = blended.lfo().value_offset(k as f32 / steps as f32);
                let blend = 1.0 - mix + mix * blended.gain_for(c);
                let direct = shallower.gain_for(c);
                assert!(
                    (blend - direct).abs() < 1e-6,
                    "mix {mix} at depth {depth} gave {blend}, not {direct}"
                );
            }
        }
    }

    /// Full depth leaves no trace of the input tone, which is what ring modulation means.
    ///
    /// Measured as the output's correlation with the input: the sidebands are at the sum
    /// and the difference and neither is the tone, so a suppressed carrier is a product
    /// that is orthogonal to what went into it. At half depth the tone is still there,
    /// which is the other half of the claim and the reason the two are one control.
    #[test]
    fn full_depth_suppresses_the_input_tone_and_half_depth_does_not() {
        let n = 1 << 15;
        let tone_hz = 1_000.0;
        let reference: Vec<f32> = (0..n)
            .map(|k| (TAU * tone_hz * k as f32 / SR).sin())
            .collect();
        let share = |depth: f32| {
            let mut ring = setup(300.0, depth);
            let (l, _) = run(&mut ring, tone_hz, n);
            let dot: f32 = l.iter().zip(&reference).map(|(a, b)| a * b).sum();
            let energy: f32 = reference.iter().map(|x| x * x).sum();
            dot / energy
        };
        let full = share(1.0);
        let half = share(SIGN_CHANGE_DEPTH);
        assert!(
            full.abs() < 0.01,
            "full depth left {full} of the input tone behind"
        );
        assert!(
            (half - 0.5).abs() < 0.02,
            "half depth left {half} of the input tone, not a half"
        );
    }

    /// Half a turn of carrier phase cancels in mono, and that is the cost of the setting.
    ///
    /// With a symmetric carrier the two sides get gains that are reflections of each other
    /// about the dry, so their sum is `2 x (1 - depth)` — the sidebands are gone and what
    /// is left is the surviving tone, which at full depth is nothing. A test rather than a
    /// comment because it is the one way to make this plugin disappear on a mono sum, and
    /// the panel's Stereo knob reaches it.
    #[test]
    fn half_a_turn_of_carrier_phase_cancels_in_mono() {
        let n = 1 << 14;
        let mut ring = setup(300.0, 1.0);
        ring.set_stereo_phase(0.5);
        let (l, r) = run(&mut ring, 1_000.0, n);
        let settled = 1_000..n;
        let worst = settled.map(|k| (l[k] + r[k]).abs()).fold(0.0f32, f32::max);
        assert!(worst < 1e-3, "the mono sum survived at {worst}");
    }

    /// Sides together is one gain, at every setting of the carrier's shape.
    ///
    /// Not a claim about the branch, which cannot be seen from here: `value_offset` is
    /// pure, so either path hands the two sides the same number at a zero offset. It is
    /// the promise the panel's Stereo knob rests on — at rest this plugin is mono-safe,
    /// and anything that gave a side a source of its own would break that silently.
    #[test]
    fn with_no_stereo_offset_the_two_channels_are_bit_identical() {
        let mut ring = setup(700.0, 0.9);
        ring.set_skew(0.3);
        ring.set_bias(0.4);
        for _ in 0..8 {
            let (l, r) = run(&mut ring, 1_000.0, 256);
            assert_eq!(l, r);
        }
    }

    /// The carrier moves within the block rather than across it.
    ///
    /// The whole reason this is not the tremolo with a wider range (`README.md`): a carrier
    /// whose cycle is shorter than a buffer has to be read per sample, and a block-rate
    /// read would alias it down to whatever the block length makes of it. At 1 kHz a
    /// 256-sample block holds five cycles, so the gain has to change sign inside one
    /// block several times over.
    #[test]
    fn the_carrier_is_read_per_sample_rather_than_per_block() {
        let mut ring = setup(1_000.0, 1.0);
        let n = 256;
        let mut l = vec![1.0f32; n];
        let mut r = vec![1.0f32; n];
        ring.process_in_place(&mut l, &mut r);
        let crossings = l.windows(2).filter(|w| w[0] * w[1] < 0.0).count();
        // Five cycles of a sine cross zero ten times, give or take where the block
        // starts; a block-rate read would give at most one.
        assert!(
            crossings >= 8,
            "the gain changed sign {crossings} times in a block holding five cycles"
        );
    }

    /// The region names are places on the axis, and each boundary is the one it claims.
    #[test]
    fn each_region_is_bounded_by_the_thing_it_is_named_for() {
        // Below the pitch floor the depth cannot buy a different name: the gain is still
        // heard as the level moving, whatever it does on the way past zero.
        assert_eq!(region(4.0, 0.2), Region::Tremolo);
        assert_eq!(region(4.0, 1.0), Region::Tremolo);
        // Above it the sign change is what separates the other two.
        assert_eq!(region(PITCH_FLOOR_HZ, SIGN_CHANGE_DEPTH), Region::Amplitude);
        assert_eq!(
            region(PITCH_FLOOR_HZ, SIGN_CHANGE_DEPTH + 0.01),
            Region::Ring
        );
        assert_eq!(region(MAX_CARRIER_HZ, 1.0), Region::Ring);
        // Three names, three labels, no two the same.
        let labels = [Region::Tremolo, Region::Amplitude, Region::Ring].map(Region::label);
        for (i, a) in labels.iter().enumerate() {
            assert!(!a.is_empty());
            assert!(!labels[..i].contains(a), "two regions print {a}");
        }
    }

    /// The carrier cannot be asked for a rate the oscillator would fold.
    #[test]
    fn the_carrier_stops_at_the_ceiling_it_declares() {
        let mut ring = RingMod::new(SR);
        ring.set_carrier_hz(MAX_CARRIER_HZ * 10.0);
        assert_eq!(ring.carrier_hz(), MAX_CARRIER_HZ);
        ring.set_carrier_hz(-5.0);
        assert_eq!(ring.carrier_hz(), 0.0);
    }
}
