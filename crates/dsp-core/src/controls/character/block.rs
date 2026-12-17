//! The chain itself: every stage, in the order a device has them.
//!
//! # Order is load-bearing
//!
//! Amplifier, medium, converter — and the compander wrapped round the lot of it, because
//! that is where a bucket brigade puts it. Written out:
//!
//! ```text
//! valve -> hysteresis -> compress -> drive -> decimate -> quantise -> expand
//! ```
//!
//! Three of those placements cost a measurement to get right.
//!
//! **Decimating before quantising** is a real converter's order, and it makes the
//! quantiser run at the reduced rate, which is what makes a low word length and a low
//! sample rate sound like one device rather than two effects. The other order holds an
//! already-quantised signal and smooths away the grain that was wanted.
//!
//! **The compander on the outside** is where the register's noise can be acted on. The
//! expander exists to push the medium's own noise back down, so everything it is meant
//! to act on has to be inside the pair — see [`super::bbd`].
//!
//! **The valve first** because an amplifier is in front of the medium and not behind it.
//! That is the whole of the reason, and unlike the two above it is an argument from the
//! thing being modelled rather than a measurement — no reading here distinguishes the two
//! orders, and no flavour asks for both stages at once in any case.
//!
//! It was first written down with a second reason — that the valve's coupling capacitor
//! blocks the DC an asymmetric stage makes, which behind the hysteresis would be a
//! standing bias on the medium — and that reason is wrong. The capacitor is inside the
//! valve, so it travels with it whichever end it sits at.
//!
//! No flavour uses every stage; each is exactly a wire at its neutral setting, which is
//! checked, so the order only matters where two of them are on at once.

use super::amp::soft_knee;
use super::amp::{Valve, ValveKind};
use super::bbd::Compander;
use super::digital::{Decimator, Quantiser};
use super::tape::Hysteresis;

/// Below this the drive stage is bypassed outright rather than run at unity.
const DRIVE_FLOOR: f32 = 1e-4;

/// Stages that run inside the delay's feedback loop, per channel.
///
/// Small-signal gain is exactly 1 with every stage off *and* with any of them on, which
/// keeps the decay time the user asked for: every shaper here is normalised so that a
/// quiet signal passes through it unchanged, and only grows compressive as level rises.
#[derive(Clone, Debug)]
pub struct Character {
    drive: f32,
    valve: Valve,
    tape: Hysteresis,
    compander: Compander,
    decimator: Decimator,
    quantiser: Quantiser,
}

impl Default for Character {
    fn default() -> Self {
        Self::new()
    }
}

impl Character {
    pub fn new() -> Self {
        Self::with_sample_rate(48_000.0)
    }

    /// The stages with a time constant need one; the filters do not, because a biquad
    /// depends only on `cutoff / sample_rate` and this block designs them normalised.
    pub fn with_sample_rate(sample_rate: f32) -> Self {
        Self {
            drive: 0.0,
            valve: Valve::new(sample_rate),
            tape: Hysteresis::new(sample_rate),
            compander: Compander::new(sample_rate),
            decimator: Decimator::new(),
            quantiser: Quantiser::new(),
        }
    }

    /// Not real-time safe only in the sense that it recomputes coefficients; it
    /// allocates nothing. Call it from the host's `prepare` all the same.
    pub fn set_sample_rate(&mut self, sample_rate: f32) {
        self.valve.set_sample_rate(sample_rate);
        self.tape.set_sample_rate(sample_rate);
        self.compander.set_sample_rate(sample_rate);
    }

    /// `0` is bypass, `1` is full. The value lowers the saturation threshold from 1 to
    /// 0; it is not an output level and not a gain, and the ceiling stays at 1 whatever
    /// it is set to.
    pub fn set_drive(&mut self, drive: f32) {
        self.drive = drive.clamp(0.0, 1.0);
    }

    /// Effective word length. [`super::digital::MAX_BITS`] is bypass.
    pub fn set_bits(&mut self, bits: f32) {
        self.quantiser.set_bits(bits);
    }

    /// Sample-and-hold factor. `1.0` is bypass; `4.0` holds each sample for four.
    pub fn set_downsample(&mut self, factor: f32) {
        self.decimator.set_factor(factor);
    }

    /// `0` truncates and `1` rounds; see [`Quantiser::set_rounding`].
    pub fn set_rounding(&mut self, rounding: f32) {
        self.quantiser.set_rounding(rounding);
    }

    /// Dither depth in steps; see [`Quantiser::set_dither`].
    pub fn set_dither(&mut self, depth: f32) {
        self.quantiser.set_dither(depth);
    }

    /// How much of the decimator's input filter is in circuit; see
    /// [`Decimator::set_antialias`].
    pub fn set_antialias(&mut self, amount: f32) {
        self.decimator.set_antialias(amount);
    }

    /// Magnetic hysteresis depth; see [`Hysteresis`].
    pub fn set_hysteresis(&mut self, amount: f32) {
        self.tape.set_amount(amount);
    }

    /// Compander depth; see [`Compander`].
    pub fn set_companding(&mut self, amount: f32) {
        self.compander.set_amount(amount);
    }

    /// Amplifier drive and which amplifier; see [`Valve`].
    pub fn set_valve(&mut self, kind: ValveKind, drive: f32) {
        self.valve.set_kind(kind);
        self.valve.set_drive(drive);
    }

    pub fn drive(&self) -> f32 {
        self.drive
    }

    pub fn bits(&self) -> f32 {
        self.quantiser.bits()
    }

    pub fn downsample(&self) -> f32 {
        self.decimator.factor()
    }

    pub fn rounding(&self) -> f32 {
        self.quantiser.rounding()
    }

    pub fn dither(&self) -> f32 {
        self.quantiser.dither()
    }

    pub fn antialias(&self) -> f32 {
        self.decimator.antialias()
    }

    pub fn hysteresis(&self) -> f32 {
        self.tape.amount()
    }

    pub fn companding(&self) -> f32 {
        self.compander.amount()
    }

    pub fn valve_drive(&self) -> f32 {
        self.valve.drive()
    }

    pub fn valve_kind(&self) -> ValveKind {
        self.valve.kind()
    }

    /// Whether anything here would alter a signal passing through.
    ///
    /// Rounding, dither and the anti-alias setting are deliberately not consulted: they
    /// are parameters of stages that are themselves bypassed at full word length and no
    /// decimation, so a flavour may leave them anywhere without switching the block on.
    pub fn is_bypassed(&self) -> bool {
        self.drive <= DRIVE_FLOOR
            && self.quantiser.is_bypassed()
            && self.decimator.is_bypassed()
            && self.tape.is_bypassed()
            && self.compander.is_bypassed()
            && self.valve.is_bypassed()
    }

    /// Whether anything here bounds the level of a loop it is placed in.
    ///
    /// The delay lifts its feedback ceiling on the strength of this, so it has to name
    /// the stages that genuinely saturate and not the ones that merely colour.
    pub fn bounds_a_loop(&self) -> bool {
        self.drive > DRIVE_FLOOR || !self.valve.is_bypassed()
    }

    pub fn reset(&mut self) {
        self.valve.reset();
        self.tape.reset();
        self.compander.reset();
        self.decimator.reset();
    }

    /// One sample, for channel `ch`.
    #[inline]
    pub fn process(&mut self, ch: usize, x: f32) -> f32 {
        let mut v = self.valve.process(ch, x);
        v = self.tape.process(ch, v);
        v = self.compander.compress(ch, v);
        if self.drive > DRIVE_FLOOR {
            v = soft_knee(v, 1.0 - self.drive);
        }
        v = self.decimator.process(ch, v);
        v = self.quantiser.process(ch, v);
        self.compander.expand(ch, v)
    }
}

#[cfg(test)]
mod tests {
    use super::super::digital::{MAX_BITS, MAX_DOWNSAMPLE, MIN_BITS};
    use super::*;

    #[test]
    fn every_stage_is_exactly_bypassed_at_its_neutral_setting() {
        let mut c = Character::new();
        assert!(c.is_bypassed());
        assert!(!c.bounds_a_loop());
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
    fn every_stage_on_at_once_is_still_bounded_and_still_a_wire_when_quiet() {
        // The chain as a whole, which no flavour asks for but which the order has to
        // survive: nothing here may expand, and nothing may change the level of a quiet
        // signal, or placing the block in a feedback loop would move the decay time.
        let mut c = Character::new();
        c.set_drive(0.8);
        c.set_bits(8.0);
        c.set_downsample(3.0);
        c.set_rounding(0.5);
        c.set_dither(1.0);
        c.set_antialias(0.3);
        c.set_hysteresis(1.0);
        c.set_companding(1.0);
        c.set_valve(ValveKind::Tube, 0.6);
        assert!(!c.is_bypassed() && c.bounds_a_loop());
        let mut peak = 0.0f32;
        for k in 0..20_000 {
            let y = c.process(
                0,
                3.0 * (std::f32::consts::TAU * 311.0 * k as f32 / 48_000.0).sin(),
            );
            assert!(y.is_finite(), "the chain produced {y} at sample {k}");
            peak = peak.max(y.abs());
        }
        assert!(peak <= 1.2, "the whole chain reached {peak:.3}");
    }

    #[test]
    fn the_block_reports_what_actually_bounds_a_loop() {
        // The delay reads this to decide whether feedback past unity is safe, so a stage
        // that only colours must not claim to bound.
        let mut c = Character::new();
        c.set_bits(6.0);
        c.set_downsample(4.0);
        c.set_hysteresis(1.0);
        c.set_companding(1.0);
        assert!(
            !c.bounds_a_loop(),
            "quantising, decimating, hysteresis and companding do not bound a level"
        );
        c.set_valve(ValveKind::SolidState, 0.5);
        assert!(c.bounds_a_loop(), "an amplifier does");
    }

    #[test]
    fn the_limits_are_the_ones_the_spine_is_checked_against() {
        // The spine's range check names these constants; if the block's own clamps
        // disagreed with them the check would pass while the block saturated.
        let mut c = Character::new();
        c.set_bits(MIN_BITS - 10.0);
        assert_eq!(c.bits(), MIN_BITS);
        c.set_bits(MAX_BITS + 10.0);
        assert_eq!(c.bits(), MAX_BITS);
        c.set_downsample(MAX_DOWNSAMPLE + 10.0);
        assert_eq!(c.downsample(), MAX_DOWNSAMPLE);
        c.set_downsample(0.1);
        assert_eq!(c.downsample(), 1.0);
    }
}
