//! Character blocks: the nonlinear and lo-fi stages that separate analog, tape and
//! digital delay from a clean one.
//!
//! # Placement is the whole design decision
//!
//! Every block here could be put after the delay instead of inside its feedback loop,
//! and the placement matters more than the block. A saturator after the delay squashes
//! every repeat identically. The same saturator *inside* the loop squashes repeat two
//! through the shaper twice, repeat three three times, so distortion grows as the echo
//! dies — which is what a tape machine does, and the reason a tape echo's last repeats
//! are a dull thud rather than a quiet copy.
//!
//! The strongest version of that argument is quantisation. An output quantiser applied to
//! a decaying tail adds a fixed-size error to a shrinking signal, so its noise is
//! constant. Quantise *inside* the loop and each pass's error is written into the delay,
//! read back, re-quantised and added to the next error: the noise accumulates across
//! repeats while the signal decays, so the grain rises to meet the tail. That is the
//! sound of an early digital rack, and it is not something an output quantiser can
//! imitate. See `grain_in_the_loop_cannot_be_faked_outside_it` for the measurement.
//!
//! # Order within the block
//!
//! Drive, then sample-and-hold, then quantise — the order a real converter chain has.
//! Decimating before quantising means the quantiser runs at the reduced rate, which is
//! what makes a low bit depth and a low sample rate sound like one device rather than two
//! effects. The other order gives a quantised signal that is then held, which smooths the
//! very grain that was wanted.
//!
//! # What is not here
//!
//! Tape hysteresis. A real treatment is a magnetic model with memory, and the usual
//! shortcut — a frequency-dependent saturation — is a waveshaper wearing a costume, with
//! no measurable claim attached that the drive block does not already make. Left out
//! rather than faked.

use crate::filter::Biquad;

/// Stages that run inside the delay's feedback loop, per channel.
///
/// Small-signal gain is exactly 1 with every stage off *and* with drive on, which keeps
/// the decay time the user asked for: the shaper is normalised so that a quiet signal
/// passes through it unchanged, and only grows compressive as level rises.
#[derive(Clone, Debug)]
pub struct Character {
    drive: f32,
    bits: f32,
    downsample: f32,
    hold: [f32; 2],
    /// Two cascaded biquads per channel: a 4th-order Butterworth anti-alias filter.
    ///
    /// Designed normalised, as the rest of this block is — a biquad depends only on
    /// `cutoff / sample_rate`, so a corner of `0.5 / factor` against a notional rate of
    /// 1.0 needs no sample rate here.
    ///
    /// It has to be this steep because the decimator feeds back: a one-pole left 4-6 dB
    /// of alias suppression and the remainder recirculated. See BACKLOG for the figures.
    aa: [[Biquad; 2]; 2],
    /// The matching **reconstruction** filter, after the hold.
    ///
    /// A zero-order hold puts images of the signal at every multiple of the hold rate,
    /// and the first of them sits at `fs / factor` — measured at 15.4 kHz for the Lo-Fi
    /// preset's 3.03, which is what the reported tail whistle turned out to be. The
    /// filter before the hold cannot touch them: they are created by the hold itself.
    ///
    /// A real sampler or BBD reconstructs on the way out for exactly this reason. In a
    /// feedback loop it matters more than in a real device, because without it each pass
    /// adds another set of images to the ones already circulating.
    recon: [[Biquad; 2]; 2],
    phase: [f32; 2],
}

/// Below this the drive stage is bypassed outright rather than run at unity.
const DRIVE_FLOOR: f32 = 1e-4;
/// Full resolution. Above this a quantiser's step is below a 32-bit float's own noise.
pub const MAX_BITS: f32 = 24.0;
pub const MIN_BITS: f32 = 2.0;
pub const MAX_DOWNSAMPLE: f32 = 64.0;

impl Default for Character {
    fn default() -> Self {
        Self::new()
    }
}

impl Character {
    pub fn new() -> Self {
        Self {
            drive: 0.0,
            bits: MAX_BITS,
            downsample: 1.0,
            hold: [0.0; 2],
            aa: [[Biquad::lowpass(0.25, 0.5412, 1.0); 2]; 2],
            recon: [[Biquad::lowpass(0.25, 0.5412, 1.0); 2]; 2],
            phase: [0.0; 2],
        }
    }

    /// `0` is bypass, `1` is full. The value lowers the saturation threshold from 1 to
    /// 0; it is not an output level and not a gain, and the ceiling stays at 1 whatever
    /// it is set to.
    pub fn set_drive(&mut self, drive: f32) {
        self.drive = drive.clamp(0.0, 1.0);
    }

    /// Effective word length. [`MAX_BITS`] is bypass.
    pub fn set_bits(&mut self, bits: f32) {
        self.bits = bits.clamp(MIN_BITS, MAX_BITS);
    }

    /// Sample-and-hold factor. `1.0` is bypass; `4.0` holds each sample for four.
    /// Fractional factors are allowed and give a hold pattern that is not periodic with
    /// the signal, which avoids a fixed aliasing comb.
    pub fn set_downsample(&mut self, factor: f32) {
        let factor = factor.clamp(1.0, MAX_DOWNSAMPLE);
        if factor == self.downsample {
            return;
        }
        self.downsample = factor;
        // Butterworth Qs for a 4th-order cascade: 1/(2cos(pi/8)) and 1/(2cos(3pi/8)).
        let fc = 0.5 / factor;
        for ch in 0..2 {
            self.aa[ch][0] = Biquad::lowpass(fc, 0.5412, 1.0);
            self.aa[ch][1] = Biquad::lowpass(fc, 1.3066, 1.0);
            self.recon[ch][0] = Biquad::lowpass(fc, 0.5412, 1.0);
            self.recon[ch][1] = Biquad::lowpass(fc, 1.3066, 1.0);
        }
    }

    pub fn drive(&self) -> f32 {
        self.drive
    }

    pub fn bits(&self) -> f32 {
        self.bits
    }

    pub fn downsample(&self) -> f32 {
        self.downsample
    }

    pub fn is_bypassed(&self) -> bool {
        self.drive <= DRIVE_FLOOR && self.bits >= MAX_BITS && self.downsample <= 1.0
    }

    pub fn reset(&mut self) {
        self.hold = [0.0; 2];
        for ch in 0..2 {
            for stage in 0..2 {
                self.aa[ch][stage].reset();
                self.recon[ch][stage].reset();
            }
        }
        self.phase = [0.0; 2];
    }

    /// One sample, for channel `ch`.
    #[inline]
    pub fn process(&mut self, ch: usize, x: f32) -> f32 {
        let mut v = x;

        if self.drive > DRIVE_FLOOR {
            // A threshold saturator: linear below the threshold, compressing above it,
            // with the ceiling always at 1.
            //
            // The obvious `tanh(g*x)/g` has unity small-signal gain too, but its ceiling
            // is `1/g` — so at a drive of 12 nothing in the loop could exceed 0.083, and
            // the measurement showed a crushed echo rather than a bounded one. Lowering
            // a threshold keeps both ends right: gain exactly 1 for quiet signals, so
            // the requested decay survives, and a ceiling of exactly 1, so the loop has
            // headroom to use. At full drive the threshold reaches zero and the whole
            // shaper is plain `tanh`, which is the natural limit of the family.
            let t = (1.0 - self.drive).clamp(0.0, 1.0);
            let a = v.abs();
            if a > t {
                let over = if t >= 1.0 { 0.0 } else { (a - t) / (1.0 - t) };
                v = v.signum() * (t + (1.0 - t) * over.tanh());
            }
        }

        if self.downsample > 1.0 {
            // Anti-alias before the hold, which a real converter has and this did not.
            // Without it, everything above the reduced Nyquist folds back as broadband
            // noise — and in a feedback loop that folded noise is read back and folded
            // again, so it accumulates into the bursts of hiss heard on the decaying
            // repeats of the Lo-Fi Digital preset. The cutoff is half the reduced rate,
            // which in normalised terms is 1/(2*factor), so no sample rate is needed:
            // a = exp(-2*pi/(2*factor)).
            let stage0 = self.aa[ch][0].process(v);
            v = self.aa[ch][1].process(stage0);
            // Counting down and latching at zero, so the very first sample is latched
            // rather than the initial hold value being emitted ahead of it. Counting up
            // instead made the first run one sample short.
            if self.phase[ch] <= 0.0 {
                self.hold[ch] = v;
                self.phase[ch] += self.downsample;
            }
            self.phase[ch] -= 1.0;
            v = self.hold[ch];
            // Reconstruction: removes the images the hold just created. Without it the
            // first image sits at the hold rate and, in a feedback loop, accumulates.
            let recon0 = self.recon[ch][0].process(v);
            v = self.recon[ch][1].process(recon0);
        }

        if self.bits < MAX_BITS {
            // Step for a signal nominally in -1..=1, truncated toward zero.
            //
            // **Rounding here is a limit cycle, not a detail.** One step fed back at gain
            // g lands on g*step, which rounds back to a whole step for any g >= 0.5 — so
            // at 4 bits and 0.9 feedback a tail sat at 0.1125 forever, which the
            // stability test caught. Truncation gives a deadband one step wide instead,
            // so the tail dies. It is also what fixed-point hardware of the era actually
            // did, which makes it the more faithful choice as well as the stable one.
            //
            // The cost is a gate at very low word lengths: at 4 bits the deadband is
            // -18 dBFS, so quiet material simply stops. That is what 4 bits is.
            let step = 2.0f32.powf(1.0 - self.bits);
            v = (v / step).trunc() * step;
        }

        v
    }
}

/// The cutoff a bucket-brigade delay would have at this delay time.
///
/// A BBD is a clocked analog shift register: the delay is the number of stages over twice
/// the clock rate, so the clock *is* the delay control. Its anti-alias and reconstruction
/// filters have to sit below half the clock, which means they move with the delay time —
/// a long setting is dark and a short one is bright, and no amount of static filtering
/// reproduces that because it is a coupling, not a colour.
///
/// Taking a 4096-stage device (an MN3005, the long one), `delay = 4096 / (2 * clock)` and
/// the filter sits near `clock / 2`, so the cutoff is `1024 / delay_seconds`. A 300 ms
/// setting lands near 3.4 kHz, which is why long BBD echoes are famously murky, and a
/// 50 ms slap lands past 20 kHz, which is why short ones are not.
///
/// `amount` crossfades from `base_hz` to that figure, so 0 leaves the delay's own damping
/// control alone.
pub fn bbd_cutoff_hz(base_hz: f32, delay_ms: f32, amount: f32) -> f32 {
    const STAGES: f32 = 4096.0;
    let delay_s = (delay_ms * 1e-3).max(1e-4);
    let coupled = (STAGES / 4.0) / delay_s;
    let amount = amount.clamp(0.0, 1.0);
    // Geometric, because a cutoff is a ratio: halfway should be a half-octave sort of
    // halfway, not an arithmetic mean dominated by whichever end is larger.
    let base = base_hz.max(20.0);
    base * (coupled.clamp(200.0, 20_000.0) / base).powf(amount)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_stage_is_exactly_bypassed_at_its_neutral_setting() {
        let mut c = Character::new();
        assert!(c.is_bypassed());
        for x in [-0.9f32, -0.317, 0.0, 1e-7, 0.5, 0.999] {
            assert_eq!(c.process(0, x), x, "neutral settings altered {x}");
        }
    }

    #[test]
    fn drive_keeps_the_small_signal_gain_so_the_decay_survives() {
        // If the shaper had gain != 1 at low level, raising drive would change the tail
        // length, and drive would silently be a decay control.
        for drive in [0.1f32, 0.5, 0.9, 1.0] {
            let mut c = Character::new();
            c.set_drive(drive);
            let x = 1e-5;
            let gain = c.process(0, x) / x;
            assert!(
                (gain - 1.0).abs() < 1e-3,
                "drive {drive} has small-signal gain {gain}"
            );
            // It must compress, not expand, or a feedback loop could run away.
            let big = c.process(0, 1.0);
            assert!(big <= 1.0 && big > 0.0, "drive {drive} gave {big} for 1.0");
            // And the ceiling must stay at 1 however hard it is driven, which is what
            // the previous shaper got wrong: its ceiling was 1/drive.
            let slammed = c.process(0, 40.0);
            assert!(
                slammed <= 1.0 && slammed > 0.5,
                "drive {drive} has a ceiling of {slammed}, not 1"
            );
        }
    }

    #[test]
    fn the_quantiser_has_a_deadband_so_a_loop_cannot_sustain() {
        // The reason for truncating rather than rounding. Under rounding, one step fed
        // back at any gain >= 0.5 rounds straight back to one step and circulates
        // forever; a deadband a full step wide is what stops that.
        let mut c = Character::new();
        c.set_bits(4.0);
        let step = 2.0f32.powf(1.0 - 4.0);
        assert_eq!(c.process(0, 0.0), 0.0);
        for frac in [0.1f32, 0.4, 0.6, 0.9, 0.999] {
            assert_eq!(
                c.process(0, step * frac),
                0.0,
                "{frac} of a step survived, which is a limit cycle waiting to happen"
            );
        }
        assert_eq!(c.process(0, step), step);
        assert_eq!(c.process(0, -step), -step);
        // And the specific case that failed: one step attenuated must not come back.
        for fb in [0.5f32, 0.7, 0.9, 0.99] {
            assert_eq!(
                c.process(0, step * fb),
                0.0,
                "one step at feedback {fb} returned a whole step"
            );
        }
    }

    #[test]
    fn the_quantiser_uses_the_word_length_it_claims() {
        for bits in [4.0f32, 8.0, 12.0] {
            let mut c = Character::new();
            c.set_bits(bits);
            let step = 2.0f32.powf(1.0 - bits);
            // Enough points to resolve the level count being asserted: a sweep shorter
            // than the number of levels can only ever report its own length.
            let expected = 2.0f32.powf(bits) as usize;
            let points = expected * 4;
            let mut seen = std::collections::BTreeSet::new();
            for k in 0..points {
                let x = -1.0 + 2.0 * k as f32 / (points - 1) as f32;
                let q = c.process(0, x);
                assert!(
                    (q / step - (q / step).round()).abs() < 1e-3,
                    "{q} is not a multiple of {step}"
                );
                seen.insert((q / step).round() as i64);
            }
            // A b-bit word over -1..=1 has about 2^b levels.
            assert!(
                seen.len() <= expected + 2 && seen.len() >= expected / 2,
                "{bits} bits produced {} levels, expected about {expected}",
                seen.len()
            );
        }
    }

    /// The hold's rate, measured where it is now observable.
    ///
    /// This used to count runs of equal samples at the output, and that stopped being
    /// possible when the reconstruction filter went in: the staircase is smoothed on the
    /// way out, exactly as it is in a real sampler. The hold still holds — it is just no
    /// longer visible there, which is the point of reconstructing.
    ///
    /// What remains observable, and matters more, is the consequence: the image a hold
    /// at `fs / factor` puts at that frequency must be gone. That image is what the
    /// reported tail whistle was.
    #[test]
    fn the_hold_rate_image_is_reconstructed_away() {
        // Normalised: `1.0` is the notional sample rate, so the hold rate is 1/factor.
        let goertzel = |x: &[f32], normalised_hz: f32| -> f32 {
            let w = std::f32::consts::TAU * normalised_hz;
            let coeff = 2.0 * w.cos();
            let (mut s1, mut s2) = (0.0f32, 0.0f32);
            for &v in x {
                let s0 = v + coeff * s1 - s2;
                s2 = s1;
                s1 = s0;
            }
            (s1 * s1 + s2 * s2 - coeff * s1 * s2).max(0.0) / (x.len() * x.len()) as f32
        };
        for factor in [2.0f32, 4.0, 8.0] {
            let mut c = Character::new();
            c.set_downsample(factor);
            // A tone well inside the decimated band, so the hold has something to image.
            let tone = 0.5 / factor / 6.0;
            let n = 8192;
            let mut out = Vec::with_capacity(n);
            for k in 0..n {
                let v = (std::f32::consts::TAU * tone * k as f32).sin();
                out.push(c.process(0, v));
            }
            let settled = &out[1024..];
            let signal = goertzel(settled, tone);
            let image = goertzel(settled, 1.0 / factor);
            let db = 10.0 * ((image + 1e-30) / (signal + 1e-30)).log10();
            println!("  factor {factor}: hold-rate image {db:.1} dB below signal");
            assert!(
                db < -40.0,
                "factor {factor} left the hold-rate image only {db:.1} dB down"
            );
        }
    }

    #[test]
    fn the_two_channels_do_not_share_state() {
        let mut c = Character::new();
        c.set_downsample(3.0);
        // Interleaving the channels must not make one channel's hold leak into the other.
        let l: Vec<f32> = (0..9).map(|k| c.process(0, k as f32)).collect();
        let mut c2 = Character::new();
        c2.set_downsample(3.0);
        let mut interleaved = Vec::new();
        for k in 0..9 {
            interleaved.push(c2.process(0, k as f32));
            c2.process(1, -1.0);
        }
        assert_eq!(l, interleaved, "channel 1 disturbed channel 0");
    }

    #[test]
    fn a_bucket_brigade_is_dark_when_long_and_bright_when_short() {
        // The coupling, which is the whole point of the block: brightness is not a
        // setting, it is a consequence of the delay time.
        let long = bbd_cutoff_hz(8_000.0, 300.0, 1.0);
        let short = bbd_cutoff_hz(8_000.0, 50.0, 1.0);
        assert!(
            long < short * 0.5,
            "300 ms gave {long:.0} Hz and 50 ms gave {short:.0} Hz; \
             a BBD's filter tracks its clock"
        );
        assert!(
            (long - 3_413.0).abs() < 50.0,
            "300 ms should land near 3.4 kHz, got {long:.0}"
        );
        // Zero amount must leave the user's own damping setting untouched.
        for delay in [20.0f32, 150.0, 900.0] {
            let off = bbd_cutoff_hz(8_000.0, delay, 0.0);
            assert!((off - 8_000.0).abs() < 1.0, "amount 0 changed it to {off}");
        }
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
/// with more of the same things. These three differ in *kind*. A bucket-brigade delay has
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
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Flavour {
    /// Bucket brigade. Clock-coupled brightness, mild compression, no quantisation.
    Analog,
    /// Saturation, head bump territory, wow and flutter. No quantisation either.
    Tape,
    /// Word length and sample rate. No clock coupling, no wow.
    Digital,
}

/// The settings a flavour and an amount imply.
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
}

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
        let neutral = CharacterSettings {
            drive: 0.0,
            bits: MAX_BITS,
            downsample: 1.0,
            bbd: 0.0,
            damping_scale: 1.0,
            mod_depth_ms: 0.0,
        };
        if t <= 0.0 {
            return neutral;
        }
        match self.flavour {
            // A bucket brigade's signature is the clock coupling, so that is what the
            // axis mostly drives. The companding noise and mild compression come along
            // because the real devices cannot avoid them. No quantiser: it is analog.
            Flavour::Analog => CharacterSettings {
                drive: 0.45 * t,
                bbd: t,
                damping_scale: geometric(1.0, 0.75, t),
                mod_depth_ms: 0.12 * t,
                ..neutral
            },
            // Tape is saturation first. The modulation is wow and flutter, kept to the
            // 1-3.5 cents a real machine has rather than the chorus a larger figure
            // gives: see the pitch measurements in the matrix-modulation work.
            Flavour::Tape => CharacterSettings {
                drive: 0.9 * t,
                damping_scale: geometric(1.0, 0.45, t),
                mod_depth_ms: 0.35 * t,
                ..neutral
            },
            // Word length and sample rate, both in the loop, which is what makes the
            // tail grainy rather than merely the output. 8 bits and a fourfold hold at
            // full amount is an early rack, not a glitch effect.
            Flavour::Digital => CharacterSettings {
                bits: 24.0 - 16.0 * t,
                downsample: geometric(1.0, 4.0, t),
                drive: 0.2 * t,
                ..neutral
            },
        }
    }
}

fn geometric(a: f32, b: f32, t: f32) -> f32 {
    a * (b / a).powf(t)
}

#[cfg(test)]
mod character_spine_tests {
    use super::*;

    #[test]
    fn every_flavour_is_clean_at_zero() {
        // The one point the three genuinely share, and the reason the control is safe to
        // leave at its default.
        for flavour in [Flavour::Analog, Flavour::Tape, Flavour::Digital] {
            let s = CharacterSpine::new(flavour, 0.0).settings();
            assert_eq!(s.drive, 0.0, "{flavour:?}");
            assert_eq!(s.bits, MAX_BITS, "{flavour:?}");
            assert_eq!(s.downsample, 1.0, "{flavour:?}");
            assert_eq!(s.bbd, 0.0, "{flavour:?}");
            assert_eq!(s.damping_scale, 1.0, "{flavour:?}");
            assert_eq!(s.mod_depth_ms, 0.0, "{flavour:?}");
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
        assert!(analog.bbd > 0.9, "the clock coupling is its signature");

        let tape = CharacterSpine::new(Flavour::Tape, 1.0).settings();
        assert_eq!(tape.bits, MAX_BITS, "tape has no quantiser either");
        assert_eq!(tape.bbd, 0.0, "nor a clock");
        assert!(tape.drive > analog.drive, "tape is the saturating one");
        assert!(tape.mod_depth_ms > 0.0, "wow and flutter");

        let digital = CharacterSpine::new(Flavour::Digital, 1.0).settings();
        assert_eq!(
            digital.bbd, 0.0,
            "a fixed sample rate does not sweep a filter"
        );
        assert_eq!(digital.mod_depth_ms, 0.0, "no transport, no wow");
        assert!(digital.bits < 10.0, "the word length is the point");
        assert!(digital.downsample > 3.0, "and the sample rate with it");
    }

    /// Every output of the spine, named, in one place: both checks below read it.
    fn legs(flavour: Flavour, amount: f32) -> crate::macro_checks::Legs {
        let s = CharacterSpine::new(flavour, amount).settings();
        vec![
            ("drive", s.drive),
            ("bits", s.bits),
            ("downsample", s.downsample),
            ("bbd", s.bbd),
            ("damping_scale", s.damping_scale),
            ("mod_depth_ms", s.mod_depth_ms),
        ]
    }

    #[test]
    fn every_leg_is_monotonic_in_the_amount() {
        use crate::macro_checks::{each_leg_moves_as_declared, Dir};
        for flavour in [Flavour::Analog, Flavour::Tape, Flavour::Digital] {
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
                ],
                |amount| legs(flavour, amount),
            );
        }
    }

    #[test]
    fn nothing_the_character_spine_asks_for_is_outside_the_blocks_limits() {
        for flavour in [Flavour::Analog, Flavour::Tape, Flavour::Digital] {
            crate::macro_checks::every_leg_stays_within(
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
                ],
                |amount| legs(flavour, amount),
            );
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
}

impl CharacterSpine {
    /// Apply to a delay, on top of the damping the user asked for.
    ///
    /// The damping is passed in rather than read back because character *scales* it: it
    /// darkens what is set, so applying it to its own output would walk the value down
    /// every block. The same reason the matrix modulation keeps a base value.
    ///
    /// Modulation is deliberately not set here. It needs a shape and a stereo phase that
    /// are the caller's business, not the spine's, so the extra depth is reported by
    /// [`CharacterSettings::mod_depth_ms`] for the caller to add to its own figure.
    pub fn apply_to(&self, delay: &mut crate::stereo_delay::StereoDelay, base_damping_hz: f32) {
        let s = self.settings();
        let c = delay.character_mut();
        c.set_drive(s.drive);
        c.set_bits(s.bits);
        c.set_downsample(s.downsample);
        delay.set_bbd(s.bbd);
        delay.set_damping_hz(base_damping_hz * s.damping_scale);
    }
}
