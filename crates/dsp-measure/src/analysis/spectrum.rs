//! Spectrum: the log-magnitude spectrum, how strongly it combs, and what level each
//! partial stands at.
//!
//! A comb makes `log|H(f)|` periodic in frequency, so asking whether this is a flange is
//! asking how much of the log spectrum is one sinusoid (`../../README.md`).
//!
//! [`levels`] answers the other question, what is at this frequency and how loud. It is a
//! separate function rather than a mode of [`log_spectrum`] because the two differ in what
//! they may throw away: a comb lives in the shape of the spectrum, so removing the mean is
//! free, while a partial's level is absolute and a spectrum with its mean removed cannot
//! be read against another's.

use realfft::RealFftPlanner;

/// A log-magnitude spectrum over one band, mean removed, carrying where its bins stand.
///
/// [`comb`] reports a period as a delay, which needs the frequency each bin sits at.
/// Keeping both figures here stops one band's spectrum being read against another's bin
/// spacing.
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
/// `window` is the FFT length and sets what the result can resolve: one bin is
/// `sample_rate / window`, so a comb's spacing has to be several bins wide before
/// [`comb`] has anything to find. The band's ends are not worth reading, the window
/// resolving no period below it and a damped tail being noise on noise above.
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

/// Absolute partial levels, in dB, against a full-scale sine.
///
/// Two captures at different sample rates read against each other, provided their windows
/// are in the same ratio as their rates so [`Levels::bin_hz`] agrees. That is why this is
/// absolute: it is how `--bin sidebands` says what a render has that an oversampled
/// render of the same thing does not.
pub struct Levels {
    /// Per-bin magnitudes in dB, from DC upwards, scaled so that a bin-centred full-scale
    /// sine peaks at `0`.
    ///
    /// Raw, so a partial between two bins reads up to 1.4 dB low to Hann scalloping. The
    /// loss cancels when two captures are compared bin by bin, and does not when one
    /// partial's level is wanted, which is [`Levels::partial_at`].
    pub db: Vec<f32>,
    /// The spacing between neighbouring bins.
    pub bin_hz: f32,
}

/// How many bins either side of a partial its energy is gathered from.
///
/// A Hann window's main lobe is four bins wide, so two either side of the nearest bin
/// holds it however the partial sits between bins. Further out is sidelobe, which is 31 dB
/// down and falling.
const MAIN_LOBE_BINS: usize = 2;

/// What a unit sine's main lobe sums to in power, as an amplitude.
///
/// Bin-centred, a Hann-windowed unit sine puts `1` in its own bin and `1/2` in each
/// neighbour on this scaling, so the power sum is `1 + 1/4 + 1/4`. Off-centre it spreads
/// differently and sums to the same thing, by Parseval;
/// `the_level_of_a_partial_does_not_depend_on_where_it_falls_between_bins` checks it.
const MAIN_LOBE_AMPLITUDE: f32 = 1.5;

impl Levels {
    /// The level of the partial at `hz`, in dB against a full-scale sine.
    ///
    /// Gathers the main lobe's power rather than reading one bin, so the figure does not
    /// depend on where the partial falls between bins. Use this for a level; use
    /// [`Levels::db`] to compare two captures.
    pub fn partial_at(&self, hz: f32) -> f32 {
        let centre = (hz / self.bin_hz).round() as usize;
        let lo = centre.saturating_sub(MAIN_LOBE_BINS);
        let hi = (centre + MAIN_LOBE_BINS).min(self.db.len() - 1);
        let power: f32 = self.db[lo..=hi]
            .iter()
            .map(|db| {
                let lin = 10.0f32.powf(db / 20.0);
                lin * lin
            })
            .sum();
        10.0 * (power / MAIN_LOBE_AMPLITUDE + 1e-24).log10()
    }

    /// The loudest bin in `band_hz`, as (frequency, its raw dB).
    ///
    /// A location. The level is the raw bin's, so ask [`Levels::partial_at`] for a figure.
    pub fn loudest_in(&self, band_hz: (f32, f32)) -> (f32, f32) {
        let lo = (band_hz.0 / self.bin_hz).floor().max(0.0) as usize;
        let hi = ((band_hz.1 / self.bin_hz).ceil() as usize).min(self.db.len() - 1);
        let mut best = (band_hz.0, f32::NEG_INFINITY);
        for k in lo..=hi {
            if self.db[k] > best.1 {
                best = (k as f32 * self.bin_hz, self.db[k]);
            }
        }
        best
    }
}

/// The absolute level of every bin of `signal`, in dB against a full-scale sine.
///
/// Hann-windowed and scaled by `window / 4`, what a Hann window puts in the peak bin of a
/// unit sine, so a full-scale tone reads 0 dB whatever the window length. Unwindowed, an
/// off-centre partial leaks across the whole spectrum; windowed, over three bins.
pub fn levels(signal: &[f32], sample_rate: f32, window: usize) -> Levels {
    let mut planner = RealFftPlanner::<f32>::new();
    let fft = planner.plan_fft_forward(window);
    let mut input = signal.to_vec();
    input.resize(window, 0.0);
    for (k, x) in input.iter_mut().enumerate() {
        let w = 0.5 - 0.5 * (std::f32::consts::TAU * k as f32 / window as f32).cos();
        *x *= w;
    }
    let mut spectrum = fft.make_output_vec();
    fft.process(&mut input, &mut spectrum).expect("fft");

    let scale = 4.0 / window as f32;
    Levels {
        db: spectrum
            .iter()
            .map(|c| 20.0 * (c.norm() * scale + 1e-12).log10())
            .collect(),
        bin_hz: sample_rate / window as f32,
    }
}

/// Where the energy around `hz` is centred and how far it spreads, both in cents from `hz`.
///
/// The power-weighted mean and standard deviation over `within` cents either side. For a
/// tone whose frequency wanders this is the wander's own RMS, whatever its rate, which is
/// what makes it readable on a tail summing many wandering copies. The floor is the
/// window's: a still tone reads about half a bin.
pub fn pitch_spread(levels: &Levels, hz: f32, within: f32) -> (f32, f32) {
    let ratio = 2f32.powf(within / 1200.0);
    let lo = ((hz / ratio / levels.bin_hz).ceil() as usize).max(1);
    let hi = ((hz * ratio / levels.bin_hz) as usize).min(levels.db.len() - 1);
    let (mut sum, mut first, mut second) = (0.0f64, 0.0f64, 0.0f64);
    for k in lo..=hi {
        let power = 10f64.powf(levels.db[k] as f64 / 10.0);
        let cents = 1200.0 * (k as f64 * levels.bin_hz as f64 / hz as f64).log2();
        sum += power;
        first += power * cents;
        second += power * cents * cents;
    }
    let mean = first / sum;
    (
        mean as f32,
        (second / sum - mean * mean).max(0.0).sqrt() as f32,
    )
}

/// How strongly a spectrum combs, and at what delay, as (coherence 0..1, delay in ms).
///
/// A comb makes `log|H(f)|` periodic in `f` with period `1/tau`, so the question is how
/// much of the log spectrum is a sinusoid at that period. This projects it onto one per
/// candidate delay and reports the best: a cepstrum evaluated where the answer could be
/// rather than everywhere. Normalised against a unit cosine, so a pure comb scores 1
/// whatever its depth and coherence stays separate from depth.
///
/// A projection is what the autocorrelation it replaced could not be, since a smooth trend
/// is orthogonal to every candidate and so cannot win (`../../DEAD-ENDS.md`).
pub fn comb(spectrum: &LogSpectrum) -> (f32, f32) {
    let db = &spectrum.db;
    let energy: f32 = db.iter().map(|v| v * v).sum();
    if energy <= 0.0 {
        return (0.0, f32::NAN);
    }
    // A unit cosine projects to `sqrt(N/2)`, so dividing by it puts a pure comb at 1.0.
    let unit = (0.5 * db.len() as f32 * energy).sqrt();

    let (mut best, mut at) = (0.0f32, f32::NAN);
    // 0.2 to 40 ms, a flange to a slapback, swept finely enough not to step over a peak.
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
mod level_tests {
    use super::*;

    const SR: f32 = 48_000.0;

    fn tone(hz: f32, amplitude: f32, n: usize) -> Vec<f32> {
        (0..n)
            .map(|k| amplitude * (std::f32::consts::TAU * hz * k as f32 / SR).sin())
            .collect()
    }

    /// A tone reads back at its own level, and is found where it was put.
    ///
    /// The calibration, and the only reason to believe a figure for a partial nobody put
    /// there. Amplitude in, dB out: a half is -6 dB and a tenth is -20.
    #[test]
    fn a_tone_reads_back_at_its_own_level_and_frequency() {
        for (amplitude, want_db) in [(1.0f32, 0.0f32), (0.5, -6.02), (0.1, -20.0)] {
            let l = levels(&tone(1_000.0, amplitude, 1 << 14), SR, 1 << 14);
            let db = l.partial_at(1_000.0);
            let (hz, _) = l.loudest_in((500.0, 1_500.0));
            assert!((hz - 1_000.0).abs() < 10.0, "a 1 kHz tone read at {hz} Hz");
            assert!(
                (db - want_db).abs() < 0.1,
                "amplitude {amplitude} read as {db} dB, not {want_db}"
            );
        }
    }

    /// The level does not depend on where the partial falls between two bins.
    ///
    /// Why [`Levels::partial_at`] gathers a lobe instead of reading a bin: sideband levels
    /// wobbling by a decibel with the carrier's arithmetic would measure the instrument.
    #[test]
    fn the_level_of_a_partial_does_not_depend_on_where_it_falls_between_bins() {
        let window = 1 << 14;
        let bin_hz = SR / window as f32;
        let mut seen = Vec::new();
        for offset in [0.0f32, 0.25, 0.5, 0.75] {
            let hz = 341.0 * bin_hz + offset * bin_hz;
            let l = levels(&tone(hz, 1.0, window), SR, window);
            seen.push(l.partial_at(hz));
        }
        let spread = seen.iter().copied().fold(f32::MIN, f32::max)
            - seen.iter().copied().fold(f32::MAX, f32::min);
        assert!(spread < 0.1, "the same tone read as {seen:?} dB");
    }

    /// The level does not depend on the window, which is what lets two captures at
    /// different sample rates be read against each other.
    #[test]
    fn the_level_of_a_tone_does_not_depend_on_the_window_length() {
        let mut seen = Vec::new();
        for window in [1 << 12, 1 << 14, 1 << 16] {
            let l = levels(&tone(1_000.0, 1.0, window), SR, window);
            seen.push(l.partial_at(1_000.0));
        }
        let spread = seen.iter().copied().fold(f32::MIN, f32::max)
            - seen.iter().copied().fold(f32::MAX, f32::min);
        assert!(spread < 0.1, "the same tone read as {seen:?} dB");
    }

    /// Two partials are found separately rather than smearing into each other.
    #[test]
    fn two_partials_are_read_without_either_burying_the_other() {
        let n = 1 << 14;
        let loud = tone(1_000.0, 1.0, n);
        let quiet = tone(3_000.0, 0.01, n);
        let both: Vec<f32> = loud.iter().zip(&quiet).map(|(a, b)| a + b).collect();
        let l = levels(&both, SR, n);
        assert!((l.partial_at(1_000.0) - 0.0).abs() < 0.1);
        assert!(
            (l.partial_at(3_000.0) - -40.0).abs() < 0.3,
            "the quiet partial read as {} dB",
            l.partial_at(3_000.0)
        );
    }

    /// A tone swept sinusoidally by `d` cents spreads by the sweep's RMS, `d / sqrt(2)`.
    #[test]
    fn the_pitch_spread_is_the_wander_put_in_and_the_centre_is_the_tone() {
        const RATE: f32 = 48_000.0;
        const WINDOW: usize = 1 << 16;
        let read = |hz: f32, cents: f32| {
            let mut phase = 0.0f64;
            let tone: Vec<f32> = (0..WINDOW)
                .map(|k| {
                    let sweep = (std::f32::consts::TAU * 5.0 * k as f32 / RATE).sin();
                    let now = hz * 2f32.powf(cents * sweep / 1200.0);
                    phase = (phase + (now / RATE) as f64).fract();
                    (std::f64::consts::TAU * phase).sin() as f32
                })
                .collect();
            pitch_spread(&levels(&tone, RATE, WINDOW), 1_000.0, 100.0)
        };
        assert!(read(1_000.0, 0.0).1 < 1.5);
        for cents in [10.0f32, 25.0] {
            let (centre, spread) = read(1_000.0, cents);
            let want = cents / 2f32.sqrt();
            assert!(
                (spread - want).abs() < want * 0.1,
                "{spread} against {want}"
            );
            assert!(centre.abs() < 1.5, "{centre}");
        }
        let sharp = read(1_000.0 * 2f32.powf(30.0 / 1200.0), 0.0).0;
        assert!((sharp - 30.0).abs() < 1.0, "{sharp}");
    }
}

#[cfg(test)]
mod comb_tests {
    use super::*;

    const SR: f32 = 48_000.0;
    /// 341 ms at 48 kHz: one bin is 2.9 Hz, so even a 10 ms delay's 100 Hz comb spacing is
    /// thirty-odd bins wide and the projection has something to find.
    const WINDOW: usize = 1 << 14;
    const BAND_HZ: (f32, f32) = (100.0, 10_000.0);

    fn spectrum(ir: &[f32]) -> LogSpectrum {
        log_spectrum(ir, SR, WINDOW, BAND_HZ)
    }

    /// The instrument finds a comb it was given, which is the only reason to believe it
    /// about one it was not.
    ///
    /// The method [`comb`] replaced failed this, reporting the search floor rather than
    /// the delay in the signal (`../../DEAD-ENDS.md`).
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

    /// Several delays at once are not a comb, which is what the `flange` bin rests on. If
    /// this scored as highly as the single comb above, coherence would measure nothing.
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
