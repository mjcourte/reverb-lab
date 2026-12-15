//! Spectrum: the log-magnitude spectrum, and how strongly it combs.
//!
//! A comb makes `log|H(f)|` periodic in frequency, so asking "is this a flange" is asking
//! how much of the log spectrum is one sinusoid. That is the only question this module
//! answers, and [`comb`] carries why two earlier attempts at it were wrong.

use realfft::RealFftPlanner;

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
