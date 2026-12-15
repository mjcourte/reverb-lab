//! The instantaneous-frequency ridge (the M2 item).
//!
//! A spectrogram's loudest bin per frame, refined and tracked over time. It answers the
//! questions that a single number cannot: is the pitch *moving*, and how fast?
//!
//! Two things want it. A spring reverb's signature is a chirp whose frequency slides with
//! time, and a slope is a ridge, not a number. And micropitch's cents figure is a mean
//! over seconds, which hides whether the pitch is steady at that value or wandering
//! around it — the zero-crossing measurement in `cents` cannot tell those apart, and this
//! can.
//!
//! # Refining the peak
//!
//! A bin is `SR/N` wide — about 12 Hz here — which is far too coarse for a nine-cent
//! question, where the whole effect is 5 Hz at 1 kHz. Fitting a parabola through the
//! peak bin and its two neighbours in the log domain recovers the true peak to a small
//! fraction of a bin, which is the standard trick and costs three multiplies. The
//! validation below is what says whether it is good enough here, rather than an appeal to
//! it being standard.

use dsp_core::Micropitch;
use dsp_measure::SAMPLE_RATE as SR;
use realfft::RealFftPlanner;

const FFT: usize = 8192;
const HOP: usize = 2048;

/// Peak frequency per frame, with parabolic refinement.
fn ridge(x: &[f32]) -> Vec<(f32, f32)> {
    let mut planner = RealFftPlanner::<f32>::new();
    let r2c = planner.plan_fft_forward(FFT);
    let mut input = r2c.make_input_vec();
    let mut spectrum = r2c.make_output_vec();
    // Hann, so the parabolic fit has a smooth main lobe to sit on. A rectangular window
    // puts sinc ripples either side of the peak and the fit lands on one of them.
    let window: Vec<f32> = (0..FFT)
        .map(|k| 0.5 - 0.5 * (std::f32::consts::TAU * k as f32 / FFT as f32).cos())
        .collect();

    let mut out = Vec::new();
    let mut start = 0;
    while start + FFT <= x.len() {
        for k in 0..FFT {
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
        let hz = (peak as f32 + delta) * SR / FFT as f32;
        out.push((start as f32 / SR, hz));
        start += HOP;
    }
    out
}

/// The tool's error floor, against a signal whose frequency is known at every instant.
fn a_known_chirp_is_tracked() {
    println!("\n  A linear chirp, 500 Hz to 5 kHz over 2 s: slope should be 2250 Hz/s.");
    let secs = 2.0f32;
    let (f0, f1) = (500.0f32, 5_000.0f32);
    let n = (SR * secs) as usize;
    let mut x = vec![0.0f32; n];
    let mut phase = 0.0f32;
    for (k, v) in x.iter_mut().enumerate() {
        let t = k as f32 / SR;
        let f = f0 + (f1 - f0) * t / secs;
        phase += std::f32::consts::TAU * f / SR;
        *v = phase.sin();
    }
    let r = ridge(&x);
    // Least squares on the ridge, with the frame's own centre as its time.
    let centre = FFT as f32 / (2.0 * SR);
    let pts: Vec<(f32, f32)> = r.iter().map(|(t, f)| (t + centre, *f)).collect();
    let n_p = pts.len() as f32;
    let (sx, sy) = pts
        .iter()
        .fold((0.0f32, 0.0f32), |a, p| (a.0 + p.0, a.1 + p.1));
    let (mx, my) = (sx / n_p, sy / n_p);
    let num: f32 = pts.iter().map(|(t, f)| (t - mx) * (f - my)).sum();
    let den: f32 = pts.iter().map(|(t, _)| (t - mx) * (t - mx)).sum();
    let slope = num / den;
    println!(
        "    frames {}   measured slope {slope:.1} Hz/s   error {:.2} %",
        pts.len(),
        (slope / 2250.0 - 1.0).abs() * 100.0
    );
    println!(
        "    first frame {:.1} Hz, last {:.1} Hz",
        pts[0].1,
        pts[pts.len() - 1].1
    );
    println!("  A chirp is the case a spring would have to be judged against, and this is");
    println!("  the accuracy available for judging it.");
}

/// What the cents measurement cannot see: whether the pitch sits still.
fn micropitch_is_steady_not_merely_right_on_average() {
    println!("\n\n  Micropitch at 9 cents on a 1 kHz tone: the ridge, not the mean.");
    println!("    carrier     target      ridge mean    wander(+-)   in cents");
    for hz in [110.0f32, 1_000.0] {
        let mut m = Micropitch::new(SR);
        m.set_detune_cents(9.0);
        m.set_mix(1.0);
        let block = 512usize;
        let total = (SR * 8.0) as usize;
        let mut phase = 0.0f32;
        let step = std::f32::consts::TAU * hz / SR;
        let (mut l, mut r) = (vec![0.0f32; block], vec![0.0f32; block]);
        let (mut ol, mut or_) = (vec![0.0f32; block], vec![0.0f32; block]);
        let mut right = Vec::new();
        while right.len() < total {
            for k in 0..block {
                l[k] = phase.sin();
                r[k] = l[k];
                phase += step;
                if phase > std::f32::consts::TAU {
                    phase -= std::f32::consts::TAU;
                }
            }
            m.process(&l, &r, &mut ol, &mut or_);
            right.extend_from_slice(&or_);
        }
        let from = SR as usize;
        let rg = ridge(&right[from..]);
        let fs: Vec<f32> = rg.iter().map(|(_, f)| *f).collect();
        let mean = fs.iter().sum::<f32>() / fs.len() as f32;
        let var = fs.iter().map(|f| (f - mean) * (f - mean)).sum::<f32>() / fs.len() as f32;
        let sd = var.sqrt();
        let target = hz * 2.0f32.powf(9.0 / 1200.0);
        println!(
            "    {hz:7.0} Hz  {target:8.2}    {mean:8.2}      {sd:8.3}    {:.3}",
            1200.0 * ((mean + sd) / mean).log2()
        );
    }
    println!("  The wander is the two-tap crossfade, the same effect that made the");
    println!("  zero-crossing figure read 9.78 at 110 Hz. A mean cannot show it; a ridge");
    println!("  can, which is the whole reason for having both.");
}

fn main() {
    a_known_chirp_is_tracked();
    micropitch_is_steady_not_merely_right_on_average();
    println!();
}
