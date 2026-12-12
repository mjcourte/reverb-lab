//! A peak envelope follower.
//!
//! Split out from the gate (the R18 item) because bloom (R26) wants the same thing, and
//! two copies of a two-line recurrence is how they come to disagree about what "attack
//! time" means.
//!
//! # What the times mean
//!
//! A one-pole follower approaches its target asymptotically, so it never arrives and
//! "attack time" has to be defined rather than assumed. Here a time is the **time
//! constant**: the interval over which the remaining distance falls by a factor of e, so
//! about 63 % of the way. That makes the coefficient the textbook
//! `1 - exp(-1 / (t · fs))` and keeps the arithmetic honest, but it is not the 10–90 %
//! figure a hardware data sheet would print — that is about 2.2 time constants, and
//! `the_time_constant_is_what_it_claims` measures both so the difference is written down
//! rather than argued about.
//!
//! Rectified, not squared: this follows peaks, which is what a gate needs in order to
//! open on a transient. An RMS follower would need a window and would lag the attack it
//! is supposed to catch.

/// The one-pole coefficient for a given time constant.
///
/// A time of zero means "instant", which is the useful setting for a gate's detector
/// attack: a gate that smooths its own key signal cannot open on a stick hit.
#[inline]
pub fn coefficient(time_secs: f32, sample_rate: f32) -> f32 {
    if time_secs <= 0.0 || sample_rate <= 0.0 {
        return 1.0;
    }
    1.0 - (-1.0 / (time_secs * sample_rate)).exp()
}

/// A rectified peak follower with independent attack and release.
#[derive(Clone, Debug)]
pub struct Envelope {
    value: f32,
    attack: f32,
    release: f32,
}

impl Envelope {
    pub fn new(attack_secs: f32, release_secs: f32, sample_rate: f32) -> Self {
        Self {
            value: 0.0,
            attack: coefficient(attack_secs, sample_rate),
            release: coefficient(release_secs, sample_rate),
        }
    }

    pub fn set_times(&mut self, attack_secs: f32, release_secs: f32, sample_rate: f32) {
        self.attack = coefficient(attack_secs, sample_rate);
        self.release = coefficient(release_secs, sample_rate);
    }

    /// Feed one sample and return the envelope. The input is rectified here, so callers
    /// pass the signal rather than its magnitude.
    #[inline]
    pub fn follow(&mut self, x: f32) -> f32 {
        let rect = x.abs();
        // Rising and falling are different coefficients, which is the whole point: a
        // single coefficient would make a fast attack force a fast release and turn the
        // follower into a rectifier.
        let c = if rect > self.value {
            self.attack
        } else {
            self.release
        };
        self.value += (rect - self.value) * c;
        self.value
    }

    #[inline]
    pub fn value(&self) -> f32 {
        self.value
    }

    pub fn reset(&mut self) {
        self.value = 0.0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SR: f32 = 48_000.0;

    #[test]
    fn an_instant_attack_arrives_in_one_sample() {
        // The setting a gate's detector uses. Anything slower loses the transient that
        // is supposed to open the gate.
        let mut e = Envelope::new(0.0, 0.1, SR);
        assert_eq!(e.follow(0.8), 0.8);
    }

    #[test]
    fn the_time_constant_is_what_it_claims() {
        // One time constant should leave 1/e of the distance, and the 10-90 % time
        // should come out at about 2.2 of them. Both are written down here because the
        // second is what a data sheet would quote and the first is what the code does.
        let tau = 0.010;
        let mut e = Envelope::new(tau, 10.0, SR);
        let n = (tau * SR) as usize;
        for _ in 0..n {
            e.follow(1.0);
        }
        let after_one_tau = e.value();
        assert!(
            (after_one_tau - (1.0 - 1.0 / std::f32::consts::E)).abs() < 0.005,
            "one time constant reached {after_one_tau}, expected about 0.632"
        );

        let mut e = Envelope::new(tau, 10.0, SR);
        let mut at_10 = None;
        for k in 0..(SR as usize) {
            let v = e.follow(1.0);
            if at_10.is_none() && v >= 0.1 {
                at_10 = Some(k);
            }
            if v >= 0.9 {
                let span = (k - at_10.unwrap()) as f32 / SR;
                let taus = span / tau;
                assert!(
                    (taus - 2.2).abs() < 0.1,
                    "10-90 % took {taus} time constants, expected about 2.2"
                );
                return;
            }
        }
        panic!("never reached 90 %");
    }

    #[test]
    fn release_is_independent_of_attack() {
        // A fast attack must not drag the release with it.
        let mut e = Envelope::new(0.0, 0.050, SR);
        e.follow(1.0);
        for _ in 0..(0.050 * SR) as usize {
            e.follow(0.0);
        }
        let left = e.value();
        assert!(
            (left - 1.0 / std::f32::consts::E).abs() < 0.01,
            "one release constant left {left}, expected about 0.368"
        );
    }

    #[test]
    fn it_follows_peaks_and_not_the_waveform() {
        // Rectified and held: a steady sine should sit near its peak rather than
        // oscillating down to zero every half cycle.
        let mut e = Envelope::new(0.001, 0.100, SR);
        for k in 0..(SR as usize / 10) {
            let t = k as f32 / SR;
            e.follow((std::f32::consts::TAU * 200.0 * t).sin());
        }
        assert!(e.value() > 0.9, "settled at {}, expected near 1", e.value());
    }
}
