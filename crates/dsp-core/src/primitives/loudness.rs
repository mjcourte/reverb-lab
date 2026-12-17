//! What a level sounds like rather than what it measures: the A-weighting curve, and a
//! window over the weighted power.
//!
//! [`AWeighting`] is the IEC 61672 curve, assembled from the sections in
//! [`magnitude`](super::magnitude) rather than from coefficients of its own: three
//! biquads, because the curve's six poles fall into pairs and every one of its zeros is
//! at DC. [`Loudness`] is that curve over a stereo pair with a one-pole window on the
//! mean square, which is the thing a player compares two signals by.
//!
//! The curve is an estimator and says so. It is the broadband weighting a sound level
//! meter uses, not a loudness model: it has no gating, no channel weighting and no
//! short-term and integrated pair, and it is fitted at 40 phon, so it under-weights bass
//! in loud material. What it is good for is the difference between two signals measured
//! the same way, which is what `dsp-plugins/src/meters.rs` asks it for.

use super::envelope::coefficient;
use super::magnitude::Biquad;
use crate::util::lin_to_db;

/// Where the curve is pinned to unity, in hertz. The convention every published
/// A-weighting table is written against.
pub const A_WEIGHT_REFERENCE_HZ: f32 = 1_000.0;

/// The curve's pole frequencies, in hertz, as IEC 61672 states them.
///
/// `A(s) = k s^4 / [(s + w1)^2 (s + w2) (s + w3) (s + w4)^2]`, so the first and the last
/// are double poles and carry the four zeros at DC with them.
const POLE_HZ: [f32; 4] = [20.598_997, 107.652_65, 737.862_23, 12_194.217];

/// Q of a two-pole section whose poles are both real and in the same place.
///
/// A second-order high-pass at this Q is `s^2 / (s + w)^2`, which is the double pole and
/// the double zero at DC in one section. Any higher and the pair goes complex, which is a
/// resonance the curve does not have.
const DOUBLE_POLE_Q: f32 = 0.5;

/// The two single poles as one low-pass section, as `(corner, q)`.
///
/// `(s + w2)(s + w3) = s^2 + (w2 + w3) s + w2 w3`, which is the form a biquad takes with
/// `w0` the geometric mean of the two and `Q = w0 / (w2 + w3)`. One second-order section
/// rather than two one-poles, because `OnePoleLp` is impulse invariant and flattens out
/// towards Nyquist where this curve is still meant to be falling: the pair of them put
/// the top of the band several decibels high. The biquad is bilinear and does not.
fn single_poles() -> (f32, f32) {
    let corner = (POLE_HZ[1] * POLE_HZ[2]).sqrt();
    (corner, corner / (POLE_HZ[1] + POLE_HZ[2]))
}

/// The A-weighting curve: unity at [`A_WEIGHT_REFERENCE_HZ`], falling either side of it.
///
/// Six poles and four zeros, as three sections: a high-pass apiece for the two double
/// poles, which is where all four zeros live, and a low-pass for the two single ones. The
/// cascade's shape is then the curve, and its overall gain is the one number left to set.
#[derive(Clone, Debug)]
pub struct AWeighting {
    low: Biquad,
    mid: Biquad,
    high: Biquad,
    gain: f32,
}

impl Default for AWeighting {
    fn default() -> Self {
        Self::new(48_000.0)
    }
}

impl AWeighting {
    pub fn new(sample_rate: f32) -> Self {
        let (corner, q) = single_poles();
        let mut curve = Self {
            low: Biquad::highpass(POLE_HZ[0], DOUBLE_POLE_Q, sample_rate),
            mid: Biquad::lowpass(corner, q, sample_rate),
            high: Biquad::highpass(POLE_HZ[3], DOUBLE_POLE_Q, sample_rate),
            gain: 1.0,
        };
        curve.normalise(sample_rate);
        curve
    }

    /// Redesign for a new rate, keeping the filter state, as the biquads' own setters do.
    pub fn set_sample_rate(&mut self, sample_rate: f32) {
        let (corner, q) = single_poles();
        self.low
            .set_highpass(POLE_HZ[0], DOUBLE_POLE_Q, sample_rate);
        self.mid.set_lowpass(corner, q, sample_rate);
        self.high
            .set_highpass(POLE_HZ[3], DOUBLE_POLE_Q, sample_rate);
        self.normalise(sample_rate);
    }

    /// Pin the cascade to unity at the reference, from its own coefficients.
    ///
    /// Derived rather than written down, because the bilinear transform puts the sections
    /// where the sample rate says and a constant fitted at one rate is wrong at the next.
    fn normalise(&mut self, sample_rate: f32) {
        self.gain = 1.0;
        let at_reference = self.magnitude_at(A_WEIGHT_REFERENCE_HZ, sample_rate);
        if at_reference > 0.0 {
            self.gain = 1.0 / at_reference;
        }
    }

    /// The curve's magnitude at one frequency, as a linear ratio.
    ///
    /// The product of the three sections, each asked from its coefficients. No sine is
    /// driven and no state is touched, so this is callable while the thing is running.
    pub fn magnitude_at(&self, hz: f32, sample_rate: f32) -> f32 {
        self.gain
            * self.low.magnitude_at(hz, sample_rate)
            * self.mid.magnitude_at(hz, sample_rate)
            * self.high.magnitude_at(hz, sample_rate)
    }

    pub fn reset(&mut self) {
        self.low.reset();
        self.mid.reset();
        self.high.reset();
    }

    #[inline(always)]
    pub fn process(&mut self, x: f32) -> f32 {
        let y = self.low.process(x);
        let y = self.mid.process(y);
        self.gain * self.high.process(y)
    }
}

/// A weighted level in decibels, over a window, for a stereo pair.
///
/// Both channels are weighted and the window runs on the mean of the two squares, rather
/// than on a mono sum. The signals this is pointed at are reverb outputs, which are
/// deliberately decorrelated: summing the sides reads a wide tail quieter than it is, by
/// as much as the picture being wide, and that error lands in exactly the reading a
/// player would use to correct it.
#[derive(Clone, Debug)]
pub struct Loudness {
    left: AWeighting,
    right: AWeighting,
    mean_square: f32,
    window: f32,
}

impl Loudness {
    /// A window stated as a one-pole time constant, not a 10-90 % time: the same
    /// convention as [`Envelope`](super::envelope::Envelope), which is where the
    /// coefficient comes from.
    pub fn new(window_secs: f32, sample_rate: f32) -> Self {
        Self {
            left: AWeighting::new(sample_rate),
            right: AWeighting::new(sample_rate),
            mean_square: 0.0,
            window: coefficient(window_secs, sample_rate),
        }
    }

    /// Redesign for a rate and a window, keeping the reading.
    pub fn prepare(&mut self, window_secs: f32, sample_rate: f32) {
        self.left.set_sample_rate(sample_rate);
        self.right.set_sample_rate(sample_rate);
        self.window = coefficient(window_secs, sample_rate);
    }

    pub fn reset(&mut self) {
        self.left.reset();
        self.right.reset();
        self.mean_square = 0.0;
    }

    /// Weight one frame and fold it into the window.
    #[inline(always)]
    pub fn observe(&mut self, l: f32, r: f32) {
        let wl = self.left.process(l);
        let wr = self.right.process(r);
        let power = (wl * wl + wr * wr) * 0.5;
        self.mean_square += (power - self.mean_square) * self.window;
    }

    /// The weighted level, in decibels, with full scale at zero.
    ///
    /// Amplitude decibels from the mean square, so a sine at full scale reads its RMS and
    /// not its peak: this is a level to compare against another level, and the peak is
    /// what the level bar beside it is for.
    pub fn level_db(&self) -> f32 {
        lin_to_db(self.mean_square.max(0.0).sqrt())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::f32::consts::TAU;

    const SR: f32 = 48_000.0;

    /// IEC 61672-1 table 2, the A-weighting at the third-octave centres, in decibels.
    ///
    /// The published figures rather than anything this crate computed. Quoted to one
    /// decimal, which is how the standard quotes them.
    const A_WEIGHT_DB: [(f32, f32); 25] = [
        (31.5, -39.4),
        (40.0, -34.6),
        (50.0, -30.2),
        (63.0, -26.2),
        (80.0, -22.5),
        (100.0, -19.1),
        (125.0, -16.1),
        (160.0, -13.4),
        (200.0, -10.9),
        (250.0, -8.6),
        (315.0, -6.6),
        (400.0, -4.8),
        (500.0, -3.2),
        (630.0, -1.9),
        (800.0, -0.8),
        (1_000.0, 0.0),
        (1_250.0, 0.6),
        (1_600.0, 1.0),
        (2_000.0, 1.2),
        (2_500.0, 1.3),
        (3_150.0, 1.2),
        (4_000.0, 1.0),
        (5_000.0, 0.5),
        (6_300.0, -0.1),
        (8_000.0, -1.1),
    ];

    /// How far the digital curve may sit from the published one, in decibels.
    ///
    /// Two bounds, because the error has two causes. Below the crossover the only error is
    /// the bilinear transform's frequency warp on sections that sit well inside the band,
    /// and it is small at every rate a host offers. Above it, the double pole at 12.2 kHz
    /// is close enough to Nyquist for the warp to bite, and the gap closes as the rate
    /// rises. Class 1 instruments are allowed 1.5 dB at the top of this table, so a curve
    /// inside the looser bound is good enough to compare two signals with.
    const TOLERANCE_DB: f32 = 0.25;
    const TOP_TOLERANCE_DB: f32 = 0.9;
    const TOLERANCE_CROSSOVER_HZ: f32 = 2_000.0;

    #[test]
    fn the_curve_is_the_published_one() {
        // Every rate a host can hand us, because the curve is derived at the rate and a
        // table that only held at 48 kHz would be a curve that quietly moved at 96.
        for sample_rate in [44_100.0, 48_000.0, 88_200.0, 96_000.0, 176_400.0, 192_000.0] {
            let curve = AWeighting::new(sample_rate);
            for (hz, want) in A_WEIGHT_DB {
                let got = 20.0 * curve.magnitude_at(hz, sample_rate).log10();
                let allowed = if hz <= TOLERANCE_CROSSOVER_HZ {
                    TOLERANCE_DB
                } else {
                    TOP_TOLERANCE_DB
                };
                if sample_rate == SR {
                    println!("{hz:>8.1} Hz: {got:>6.2} dB against {want:>5.1}");
                }
                assert!(
                    (got - want).abs() <= allowed,
                    "at {sample_rate} Hz, {hz} Hz reads {got} dB where the standard says {want}"
                );
            }
        }
    }

    #[test]
    fn the_reference_frequency_is_untouched() {
        for sample_rate in [44_100.0, 48_000.0, 96_000.0, 192_000.0] {
            let curve = AWeighting::new(sample_rate);
            let at_1k = curve.magnitude_at(A_WEIGHT_REFERENCE_HZ, sample_rate);
            assert!(
                (at_1k - 1.0).abs() < 1e-4,
                "{sample_rate} Hz: 1 kHz reads {at_1k}"
            );
        }
    }

    /// What the cascade does to a sine is what it says it does to that frequency.
    ///
    /// The one that matters: `magnitude_at` is arithmetic over coefficients and `process`
    /// is the code the audio runs through, and the window below is calibrated against the
    /// first while the plugin hears the second.
    #[test]
    fn the_stated_curve_is_the_curve_it_plays() {
        let curve = AWeighting::new(SR);
        for hz in [50.0, 200.0, 1_000.0, 2_000.0, 6_300.0] {
            let mut played = AWeighting::new(SR);
            let mut peak = 0.0f32;
            // Two tenths of a second, the first of which is thrown away: the sections
            // start empty and a magnitude is a steady state.
            let settle = (SR * 0.1) as usize;
            for k in 0..(settle * 2) {
                let x = (TAU * hz * k as f32 / SR).sin();
                let y = played.process(x);
                if k >= settle {
                    peak = peak.max(y.abs());
                }
            }
            let stated = curve.magnitude_at(hz, SR);
            assert!(
                (peak - stated).abs() < 0.02 * stated.max(0.05),
                "{hz} Hz: played {peak}, stated {stated}"
            );
        }
    }

    /// Fill a window with a sine of the given amplitude and read it back.
    fn settled_db(amplitude: f32, hz: f32, window_secs: f32) -> f32 {
        let mut loudness = Loudness::new(window_secs, SR);
        let n = (SR * window_secs * 12.0) as usize;
        for k in 0..n {
            let x = amplitude * (TAU * hz * k as f32 / SR).sin();
            loudness.observe(x, x);
        }
        loudness.level_db()
    }

    /// At the reference frequency the weighting is out of the way, so the reading is the
    /// RMS of what went in: 3 dB under a sine's own amplitude.
    #[test]
    fn a_sine_at_the_reference_reads_its_rms() {
        for amplitude_db in [0.0, -6.0, -20.0] {
            let amplitude = crate::util::db_to_lin(amplitude_db);
            let got = settled_db(amplitude, A_WEIGHT_REFERENCE_HZ, 0.4);
            let want = amplitude_db - 3.01;
            assert!(
                (got - want).abs() < 0.1,
                "a {amplitude_db} dB sine read {got}, expected {want}"
            );
        }
    }

    /// A level is a ratio, so the window's own reading tracks the weighting: a 100 Hz
    /// sine reads the table's figure below a 1 kHz one of the same amplitude.
    #[test]
    fn the_window_reads_through_the_weighting() {
        let reference = settled_db(0.5, A_WEIGHT_REFERENCE_HZ, 0.4);
        let low = settled_db(0.5, 100.0, 0.4);
        let table = A_WEIGHT_DB
            .iter()
            .find(|(hz, _)| *hz == 100.0)
            .expect("100 Hz is in the table")
            .1;
        assert!(
            (low - reference - table).abs() < TOLERANCE_DB,
            "100 Hz sat {} dB under 1 kHz, where the table says {table}",
            low - reference
        );
    }

    /// Silence empties the window instead of holding the last reading, and the floor is a
    /// number rather than negative infinity.
    #[test]
    fn the_window_empties_and_has_a_floor() {
        let mut loudness = Loudness::new(0.05, SR);
        for k in 0..(SR as usize) {
            let x = (TAU * 1_000.0 * k as f32 / SR).sin();
            loudness.observe(x, x);
        }
        let playing = loudness.level_db();
        for _ in 0..(SR as usize) {
            loudness.observe(0.0, 0.0);
        }
        assert!(playing > -6.0, "a full-scale sine read {playing}");
        // A one-pole on the power empties exponentially, so a second against a 50 ms
        // window is twenty time constants and the reading is far below any meter floor.
        assert!(
            loudness.level_db() < -60.0,
            "a second of silence left {}",
            loudness.level_db()
        );
        assert!(loudness.level_db().is_finite());
    }

    /// Two decorrelated channels read as the power in both, not as what is left after
    /// summing them.
    ///
    /// The reason the pair is weighted separately. Fed a sine against its own inverse, a
    /// mono sum is silence and the honest reading is the level of either side.
    #[test]
    fn opposite_channels_do_not_cancel() {
        let mut loudness = Loudness::new(0.4, SR);
        for k in 0..(SR as usize * 2) {
            let x = (TAU * 1_000.0 * k as f32 / SR).sin();
            loudness.observe(x, -x);
        }
        let got = loudness.level_db();
        assert!(
            (got + 3.01).abs() < 0.1,
            "an anti-phase pair read {got}, expected the level of one side"
        );
    }

    #[test]
    fn reset_empties_the_window() {
        let mut loudness = Loudness::new(0.4, SR);
        for _ in 0..1_000 {
            loudness.observe(1.0, 1.0);
        }
        loudness.reset();
        assert!(
            loudness.level_db() < -100.0,
            "reset left {}",
            loudness.level_db()
        );
    }
}
