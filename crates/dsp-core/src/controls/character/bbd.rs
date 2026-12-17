//! Bucket brigade: the clock-coupled filter, and the compander wrapped round it.
//!
//! A BBD is a clocked analog shift register. Two facts follow from that and nothing else
//! in this crate expresses either of them.
//!
//! The first is the clock coupling, which [`bbd_cutoff_hz`] has: the delay *is* the clock
//! rate, so the filters that have to sit below half the clock move with the delay time.
//!
//! The second is why every bucket brigade ever sold has a compander bolted to it. Charge
//! leaks between buckets, so the noise floor of the register itself is poor — tens of dB
//! worse than the tape it was competing with. The answer was to compress on the way in and
//! expand on the way out, so quiet signal is carried high above the register's noise and
//! the expander pushes that noise back down with the signal on the way out. Everything
//! people describe as the BBD sound other than the darkness is this pair mistracking:
//! breathing on a sustained note, noise swelling behind a transient, a tail whose hiss
//! sinks with it instead of standing still.
//!
//! [`Compander`] is that pair, with the register's noise between its halves, which is the
//! only place noise can go if the expander is to act on it.

use super::rng::Rng;
use crate::primitives::envelope::Envelope;

/// The cutoff a bucket-brigade delay would have at this delay time.
///
/// Taking a 4096-stage device (an MN3005, the long one), `delay = STAGES / (2 * clock)`
/// and the filter sits near `clock / 2`, so the cutoff is `STAGES / (4 * delay)`. A 300 ms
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

/// Where the compressor's gain is allowed to stop rising, as a signal level.
///
/// A 2:1 compressor referred to full scale has gain `env^-0.5`, which is unbounded as the
/// signal approaches zero. This floor caps it at ~30 dB of make-up, which is about what
/// the NE570-era parts had.
const LEVEL_FLOOR: f32 = 1e-3;

/// The register's own noise floor at full companding, relative to full scale.
///
/// −70 dB is the right order for an MN3005 run at its nominal level; the published
/// figures are quoted against a signal level rather than a ceiling, so this is a level
/// and not a specification.
const STAGE_NOISE: f32 = 3.0e-4;

/// Detector time constants. The expander is the faster of the two.
///
/// Not a taste decision: see [`Compander::expand`] for why the pair must never come out
/// of the loop above unity, and why making the expander quicker to let go is most of
/// what keeps it there.
const COMPRESS_ATTACK: f32 = 1.5e-3;
const COMPRESS_RELEASE: f32 = 60e-3;
const EXPAND_ATTACK: f32 = 1.0e-3;
const EXPAND_RELEASE: f32 = 25e-3;

/// Compress in, expand out, with the register's noise between.
///
/// The two halves are exact inverses *at steady state* and only there. Compression
/// multiplies by `env^-0.5`; expansion multiplies by its own detected envelope, which for
/// a settled signal is exactly `env^0.5`, so the pair is unity and the delay time the
/// user asked for survives. Everything audible is the lag between the two detectors.
#[derive(Clone, Debug)]
pub struct Compander {
    amount: f32,
    compress_env: [Envelope; 2],
    expand_env: [Envelope; 2],
    /// The gain the compressor last applied, per channel, so the expander can be held to
    /// its reciprocal. See [`Compander::expand`].
    applied: [f32; 2],
    rng: [Rng; 2],
}

impl Default for Compander {
    fn default() -> Self {
        Self::new(48_000.0)
    }
}

impl Compander {
    pub fn new(sample_rate: f32) -> Self {
        Self {
            amount: 0.0,
            compress_env: std::array::from_fn(|_| {
                Envelope::new(COMPRESS_ATTACK, COMPRESS_RELEASE, sample_rate)
            }),
            expand_env: std::array::from_fn(|_| {
                Envelope::new(EXPAND_ATTACK, EXPAND_RELEASE, sample_rate)
            }),
            applied: [1.0; 2],
            // Two streams, so the channels are independent noise and not one noise panned
            // to the centre. A correlated floor would sum rather than spread.
            rng: [Rng::new(0x9e37_79b9), Rng::new(0x85eb_ca6b)],
        }
    }

    pub fn set_sample_rate(&mut self, sample_rate: f32) {
        for ch in 0..2 {
            self.compress_env[ch].set_times(COMPRESS_ATTACK, COMPRESS_RELEASE, sample_rate);
            self.expand_env[ch].set_times(EXPAND_ATTACK, EXPAND_RELEASE, sample_rate);
        }
    }

    /// `0` bypasses both halves exactly; `1` is a full 2:1 / 1:2 pair.
    pub fn set_amount(&mut self, amount: f32) {
        self.amount = amount.clamp(0.0, 1.0);
    }

    pub fn amount(&self) -> f32 {
        self.amount
    }

    pub fn is_bypassed(&self) -> bool {
        self.amount <= 0.0
    }

    pub fn reset(&mut self) {
        for ch in 0..2 {
            self.compress_env[ch].reset();
            self.expand_env[ch].reset();
            self.applied[ch] = 1.0;
        }
    }

    /// Into the register.
    ///
    /// The early return is a cost guard and not a correctness one: at amount zero both
    /// exponents are zero, `powf(0)` is exactly 1 and the noise is scaled by the amount,
    /// so the pair degenerates to a wire on its own arithmetic. Removing the branch does
    /// not change a sample, which is why
    /// `zero_amount_is_a_wire_and_not_a_quiet_compander` cannot be broken by removing it.
    #[inline]
    pub fn compress(&mut self, ch: usize, x: f32) -> f32 {
        if self.amount <= 0.0 {
            self.applied[ch] = 1.0;
            return x;
        }
        let env = self.compress_env[ch].follow(x).max(LEVEL_FLOOR);
        // `env^-0.5` is 2:1 referred to full scale; the exponent carries the amount, so
        // a partial setting is a gentler ratio rather than a blend of two signals.
        let gain = env.powf(-0.5 * self.amount);
        self.applied[ch] = gain;
        x * gain
    }

    /// Out of the register, with the register's noise added first.
    ///
    /// **The pair is clamped so it can never come out above unity.** A real compander has
    /// a signal path that goes one way; this one sits inside a feedback loop, where any
    /// net gain above 1 is a gain the loop will find and hold. The detectors mistrack by
    /// design, and during a decay the expander's envelope lags *above* the truth, so the
    /// uncapped pair reaches about +1.5 dB — which a loop at 0.95 turns into a tail that
    /// never ends. Capping the product at 1 keeps every mistracking that attenuates,
    /// which is all of the audible ones, and discards the one that cannot be allowed.
    #[inline]
    pub fn expand(&mut self, ch: usize, x: f32) -> f32 {
        if self.amount <= 0.0 {
            return x;
        }
        let noisy = x + self.rng[ch].bipolar() * STAGE_NOISE * self.amount;
        let env = self.expand_env[ch].follow(noisy).max(LEVEL_FLOOR);
        // **`p / (1 - p)` and not `p`, and the difference only shows below full amount.**
        // The compressor applies `env_c^-p`, so what the expander's own detector sees is
        // `env_c^(1-p)`; to put back exactly `env_c^p` it has to raise that to
        // `p / (1 - p)`. At `p = 0.5` the exponent is 1 and the two coincide, which is why
        // a plain `self.amount` was right at full companding and wrong everywhere else —
        // at amount 0.5 the pair settled 2.5 dB down at low level, which is a decay
        // control. The clamp below hid it from the test until the exponent was mutated.
        let p = 0.5 * self.amount;
        let gain = env.powf(p / (1.0 - p)).min(1.0 / self.applied[ch]);
        noisy * gain
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Sample rate for the tests here; the detector times are in seconds, so one is
    /// needed and it may as well be the familiar one.
    const SR: f32 = 48_000.0;

    /// RMS in and RMS out over a settled stretch, which is the only honest way to read a
    /// gain through a pair that is deliberately time-varying.
    fn settled_gain(amount: f32, level: f32) -> f32 {
        let mut c = Compander::new(SR);
        c.set_amount(amount);
        let n = SR as usize / 4;
        let (mut si, mut so) = (0.0f32, 0.0f32);
        for k in 0..n {
            let v = level * (std::f32::consts::TAU * 220.0 * k as f32 / SR).sin();
            let through = c.compress(0, v);
            let out = c.expand(0, through);
            // Skip the detectors' own settling, which is the slower of the two releases.
            if k > n / 2 {
                si += v * v;
                so += out * out;
            }
        }
        (so / si.max(1e-30)).sqrt()
    }

    #[test]
    fn a_settled_compander_is_a_wire_so_the_decay_time_survives() {
        // The property the whole pair rests on. If the halves did not invert each other
        // at steady state, engaging the BBD flavour would quietly change the delay's
        // feedback gain, and Character would be a decay control.
        // **At partial amounts as well as at full.** The two halves coincide at amount
        // 1 whatever the expander's exponent is, so a test that only read full
        // companding could not see the exponent at all — and the exponent was wrong.
        for amount in [0.35f32, 0.6, 1.0] {
            for level in [0.05f32, 0.2, 0.7] {
                let g = settled_gain(amount, level);
                let db = 20.0 * g.log10();
                println!("  amount {amount}, level {level}: {db:+.2} dB");
                assert!(
                    db.abs() < 0.5,
                    "a settled pair at amount {amount} and level {level} has net gain \
                     {db:.2} dB, not unity"
                );
            }
        }
    }

    #[test]
    fn the_pair_never_comes_out_of_a_loop_above_unity() {
        // The clamp, measured on the case that motivated it: a decaying signal, where
        // the expander's envelope lags above the truth.
        //
        // Window RMS and not an instantaneous ratio. The pair adds the register's noise,
        // so `out / in` at a zero crossing divides noise by nothing and reads in the
        // hundreds — which is the first version of this test, and it was measuring the
        // noise floor's existence rather than the loop's gain.
        let mut c = Compander::new(SR);
        c.set_amount(1.0);
        let window = (SR * 0.01) as usize;
        let (mut si, mut so) = (0.0f32, 0.0f32);
        let mut worst: f32 = 0.0;
        for k in 0..(SR as usize) {
            let t = k as f32 / SR;
            // A burst that stops dead, which is the hardest case for the detectors.
            let env = if t < 0.2 {
                1.0
            } else {
                (-(t - 0.2) * 12.0).exp()
            };
            let v = env * (std::f32::consts::TAU * 400.0 * k as f32 / SR).sin();
            let through = c.compress(0, v);
            let out = c.expand(0, through);
            si += v * v;
            so += out * out;
            if k % window == window - 1 {
                let rms_in = (si / window as f32).sqrt();
                // Only where the signal is clear of the register's own floor; below
                // that the ratio is the noise and the loop has nothing to hold on to.
                if rms_in > STAGE_NOISE * 10.0 {
                    worst = worst.max((so / si).sqrt());
                }
                si = 0.0;
                so = 0.0;
            }
        }
        assert!(
            worst <= 1.0 + 1e-3,
            "the pair reached a gain of {worst:.3}, which a feedback loop would hold"
        );
        assert!(
            worst > 0.5,
            "the worst window read {worst:.3}, so the sweep never engaged the pair at all"
        );
    }

    #[test]
    fn the_registers_noise_sinks_with_the_signal_instead_of_standing_still() {
        // What companding is *for*, and the one claim that separates this flavour's noise
        // from the digital flavour's. Quantisation noise is a fixed amplitude, so it
        // stands still while a tail decays. Companded noise is multiplied by the
        // expander's envelope, so it goes down with the tail.
        //
        // **Read at idle, and two earlier readings are recorded here because each of them
        // passed while measuring something else.**
        //
        // `out - v` under a steady tone: that difference is mostly the pair's gain error,
        // which scales with the signal, so it passed with the register's noise moved
        // *after* the expander, where it cannot breathe at all.
        //
        // The broadband residual after fitting the tone out, loud against quiet: better,
        // and it is a real reading, but under any signal the residual is dominated by the
        // companding artefacts rather than by the floor. It passed the same mutation —
        // 1.87e-3 under a loud tone against a register floor of 3e-4 — and removing the
        // noise outright moved it only from 2.20e-5 to 1.86e-5 under a quiet one.
        //
        // What has no signal in it to confuse the reading is silence, and silence is also
        // where the claim lives: with nothing to mask, the expander closes down. The two
        // assertions bracket it from both sides, because 65 dB of headroom between them
        // is the whole measurement.
        let mut c = Compander::new(SR);
        c.set_amount(1.0);
        let n = SR as usize / 4;
        let mut acc = 0.0f32;
        for k in 0..n {
            let through = c.compress(0, 0.0);
            let out = c.expand(0, through);
            if k > n / 2 {
                acc += out * out;
            }
        }
        let idle = (acc / (n - n / 2) as f32).sqrt();
        println!("  idle floor {idle:.3e} against a register floor of {STAGE_NOISE:.3e}");
        assert!(
            idle < STAGE_NOISE * 0.1,
            "with no signal at all the output still sat at {idle:.3e} against a register \
             floor of {STAGE_NOISE:.3e}; an expander that does not close down is not a \
             compander"
        );
        assert!(
            idle > 0.0,
            "the idle output is exactly silent, so there is no register floor here for \
             the expander to be pulling down and the reading above is vacuous — an \
             analog path hisses a little at idle and that is what distinguishes it"
        );
    }

    #[test]
    fn zero_amount_is_a_wire_and_not_a_quiet_compander() {
        let mut c = Compander::new(SR);
        c.set_amount(0.0);
        assert!(c.is_bypassed());
        for x in [-0.9f32, -1e-7, 0.0, 0.31, 1.0] {
            assert_eq!(c.compress(0, x), x);
            assert_eq!(c.expand(0, x), x, "a bypassed register still added noise");
        }
    }

    #[test]
    fn a_bucket_brigade_is_dark_when_long_and_bright_when_short() {
        // The coupling, which is the other half of the model: brightness is not a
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
