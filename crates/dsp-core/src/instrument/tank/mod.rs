//! The two gain stages a reverb tank sits between, which are one block in two positions.
//!
//! A spring reverb in a guitar amp is not reached directly. One stage drives the input
//! transducer, and a second reads the output pickup, whose signal is small enough that the
//! stage reading it runs hot. Both are ordinary amplifier stages, and the character axis
//! already has one: [`Valve`], from the two devices the character axis added. So this
//! module holds
//! no new nonlinearity. What it holds is the *arrangement*, which is the part that is not
//! obvious and which `README.md` records.
//!
//! **The pair is one block in two placements, and the placement is the whole of the
//! difference.** Both stages are the same device at the same drive seeing roughly the same
//! level — `--bin tank` measures the tail arriving at about the level that drove the tank,
//! so nothing here is confounded by gain staging. They still do opposite things, and the
//! measurement that separates them is the distortion of a tail *as it decays*:
//!
//! - The **driver** distorts what is about to be reverberated. Its harmonics enter the
//!   network as signal and decay with everything else, so their level relative to the
//!   fundamental is flat all the way down the tail.
//! - The **recovery** stage distorts the tail itself. A compressive shaper makes
//!   distortion in proportion to level (`../../controls/character/README.md`'s retraction), so
//!   as the tail falls the
//!   stage linearises and the ratio falls with it.
//!
//! Flat against falling is a signature neither placement can imitate, which is why one
//! block in two positions is two effects and not one applied twice.
//!
//! **Neither stage is inside the network's feedback.** The driver is the last thing before
//! it and the recovery stage the first thing after it, so both are in series with the tank
//! rather than circulating in it. That is what makes a compressing stage safe here: the
//! bound the character axis had to defend in the delay's loop — a ceiling that shortens the
//! decay —
//! cannot arise when nothing recirculates through the ceiling. The decay is the network's
//! and these only colour what enters and leaves it.
//!
//! **One drive for both**, because one gain control in the amplifier raises the whole
//! reverb circuit's working level; the two stages do not come into circuit one after the
//! other, so the staged knees the other macros use (`../../controls/README.md`) would describe
//! nothing. The
//! per-stage setters exist for the bench, which has to drive one alone to show the claim
//! above.

use crate::controls::character::valve::{Valve, ValveKind};

/// The driver and the recovery stage, with the tank between them.
///
/// Zero drive is exactly a wire on both sides, as every point on the character axis is at
/// zero (`../../controls/character/README.md`), so a session that never touches this is
/// bit-identical to one from
/// before it existed.
#[derive(Clone, Debug)]
pub struct TankAmps {
    driver: Valve,
    recovery: Valve,
}

impl Default for TankAmps {
    fn default() -> Self {
        Self::new(48_000.0)
    }
}

impl TankAmps {
    pub fn new(sample_rate: f32) -> Self {
        Self {
            driver: Valve::new(sample_rate),
            recovery: Valve::new(sample_rate),
        }
    }

    pub fn set_sample_rate(&mut self, sample_rate: f32) {
        self.driver.set_sample_rate(sample_rate);
        self.recovery.set_sample_rate(sample_rate);
    }

    /// Which amplifier both stages are, since they are stages of the same one.
    pub fn set_kind(&mut self, kind: ValveKind) {
        self.driver.set_kind(kind);
        self.recovery.set_kind(kind);
    }

    pub fn kind(&self) -> ValveKind {
        self.driver.kind()
    }

    /// How hard the reverb circuit is run, `0` a wire and `1` both stages at full tilt.
    pub fn set_drive(&mut self, drive: f32) {
        self.driver.set_drive(drive);
        self.recovery.set_drive(drive);
    }

    /// The driver alone, for the bench. The chain always uses [`Self::set_drive`].
    pub fn set_driver_drive(&mut self, drive: f32) {
        self.driver.set_drive(drive);
    }

    /// The recovery stage alone, for the bench.
    pub fn set_recovery_drive(&mut self, drive: f32) {
        self.recovery.set_drive(drive);
    }

    pub fn driver_drive(&self) -> f32 {
        self.driver.drive()
    }

    pub fn recovery_drive(&self) -> f32 {
        self.recovery.drive()
    }

    pub fn is_bypassed(&self) -> bool {
        self.driver.is_bypassed() && self.recovery.is_bypassed()
    }

    pub fn reset(&mut self) {
        self.driver.reset();
        self.recovery.reset();
    }

    /// Into the tank.
    #[inline]
    pub fn drive_in(&mut self, ch: usize, x: f32) -> f32 {
        self.driver.process(ch, x)
    }

    /// Out of it.
    #[inline]
    pub fn recover(&mut self, ch: usize, x: f32) -> f32 {
        self.recovery.process(ch, x)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SR: f32 = 48_000.0;

    /// `n` samples of a tone at `hz`.
    fn tone(hz: f32, amplitude: f32, n: usize) -> Vec<f32> {
        (0..n)
            .map(|k| amplitude * (std::f32::consts::TAU * hz * k as f32 / SR).sin())
            .collect()
    }

    /// Pushes `input` through whichever stage `through` names.
    fn run(
        amps: &mut TankAmps,
        input: &[f32],
        through: fn(&mut TankAmps, usize, f32) -> f32,
    ) -> Vec<f32> {
        input.iter().map(|&x| through(amps, 0, x)).collect()
    }

    /// Both stages at once on one channel.
    fn both(amps: &mut TankAmps, ch: usize, x: f32) -> f32 {
        let driven = amps.drive_in(ch, x);
        amps.recover(ch, driven)
    }

    #[test]
    fn zero_drive_is_exactly_a_wire_on_both_sides() {
        let mut amps = TankAmps::new(SR);
        assert!(amps.is_bypassed());
        let input = tone(220.0, 0.9, 2000);
        let driven = run(&mut amps, &input, TankAmps::drive_in);
        let recovered = run(&mut amps, &input, TankAmps::recover);
        // Exactly, not nearly: a stage that is off has no business touching the bits, and
        // this is what lets a session made before the pair existed still measure the same.
        assert_eq!(driven, input, "the driver is not a wire at zero");
        assert_eq!(recovered, input, "the recovery stage is not a wire at zero");
    }

    /// The chain drives both from one figure; the bench drives one at a time. If those
    /// setters reached the same stage the bench would be measuring one thing twice, and
    /// the whole of the bookending argument rests on the two being measurable apart.
    #[test]
    fn the_two_stages_are_driven_separately_and_together() {
        let mut amps = TankAmps::new(SR);
        amps.set_drive(0.7);
        assert_eq!(amps.driver_drive(), 0.7);
        assert_eq!(amps.recovery_drive(), 0.7);

        amps.set_driver_drive(0.2);
        assert_eq!(amps.driver_drive(), 0.2);
        assert_eq!(amps.recovery_drive(), 0.7, "setting one moved the other");

        amps.set_recovery_drive(0.0);
        assert_eq!(amps.driver_drive(), 0.2, "setting one moved the other");
        assert!(
            !amps.is_bypassed(),
            "one stage still driven is not bypassed"
        );

        amps.set_driver_drive(0.0);
        assert!(amps.is_bypassed(), "both stages at zero is bypassed");
    }

    /// Both stages at once, hit far past full scale.
    ///
    /// The pair is in series with the network rather than inside it, so a ceiling here
    /// cannot shorten the decay — but it is still the last thing before the limiter, and a
    /// stage that passed more than full scale would hand the limiter work belonging to the
    /// ceiling. The `peak > 0.3` half is the other side of it: a bound met by crushing the
    /// signal is not a bound but a fault, which is the character axis's own retraction.
    #[test]
    fn neither_stage_can_pass_more_than_full_scale_however_hard_it_is_hit() {
        for kind in [ValveKind::Tube, ValveKind::SolidState] {
            let mut amps = TankAmps::new(SR);
            amps.set_kind(kind);
            amps.set_drive(1.0);
            let mut peak = 0.0f32;
            for (k, &x) in tone(300.0, 8.0, 4000).iter().enumerate() {
                let v = both(&mut amps, 0, x);
                assert!(
                    v.abs() <= 1.0 + 1e-5,
                    "{kind:?} passed {v} at sample {k}, which is past full scale"
                );
                // The first samples are the coupling capacitors settling, not a level.
                if k > 500 {
                    peak = peak.max(v.abs());
                }
            }
            assert!(
                peak > 0.3,
                "{kind:?} bounded the signal by crushing it: {peak}"
            );
        }
    }

    /// Two channels, two sets of operating points. One shared bias envelope would let a
    /// loud left channel duck the right one, which is not what a stereo pair of stages
    /// does.
    #[test]
    fn both_channels_are_remembered_separately() {
        let loud = tone(300.0, 0.95, 3000);
        let quiet = tone(300.0, 0.02, 3000);

        let mut beside = TankAmps::new(SR);
        beside.set_drive(1.0);
        let mut interleaved = Vec::with_capacity(quiet.len());
        for k in 0..quiet.len() {
            both(&mut beside, 0, loud[k]);
            interleaved.push(both(&mut beside, 1, quiet[k]));
        }

        let mut alone = TankAmps::new(SR);
        alone.set_drive(1.0);
        let on_its_own: Vec<f32> = quiet.iter().map(|&x| both(&mut alone, 1, x)).collect();

        assert_eq!(
            interleaved, on_its_own,
            "the two channels shared an operating point"
        );
    }

    /// Which device is a property of the amplifier and so of both its stages.
    ///
    /// Checked through the sound rather than through `kind()`, which reads the driver's
    /// and would agree with itself while the recovery stage stayed a triode.
    #[test]
    fn the_device_reaches_both_stages() {
        let input = tone(300.0, 0.9, 3000);
        for (name, stage) in [
            (
                "driver",
                TankAmps::drive_in as fn(&mut TankAmps, usize, f32) -> f32,
            ),
            ("recovery", TankAmps::recover),
        ] {
            let mut tube = TankAmps::new(SR);
            tube.set_kind(ValveKind::Tube);
            tube.set_drive(1.0);
            let mut solid = TankAmps::new(SR);
            solid.set_kind(ValveKind::SolidState);
            solid.set_drive(1.0);

            let a = run(&mut tube, &input, stage);
            let b = run(&mut solid, &input, stage);
            let apart: f32 = a.iter().zip(&b).map(|(x, y)| (x - y).abs()).sum();
            assert!(
                apart > 1.0,
                "the {name} stage sounded the same as both devices: {apart}"
            );
        }
    }

    /// Re-rating and clearing reach both stages.
    ///
    /// The envelope that moves the operating point and the capacitor that couples it out
    /// are both in seconds, so a stage left at the old rate blocks for the wrong length of
    /// time, and one left uncleared starts the next block from the last one's loud passage.
    /// Both are silent faults in one channel of a pair, which is why this compares against
    /// a freshly built instance rather than against a figure.
    #[test]
    fn re_rating_and_clearing_reach_both_stages() {
        let input = tone(300.0, 0.9, 3000);
        let loud = tone(90.0, 0.99, 3000);
        for (name, stage) in [
            (
                "driver",
                TankAmps::drive_in as fn(&mut TankAmps, usize, f32) -> f32,
            ),
            ("recovery", TankAmps::recover),
        ] {
            let mut fresh = TankAmps::new(2.0 * SR);
            fresh.set_drive(1.0);
            let want = run(&mut fresh, &input, stage);

            let mut rerated = TankAmps::new(SR);
            rerated.set_drive(1.0);
            rerated.set_sample_rate(2.0 * SR);
            assert_eq!(
                run(&mut rerated, &input, stage),
                want,
                "the {name} stage kept the old sample rate"
            );

            let mut cleared = TankAmps::new(2.0 * SR);
            cleared.set_drive(1.0);
            run(&mut cleared, &loud, stage);
            cleared.reset();
            assert_eq!(
                run(&mut cleared, &input, stage),
                want,
                "the {name} stage remembered a passage it was told to forget"
            );
        }
    }
}
