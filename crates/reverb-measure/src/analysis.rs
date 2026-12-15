//! Decay analysis: Schroeder backward integration, least-squares T60, octave bands.
//!
//! Schroeder, "New Method of Measuring Reverberation Time", JASA, 1965.

use crate::ir::Ir;
use dsp_core::{util::lin_to_db, Biquad};
use realfft::RealFftPlanner;

/// ISO 3382 octave band centres, Hz.
pub const OCTAVE_CENTERS: [f32; 7] = [125.0, 250.0, 500.0, 1_000.0, 2_000.0, 4_000.0, 8_000.0];

/// Result of fitting a decay slope to an energy decay curve.
#[derive(Clone, Copy, Debug)]
pub struct Decay {
    /// Extrapolated -60 dB decay time in seconds.
    pub t60: f32,
    /// Fitted slope in dB per second (negative for a decaying tail).
    pub slope_db_per_sec: f32,
    /// Coefficient of determination of the fit; below ~0.98 the "decay" is not a
    /// straight line and the T60 number should not be trusted.
    pub r_squared: f32,
    /// dB window the fit actually used.
    pub fit_range_db: (f32, f32),
}

/// Schroeder backward integration: the energy decay curve in dB, normalised to 0 dB.
///
/// Integrating the squared IR from the tail backwards removes the fluctuation you get
/// from reading the squared IR directly, which is what makes a straight-line fit
/// meaningful in the first place.
pub fn schroeder_edc(ir: &[f32]) -> Vec<f32> {
    let mut edc = vec![0.0f32; ir.len()];
    let mut acc = 0.0f64;
    for i in (0..ir.len()).rev() {
        acc += (ir[i] as f64) * (ir[i] as f64);
        edc[i] = acc as f32;
    }
    let total = edc.first().copied().unwrap_or(0.0);
    if total <= 0.0 {
        return vec![-f32::INFINITY; ir.len()];
    }
    for v in &mut edc {
        *v = lin_to_db((*v / total).sqrt());
    }
    edc
}

/// Least-squares fit of an EDC between two dB levels, extrapolated to -60 dB.
///
/// The default window is -5 dB to -35 dB (i.e. T30, the ISO 3382 convention): starting
/// below 0 dB skips the direct sound and the early reflections, and stopping at -35 dB
/// stays above the noise or numerical floor.
pub fn decay_from_edc(edc_db: &[f32], sample_rate: f32, from_db: f32, to_db: f32) -> Option<Decay> {
    let start = edc_db.iter().position(|&v| v <= from_db)?;
    let end = edc_db.iter().position(|&v| v <= to_db)?;
    if end <= start + 2 {
        return None;
    }

    let n = (end - start) as f64;
    let (mut sx, mut sy, mut sxx, mut sxy, mut syy) = (0.0f64, 0.0f64, 0.0f64, 0.0f64, 0.0f64);
    for (i, &db) in edc_db[start..end].iter().enumerate() {
        let x = i as f64 / sample_rate as f64;
        let y = db as f64;
        sx += x;
        sy += y;
        sxx += x * x;
        sxy += x * y;
        syy += y * y;
    }
    let denom = n * sxx - sx * sx;
    if denom.abs() < f64::EPSILON {
        return None;
    }
    let slope = (n * sxy - sx * sy) / denom;
    if slope >= 0.0 {
        return None;
    }

    // Pearson r^2 between time and level over the fit window.
    let num = n * sxy - sx * sy;
    let r2 = (num * num) / ((n * sxx - sx * sx) * (n * syy - sy * sy)).max(f64::EPSILON);

    Some(Decay {
        t60: (-60.0 / slope) as f32,
        slope_db_per_sec: slope as f32,
        r_squared: r2 as f32,
        fit_range_db: (from_db, to_db),
    })
}

/// Fit with the standard T30 window.
///
/// On a **banded** curve this is a decay time. On a broadband one it is a straight-line
/// fit to something that is not a straight line: the tail is a sum of bands that decay at
/// different rates, so the broadband curve bends, and where the window lands on that bend
/// depends on how much spectrum there is to integrate. That makes a broadband T60 a
/// function of the sample rate: measured 44.1 kHz against 192 kHz it reads 20.4 % shorter at
/// a 1 s request, 14.5 % at 2 s and 10.1 % at 3 s, while every octave band held within a
/// few per cent of its own value throughout.
///
/// So a broadband figure is usable for comparing two settings at one sample rate, which is
/// what `matrixmod` and `topology` do with it, and is not comparable to anything measured
/// at another rate. Quote the bands. See ADR-0023.
pub fn decay(edc_db: &[f32], sample_rate: f32) -> Option<Decay> {
    decay_from_edc(edc_db, sample_rate, -5.0, -35.0)
}

/// Fourth-order octave bandpass (two cascaded RBJ biquads) applied to `ir`.
///
/// Forward-only filtering, as ISO 3382 prescribes: the filter's own ringing is far
/// shorter than any reverb tail worth measuring.
pub fn octave_band(ir: &[f32], center_hz: f32, sample_rate: f32) -> Vec<f32> {
    // Octave bandwidth is fc * (2^0.5 - 2^-0.5), so Q = fc / BW = 1.4142.
    const Q: f32 = std::f32::consts::SQRT_2;
    let mut a = Biquad::bandpass(center_hz, Q, sample_rate);
    let mut b = Biquad::bandpass(center_hz, Q, sample_rate);
    ir.iter().map(|&x| b.process(a.process(x))).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A synthetic exponential decay with a known T60 must measure as that T60.
    #[test]
    fn measures_a_known_exponential_decay() {
        let (fs, t60) = (48_000.0f32, 1.7f32);
        // Amplitude envelope reaching -60 dB at t60, filled with noise-like content.
        let decay_per_sample = 10f32.powf(-3.0 / (t60 * fs));
        let mut amp = 1.0f32;
        let mut seed = 0x1234_5678u32;
        let ir: Vec<f32> = (0..(fs * 4.0) as usize)
            .map(|_| {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let noise = (seed >> 8) as f32 / 8_388_608.0 - 1.0;
                let y = noise * amp;
                amp *= decay_per_sample;
                y
            })
            .collect();

        let edc = schroeder_edc(&ir);
        let d = decay(&edc, fs).expect("fit");
        assert!(d.r_squared > 0.999, "poor fit: r2 = {}", d.r_squared);
        assert!(
            (d.t60 - t60).abs() / t60 < 0.02,
            "measured {} vs expected {t60}",
            d.t60
        );
    }

    #[test]
    fn edc_is_monotonic_and_starts_at_zero() {
        let ir: Vec<f32> = (0..1000).map(|i| 0.99f32.powi(i)).collect();
        let edc = schroeder_edc(&ir);
        assert!((edc[0]).abs() < 1e-6);
        assert!(edc.windows(2).all(|w| w[1] <= w[0] + 1e-6));
    }

    #[test]
    fn silence_fits_nothing() {
        let edc = schroeder_edc(&vec![0.0; 1000]);
        assert!(decay(&edc, 48_000.0).is_none());
    }
}

/// Fraction of a Gaussian signal's samples lying more than one standard deviation from
/// the mean: `erfc(1/sqrt(2))`.
///
/// This is the normalising constant for [`echo_density`], and it is specifically a
/// *Gaussian* figure. Uniform noise sits at about 1.33 on the same scale, not 1.0.
const GAUSSIAN_OUTLIER_FRACTION: f32 = 0.317_310_5;

/// A point on the echo-density profile.
#[derive(Clone, Copy, Debug)]
pub struct EchoDensity {
    /// Centre of the analysis window, in seconds from the impulse.
    pub time_secs: f32,
    /// Normalised echo density. Near 0 for sparse, isolated echoes; 1.0 when the
    /// response is indistinguishable from Gaussian noise, i.e. fully diffuse.
    pub normalised: f32,
    /// False when the window holds too little energy for the statistic to mean anything.
    ///
    /// This matters more than it looks. The measure is **scale-invariant**: it compares a
    /// window's samples against that same window's own standard deviation. So a window
    /// containing nothing but a DC blocker's -66 dB settling tail still reports a
    /// density — the shape of the artifact, not of any reverb. Measured on a single
    /// delay line, that read as 0.955, i.e. "fully diffuse", which is nonsense. Windows
    /// below the floor are marked here and skipped by the summary functions.
    pub valid: bool,
}

/// How far below the impulse response peak a window may sit before its density is
/// meaningless.
const VALID_FLOOR_DB: f32 = -50.0;

/// deviation, then divide by the fraction a Gaussian signal would give. A sparse set of
/// echoes has most samples near zero and a few large ones, so the fraction is small; a
/// diffuse wash looks Gaussian, so the ratio approaches 1.
///
/// This is the metric the density spine is tuned against. "Lusher" is not a quantity,
/// but this is, and it is the only way to tell whether a macro control progresses
/// smoothly or collapses somewhere in the middle.
pub fn echo_density(ir: &[f32], sample_rate: f32, window_ms: f32, hop_ms: f32) -> Vec<EchoDensity> {
    let window = ((window_ms * 1e-3 * sample_rate) as usize).max(16);
    let hop = ((hop_ms * 1e-3 * sample_rate) as usize).max(1);
    if ir.len() < window {
        return Vec::new();
    }

    // First pass: the window standard deviations, which double as the level reference.
    let mut sigmas = Vec::with_capacity((ir.len() - window) / hop + 1);
    let mut start = 0;
    while start + window <= ir.len() {
        let slice = &ir[start..start + window];
        let mean_square: f64 =
            slice.iter().map(|&x| (x as f64) * (x as f64)).sum::<f64>() / window as f64;
        sigmas.push(mean_square.sqrt() as f32);
        start += hop;
    }
    // The floor is referenced to the impulse response's PEAK, not to the loudest
    // window's RMS. A window RMS reference is too lenient: a DC blocker with
    // r = 0.9995 leaves a 42 ms exponential after every echo, and although that sits
    // around -66 dB it is smooth, so a window containing only that tail reports a
    // high density. Measured on a single delay line that read 0.63 at 150 ms, which
    // is meaningless: the window simply held no echo.
    let peak = ir.iter().fold(0.0f32, |m, &x| m.max(x.abs()));
    let floor = peak * 10f32.powf(VALID_FLOOR_DB / 20.0);

    // Second pass: the statistic itself.
    let mut profile = Vec::with_capacity(sigmas.len());
    for (w, &sigma) in sigmas.iter().enumerate() {
        let from = w * hop;
        let slice = &ir[from..from + window];
        let normalised = if sigma <= 0.0 {
            0.0
        } else {
            let outliers = slice.iter().filter(|&&x| x.abs() > sigma).count();
            (outliers as f32 / window as f32) / GAUSSIAN_OUTLIER_FRACTION
        };
        profile.push(EchoDensity {
            time_secs: (from + window / 2) as f32 / sample_rate,
            normalised,
            valid: sigma > floor,
        });
    }
    profile
}

/// Time at which the response first becomes statistically indistinguishable from noise,
/// i.e. the echo density first reaches 1.0. `None` if it never does.
///
/// This is the single most useful scalar for the spine: it says how long the ear waits
/// before the tail stops sounding like separate echoes.
pub fn mixing_time_secs(profile: &[EchoDensity]) -> Option<f32> {
    profile
        .iter()
        .find(|p| p.valid && p.normalised >= 1.0)
        .map(|p| p.time_secs)
}

/// Echo density at a given time, by nearest window.
pub fn density_at(profile: &[EchoDensity], time_secs: f32) -> Option<f32> {
    profile
        .iter()
        .filter(|p| p.valid)
        .min_by(|a, b| {
            (a.time_secs - time_secs)
                .abs()
                .partial_cmp(&(b.time_secs - time_secs).abs())
                .unwrap()
        })
        .map(|p| p.normalised)
}

#[cfg(test)]
mod density_tests {
    use super::*;

    /// Approximately Gaussian noise by the central limit theorem. The metric is
    /// calibrated for Gaussian specifically, so a uniform generator would read ~1.33.
    fn gaussian_noise(len: usize, seed: u32) -> Vec<f32> {
        let mut seed = seed;
        (0..len)
            .map(|_| {
                let mut sum = 0.0f32;
                for _ in 0..12 {
                    seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                    sum += (seed >> 8) as f32 / 16_777_216.0;
                }
                // Irwin-Hall(12) has mean 6 and variance 1.
                sum - 6.0
            })
            .collect()
    }

    #[test]
    fn gaussian_noise_reads_as_fully_diffuse() {
        let noise = gaussian_noise(48_000, 0x1234_5678);
        let profile = echo_density(&noise, 48_000.0, 30.0, 10.0);
        let mean: f32 = profile.iter().map(|p| p.normalised).sum::<f32>() / profile.len() as f32;
        println!("gaussian noise: mean normalised density {mean:.4}");
        assert!((mean - 1.0).abs() < 0.08, "expected ~1.0, got {mean}");
    }

    #[test]
    fn a_lone_impulse_is_maximally_sparse() {
        let mut ir = vec![0.0f32; 48_000];
        ir[0] = 1.0;
        let profile = echo_density(&ir, 48_000.0, 30.0, 10.0);
        assert!(
            profile[0].normalised < 0.05,
            "got {}",
            profile[0].normalised
        );
    }

    #[test]
    fn a_sparse_echo_train_is_less_dense_than_noise() {
        let mut sparse = vec![0.0f32; 48_000];
        for k in 0..200 {
            sparse[k * 240] = 0.98f32.powi(k as i32);
        }
        let sparse_profile = echo_density(&sparse, 48_000.0, 30.0, 10.0);
        let noise_profile = echo_density(&gaussian_noise(48_000, 99), 48_000.0, 30.0, 10.0);
        let mean = |p: &[EchoDensity]| p.iter().map(|d| d.normalised).sum::<f32>() / p.len() as f32;
        let (sparse_mean, noise_mean) = (mean(&sparse_profile), mean(&noise_profile));
        println!("sparse train {sparse_mean:.4} vs noise {noise_mean:.4}");
        assert!(
            sparse_mean < noise_mean * 0.5,
            "{sparse_mean} vs {noise_mean}"
        );
    }

    #[test]
    fn mixing_time_is_found_for_noise_and_not_for_an_impulse() {
        let noise = gaussian_noise(48_000, 7);
        let profile = echo_density(&noise, 48_000.0, 30.0, 5.0);
        assert!(mixing_time_secs(&profile).is_some());

        let mut ir = vec![0.0f32; 4_800];
        ir[0] = 1.0;
        let sparse = echo_density(&ir, 48_000.0, 30.0, 5.0);
        assert!(mixing_time_secs(&sparse).is_none());
    }
}

/// Mean echo density over a time range, ignoring windows below the validity floor.
///
/// Prefer this to [`density_at`] for anything you intend to act on. A single window is
/// 25 ms wide and a sparse response may or may not happen to have an echo in it, so
/// point samples of a sparse tail swing wildly: measured along the density spine, point
/// samples at 150 ms read 0.305, 0.194, 0.286, 0.118 at four adjacent settings, which
/// looks like a broken curve rather than the sampling artefact it is.
pub fn mean_density(profile: &[EchoDensity], from_secs: f32, to_secs: f32) -> Option<f32> {
    let considered: Vec<f32> = profile
        .iter()
        .filter(|p| p.valid && p.time_secs >= from_secs && p.time_secs <= to_secs)
        .map(|p| p.normalised)
        .collect();
    if considered.is_empty() {
        return None;
    }
    Some(considered.iter().sum::<f32>() / considered.len() as f32)
}

/// A log-magnitude spectrum over one band, mean removed, carrying where its bins stand.
///
/// [`comb`] reads a period off this and reports it as a delay, which it can only do if it
/// knows the frequency each bin sits at. Keeping the two figures with the spectrum is what
/// stops a spectrum taken over one band from being read against another's bin spacing.
pub struct LogSpectrum {
    /// Magnitudes in dB, mean removed.
    pub db: Vec<f32>,
    /// The frequency the first bin stands at.
    pub f0_hz: f32,
    /// The spacing between neighbouring bins.
    pub bin_hz: f32,
}

/// The log-magnitude spectrum of `ir` over `band_hz`, mean removed.
///
/// `window` is the FFT length, and it sets what the result can resolve: one bin is
/// `sample_rate / window`, so a comb's spacing has to be several bins wide before
/// [`comb`] has anything to find. The band exists because the ends are not worth reading
/// — below it the window cannot resolve a period, and above it a damped tail's spectrum
/// is noise on noise.
pub fn log_spectrum(
    ir: &[f32],
    sample_rate: f32,
    window: usize,
    band_hz: (f32, f32),
) -> LogSpectrum {
    let mut planner = RealFftPlanner::<f32>::new();
    let fft = planner.plan_fft_forward(window);
    let mut input = ir.to_vec();
    input.resize(window, 0.0);
    let mut spectrum = fft.make_output_vec();
    fft.process(&mut input, &mut spectrum).expect("fft");

    let bin_hz = sample_rate / window as f32;
    let lo = (band_hz.0 / bin_hz) as usize;
    let hi = ((band_hz.1 / bin_hz) as usize).min(spectrum.len() - 1);

    let mut db: Vec<f32> = spectrum[lo..hi]
        .iter()
        .map(|c| 20.0 * (c.norm() + 1e-12).log10())
        .collect();
    let mean = db.iter().sum::<f32>() / db.len() as f32;
    for v in &mut db {
        *v -= mean;
    }
    LogSpectrum {
        db,
        f0_hz: lo as f32 * bin_hz,
        bin_hz,
    }
}

/// How strongly a spectrum combs, and at what delay, as (coherence 0..1, delay in ms).
///
/// A comb makes `log|H(f)|` periodic in `f` with period `1/τ`, so the question is how much
/// of the log spectrum is a sinusoid at that period. This projects it onto one, for each
/// candidate delay, and reports the best — a cepstrum evaluated where the answer could be
/// rather than everywhere. Normalised against a unit cosine, so a spectrum that is purely
/// one comb scores 1 whatever its depth, and coherence and depth stay separate figures.
///
/// **Two earlier versions of this were wrong, in the same direction.** Both autocorrelated
/// the spectrum and took the largest peak. Neighbouring bins of any spectrum correlate, so
/// the autocorrelation falls away monotonically from lag zero and its maximum is whatever
/// lag the search starts at; detrending it with a moving average moved the figure without
/// fixing it. Each version read the Flange preset — a 3 ms delay, whose comb is 333 Hz —
/// as a period of tens of milliseconds, which was the search floor and nothing else. A
/// sinusoidal projection has no such shoulder: a smooth trend is orthogonal to every
/// candidate, so it cannot win. `the_instrument_finds_a_comb_it_was_given` is the check
/// that the answer comes back as the delay that was put in.
pub fn comb(spectrum: &LogSpectrum) -> (f32, f32) {
    let db = &spectrum.db;
    let energy: f32 = db.iter().map(|v| v * v).sum();
    if energy <= 0.0 {
        return (0.0, f32::NAN);
    }
    // A unit cosine over this many samples projects to `sqrt(N/2)`, so dividing by it puts
    // a pure comb at 1.0.
    let unit = (0.5 * db.len() as f32 * energy).sqrt();

    let (mut best, mut at) = (0.0f32, f32::NAN);
    // 0.2 to 40 ms, a flange at one end and a slapback at the other, swept finely enough
    // that the peak is not missed between steps.
    let mut tau_ms = 0.2f32;
    while tau_ms <= 40.0 {
        let tau = tau_ms / 1000.0;
        let (mut re, mut im) = (0.0f32, 0.0f32);
        for (k, v) in db.iter().enumerate() {
            let phase = std::f32::consts::TAU * (spectrum.f0_hz + k as f32 * spectrum.bin_hz) * tau;
            re += v * phase.cos();
            im += v * phase.sin();
        }
        let score = (re * re + im * im).sqrt() / unit;
        if score > best {
            best = score;
            at = tau_ms;
        }
        tau_ms *= 1.01;
    }
    (best, at)
}

#[cfg(test)]
mod comb_tests {
    use super::*;

    const SR: f32 = 48_000.0;
    /// 341 ms at 48 kHz: one bin is 2.9 Hz, so even a 10 ms delay's 100 Hz comb spacing is
    /// thirty-odd bins wide and the autocorrelation has something to find.
    const WINDOW: usize = 1 << 14;
    const BAND_HZ: (f32, f32) = (100.0, 10_000.0);

    fn spectrum(ir: &[f32]) -> LogSpectrum {
        log_spectrum(ir, SR, WINDOW, BAND_HZ)
    }

    /// The instrument finds a comb it was given, which is the only reason to believe it
    /// about one it was not.
    ///
    /// Two earlier versions of [`comb`] would have failed this, both reporting the search
    /// floor rather than the delay in the signal, which is why it exists.
    #[test]
    fn the_instrument_finds_a_comb_it_was_given() {
        for want_ms in [1.0f32, 3.0, 8.0, 20.0] {
            let delay = (want_ms / 1000.0 * SR).round() as usize;
            // The textbook comb: a signal plus one delayed copy of itself.
            let mut ir = vec![0.0f32; WINDOW];
            ir[0] = 1.0;
            ir[delay] = 0.9;

            let (coherence, got_ms) = comb(&spectrum(&ir));
            assert!(
                (got_ms - want_ms).abs() < want_ms * 0.05,
                "a {want_ms} ms comb was read as {got_ms} ms"
            );
            assert!(
                coherence > 0.5,
                "a textbook comb at {want_ms} ms scored only {coherence}"
            );
        }
    }

    /// Several delays at once are not a comb, which is the distinction the `flange` bin
    /// rests on: if this scored as highly as the single comb above, coherence would be
    /// measuring nothing and every figure in that table would be meaningless.
    #[test]
    fn several_delays_at_once_cohere_far_less_than_one() {
        let mut one = vec![0.0f32; WINDOW];
        one[0] = 1.0;
        one[(0.003 * SR) as usize] = 0.9;

        let mut many = vec![0.0f32; WINDOW];
        many[0] = 1.0;
        for ms in [2.6f32, 3.0, 3.7, 4.4, 5.3] {
            many[(ms / 1000.0 * SR) as usize] = 0.9 / 5.0;
        }

        let (single, _) = comb(&spectrum(&one));
        let (several, _) = comb(&spectrum(&many));
        assert!(
            single > several * 1.5,
            "one delay scored {single} and five scored {several}: the metric does not \
             separate a flange from a chorus"
        );
    }
}

/// Stereo width in dB: the energy in the difference against the energy in the sum.
///
/// Zero is a pair of channels as far apart as they are alike, and a mono signal floors at
/// whatever the epsilon allows rather than at negative infinity. `skip` drops the head,
/// where a delay is still gliding and a detuner has not yet walked a cycle apart, so what
/// is left is the steady state the figure is about.
pub fn width_db(ir: &Ir, skip: usize) -> f32 {
    let skip = skip.min(ir.len());
    let energy = |f: fn(f32, f32) -> f32| -> f32 {
        ir.left[skip..]
            .iter()
            .zip(&ir.right[skip..])
            .map(|(l, r)| f(*l, *r) * f(*l, *r))
            .sum()
    };
    10.0 * ((energy(|l, r| l - r) + 1e-20) / (energy(|l, r| l + r) + 1e-20)).log10()
}
