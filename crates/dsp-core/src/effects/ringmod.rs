//! Multiplication by a carrier: tremolo, amplitude modulation and ring modulation as one
//! control.
//!
//! ```text
//!     y = x * g,        g = (1 - depth) + depth * c,        c in -1 ..= 1
//! ```
//!
//! The mean over a cycle is `1 - depth`, the share of the input tone that survives, and
//! the minimum is `1 - 2 depth`, which changes sign at [`SIGN_CHANGE_DEPTH`]. Both
//! landmarks fall out of the expression rather than being tuned, so the axis is one
//! control with no mode switch (ADR-0029). `README.md` carries the rest, including why
//! this is a second block rather than a wider range on [`crate::Tremolo`].
//!
//! Which of the three names a setting has earned is [`region`], and it takes the rate as
//! well: the first boundary is a rate, an envelope below [`PITCH_FLOOR_HZ`] being heard
//! as the level changing and the same envelope above it as new partials.
//!
//! **Nothing here band-limits the product.** A sum above Nyquist folds back as a partial
//! related to neither signal. That is inherent to the structure and left in rather than
//! oversampled away; where it stops being the sound and starts being a fault is a table
//! in `--bin sidebands`.

use crate::primitives::lfo::{Lfo, LfoShape};

/// Fastest carrier the control offers, in hertz.
///
/// The clangorous end. Past a few kilohertz the sum component folds for any input with
/// top on it, so the extra range would buy settings that are mostly their own aliasing;
/// `--bin sidebands` is the figure that put the ceiling here.
pub const MAX_CARRIER_HZ: f32 = 4_000.0;

/// Where the gain stops being an envelope and starts changing sign.
///
/// `g` bottoms out at `1 - 2 depth`, so this is where it first reaches zero: a half
/// rather than a tuned number. Below it the effect is an envelope however fast it runs;
/// above it the signal is turned over for part of every cycle.
pub const SIGN_CHANGE_DEPTH: f32 = 0.5;

/// Where a rate stops being heard as movement and starts being heard as pitch, in hertz.
///
/// The bottom of hearing. Below it the two sidebands sit so close to the input that no
/// ear separates them, so what is left to hear is the envelope. The same figure as
/// [`crate::effects::tremolo::MAX_RATE_HZ`] for that reason rather than by coincidence,
/// repeated rather than shared because the two blocks are siblings.
pub const PITCH_FLOOR_HZ: f32 = 20.0;

/// Which of the three names a carrier setting has earned.
///
/// Volumes in the `(rate, depth)` plane rather than settings, as
/// [`crate::instrument::regions`] treats the network's rooms. A name is only worth
/// printing if it measures differently from its neighbours: `--bin sidebands`.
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
    /// Zero is a wire. [`SIGN_CHANGE_DEPTH`] is where the gain first reaches zero, and one
    /// is a carrier swinging the whole way through it with none of the input tone left.
    ///
    /// There is no dry/wet blend and no room for one: a blend at `m` is this control again
    /// at `m * depth` (`README.md`), which
    /// `a_blend_against_the_dry_is_this_control_again` holds it to.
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
    /// At audio rate a timbre control and not a sweep shape. A sine carrier puts energy at
    /// the sum and the difference and nowhere else; every other point has harmonics of its
    /// own, each bringing a sideband pair. It also decides when the folding starts, those
    /// harmonics reaching Nyquist long before the fundamental.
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
    /// scales the carrier about the dry signal and so decides how much of the tone
    /// survives; bias leans its dwell to one end while pinning both peaks, so the tone
    /// survives as much as it did and the sidebands change balance instead.
    pub fn set_bias(&mut self, bias: f32) {
        self.lfo.set_bias(bias);
    }

    /// Blend filtered noise into the carrier, `0` to `1`.
    ///
    /// The noise is wow-and-flutter slow whatever the carrier does, so at audio rate this
    /// is not a detune but a carrier whose amplitude collapses and recovers at random. A
    /// blend and not a sum, so the bound on the gain survives it.
    pub fn set_jitter(&mut self, jitter: f32) {
        self.lfo.set_jitter(jitter);
    }

    /// Phase offset of the right channel's carrier, in turns.
    ///
    /// At audio rate this reads as width rather than placement, the two channels getting
    /// the same sidebands with different phases. Half a turn with a symmetric carrier is
    /// the two wet signals inverted against each other, so a mono sum cancels the
    /// sidebands outright: `half_a_turn_of_carrier_phase_cancels_in_mono`.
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
    /// At zero depth it returns without touching the buffers, which is a cost saving and
    /// nothing more: the gain law reads exactly one there, so either path leaves every
    /// sample alone to the last bit.
    pub fn process_in_place(&mut self, left: &mut [f32], right: &mut [f32]) {
        let n = left.len().min(right.len());
        if self.depth <= 0.0 || n == 0 {
            self.lfo.advance(n);
            return;
        }

        // Sides together is one evaluation rather than two, worth a branch because the
        // carrier is the expensive part of the block, two transcendentals a sample at the
        // sine landmark and four at the square. Cost only: `value_offset` is pure, so the
        // general path hands the two sides the same number at this setting anyway.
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

    /// The two landmarks are the expression's own, not tuned numbers. Read off the gain
    /// rather than assumed, because the whole design claim rests on them.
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
    /// Checked either side of the constant rather than at it: at the constant the gain
    /// touches zero without passing it, which is the boundary and not either side of it.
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
    /// `x (1 - m) + m x g` is `x` times `(1 - m d) + m d c`, the gain law at depth `m d`.
    /// Checked over the cycle rather than argued, the argument being what decides there is
    /// no Mix knob.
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
    /// As correlation with the input: the sidebands are at the sum and the difference and
    /// neither is the tone, so a suppressed carrier is orthogonal to what went in. At half
    /// depth the tone is still there, which is why the two are one control.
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
    /// The two sides' gains are reflections about the dry, so their sum is
    /// `2 x (1 - depth)`: the sidebands are gone and what is left is the surviving tone,
    /// which at full depth is nothing. A test rather than a comment because the panel's
    /// Stereo knob reaches it.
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
    /// Not a claim about the branch, which cannot be seen from here. It is the promise the
    /// panel's Stereo knob rests on: at rest this plugin is mono-safe, and anything giving
    /// a side a source of its own would break that silently.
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

    /// The carrier moves within the block rather than across it, which is the whole
    /// reason this is not the tremolo with a wider range (`README.md`). At 1 kHz a
    /// 256-sample block holds five cycles, so the gain changes sign inside one block
    /// several times over.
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
