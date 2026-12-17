//! A spring tank and the amplifier it sits in: the whole of what the Spring plugin is.
//!
//! In `instrument` rather than `effects` for the reason [`engine`](super::engine) is: this
//! is a chain rather than a component, and it lives in the core so that `dsp-measure` can
//! play the assembled thing and not only its parts (R53, `README.md`).
//!
//! # Two tanks, not one tank and a pan
//!
//! A tank in an amplifier is one tank with one pickup, and it is mono in and mono out.
//! This runs **two of them**, one per channel, which is two amplifiers side by side rather
//! than one tank shared.
//!
//! The first version summed the input to one tank and panned the three springs apart for
//! width. That is wrong for the instrument this is: a guitar track is mono, and summing
//! then spreading meant a mono part came back wide, which no amplifier does. Worse, the
//! width was the same picture whatever went in, because it came from where the springs
//! were placed and not from the signal.
//!
//! Dual mono gives the behaviour the thing is named after. A mono source reaches two
//! identical tanks, so the two outputs are identical and the tail is mono — the amp. A
//! stereo source keeps its own image, because neither side is mixed into the other at any
//! point. The cost is twice the springs, and the dispersion cascade is the expensive part
//! of a spring, so that cost is real and `--bin spring` reports it.
//!
//! Both channels run the *same* lengths. Detuning them would make a mono source come back
//! stereo, which is the thing this change was made to stop.
//!
//! # Three springs of deliberately different lengths
//!
//! A real tank has two or three, cut to lengths that are not simple ratios of each other,
//! so their mode series do not line up and the tank does not ring on a pitch. The lengths
//! here are an Accutronics-style long-decay set; [`SIZE_RANGE`] scales all three together,
//! which is what a bigger tank is.
//!
//! # Emphasis is one knob, and it bookends the amplifier stages
//!
//! Pre-emphasis boosts the top before the tank and the de-emphasis puts it back after.
//! Two reasons, and the second is the interesting one. A tank is bandwidth limited and
//! noisy, so lifting the top on the way in and lowering it on the way out buries the
//! tank's own hiss under the de-emphasis. And the lift happens *before* the driver, so a
//! high-frequency transient hits the nonlinearity harder than its level alone would
//! suggest: the emphasis knob is also how hard the tank clanks.
//!
//! Built from two [`LowShelf`]s at reciprocal gains rather than a shelf pair, because this
//! one is exactly a wire at unity — `x + (g - 1) * lp(x)` with `g == 1.0` is `x` — and
//! "off" has to mean off.
//!
//! The pair is **exactly** flat at DC, where the shelf's one-pole is at unity and the
//! reciprocal gains cancel outright. It is not flat at the top, and the first version of
//! this comment said it was: a one-pole is still passing a few per cent at Nyquist, so the
//! two shelves go on interacting up there and the round trip measures about a tenth out at
//! full tilt. A gentler slope would cost more than the colour does — this is a spring, and
//! a decibel of tilt at the top of a tank that stops at 4.5 kHz anyway is not the thing
//! anyone will hear. `--bin spring` reports the figure rather than leaving it claimed.

use crate::effects::spring::{Profile, Spring};
use crate::instrument::tank::TankAmps;
use crate::primitives::filter::LowShelf;

/// Springs in one tank.
pub const SPRINGS: usize = 3;

/// Tanks, which is one per channel.
pub const CHANNELS: usize = 2;

/// Spring lengths at size 1, in milliseconds. Not simple ratios of each other, so the
/// three mode series do not line up and the tank has no pitch of its own.
const LENGTHS_MS: [f32; SPRINGS] = [28.0, 37.0, 43.0];

/// How far the size control scales the lengths.
pub const SIZE_RANGE: (f32, f32) = (0.45, 2.0);

/// Sections per spring.
///
/// The figure the literature uses for the main chirp cascade. Fewer makes a shorter
/// chirp rather than a worse-shaped one — the shape is [`Profile`]'s — so this is the
/// knob that trades drip length against cost, and `--bin spring` reports both.
const SECTIONS: usize = 100;

/// Where the transition sits and how much delay piles up under it.
const PROFILE: Profile = Profile::TANK;

/// Where the emphasis tilt hinges.
const EMPHASIS_HINGE_HZ: f32 = 800.0;

/// The most the tilt reaches, as a gain on the low side.
const MAX_EMPHASIS: f32 = 4.0;

/// One tank: three springs, the amplifier either side of them, and the emphasis pair.
///
/// Private because a channel is not a thing anyone outside assembles — the tank owns two
/// and that is the whole of the stereo story.
struct Channel {
    springs: [Spring; SPRINGS],
    amps: TankAmps,
    pre: LowShelf,
    post: LowShelf,
}

impl Channel {
    fn new(sample_rate: f32) -> Self {
        let longest = LENGTHS_MS[SPRINGS - 1] * SIZE_RANGE.1;
        let springs = std::array::from_fn(|i| {
            let mut s = Spring::new(longest, SECTIONS, PROFILE, sample_rate);
            s.set_delay_ms(LENGTHS_MS[i], sample_rate);
            // Longer springs ring longer, which is the one place decay is a consequence
            // of the structure rather than a control over it.
            //
            // Raised once the cascade stopped piling its group delay on the transition.
            // Feedback multiplies whatever per-trip difference is left, so with a sharp
            // cascade spending it bought a louder ring at fC rather than a longer drip;
            // with a flat one it lengthens the bands together. `--bin spring` has both.
            s.set_feedback(0.84 + 0.02 * i as f32);
            s
        });
        Self {
            springs,
            amps: TankAmps::new(sample_rate),
            pre: LowShelf::new(EMPHASIS_HINGE_HZ, 1.0, sample_rate),
            post: LowShelf::new(EMPHASIS_HINGE_HZ, 1.0, sample_rate),
        }
    }

    fn reset(&mut self) {
        for s in &mut self.springs {
            s.reset();
        }
        self.amps.reset();
        self.pre.reset();
        self.post.reset();
    }

    #[inline]
    fn process(&mut self, x: f32) -> f32 {
        // Index 0 of this channel's own amps: each tank has one driver and one pickup,
        // so the pair of stages here is that tank's, not a stereo pair.
        let driven = self.amps.drive_in(0, self.pre.process(x));

        let mut wet = 0.0;
        for s in &mut self.springs {
            wet += s.process(driven);
        }
        // One pickup reads all three springs, so the recovery stage sees their sum and
        // not each one; running it per spring would be three pickups.
        let wet = self.amps.recover(0, wet * (1.0 / SPRINGS as f32));
        self.post.process(wet)
    }
}

pub struct SpringTank {
    channels: [Channel; CHANNELS],
    sample_rate: f32,
    size: f32,
    mix: f32,
}

impl SpringTank {
    pub fn new(sample_rate: f32) -> Self {
        let mut t = Self {
            channels: std::array::from_fn(|_| Channel::new(sample_rate)),
            sample_rate,
            size: 1.0,
            mix: 0.3,
        };
        t.set_size(1.0);
        t
    }

    pub fn prepare(&mut self, sample_rate: f32) {
        if sample_rate != self.sample_rate {
            let (size, mix) = (self.size, self.mix);
            *self = Self::new(sample_rate);
            self.set_size(size);
            self.set_mix(mix);
        }
        self.reset();
    }

    /// How big the tank is: every spring's length together, in both channels.
    pub fn set_size(&mut self, size: f32) {
        self.size = size.clamp(SIZE_RANGE.0, SIZE_RANGE.1);
        for c in &mut self.channels {
            for (i, s) in c.springs.iter_mut().enumerate() {
                s.set_delay_ms(LENGTHS_MS[i] * self.size, self.sample_rate);
            }
        }
    }

    pub fn size(&self) -> f32 {
        self.size
    }

    pub fn set_mix(&mut self, mix: f32) {
        self.mix = mix.clamp(0.0, 1.0);
    }

    pub fn mix(&self) -> f32 {
        self.mix
    }

    /// Move every spring's loop filter, for the bench only.
    ///
    /// Not a control: the corner is a property of the structure and `--bin spring` is
    /// the only caller, which needs to sweep it to choose where it sits.
    pub fn set_damping_corner(&mut self, corner_hz: f32) {
        let sr = self.sample_rate;
        for c in &mut self.channels {
            for s in &mut c.springs {
                s.set_damping(corner_hz, sr);
            }
        }
    }

    /// How hard the two amplifier stages are run, in both channels.
    pub fn set_drive(&mut self, drive: f32) {
        for c in &mut self.channels {
            c.amps.set_drive(drive);
        }
    }

    /// The tilt, `0..1`. Zero is exactly a wire on both sides.
    pub fn set_emphasis(&mut self, emphasis: f32) {
        let t = emphasis.clamp(0.0, 1.0);
        // One at zero, so the shelves are pass-through and nothing is coloured by a
        // control that is off.
        let lift = 1.0 + t * (MAX_EMPHASIS - 1.0);
        for c in &mut self.channels {
            // Cut the low side going in, which is a lift of the top against it, and put
            // it back coming out. Reciprocal, so the pair is exactly flat at DC.
            c.pre.set_gain(1.0 / lift);
            c.post.set_gain(lift);
        }
    }

    pub fn reset(&mut self) {
        for c in &mut self.channels {
            c.reset();
        }
    }

    /// One frame in, one stereo frame out.
    ///
    /// The two channels never meet. That is the whole of what dual mono means here, and
    /// it is why a mono source comes back mono.
    #[inline]
    pub fn process(&mut self, in_l: f32, in_r: f32) -> (f32, f32) {
        let wet_l = self.channels[0].process(in_l);
        let wet_r = self.channels[1].process(in_r);

        let dry = 1.0 - self.mix;
        (dry * in_l + self.mix * wet_l, dry * in_r + self.mix * wet_r)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SR: f32 = 48_000.0;

    /// Emphasis at zero is a wire, so a tank with it off is not coloured by it.
    #[test]
    fn no_emphasis_is_exactly_no_filter() {
        let mut pre = LowShelf::new(EMPHASIS_HINGE_HZ, 1.0, SR);
        let mut post = LowShelf::new(EMPHASIS_HINGE_HZ, 1.0, SR);
        for x in [1.0f32, -0.5, 0.25, 0.0, 0.75] {
            assert_eq!(pre.process(x), x);
            assert_eq!(post.process(x), x);
        }
    }

    /// The emphasis pair puts back exactly what it took at DC, and nearly at the top.
    ///
    /// Reciprocal gains cancel outright where the shelf's lowpass is at unity, which is
    /// DC. At Nyquist a one-pole is still passing a few per cent, so the two go on
    /// interacting and the round trip is about a tenth out at full tilt. That bound is
    /// the claim, not flatness: a tighter one would fail, and a looser one would stop
    /// noticing if the pair came apart.
    #[test]
    fn the_emphasis_pair_is_exact_at_dc_and_close_at_the_top() {
        let mut t = SpringTank::new(SR);
        t.set_emphasis(1.0);

        // DC: a settled constant through both shelves comes back as itself. Settled
        // *through the chain* — warming the two separately leaves the second shelf
        // expecting the input the first one already cut, which reads as a gain of the
        // emphasis rather than of one.
        let mut dc = 0.0;
        for _ in 0..4_000 {
            dc = t.channels[0].post.process(t.channels[0].pre.process(1.0));
        }
        assert!((dc - 1.0).abs() < 1e-3, "DC came back at {dc}");

        // Nyquist: alternating sign, which the shelf's lowpass sees as nothing.
        t.channels[0].pre.reset();
        t.channels[0].post.reset();
        let mut worst = 0.0f32;
        for k in 0..4_000 {
            let x = if k % 2 == 0 { 1.0 } else { -1.0 };
            let y = t.channels[0].post.process(t.channels[0].pre.process(x));
            if k > 2_000 {
                worst = worst.max((y - x).abs());
            }
        }
        assert!(
            (0.05..0.15).contains(&worst),
            "Nyquist came back out by {worst}, which is not the tenth this pair gives"
        );
    }

    /// A bigger tank is longer springs, all of them.
    #[test]
    fn size_moves_every_spring_together() {
        let mut t = SpringTank::new(SR);
        let at = |t: &SpringTank| -> Vec<f32> {
            t.channels[0]
                .springs
                .iter()
                .map(|s| s.delay_samples())
                .collect()
        };
        t.set_size(SIZE_RANGE.0);
        let small = at(&t);
        t.set_size(SIZE_RANGE.1);
        let large = at(&t);
        for (s, l) in small.iter().zip(&large) {
            assert!(l > s, "a spring did not grow: {s} to {l}");
        }
        // And they keep their proportions, which is what stops the tank gaining a pitch
        // at one size and losing it at another.
        let ratio = |v: &[f32]| v[2] / v[0];
        assert!((ratio(&small) - ratio(&large)).abs() < 1e-3);
    }

    /// The springs are not the same length, so the tank has no note of its own.
    #[test]
    fn no_two_springs_are_the_same_length() {
        let t = SpringTank::new(SR);
        for i in 0..SPRINGS {
            for j in i + 1..SPRINGS {
                let (a, b) = (
                    t.channels[0].springs[i].delay_samples(),
                    t.channels[0].springs[j].delay_samples(),
                );
                assert!((a - b).abs() > 1.0, "springs {i} and {j} are both {a}");
                // And not a simple ratio either, which would line their modes up anyway.
                let r = a.max(b) / a.min(b);
                assert!(
                    (r - r.round()).abs() > 0.05,
                    "springs {i} and {j} are a {r} ratio"
                );
            }
        }
    }

    /// A dry tank passes its input through unchanged.
    #[test]
    fn a_tank_at_no_mix_is_the_signal_that_went_in() {
        let mut t = SpringTank::new(SR);
        t.set_mix(0.0);
        for k in 0..1_000 {
            let x = (k as f32 * 0.01).sin();
            let (l, r) = t.process(x, x);
            assert!((l - x).abs() < 1e-6 && (r - x).abs() < 1e-6);
        }
    }

    /// A mono source comes back mono, which is the whole point of two tanks.
    ///
    /// Bit-exact, not close: the two channels run identical lengths and never meet, so
    /// identical inputs cannot produce different outputs by any route. A tolerance here
    /// would hide exactly the bug this exists to catch — a stray cross-channel term, or
    /// the two tanks drifting apart — so there isn't one.
    #[test]
    fn a_mono_source_comes_back_mono() {
        let mut t = SpringTank::new(48_000.0);
        t.set_mix(1.0);
        t.set_drive(0.8);
        t.set_emphasis(0.7);

        for k in 0..20_000 {
            let x = if k < 64 { (k as f32 * 0.1).sin() } else { 0.0 };
            let (l, r) = t.process(x, x);
            assert_eq!(l, r, "the two tanks parted company at sample {k}");
        }
    }

    /// Neither channel hears the other.
    ///
    /// Signal into the left alone must leave the right silent. Summing, which this
    /// replaced, failed this on the first sample.
    #[test]
    fn nothing_crosses_from_one_channel_to_the_other() {
        let mut t = SpringTank::new(48_000.0);
        t.set_mix(1.0);
        t.set_drive(0.5);

        let mut loudest_right = 0.0f32;
        let mut loudest_left = 0.0f32;
        for k in 0..20_000 {
            let x = if k < 64 { 1.0 } else { 0.0 };
            let (l, r) = t.process(x, 0.0);
            loudest_right = loudest_right.max(r.abs());
            loudest_left = loudest_left.max(l.abs());
        }
        // Without this the test passes on a tank that does nothing at all, which is how
        // a silence check usually goes wrong.
        assert!(
            loudest_left > 0.01,
            "the left tank produced nothing to leak"
        );
        assert_eq!(loudest_right, 0.0, "the right channel heard the left");
    }

    /// A stereo source keeps its own picture.
    ///
    /// The two sides are driven differently, so they must come back differently. With the
    /// springs panned rather than doubled this held for the wrong reason — the width was
    /// the spring placement, the same whatever went in.
    #[test]
    fn a_stereo_source_keeps_the_difference_it_arrived_with() {
        let mut t = SpringTank::new(48_000.0);
        t.set_mix(1.0);

        let mut apart = 0.0f32;
        for k in 0..20_000 {
            let (xl, xr) = if k < 64 { (1.0, -1.0) } else { (0.0, 0.0) };
            let (l, r) = t.process(xl, xr);
            apart = apart.max((l - r).abs());
        }
        assert!(apart > 1e-3, "the two sides came back the same: {apart}");
    }
    /// The tank rings after the input stops, and then stops.
    #[test]
    fn the_tank_rings_and_then_settles() {
        let mut t = SpringTank::new(SR);
        t.set_mix(1.0);
        let mut out = Vec::new();
        let (l, r) = t.process(1.0, 1.0);
        out.push(l.abs().max(r.abs()));
        for _ in 0..(SR as usize * 4) {
            let (l, r) = t.process(0.0, 0.0);
            out.push(l.abs().max(r.abs()));
        }
        let window = |from: usize, to: usize| out[from..to].iter().fold(0.0f32, |m, &v| m.max(v));
        let early = window(SR as usize / 10, SR as usize / 2);
        let late = window(out.len() - SR as usize / 2, out.len());
        assert!(early > 1e-4, "nothing rang: {early}");
        assert!(late < early, "it never decayed: {early} then {late}");
    }
}
