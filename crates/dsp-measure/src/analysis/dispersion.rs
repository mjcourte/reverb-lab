//! Group delay against frequency, and the instantaneous-frequency ridge.
//!
//! Both answer the same question from opposite ends: does this structure delay some
//! frequencies more than others? Group delay asks it of the response, the ridge asks it
//! of a tail as it sounds. A diffuse field has a flat mean with a large spread — energy
//! arrives at all delays at every frequency about equally — and a dispersive one has the
//! **mean** sloping. That is the figure a spring has to beat, and `--bin groupdelay`
//! holds the network's baseline for it.
//!
//! Here rather than in a bin because three of them now want these, and a figure stated
//! three times is two chances to drift.

use crate::SAMPLE_RATE as SR;
use realfft::RealFftPlanner;

/// Window and hop for the ridge. A bin is `SR / FFT` wide, which the parabolic fit below
/// then refines to a small fraction of.
pub const RIDGE_FFT: usize = 8192;
pub const RIDGE_HOP: usize = 2048;

/// Group delay in samples, per frequency bin, by the `n * h[n]` identity.
///
/// ```text
///   tau(w) = Re{ FFT(n * h[n]) / FFT(h[n]) }
/// ```
///
/// No unwrapping and no branch cuts, which is the only reason this is tractable on a
/// diffuse tail: the phase of a late field is essentially random and an unwrapper cannot
/// tell a real step from noise.
pub fn group_delay(h: &[f32]) -> (Vec<f32>, Vec<f32>) {
    let len = h.len();
    let mut planner = RealFftPlanner::<f32>::new();
    let r2c = planner.plan_fft_forward(len);

    let mut a = r2c.make_input_vec();
    let mut b = r2c.make_input_vec();
    for k in 0..len {
        a[k] = h[k];
        b[k] = k as f32 * h[k];
    }
    let mut spec_h = r2c.make_output_vec();
    let mut spec_nh = r2c.make_output_vec();
    r2c.process(&mut a, &mut spec_h).unwrap();
    r2c.process(&mut b, &mut spec_nh).unwrap();

    let mut freqs = Vec::with_capacity(spec_h.len());
    let mut taus = Vec::with_capacity(spec_h.len());
    for (i, (nh, hh)) in spec_nh.iter().zip(spec_h.iter()).enumerate() {
        let mag2 = hh.re * hh.re + hh.im * hh.im;
        // Where the response has a null there is no phase to differentiate, and the
        // divide would amplify nothing into anything. Reported as NaN rather than as a
        // number, so it cannot be averaged into a figure that looks meaningful.
        let tau = if mag2 < 1e-20 {
            f32::NAN
        } else {
            (nh.re * hh.re + nh.im * hh.im) / mag2
        };
        freqs.push(i as f32 * SR / len as f32);
        taus.push(tau);
    }
    (freqs, taus)
}

/// Mean and spread of the group delay over a band, ignoring nulls.
pub fn band(freqs: &[f32], taus: &[f32], lo: f32, hi: f32) -> (f32, f32) {
    let v: Vec<f32> = freqs
        .iter()
        .zip(taus)
        .filter(|(f, t)| **f >= lo && **f <= hi && t.is_finite())
        .map(|(_, t)| *t)
        .collect();
    if v.is_empty() {
        return (f32::NAN, f32::NAN);
    }
    let mean = v.iter().sum::<f32>() / v.len() as f32;
    let var = v.iter().map(|x| (x - mean) * (x - mean)).sum::<f32>() / v.len() as f32;
    (mean, var.sqrt())
}

/// Peak frequency per frame, with parabolic refinement. Seconds and hertz.
pub fn ridge(x: &[f32]) -> Vec<(f32, f32)> {
    let mut planner = RealFftPlanner::<f32>::new();
    let r2c = planner.plan_fft_forward(RIDGE_FFT);
    let mut input = r2c.make_input_vec();
    let mut spectrum = r2c.make_output_vec();
    // Hann, so the parabolic fit has a smooth main lobe to sit on. A rectangular window
    // puts sinc ripples either side of the peak and the fit lands on one of them.
    let window: Vec<f32> = (0..RIDGE_FFT)
        .map(|k| 0.5 - 0.5 * (std::f32::consts::TAU * k as f32 / RIDGE_FFT as f32).cos())
        .collect();

    let mut out = Vec::new();
    let mut start = 0;
    while start + RIDGE_FFT <= x.len() {
        for k in 0..RIDGE_FFT {
            input[k] = x[start + k] * window[k];
        }
        r2c.process(&mut input, &mut spectrum).unwrap();
        let mags: Vec<f32> = spectrum
            .iter()
            .map(|c| (c.re * c.re + c.im * c.im).max(1e-30))
            .collect();
        let mut peak = 1usize;
        for i in 2..mags.len() - 1 {
            if mags[i] > mags[peak] {
                peak = i;
            }
        }
        // Parabola through the log magnitudes of the peak and its neighbours.
        let (a, b, c) = (mags[peak - 1].ln(), mags[peak].ln(), mags[peak + 1].ln());
        let denom = a - 2.0 * b + c;
        let delta = if denom.abs() < 1e-12 {
            0.0
        } else {
            0.5 * (a - c) / denom
        };
        let hz = (peak as f32 + delta) * SR / RIDGE_FFT as f32;
        out.push((start as f32 / SR, hz));
        start += RIDGE_HOP;
    }
    out
}

/// Least-squares slope of a ridge, in hertz per second.
///
/// The one number a chirp reduces to, and the pass/fail for a dispersive structure: a
/// tail that does not chirp has a slope indistinguishable from zero.
pub fn ridge_slope(ridge: &[(f32, f32)]) -> f32 {
    let n = ridge.len() as f32;
    if n < 2.0 {
        return f32::NAN;
    }
    let (mut st, mut sf, mut stt, mut stf) = (0.0, 0.0, 0.0, 0.0);
    for &(t, f) in ridge {
        st += t;
        sf += f;
        stt += t * t;
        stf += t * f;
    }
    (n * stf - st * sf) / (n * stt - st * st)
}
