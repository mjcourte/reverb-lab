//! Decay: Schroeder backward integration, least-squares T60, octave bands.
//!
//! Schroeder, "New Method of Measuring Reverberation Time", JASA, 1965.
//!
//! A T60 is quoted per octave band and never broadband (ADR-0023), which is why
//! [`octave_band`] is here rather than in a bin: a decay figure without a band is not a
//! decay figure.

use dsp_core::{util::lin_to_db, Biquad};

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
