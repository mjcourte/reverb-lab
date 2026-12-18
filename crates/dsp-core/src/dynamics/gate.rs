//! A noise gate and downward expander.
//!
//! Hysteresis, hold, attack and release all exist to stop a gate behaving like a switch,
//! which chatters on anything hovering near the threshold. Removing any of them brings
//! that back.
//!
//! Three things are deliberately not controls. Hysteresis is a fixed margin, as on the
//! desks this follows, because a setting for it is a way to switch the fix off. Stereo is
//! linked — one detector, one gain — because per-channel gains move the image every time
//! the gate opens. And ratio is continuous rather than a gate/expander mode switch, since
//! by 20:1 the curve is already a hard gate.

use crate::primitives::envelope::{coefficient, Envelope};
use crate::util::{db_to_lin, lin_to_db};

/// How far below the opening threshold the gate has to fall before it closes.
///
/// Three decibels, fixed. Too little and a steady signal near the threshold chatters;
/// too much and the gate refuses to close on material that genuinely decays.
pub const HYSTERESIS_DB: f32 = 3.0;

/// The detector's own release, which is not the Release control.
///
/// Long enough that the envelope of a low note does not dip between cycles — 10 ms is
/// four periods of a 400 Hz tone and two of 200 Hz — and short enough that what is heard
/// closing is the gain's Release rather than this. Hold exists for the cases this cannot
/// cover.
const DETECTOR_RELEASE_MS: f32 = 10.0;

/// The ratio at and below which the gate does nothing at all.
pub const BYPASS_RATIO: f32 = 1.0;

#[derive(Clone, Debug)]
pub struct Gate {
    sample_rate: f32,
    detector: Envelope,

    threshold_db: f32,
    open_level: f32,
    close_level: f32,
    floor_db: f32,
    ratio: f32,

    attack: f32,
    release: f32,
    hold_samples: u32,

    gain: f32,
    hold_left: u32,
    open: bool,
}

impl Gate {
    pub fn new(sample_rate: f32) -> Self {
        let mut g = Self {
            sample_rate,
            // Instant attack on the detector: a gate that smooths its own key signal
            // cannot open on a transient, which is the one thing it has to do.
            detector: Envelope::new(0.0, DETECTOR_RELEASE_MS * 1e-3, sample_rate),
            threshold_db: -40.0,
            open_level: 0.0,
            close_level: 0.0,
            floor_db: -60.0,
            ratio: BYPASS_RATIO,
            attack: 1.0,
            release: 1.0,
            hold_samples: 0,
            // Open, so a gate that is switched on mid-note does not have to let the
            // signal back in before it can be heard.
            gain: 1.0,
            hold_left: 0,
            open: true,
        };
        g.set_threshold_db(-40.0);
        g.set_attack_ms(1.0);
        g.set_release_ms(100.0);
        g.set_hold_ms(10.0);
        g
    }

    pub fn prepare(&mut self, sample_rate: f32) {
        self.sample_rate = sample_rate;
        self.detector = Envelope::new(0.0, DETECTOR_RELEASE_MS * 1e-3, sample_rate);
        self.set_attack_ms(self.attack_ms());
        self.set_release_ms(self.release_ms());
        self.set_hold_ms(self.hold_ms());
        self.reset();
    }

    pub fn reset(&mut self) {
        self.detector.reset();
        self.gain = 1.0;
        self.hold_left = 0;
        self.open = true;
    }

    pub fn set_threshold_db(&mut self, db: f32) {
        self.threshold_db = db;
        self.open_level = db_to_lin(db);
        self.close_level = db_to_lin(db - HYSTERESIS_DB);
    }

    /// How far down "closed" is, in decibels below unity. Zero is no attenuation.
    pub fn set_range_db(&mut self, db: f32) {
        self.floor_db = -db.abs();
    }

    /// 1:1 is a bypass; by 20:1 the curve is indistinguishable from a hard gate.
    pub fn set_ratio(&mut self, ratio: f32) {
        self.ratio = ratio.max(BYPASS_RATIO);
    }

    pub fn set_attack_ms(&mut self, ms: f32) {
        self.attack = coefficient(ms * 1e-3, self.sample_rate);
    }

    pub fn set_release_ms(&mut self, ms: f32) {
        self.release = coefficient(ms * 1e-3, self.sample_rate);
    }

    pub fn set_hold_ms(&mut self, ms: f32) {
        self.hold_samples = (ms * 1e-3 * self.sample_rate).max(0.0) as u32;
    }

    fn attack_ms(&self) -> f32 {
        Self::ms_from(self.attack, self.sample_rate)
    }

    fn release_ms(&self) -> f32 {
        Self::ms_from(self.release, self.sample_rate)
    }

    fn hold_ms(&self) -> f32 {
        self.hold_samples as f32 * 1e3 / self.sample_rate
    }

    fn ms_from(coeff: f32, sample_rate: f32) -> f32 {
        if coeff >= 1.0 {
            return 0.0;
        }
        -1e3 / ((1.0 - coeff).ln() * sample_rate)
    }

    /// The gain the gate is currently applying, for metering and for tests.
    #[inline]
    pub fn gain(&self) -> f32 {
        self.gain
    }

    /// What the detector is hearing, as a linear amplitude, for a meter.
    ///
    /// The key the threshold is compared against, so a panel drawing this beside the
    /// threshold is showing the comparison the gate itself makes.
    #[inline]
    pub fn key_level(&self) -> f32 {
        self.detector.value()
    }

    #[inline]
    pub fn is_open(&self) -> bool {
        self.open
    }

    /// One stereo sample. `key_l` and `key_r` are what the gate listens to, which need
    /// not be what it attenuates: gating a reverb tail with the dry signal is the whole
    /// point of keeping them separate.
    #[inline]
    pub fn process_sample(&mut self, l: f32, r: f32, key_l: f32, key_r: f32) -> (f32, f32) {
        // One detector over both channels, so the gain is common and the image cannot
        // move when the gate opens.
        let key = key_l.abs().max(key_r.abs());
        let env = self.detector.follow(key);

        // The bypass stops at the gain, not at the detector: a threshold is set by
        // reading the key against it, and a key that only arrived once the ratio was up
        // would have to be found in the dark. The pair returns untouched either way, and
        // the open/hold state is left where it stood, there being nothing to hold open.
        // `README.md`.
        if self.ratio <= BYPASS_RATIO {
            self.gain = 1.0;
            return (l, r);
        }

        if env >= self.open_level {
            self.open = true;
            self.hold_left = self.hold_samples;
        } else if env < self.close_level {
            // Between the two levels nothing happens, which is the hysteresis: the
            // signal has to fall past the close level before the hold even starts.
            if self.hold_left > 0 {
                self.hold_left -= 1;
            } else {
                self.open = false;
            }
        }

        let target = if self.open {
            1.0
        } else {
            let under = (self.threshold_db - lin_to_db(env)).max(0.0);
            db_to_lin((-under * (self.ratio - 1.0)).max(self.floor_db))
        };

        let c = if target > self.gain {
            self.attack
        } else {
            self.release
        };
        self.gain += (target - self.gain) * c;
        (l * self.gain, r * self.gain)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SR: f32 = 48_000.0;

    fn hard() -> Gate {
        let mut g = Gate::new(SR);
        g.set_ratio(20.0);
        g.set_threshold_db(-20.0);
        g.set_range_db(60.0);
        g.set_attack_ms(0.1);
        g.set_release_ms(10.0);
        g.set_hold_ms(0.0);
        g
    }

    /// Run `n` samples of a constant magnitude through as both signal and key.
    fn drive(g: &mut Gate, level: f32, n: usize) -> f32 {
        let mut last = 0.0;
        for k in 0..n {
            // Alternating sign so the detector sees a peak rather than DC.
            let s = if k % 2 == 0 { level } else { -level };
            last = g.process_sample(s, s, s, s).0.abs();
        }
        last
    }

    #[test]
    fn a_ratio_of_one_passes_everything_untouched() {
        // The off position, and it has to be exact rather than nearly: a gate at 1:1
        // sitting in the signal path must not colour it.
        let mut g = Gate::new(SR);
        g.set_ratio(1.0);
        g.set_threshold_db(0.0);
        for k in 0..1000 {
            let s = 1e-6 * k as f32;
            let (l, r) = g.process_sample(s, -s, s, -s);
            assert_eq!(l, s);
            assert_eq!(r, -s);
        }
    }

    /// A bypassed gate still hears, so the threshold can be found before the ratio is up.
    ///
    /// Two claims in one test, and both matter: the detector has followed the key, and
    /// the pair came back bit-identical while it did.
    #[test]
    fn the_key_still_reads_while_the_gate_is_bypassed() {
        let mut g = Gate::new(SR);
        g.set_ratio(BYPASS_RATIO);
        let level = db_to_lin(-12.0);
        for k in 0..(SR as usize / 10) {
            let s = if k % 2 == 0 { level } else { -level };
            let (l, r) = g.process_sample(s, -s, s, -s);
            assert_eq!((l, r), (s, -s), "a bypassed gate touched the signal");
        }
        let key_db = lin_to_db(g.key_level());
        assert!(
            (key_db + 12.0).abs() < 0.5,
            "the key read {key_db} dB where the source was at -12 dB"
        );
        assert_eq!(g.gain(), 1.0);
    }

    #[test]
    fn a_signal_above_the_threshold_passes_at_unity() {
        let mut g = hard();
        let out = drive(&mut g, 0.5, 4800);
        assert!((out - 0.5).abs() < 1e-3, "passed at {out}, expected 0.5");
        assert!(g.is_open());
    }

    #[test]
    fn a_signal_below_the_threshold_is_held_down_to_the_range() {
        // Range is a floor, not a target: a steep ratio should reach it and stop there.
        let mut g = hard();
        drive(&mut g, 0.5, 1000);
        drive(&mut g, 0.0, (0.5 * SR) as usize);
        let floor = db_to_lin(-60.0);
        assert!(
            g.gain() <= floor * 1.3,
            "closed to {} ({} dB), expected the -60 dB floor",
            g.gain(),
            lin_to_db(g.gain())
        );
    }

    #[test]
    fn the_hold_keeps_the_gate_open_for_as_long_as_it_says() {
        // The control this exists for: without it, anything that dips mid-note retriggers.
        for hold_ms in [5.0f32, 25.0, 100.0] {
            let mut g = hard();
            g.set_hold_ms(hold_ms);
            drive(&mut g, 0.5, 1000);
            assert!(g.is_open());

            // Count how long it stays open with no signal at all.
            let mut open_for = 0usize;
            for _ in 0..(SR as usize) {
                g.process_sample(0.0, 0.0, 0.0, 0.0);
                if !g.is_open() {
                    break;
                }
                open_for += 1;
            }
            let held_ms = open_for as f32 * 1e3 / SR;
            // The detector has to fall past the close level before the hold starts, so
            // the measured figure is the hold plus that fall and never less than it.
            assert!(
                held_ms >= hold_ms,
                "asked {hold_ms} ms of hold, stayed open {held_ms} ms"
            );
            assert!(
                held_ms < hold_ms + 60.0,
                "asked {hold_ms} ms of hold, stayed open {held_ms} ms — too long to be \
                 the detector's own fall"
            );
        }
    }

    #[test]
    fn hysteresis_stops_a_signal_at_the_threshold_from_chattering() {
        // A level sitting between the open and close levels must not toggle. Without
        // hysteresis this is the worst case for a gate, and it is a common one: a note
        // decaying through the threshold.
        let mut g = hard();
        g.set_hold_ms(0.0);
        let between = db_to_lin(-20.0 - HYSTERESIS_DB * 0.5);
        drive(&mut g, 0.5, 1000);
        assert!(g.is_open());
        let mut flips = 0;
        let mut was = g.is_open();
        for k in 0..(SR as usize) {
            let s = if k % 2 == 0 { between } else { -between };
            g.process_sample(s, s, s, s);
            if g.is_open() != was {
                flips += 1;
                was = g.is_open();
            }
        }
        assert_eq!(
            flips, 0,
            "the gate toggled {flips} times inside its hysteresis"
        );
    }

    #[test]
    fn the_two_channels_always_get_the_same_gain() {
        // An unlinked gate moves the image as it opens. Here a signal present only on
        // the left must still scale both sides identically.
        let mut g = hard();
        for k in 0..(SR as usize / 2) {
            let s = if k % 2 == 0 { 0.5 } else { -0.5 };
            let (l, r) = g.process_sample(s, s, s, 0.0);
            assert!(
                (l - r).abs() < 1e-9,
                "channels diverged: {l} against {r} at sample {k}"
            );
        }
    }

    #[test]
    fn an_expander_reduces_less_than_a_gate_at_the_same_level() {
        // What the ratio is for. At a level below the threshold, a gentle slope should
        // sit well above a steep one.
        let mut gentle = hard();
        gentle.set_ratio(2.0);
        let mut steep = hard();
        steep.set_ratio(20.0);
        let level = db_to_lin(-30.0);
        drive(&mut gentle, 0.5, 1000);
        drive(&mut steep, 0.5, 1000);
        let n = (0.5 * SR) as usize;
        drive(&mut gentle, level, n);
        drive(&mut steep, level, n);
        assert!(
            lin_to_db(gentle.gain()) > lin_to_db(steep.gain()) + 10.0,
            "2:1 gave {:.1} dB and 20:1 gave {:.1} dB — not far enough apart to be a ratio",
            lin_to_db(gentle.gain()),
            lin_to_db(steep.gain())
        );
    }

    #[test]
    fn the_attack_is_slow_enough_not_to_click() {
        // A step in gain is a step in the signal. The attack must actually take time.
        let mut g = hard();
        g.set_attack_ms(10.0);
        // Close it first: the gate starts open at unity, so opening is only observable
        // from a closed state.
        drive(&mut g, 0.0, (0.5 * SR) as usize);
        assert!(!g.is_open());
        let mut biggest = 0.0f32;
        let mut prev = g.gain();
        for k in 0..(SR as usize / 10) {
            let s = if k % 2 == 0 { 0.5 } else { -0.5 };
            g.process_sample(s, s, s, s);
            biggest = biggest.max((g.gain() - prev).abs());
            prev = g.gain();
        }
        // One sample of a 10 ms time constant is about 0.2 % of the distance.
        assert!(
            biggest < 0.01,
            "gain jumped {biggest} in one sample, which is a click"
        );
    }
}
