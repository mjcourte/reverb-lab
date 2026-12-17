//! Character: the nonlinear and lo-fi stages that separate analog, tape, digital, valve
//! and transistor from a clean path. `README.md`.
//!
//! # The shape of the control
//!
//! A discrete [`Flavour`] and a continuous amount. The amount is the spine; the flavour
//! decides what the spine drives. At amount 0 every flavour is clean, which is the one
//! point they all genuinely share. `README.md` argues why a single axis through the media
//! cannot work and that argument is not repeated here.
//!
//! # Placement is the other whole design decision
//!
//! Every block here could sit after the delay instead of inside its feedback loop, and the
//! placement matters more than the block. Quantisation is the case that cannot be faked
//! outside at all: an output quantiser adds a fixed error to a shrinking signal, so its
//! noise is constant, while in the loop each pass's error is written to the delay, read
//! back and re-quantised, so grain rises to meet the decaying tail. Measured by
//! `grain_in_the_loop_cannot_be_faked_outside_it`.
//!
//! In-loop saturation does *not* make distortion grow as the echo dies — `README.md` retracts
//! that. What the placement buys for the saturating stages is a bounded loop, which is what
//! lets the delay's feedback go past unity at all.
//!
//! The converse also holds and cost a release: with nothing circulating, an in-loop block
//! processes nothing, so a chorus at zero feedback heard none of this until the Modulation
//! front end placed the blocks `Post`.
//!
//! # Where everything lives
//!
//! | file | what |
//! | --- | --- |
//! | [`block`] | the chain and the order of it, and the plain drive stage |
//! | [`bbd`] | clock-coupled brightness, and the compander round the register |
//! | [`digital`] | word length, rounding, dither, decimation and its filters |
//! | [`tape`] | magnetic hysteresis, as a Prandtl-Ishlinskii superposition |
//! | [`valve`] | tube and transistor drive, with the recovery that separates them |

pub mod bbd;
pub mod block;
pub mod digital;
pub mod tape;
pub mod valve;

pub use bbd::bbd_cutoff_hz;
pub use block::Character;
pub use digital::{MAX_BITS, MAX_DOWNSAMPLE, MIN_BITS};
pub use valve::ValveKind;

/// The house saturator: linear below `threshold`, compressing above it, ceiling at 1.
///
/// Odd-symmetric, so a caller may hand it a negative value and get the mirror back.
///
/// The obvious `tanh(g*x)/g` has unity small-signal gain too, but its ceiling is `1/g` —
/// so at a drive of 12 nothing in the loop could exceed 0.083, and the measurement showed
/// a crushed echo rather than a bounded one. Lowering a threshold keeps both ends right:
/// gain exactly 1 for quiet signals, so the requested decay survives, and a ceiling of
/// exactly 1, so the loop has headroom to use. At a threshold of zero the whole shaper is
/// plain `tanh`, which is the natural limit of the family.
#[inline]
pub(crate) fn soft_knee(x: f32, threshold: f32) -> f32 {
    let t = threshold.clamp(0.0, 1.0);
    let a = x.abs();
    if a <= t {
        return x;
    }
    let over = if t >= 1.0 { 0.0 } else { (a - t) / (1.0 - t) };
    x.signum() * (t + (1.0 - t) * over.tanh())
}

/// A deterministic noise source for the stages that need one.
///
/// Deterministic on purpose: a dither generator and a noise floor both have to be
/// measurable, and a test that reads a different figure every run cannot assert one. An
/// xorshift is enough — the spectral demands here are "flat enough to be hiss", not
/// cryptographic, and it costs three shifts.
#[derive(Clone, Debug)]
pub(crate) struct Rng {
    state: u32,
}

impl Rng {
    pub(crate) const fn new(seed: u32) -> Self {
        // Zero is the xorshift's fixed point, so it is not allowed to be the seed.
        Self {
            state: if seed == 0 { 0x6d2b_79f5 } else { seed },
        }
    }

    /// Uniform on `-1..1`.
    #[inline]
    pub(crate) fn bipolar(&mut self) -> f32 {
        let mut x = self.state;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.state = x;
        // 24 bits into the mantissa, which is all a single-precision float has.
        ((x >> 8) as f32 / 8_388_608.0) - 1.0
    }
}

/// Which medium is being imitated.
///
/// # Why this is a choice and not a position on the axis
///
/// The backlog asked whether analog, tape and digital delay could be *points in parameter
/// space* reachable by one `Character` control, the way `Density` reaches delay and cloud
/// on one axis. Building the blocks answered it, and the answer is no — not on a line.
///
/// Density works as an axis because its endpoints differ in *degree*: a cloud is a delay
/// with more of the same things. These differ in *kind*. A bucket-brigade delay has
/// no quantiser, because it is analog; a digital rack has no clock-coupled anti-alias
/// filter sweeping with the delay time, because its sample rate is fixed; tape has
/// neither a quantiser nor a BBD clock, and has wow and flutter that neither of the others
/// has. An axis forced through all three would spend its middle in states no device has
/// ever occupied — eight-bit bucket brigades — and the midpoint of a line between two
/// characters is not a third character, it is the absence of both.
///
/// So the shape is a flavour and an amount: one discrete choice of *which* blocks apply,
/// and one continuous axis of *how much*. The amount is the spine; the flavour decides
/// what the spine drives. At amount 0 every flavour is clean, which is the one point they
/// genuinely share.
///
/// [`Flavour::Tube`] and [`Flavour::SolidState`] join the same axis rather than becoming a
/// second control, for the reasons in `README.md`: an amplifier is a medium in exactly the
/// sense the other three are, and a second drive control would be a second signal path to
/// maintain and a second thing to automate.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Flavour {
    /// Bucket brigade. Clock-coupled brightness, a compander, mild compression, no
    /// quantisation.
    Analog,
    /// Saturation, magnetic hysteresis, wow and flutter. No quantisation either.
    Tape,
    /// Word length and sample rate, and how carefully the converter was built.
    Digital,
    /// Single-ended valve stage: asymmetric drive that blocks and recovers slowly.
    Tube,
    /// Push-pull transistor stage: symmetric drive that clips hard and recovers at once.
    SolidState,
}

impl Flavour {
    /// Every flavour, for tests and for a front end that wants to enumerate them.
    pub const ALL: [Flavour; 5] = [
        Flavour::Analog,
        Flavour::Tape,
        Flavour::Digital,
        Flavour::Tube,
        Flavour::SolidState,
    ];
}

/// The settings a flavour and an amount imply.
///
/// Every field is one physical fact about the medium, and a flavour leaves alone the ones
/// its medium does not have — which is what
/// `each_flavour_only_uses_the_blocks_its_medium_has` checks.
#[derive(Clone, Copy, Debug)]
pub struct CharacterSettings {
    pub drive: f32,
    pub bits: f32,
    pub downsample: f32,
    pub bbd: f32,
    /// A multiplier on the damping cutoff the user asked for, not an absolute figure:
    /// character darkens what is there rather than overriding it.
    pub damping_scale: f32,
    /// Added modulation depth in milliseconds, for the flavours that physically have it.
    pub mod_depth_ms: f32,
    /// Compander depth, which only the bucket brigade has.
    pub companding: f32,
    /// How much of the decimator's input filter is in circuit. Falls as the word length
    /// does, because a converter that skimped on one skimped on both.
    pub antialias: f32,
    /// Dither depth in steps.
    pub dither: f32,
    /// `0` truncates, `1` rounds.
    pub rounding: f32,
    /// Magnetic hysteresis depth, which only tape has.
    pub hysteresis: f32,
    /// Amplifier drive, which only the two amplifiers have.
    pub valve: f32,
    /// Which amplifier, when there is one. Discrete, so not an axis and not a leg of one.
    pub valve_kind: Option<ValveKind>,
}

/// What every flavour is at amount zero.
pub const NEUTRAL: CharacterSettings = CharacterSettings {
    drive: 0.0,
    bits: MAX_BITS,
    downsample: 1.0,
    bbd: 0.0,
    damping_scale: 1.0,
    mod_depth_ms: 0.0,
    companding: 0.0,
    // One, not zero: a converter with its filter in circuit and its dither running is the
    // clean end of the digital axis, and both settings are inert while the stages they
    // belong to are bypassed.
    antialias: 1.0,
    dither: 1.0,
    rounding: 1.0,
    hysteresis: 0.0,
    valve: 0.0,
    valve_kind: None,
};

/// One continuous axis of degradation, per flavour.
///
/// Follows the same pattern as the density spine and the tone macro: the curve is fitted
/// through settings that sound like the thing, every leg of a ratio is geometric, and the
/// endpoints are asserted by test so the curve cannot drift off them quietly.
#[derive(Clone, Copy, Debug)]
pub struct CharacterSpine {
    flavour: Flavour,
    amount: f32,
}

impl Default for CharacterSpine {
    fn default() -> Self {
        Self::new(Flavour::Tape, 0.0)
    }
}

impl CharacterSpine {
    pub fn new(flavour: Flavour, amount: f32) -> Self {
        Self {
            flavour,
            amount: amount.clamp(0.0, 1.0),
        }
    }

    pub fn set_amount(&mut self, amount: f32) {
        self.amount = amount.clamp(0.0, 1.0);
    }

    pub fn set_flavour(&mut self, flavour: Flavour) {
        self.flavour = flavour;
    }

    pub fn amount(&self) -> f32 {
        self.amount
    }

    pub fn flavour(&self) -> Flavour {
        self.flavour
    }

    pub fn settings(&self) -> CharacterSettings {
        let t = self.amount;
        if t <= 0.0 {
            return NEUTRAL;
        }
        match self.flavour {
            // A bucket brigade's signature is the clock coupling, so that is what the
            // axis mostly drives. The compander comes along because no bucket brigade
            // was ever sold without one — the register's noise floor made it compulsory,
            // and the pair mistracking is most of what the devices are described by.
            // No quantiser: it is analog.
            Flavour::Analog => CharacterSettings {
                drive: 0.45 * t,
                bbd: t,
                damping_scale: geometric(1.0, 0.75, t),
                mod_depth_ms: 0.12 * t,
                companding: t,
                ..NEUTRAL
            },
            // Tape is saturation and hysteresis. The modulation is wow and flutter, kept
            // to the 1-3.5 cents a real machine has rather than the chorus a larger
            // figure gives: see the pitch measurements in the matrix-modulation work.
            Flavour::Tape => CharacterSettings {
                drive: 0.9 * t,
                damping_scale: geometric(1.0, 0.45, t),
                mod_depth_ms: 0.35 * t,
                hysteresis: t,
                ..NEUTRAL
            },
            // Word length and sample rate, both in the loop, which is what makes the
            // tail grainy rather than merely the output. 8 bits and a fourfold hold at
            // full amount is an early rack, not a glitch effect.
            //
            // The three staged knees are the converter's budget being spent, in the
            // order a designer spent it: rounding goes first because truncating is free,
            // then the dither generator, then the input filter — and only once the word
            // length is already down far enough that aliasing is not the first thing
            // anyone would notice.
            Flavour::Digital => CharacterSettings {
                bits: 24.0 - 16.0 * t,
                downsample: geometric(1.0, 4.0, t),
                drive: 0.2 * t,
                rounding: 1.0 - knee(t, 0.15, 0.45),
                dither: 1.0 - knee(t, 0.3, 0.6),
                antialias: 1.0 - 0.85 * knee(t, 0.4, 1.0),
                ..NEUTRAL
            },
            // An amplifier, not a medium that stores anything: no word length, no clock,
            // no transport, so no wow. What it has instead is a recovery, and in the
            // loop that recovery accumulates across repeats.
            //
            // The damping scale is the output transformer, which is the one part of a
            // valve stage that is genuinely a filter.
            Flavour::Tube => CharacterSettings {
                valve: t,
                valve_kind: Some(ValveKind::Tube),
                damping_scale: geometric(1.0, 0.8, t),
                ..NEUTRAL
            },
            // The same axis with the other amplifier on it. Flat to well past audio, so
            // the damping scale stays where the user put it: the difference between the
            // two is the shape of the clip and the length of the recovery, and letting
            // it also be a tone change would hide that.
            Flavour::SolidState => CharacterSettings {
                valve: t,
                valve_kind: Some(ValveKind::SolidState),
                ..NEUTRAL
            },
        }
    }

    /// Apply to a delay, on top of the damping the user asked for.
    ///
    /// The damping is passed in rather than read back because character *scales* it: it
    /// darkens what is set, so applying it to its own output would walk the value down
    /// every block. The same reason the matrix modulation keeps a base value.
    ///
    /// Modulation is deliberately not set here. It needs a shape and a stereo phase that
    /// are the caller's business, not the spine's, so the extra depth is reported by
    /// [`CharacterSettings::mod_depth_ms`] for the caller to add to its own figure.
    pub fn apply_to(
        &self,
        delay: &mut crate::effects::stereo_delay::StereoDelay,
        base_damping_hz: f32,
    ) {
        let s = self.apply_to_block(delay.character_mut());
        delay.set_bbd(s.bbd);
        delay.set_damping_hz(base_damping_hz * s.damping_scale);
    }

    /// Apply to a bare block, and report what was left over.
    ///
    /// For a chain with no delay line in it. Three of a medium's facts are not stages of
    /// the block and have nowhere to go here: `bbd` is the clock coupling, which is a
    /// filter on a register's output; `mod_depth_ms` is a transport slipping; and
    /// `damping_scale` is a loss the signal takes on its way through. The first two need a
    /// line to be on and are simply absent from such a chain â a bucket brigade with no
    /// bucket brigade in it is the drive and the compander and nothing else, which is
    /// `--bin character` territory and the reason a front end here should check its
    /// flavours still measure apart. The third needs only a filter, and the caller is
    /// expected to own one, so it is returned rather than dropped.
    ///
    /// Returning the whole settings rather than that one figure keeps the caller from
    /// asking [`Self::settings`] a second time and getting a second answer, which is
    /// cheap but is also two places deciding what a flavour is.
    pub fn apply_to_block(&self, c: &mut Character) -> CharacterSettings {
        let s = self.settings();
        c.set_drive(s.drive);
        c.set_bits(s.bits);
        c.set_downsample(s.downsample);
        c.set_rounding(s.rounding);
        c.set_dither(s.dither);
        c.set_antialias(s.antialias);
        c.set_hysteresis(s.hysteresis);
        c.set_companding(s.companding);
        // A kind is meaningless at zero drive, and `set_valve` is the only way to set
        // either, so the bypassed case names one and asks for nothing.
        c.set_valve(s.valve_kind.unwrap_or(ValveKind::Tube), s.valve);
        s
    }
}

fn geometric(a: f32, b: f32, t: f32) -> f32 {
    a * (b / a).powf(t)
}

/// A staged knee: zero until `start`, one from `end`, linear between.
///
/// The density spine's shape, stated once. Staging is the reason a macro sounds like one
/// thing moving rather than six: a knee that starts where the last one finished reads as
/// a continuation, and six legs all moving at once read as a mix control.
fn knee(t: f32, start: f32, end: f32) -> f32 {
    ((t - start) / (end - start)).clamp(0.0, 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_flavour_is_clean_at_zero() {
        // The one point they genuinely share, and the reason the control is safe to
        // leave at its default.
        for flavour in Flavour::ALL {
            let s = CharacterSpine::new(flavour, 0.0).settings();
            assert_eq!(s.drive, 0.0, "{flavour:?}");
            assert_eq!(s.bits, MAX_BITS, "{flavour:?}");
            assert_eq!(s.downsample, 1.0, "{flavour:?}");
            assert_eq!(s.bbd, 0.0, "{flavour:?}");
            assert_eq!(s.damping_scale, 1.0, "{flavour:?}");
            assert_eq!(s.mod_depth_ms, 0.0, "{flavour:?}");
            assert_eq!(s.companding, 0.0, "{flavour:?}");
            assert_eq!(s.hysteresis, 0.0, "{flavour:?}");
            assert_eq!(s.valve, 0.0, "{flavour:?}");
            // And a block set from it must be a wire, which is the claim that actually
            // matters: the settings being neutral is only evidence for it.
            let mut delay = crate::effects::stereo_delay::StereoDelay::new(48_000.0, 0.1);
            CharacterSpine::new(flavour, 0.0).apply_to(&mut delay, 20_000.0);
            assert!(
                delay.character().is_bypassed(),
                "{flavour:?} at zero left the block switched on"
            );
        }
    }

    #[test]
    fn each_flavour_only_uses_the_blocks_its_medium_has() {
        // The whole argument for a flavour rather than an axis position. If this ever
        // fails, the flavours have blurred into each other and the discrete dimension
        // has stopped earning its place.
        let analog = CharacterSpine::new(Flavour::Analog, 1.0).settings();
        assert_eq!(analog.bits, MAX_BITS, "a bucket brigade has no quantiser");
        assert_eq!(analog.downsample, 1.0, "nor a sample rate to reduce");
        assert_eq!(analog.hysteresis, 0.0, "nor anything magnetic");
        assert_eq!(analog.valve, 0.0, "nor an amplifier of its own");
        assert!(analog.bbd > 0.9, "the clock coupling is its signature");
        assert!(analog.companding > 0.9, "and the compander is compulsory");

        let tape = CharacterSpine::new(Flavour::Tape, 1.0).settings();
        assert_eq!(tape.bits, MAX_BITS, "tape has no quantiser either");
        assert_eq!(tape.bbd, 0.0, "nor a clock");
        assert_eq!(tape.companding, 0.0, "nor a compander");
        assert_eq!(tape.valve, 0.0, "nor an amplifier of its own");
        assert!(tape.drive > analog.drive, "tape is the saturating one");
        assert!(tape.hysteresis > 0.9, "and the hysteretic one");
        assert!(tape.mod_depth_ms > 0.0, "wow and flutter");

        let digital = CharacterSpine::new(Flavour::Digital, 1.0).settings();
        assert_eq!(
            digital.bbd, 0.0,
            "a fixed sample rate does not sweep a filter"
        );
        assert_eq!(digital.mod_depth_ms, 0.0, "no transport, no wow");
        assert_eq!(digital.companding, 0.0, "nor a compander");
        assert_eq!(digital.hysteresis, 0.0, "nor anything magnetic");
        assert_eq!(digital.valve, 0.0, "nor an amplifier of its own");
        assert!(digital.bits < 10.0, "the word length is the point");
        assert!(digital.downsample > 3.0, "and the sample rate with it");
        assert_eq!(digital.rounding, 0.0, "a cheap converter truncates");
        assert_eq!(digital.dither, 0.0, "and does not dither");
        assert!(digital.antialias < 0.2, "and barely filters");

        for (flavour, kind) in [
            (Flavour::Tube, ValveKind::Tube),
            (Flavour::SolidState, ValveKind::SolidState),
        ] {
            let amp = CharacterSpine::new(flavour, 1.0).settings();
            assert_eq!(amp.bits, MAX_BITS, "{flavour:?} stores nothing to quantise");
            assert_eq!(amp.downsample, 1.0, "{flavour:?} has no clock");
            assert_eq!(amp.bbd, 0.0, "{flavour:?} has no clock to couple to");
            assert_eq!(amp.mod_depth_ms, 0.0, "{flavour:?} has no transport");
            assert_eq!(amp.hysteresis, 0.0, "{flavour:?} stores nothing magnetic");
            assert_eq!(
                amp.companding, 0.0,
                "{flavour:?} has no register to protect"
            );
            assert_eq!(
                amp.drive, 0.0,
                "{flavour:?} drives its own stage, not this one"
            );
            assert!(amp.valve > 0.9, "{flavour:?} is the amplifier");
            assert_eq!(amp.valve_kind, Some(kind));
        }
    }

    /// Every output of the spine, named, in one place: both checks below read it.
    fn legs(flavour: Flavour, amount: f32) -> crate::controls::checks::Legs {
        let s = CharacterSpine::new(flavour, amount).settings();
        vec![
            ("drive", s.drive),
            ("bits", s.bits),
            ("downsample", s.downsample),
            ("bbd", s.bbd),
            ("damping_scale", s.damping_scale),
            ("mod_depth_ms", s.mod_depth_ms),
            ("companding", s.companding),
            ("antialias", s.antialias),
            ("dither", s.dither),
            ("rounding", s.rounding),
            ("hysteresis", s.hysteresis),
            ("valve", s.valve),
        ]
    }

    #[test]
    fn every_leg_is_monotonic_in_the_amount() {
        use crate::controls::checks::{each_leg_moves_as_declared, Dir};
        for flavour in Flavour::ALL {
            each_leg_moves_as_declared(
                &format!("character/{flavour:?}"),
                40,
                &[
                    ("drive", Dir::Up),
                    ("bits", Dir::Down),
                    ("downsample", Dir::Up),
                    ("bbd", Dir::Up),
                    ("damping_scale", Dir::Down),
                    ("mod_depth_ms", Dir::Up),
                    ("companding", Dir::Up),
                    // The three that start switched on and are spent as the budget runs
                    // out. Monotone down matters here as much as anywhere: a converter
                    // that got its dither back halfway up the axis would be a tear.
                    ("antialias", Dir::Down),
                    ("dither", Dir::Down),
                    ("rounding", Dir::Down),
                    ("hysteresis", Dir::Up),
                    ("valve", Dir::Up),
                ],
                |amount| legs(flavour, amount),
            );
        }
    }

    #[test]
    fn nothing_the_character_spine_asks_for_is_outside_the_blocks_limits() {
        for flavour in Flavour::ALL {
            crate::controls::checks::every_leg_stays_within(
                &format!("character/{flavour:?}"),
                50,
                &[
                    ("bits", MIN_BITS, MAX_BITS),
                    ("downsample", 1.0, MAX_DOWNSAMPLE),
                    ("bbd", 0.0, 1.0),
                    // A finite upper bound also rules out inf and NaN, which the
                    // hand-written version checked with `is_finite`.
                    ("drive", 0.0, 1e6),
                    // Strictly positive: a damping scale of zero would mean no damping
                    // at all rather than less of it.
                    ("damping_scale", 1e-6, 1.0),
                    ("companding", 0.0, 1.0),
                    ("antialias", 0.0, 1.0),
                    ("dither", 0.0, 2.0),
                    ("rounding", 0.0, 1.0),
                    ("hysteresis", 0.0, 1.0),
                    ("valve", 0.0, 1.0),
                ],
                |amount| legs(flavour, amount),
            );
        }
    }

    /// A burst through a delay carrying one flavour at full amount, for the test below.
    ///
    /// Through the delay and not through the block alone, because a flavour is not only
    /// its blocks: the clock coupling and the damping scale are the delay's, the wow is
    /// the oscillator's, and a pair that differed only in those would still be two
    /// different things to listen to.
    fn rendered(flavour: Flavour) -> Vec<f32> {
        use crate::effects::stereo_delay::{Placement, StereoDelay};
        let sr = 48_000.0f32;
        let mut d = StereoDelay::new(sr, 1.0);
        d.set_times_ms(120.0, 120.0);
        d.snap_times();
        d.set_feedback(0.72);
        d.set_placement(Placement::InLoop);
        let spine = CharacterSpine::new(flavour, 1.0);
        spine.apply_to(&mut d, 9_000.0);
        let s = spine.settings();
        d.set_modulation(
            s.mod_depth_ms,
            0.7,
            crate::primitives::lfo::LfoShape::Sine,
            0.25,
        );
        let total = (sr * 1.5) as usize;
        let block = 256usize;
        let (mut ol, mut or_) = (vec![0.0f32; block], vec![0.0f32; block]);
        let mut out = Vec::with_capacity(total);
        let mut k = 0usize;
        while out.len() < total {
            let inb: Vec<f32> = (0..block)
                .map(|j| {
                    let n = k + j;
                    if n < (sr * 0.05) as usize {
                        0.7 * (std::f32::consts::TAU * 500.0 * n as f32 / sr).sin()
                    } else {
                        0.0
                    }
                })
                .collect();
            d.process(&inb, &inb, &mut ol, &mut or_);
            out.extend_from_slice(&ol);
            k += block;
        }
        out
    }

    #[test]
    fn no_two_flavours_sound_the_same_at_full_amount() {
        // The claim the discrete dimension rests on, read off the signal rather than off
        // the settings. `each_flavour_only_uses_the_blocks_its_medium_has` checks that
        // the curves differ; this checks that the difference reaches the output, which
        // is a separate thing and the one that matters. `--bin character` carries the
        // per-flavour figures; this only has to catch two of them collapsing together.
        let rms = |v: &[f32]| (v.iter().map(|x| x * x).sum::<f32>() / v.len() as f32).sqrt();
        let rendered: Vec<(Flavour, Vec<f32>)> =
            Flavour::ALL.iter().map(|&f| (f, rendered(f))).collect();
        for (i, (fa, a)) in rendered.iter().enumerate() {
            let level = rms(a);
            assert!(
                level > 1e-4,
                "{fa:?} produced nothing to compare: {level:.3e}"
            );
            for (fb, b) in rendered.iter().skip(i + 1) {
                let diff: Vec<f32> = a.iter().zip(b).map(|(x, y)| x - y).collect();
                let separation = 20.0 * (rms(&diff) / level).log10();
                println!("  {fa:?} against {fb:?}: {separation:.1} dB apart");
                assert!(
                    separation > -20.0,
                    "{fa:?} and {fb:?} differ by only {separation:.1} dB of the signal, \
                     which is two names for one sound"
                );
            }
        }
    }

    #[test]
    fn tape_wow_stays_in_the_range_a_real_machine_has() {
        // 0.35 ms at the modulation rates in use is a few cents, which is what tape does.
        // The matrix-modulation work measured a feedback loop multiplying a single pass's
        // deviation about fifteenfold, so this is the figure that matters, not the knob.
        let tape = CharacterSpine::new(Flavour::Tape, 1.0).settings();
        let rate = 0.7f32;
        let single_pass_cents =
            1200.0 * (1.0 + 2.0 * std::f32::consts::PI * rate * tape.mod_depth_ms * 1e-3).log2();
        let compounded = single_pass_cents * 15.0;
        assert!(
            compounded < 40.0,
            "tape wow would compound to {compounded:.1} cents, which is a chorus"
        );
    }

    #[test]
    fn the_digital_knees_are_staged_rather_than_simultaneous() {
        // The density spine's shape, applied here: a macro whose legs all move at once
        // reads as a
        // mix control. Each of the three converter economies has to finish before the
        // next is fully under way, or the axis has one event on it instead of three.
        let s = |t: f32| CharacterSpine::new(Flavour::Digital, t).settings();
        // Rounding is spent first and alone.
        assert_eq!(s(0.1).rounding, 1.0, "rounding started before its knee");
        assert_eq!(s(0.1).dither, 1.0, "dither started with rounding");
        assert_eq!(s(0.1).antialias, 1.0, "the filter started with rounding");
        // Then the dither, while the filter is still in circuit.
        assert_eq!(s(0.5).rounding, 0.0, "rounding had not finished by 0.5");
        assert!(
            s(0.5).dither > 0.0 && s(0.5).dither < 1.0,
            "dither skipped 0.5"
        );
        assert_eq!(s(0.35).antialias, 1.0, "the filter went early");
        // Then the filter, last, and only it.
        assert_eq!(s(0.7).dither, 0.0, "dither had not finished by 0.7");
        assert!(s(0.7).antialias < 1.0, "the filter had not started by 0.7");
    }

    #[test]
    fn the_saturator_is_a_wire_below_its_threshold_and_bounded_above_it() {
        // `soft_knee` is used by the plain drive stage and by both amplifiers, so its two
        // properties are worth one test rather than three.
        for t in [0.0f32, 0.2, 0.75, 1.0] {
            // Several points below the knee, not one: a single probe at half the
            // threshold cannot tell a knee at `t` from a knee at `t / 2`, because the
            // probe sits exactly on the second one.
            for frac in [0.05f32, 0.3, 0.6, 0.95] {
                let x = t * frac;
                assert_eq!(
                    soft_knee(x, t),
                    x,
                    "bent below threshold {t} at {frac} of it"
                );
                assert_eq!(soft_knee(-x, t), -x, "asymmetric at {t}");
            }
            let slammed = soft_knee(50.0, t);
            assert!(
                slammed <= 1.0 && slammed >= t.max(0.5),
                "threshold {t} has a ceiling of {slammed}"
            );
            assert_eq!(soft_knee(-50.0, t), -slammed, "not odd at threshold {t}");
        }
    }

    #[test]
    fn the_noise_source_is_flat_enough_to_be_hiss_and_repeatable_enough_to_measure() {
        // Both properties the stages that use it depend on. A biased or correlated source
        // would make the dither a tone and the register's floor a hum.
        let mut a = Rng::new(0x1234_5678);
        let mut b = Rng::new(0x1234_5678);
        let n = 1 << 16;
        let (mut mean, mut power, mut corr, mut prev) = (0.0f64, 0.0f64, 0.0f64, 0.0f32);
        for k in 0..n {
            let v = a.bipolar();
            assert_eq!(v, b.bipolar(), "two streams from one seed diverged at {k}");
            assert!((-1.0..1.0).contains(&v), "{v} is outside -1..1");
            mean += v as f64;
            power += (v * v) as f64;
            corr += (v * prev) as f64;
            prev = v;
        }
        let mean = mean / n as f64;
        let power = power / n as f64;
        let corr = corr / n as f64 / power;
        assert!(mean.abs() < 0.01, "the source has a {mean:.4} offset");
        assert!(
            corr.abs() < 0.02,
            "neighbouring samples correlate at {corr:.4}"
        );
    }
    /// The two ways in leave the block in the same state.
    ///
    /// `apply_to` is `apply_to_block` with a line's own two facts added, and this is what
    /// keeps that true: a stage added to one and forgotten in the other would be a front
    /// end with no delay quietly missing part of a medium.
    #[test]
    fn a_delay_and_a_bare_block_are_set_the_same_way() {
        for flavour in Flavour::ALL {
            for amount in [0.0f32, 0.3, 0.7, 1.0] {
                let spine = CharacterSpine::new(flavour, amount);
                let mut delay = crate::effects::stereo_delay::StereoDelay::new(48_000.0, 0.1);
                spine.apply_to(&mut delay, 20_000.0);
                let mut bare = Character::with_sample_rate(48_000.0);
                let s = spine.apply_to_block(&mut bare);

                let d = delay.character();
                let at = format!("{flavour:?} at {amount}");
                assert_eq!(d.drive(), bare.drive(), "{at}");
                assert_eq!(d.bits(), bare.bits(), "{at}");
                assert_eq!(d.downsample(), bare.downsample(), "{at}");
                assert_eq!(d.rounding(), bare.rounding(), "{at}");
                assert_eq!(d.dither(), bare.dither(), "{at}");
                assert_eq!(d.antialias(), bare.antialias(), "{at}");
                assert_eq!(d.hysteresis(), bare.hysteresis(), "{at}");
                assert_eq!(d.companding(), bare.companding(), "{at}");
                assert_eq!(d.valve_drive(), bare.valve_drive(), "{at}");
                assert_eq!(d.valve_kind(), bare.valve_kind(), "{at}");
                assert_eq!(d.is_bypassed(), bare.is_bypassed(), "{at}");
                // And the one fact a bare block cannot hold comes back out.
                assert_eq!(s.damping_scale, spine.settings().damping_scale, "{at}");
            }
        }
    }

    /// Which flavours survive having no delay line to live on.
    ///
    /// Not every one does, and the honest place to say so is here rather than in a front
    /// end's comment. A flavour whose block is still a wire at full amount has nothing
    /// left once the line is taken away, and offering it would be a button that does
    /// nothing. Every flavour currently passes; the test exists so that adding one whose
    /// signature is entirely the line's cannot go unnoticed.
    #[test]
    fn every_flavour_still_has_a_block_of_its_own_without_a_line() {
        for flavour in Flavour::ALL {
            let mut bare = Character::with_sample_rate(48_000.0);
            CharacterSpine::new(flavour, 1.0).apply_to_block(&mut bare);
            assert!(
                !bare.is_bypassed(),
                "{flavour:?} is nothing but its delay line"
            );
        }
    }
}
