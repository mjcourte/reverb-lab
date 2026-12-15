//! Is a phaser a different effect from a flanger, or the same one tuned differently?
//!
//! The question matters because this project resists adding a signal path: ADR-0028 makes
//! delay and reverb positions on one axis, and the Flange preset already proves a short
//! delay summed with the dry makes notches. If a phaser's notches were the same notches,
//! [`dsp_core::Phaser`] would be a second path where one would do.
//!
//! **A comb's notches are evenly spaced and a phaser's are not.** One delay summed with the
//! dry nulls wherever the copy arrives half a cycle late, at `(2k+1)/2τ` — evenly spaced by
//! `1/τ`, which is what [`comb`] finds and reports as a delay. An allpass cascade nulls
//! wherever its phase passes an odd half turn, and its phase is a function of
//! `arctan(tan(pi f / fs) / tan(pi fb / fs))`, which is not linear in frequency. So the
//! notches land spread wide apart, a handful of them, at ratios no delay produces.
//!
//! Four figures, none asserted:
//!
//! * **Notches.** How many, where, and how deep, against the stage count. The claim under
//!   test is `n/2`, and that the break is a notch only when the stage count leaves two on
//!   division by four.
//! * **Comb coherence.** The same figure `--bin flange` quotes, so the two are comparable:
//!   the Flange preset scores 0.983 there. A phaser scoring near it would be a flanger.
//! * **What the coefficient glide buys.** The sweep is read once per
//!   [`SWEEP_SEGMENT`] and interpolated between readings. Quoted as error against a
//!   per-sample reference, beside the error from holding the segment's opening value, and
//!   beside the realisation the textbook says to use for a swept allpass.
//! * **Resonance.** Peak gain against feedback, which should track `1 / (1 - g)`.

use dsp_core::effects::phaser::SWEEP_SEGMENT;
use dsp_core::{LatticeAllpass, Lfo, Phaser, MAX_PHASER_STAGES};
use dsp_measure::SAMPLE_RATE as SR;
use dsp_measure::{comb, log_spectrum};

/// 341 ms at 48 kHz: one bin is 2.9 Hz, fine enough to place a notch to better than a
/// semitone anywhere the sweep goes. The window `--bin flange` uses, so the two bins' comb
/// coherences are read off the same resolution.
const WINDOW: usize = 1 << 14;
/// The band the comb coherence is read over, matching `--bin flange` so the figures compare.
const COMB_BAND_HZ: (f32, f32) = (100.0, 10_000.0);
/// The band the notches are counted over, which has to be wider than the one above: twelve
/// stages centred at 600 Hz put their lowest null near 80 Hz, and counting inside the comb
/// band would report five notches for twelve stages and call the claim wrong.
const NOTCH_BAND_HZ: (f32, f32) = (40.0, 15_000.0);
/// How far below its surroundings a dip has to sit to be counted.
const NOTCH_DB: f32 = 12.0;
/// Half-width of the window a dip has to be the minimum of: wider than a notch, narrower
/// than the gap to the next one.
const REACH: usize = 48;

fn parked(centre_hz: f32, stages: usize, feedback: f32, depth: f32) -> Phaser {
    let mut p = Phaser::new(SR);
    p.set_rate(0.0);
    p.set_sweep(centre_hz, 0.0);
    p.set_stages(stages);
    p.set_feedback(feedback);
    p.set_depth(depth);
    p
}

/// The static impulse response of a parked phaser. Linear and time-invariant while the
/// sweep is stopped, feedback included, so one impulse is the whole response.
fn impulse(p: &mut Phaser, n: usize) -> Vec<f32> {
    let (mut l, mut r) = (vec![0.0f32; n], vec![0.0f32; n]);
    l[0] = 1.0;
    r[0] = 1.0;
    p.process_in_place(&mut l, &mut r);
    l
}

/// Notch centres in hertz with their prominence, as local minima sitting [`NOTCH_DB`] below
/// their surroundings.
///
/// Prominence rather than an absolute floor: the mean-removed spectrum of a six notch
/// phaser sits lower overall than a one notch phaser's, and a fixed threshold would count a
/// different number of the same notches at each stage count. The window is clamped at the
/// ends rather than the ends being skipped, because the lowest notch of a deep cascade sits
/// close to the floor of any band wide enough to hold the rest.
fn notches(ir: &[f32]) -> Vec<(f32, f32)> {
    let s = log_spectrum(ir, SR, WINDOW, NOTCH_BAND_HZ);
    let mut found = Vec::new();
    for k in 0..s.db.len() {
        let here = s.db[k];
        let lo = k.saturating_sub(REACH);
        let hi = (k + REACH).min(s.db.len());
        if s.db[lo..hi].iter().any(|v| *v < here) {
            continue;
        }
        let around = s.db[lo..hi].iter().fold(f32::MIN, |m, v| m.max(*v));
        if around - here >= NOTCH_DB {
            found.push((s.f0_hz + k as f32 * s.bin_hz, around - here));
        }
    }
    found
}

/// How far the response swings, as the 95th percentile over the 5th in dB.
///
/// The figure `--bin flange` quotes for notch depth, for the same reason: a count says how
/// many notches there are and nothing about whether any of them is audible.
fn swing_db(ir: &[f32]) -> f32 {
    let mut db = log_spectrum(ir, SR, WINDOW, COMB_BAND_HZ).db;
    db.sort_by(f32::total_cmp);
    db[db.len() * 95 / 100] - db[db.len() * 5 / 100]
}

/// RMS gain through a parked phaser at one frequency, over whole cycles.
fn gain_at(p: &mut Phaser, freq: f32) -> f32 {
    let per_cycle = (SR / freq) as usize;
    let total = per_cycle * 96;
    let tone = |k: usize| (std::f32::consts::TAU * (k % per_cycle) as f32 / per_cycle as f32).sin();
    let (mut in_sq, mut out_sq) = (0.0f64, 0.0f64);
    let (mut l, mut r) = (vec![0.0f32; 64], vec![0.0f32; 64]);
    let mut k = 0;
    while k < total {
        let n = 64.min(total - k);
        for i in 0..n {
            l[i] = tone(k + i);
            r[i] = l[i];
        }
        p.process_in_place(&mut l[..n], &mut r[..n]);
        if k >= total / 2 {
            for (i, &y) in l[..n].iter().enumerate() {
                let x = tone(k + i);
                in_sq += f64::from(x) * f64::from(x);
                out_sq += f64::from(y) * f64::from(y);
            }
        }
        k += n;
    }
    (out_sq / in_sq.max(1e-30)).sqrt() as f32
}

/// The loudest the parked phaser gets, scanned over whole divisors of the sample rate.
///
/// Measured in the time domain rather than off the spectrum, because the resonance is an
/// absolute gain and `log_spectrum` removes the mean. Against a true zero in the same
/// response, a peak read off a mean-removed spectrum is mostly the depth of the notch.
fn peak_gain(stages: usize, feedback: f32) -> (f32, f32) {
    const SCAN: [f32; 24] = [
        100.0, 125.0, 150.0, 200.0, 240.0, 250.0, 300.0, 320.0, 400.0, 480.0, 500.0, 600.0, 750.0,
        800.0, 960.0, 1_000.0, 1_200.0, 1_500.0, 2_000.0, 2_400.0, 3_000.0, 4_000.0, 6_000.0,
        8_000.0,
    ];
    let mut worst = (f32::NAN, 0.0f32);
    for freq in SCAN {
        let gain = gain_at(&mut parked(600.0, stages, feedback, 1.0), freq);
        if gain > worst.1 {
            worst = (freq, gain);
        }
    }
    worst
}

/// One side of the sweep taken several ways. `seg` of 1 is the per-sample reference;
/// `glide` false holds each segment's opening coefficient; `direct_form` swaps the lattice
/// for the direct form I realisation of the same transfer function.
fn sweep_path(rate: f32, seg: usize, glide: bool, direct_form: bool) -> Vec<f32> {
    const CENTRE: f32 = 600.0;
    const SPAN: f32 = 8.0;
    let mut lattice = [LatticeAllpass::new(CENTRE, SR); 8];
    let mut direct = [(0.0f32, 0.0f32); 8];
    let mut lfo = Lfo::new(rate, SR);
    let coeff = |v: f32| LatticeAllpass::coefficient_for(CENTRE * (v * SPAN * 0.5).exp2(), SR);

    let total = SR as usize;
    let mut out = Vec::with_capacity(total);
    let mut k = 0usize;
    while k < total {
        let n = seg.min(total - k);
        let from = coeff(lfo.value());
        let mut next = lfo;
        next.advance(n);
        let to = coeff(next.value());
        for i in 0..n {
            let a = if glide {
                from + (to - from) * (i as f32 / n as f32)
            } else {
                from
            };
            let mut w = (std::f32::consts::TAU * ((k + i) % 48) as f32 / 48.0).sin();
            if direct_form {
                for (x1, y1) in direct.iter_mut() {
                    let y = a * w + *x1 - a * *y1;
                    *x1 = w;
                    *y1 = y;
                    w = y;
                }
            } else {
                for s in lattice.iter_mut() {
                    s.set_coefficient(a);
                    w = s.process(w);
                }
            }
            out.push(w);
        }
        lfo = next;
        k += n;
    }
    out
}

fn relative_error(against: &[f32], v: &[f32]) -> f64 {
    let num: f64 = v
        .iter()
        .zip(against)
        .map(|(a, b)| f64::from(a - b) * f64::from(a - b))
        .sum();
    let den: f64 = against.iter().map(|x| f64::from(*x) * f64::from(*x)).sum();
    (num / den.max(1e-30)).sqrt()
}

/// RMS out over RMS in through a steady tone, which is the quantity structural losslessness
/// is a claim about.
fn level_under_sweep(rate: f32, direct_form: bool) -> f64 {
    let out = sweep_path(rate, SWEEP_SEGMENT, true, direct_form);
    let n = out.len();
    let in_sq: f64 = (0..n)
        .map(|k| {
            let x = f64::from((std::f32::consts::TAU * (k % 48) as f32 / 48.0).sin());
            x * x
        })
        .sum();
    let out_sq: f64 = out.iter().map(|y| f64::from(*y) * f64::from(*y)).sum();
    (out_sq / in_sq).sqrt()
}

fn main() {
    println!("Notches: parked at 600 Hz, depth 1.0, no feedback.");
    println!("The claim is n/2, and that the break itself is a notch only at 2 stages of 4.\n");
    println!(
        "{:>7}  {:>8}  {:>7}  {:>7}  centres in Hz",
        "stages", "notches", "swing", "comb"
    );
    for stages in [2, 4, 6, 8, 12] {
        let ir = impulse(&mut parked(600.0, stages, 0.0, 1.0), WINDOW);
        let found = notches(&ir);
        let (coherence, _) = comb(&log_spectrum(&ir, SR, WINDOW, COMB_BAND_HZ));
        let where_: Vec<String> = found.iter().map(|(hz, _)| format!("{hz:.0}")).collect();
        println!(
            "{stages:>7}  {:>8}  {:>6.1}  {coherence:>7.3}  {}",
            found.len(),
            swing_db(&ir),
            where_.join(" ")
        );
    }
    println!("\n`--bin flange` reads the Flange preset at 0.983 on that last column.");

    println!("\nDepth sets how deep the null goes, at eight stages.");
    println!("The count is prominence-based, so a null shallower than the threshold counts as");
    println!("none; `null` is where an ideal one sits, which is past what the window resolves.\n");
    println!(
        "{:>7}  {:>9}  {:>8}  {:>9}",
        "depth", ">=12 dB", "swing", "null, dB"
    );
    for depth in [0.25f32, 0.5, 0.75, 0.9, 1.0] {
        let ir = impulse(&mut parked(600.0, 8, 0.0, depth), WINDOW);
        println!(
            "{depth:>7.2}  {:>9}  {:>7.1}  {:>9.1}",
            notches(&ir).len(),
            swing_db(&ir),
            20.0 * (1.0 - depth).max(1e-7).log10()
        );
    }

    println!("\nResonance against the 1/(1-g) bound, at twelve stages.");
    println!(
        "{:>9}  {:>9}  {:>9}  {:>8}",
        "feedback", "peak", "bound", "at Hz"
    );
    for want in [0.0f32, 0.3, 0.6, 0.875] {
        let got = {
            let mut p = Phaser::new(SR);
            p.set_feedback(want);
            p.feedback()
        };
        let (at, peak) = peak_gain(MAX_PHASER_STAGES, got);
        println!(
            "{got:>9.3}  {peak:>9.3}  {:>9.3}  {at:>8.0}",
            1.0 / (1.0 - got)
        );
    }

    println!("\nWhat the coefficient glide buys, against a per-sample reference.");
    println!(
        "{:>8}  {:>11}  {:>11}  {:>7}",
        "rate Hz", "held", "glided", "ratio"
    );
    for rate in [0.3f32, 2.0, 8.0, 20.0] {
        let exact = sweep_path(rate, 1, false, false);
        let held = relative_error(&exact, &sweep_path(rate, SWEEP_SEGMENT, false, false));
        let glided = relative_error(&exact, &sweep_path(rate, SWEEP_SEGMENT, true, false));
        println!(
            "{rate:>8.1}  {held:>11.2e}  {glided:>11.2e}  {:>6.1}x",
            held / glided
        );
    }

    println!("\nThe lattice against direct form I: level held through a sweeping coefficient.");
    println!("The textbook reason for the lattice, and it buys nothing until the sweep rate");
    println!("is two orders of magnitude past anything a phaser asks for.\n");
    println!(
        "{:>8}  {:>11}  {:>13}",
        "rate Hz", "lattice", "direct form I"
    );
    for rate in [0.3f32, 2.0, 20.0, 50.0, 500.0] {
        println!(
            "{rate:>8.1}  {:>11.5}  {:>13.5}",
            level_under_sweep(rate, false),
            level_under_sweep(rate, true)
        );
    }
}
