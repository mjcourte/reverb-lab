//! Is the A-weighting curve the plugins measure with the published one, and how long does
//! a reading take to arrive?
//!
//! The curve is three biquads derived at the sample rate, so it is a different filter at
//! every rate a host offers and the question has to be asked at each of them. Method: the
//! cascade's own magnitude at the third-octave centres, against IEC 61672 table 2, printed
//! as the error in decibels. The sections are bilinear, so the error is where the warp is:
//! negligible below a couple of kilohertz and worst where the 12.2 kHz double pole sits
//! closest to Nyquist, which is 44.1 kHz.
//!
//! The second table is the window. A level meter that is still filling reads low, and a
//! reading is only honest once it has settled, so what matters is how long after a step it
//! is within a tenth of a decibel of the level it will come to.
//!
//! The third is the reading the panels actually show, which is a difference of two windows
//! and not either of them: the weighted level leaving a preset against the level arriving.
//! A difference converges faster than either side, because a window still filling on the
//! input is a window still filling on the output, and most of that error divides out. What
//! does not divide out is a tail, which arrives later than the source that caused it, so
//! the figure a long reverb settles at is worth having and so is the time it takes.

use dsp_core::primitives::loudness::{AWeighting, Loudness, A_WEIGHT_REFERENCE_HZ};
use dsp_measure::instrument::{engine_for, preset, BLOCK, SAMPLE_RATE};
use dsp_measure::Rng;
use std::f32::consts::TAU;

/// IEC 61672-1 table 2: the A-weighting at the third-octave centres, in decibels.
const PUBLISHED: [(f32, f32); 28] = [
    (20.0, -50.5),
    (25.0, -44.7),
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
    (10_000.0, -2.5),
];

/// Every rate a host can activate at.
const RATES: [f32; 6] = [44_100.0, 48_000.0, 88_200.0, 96_000.0, 176_400.0, 192_000.0];

/// Windows the reading is taken over, in milliseconds.
const WINDOWS_MS: [f32; 4] = [100.0, 200.0, 400.0, 1_000.0];

/// Presets the balance is reported through: the longest tail the core ships and one of
/// the shortest, because the time a difference takes to settle is the time the tail takes
/// to arrive.
const THROUGH: [&str; 3] = ["Cathedral", "Ambience", "Slapback"];

/// Where the balance is read, in milliseconds after the source starts.
const MARKS_MS: [f32; 6] = [100.0, 200.0, 400.0, 800.0, 1_600.0, 3_200.0];

fn main() {
    curve();
    println!();
    settling();
    println!();
    balance();
}

fn curve() {
    println!("the A-weighting curve against IEC 61672 table 2, error in dB\n");
    print!("{:>9}  {:>7}", "Hz", "table");
    for rate in RATES {
        print!("{:>9.1}k", rate / 1_000.0);
    }
    println!();

    let curves: Vec<AWeighting> = RATES.iter().map(|rate| AWeighting::new(*rate)).collect();
    let mut worst = [0.0f32; RATES.len()];
    for (hz, want) in PUBLISHED {
        print!("{hz:>9.1}  {want:>7.1}");
        for (k, rate) in RATES.iter().enumerate() {
            // Above Nyquist there is no curve to report, which 192 kHz never reaches and
            // 44.1 kHz would if the table ran further up.
            if hz >= rate * 0.5 {
                print!("{:>10}", "--");
                continue;
            }
            let got = 20.0 * curves[k].magnitude_at(hz, *rate).log10();
            let error = got - want;
            worst[k] = worst[k].max(error.abs());
            print!("{error:>+10.2}");
        }
        println!();
    }
    print!("{:>9}  {:>7}", "worst", "");
    for w in worst {
        print!("{w:>10.2}");
    }
    println!();
}

fn settling() {
    println!("how long a reading takes to arrive, in ms to within 0.1 dB of its level\n");
    println!(
        "{:>10}  {:>10}  {:>10}  {:>10}  {:>10}",
        "window ms", "settled", "at 100 ms", "at 200 ms", "at 400 ms"
    );
    let rate = RATES[1];
    for window_ms in WINDOWS_MS {
        let window = window_ms * 1e-3;
        let mut loudness = Loudness::new(window, rate);
        // Two seconds of a steady tone at the reference, where the weighting is out of
        // the way, so what the figures show is the window and nothing else.
        let total = (rate * 2.0) as usize;
        let mut settled_ms = f32::NAN;
        let (mut at_100, mut at_200, mut at_400) = (0.0, 0.0, 0.0);
        let target = -3.01;
        for k in 0..total {
            let x = (TAU * A_WEIGHT_REFERENCE_HZ * k as f32 / rate).sin();
            loudness.observe(x, x);
            let ms = k as f32 * 1_000.0 / rate;
            let db = loudness.level_db();
            if settled_ms.is_nan() && (db - target).abs() < 0.1 {
                settled_ms = ms;
            }
            match k {
                _ if k == (rate * 0.1) as usize => at_100 = db,
                _ if k == (rate * 0.2) as usize => at_200 = db,
                _ if k == (rate * 0.4) as usize => at_400 = db,
                _ => {}
            }
        }
        println!(
            "{window_ms:>10.0}  {settled_ms:>10.0}  {at_100:>10.2}  {at_200:>10.2}  {at_400:>10.2}"
        );
    }
    println!("\n  a full-scale sine settles at its RMS, {:.2} dB.", -3.01);
}

/// The balance a preset reads at, over time, with a 400 ms window on each side.
fn balance() {
    println!("output against input through a preset, in dB, 400 ms window\n");
    print!("{:>12}", "preset");
    for ms in MARKS_MS {
        print!("{ms:>9.0}");
    }
    println!("{:>9}", "settled");

    for name in THROUGH {
        let settings = preset(name);
        let (mut engine, routing) = engine_for(&settings);
        let mut arriving = Loudness::new(0.4, SAMPLE_RATE);
        let mut leaving = Loudness::new(0.4, SAMPLE_RATE);

        let total = (SAMPLE_RATE * 4.0) as usize;
        let (mut fed_l, mut fed_r) = (vec![0.0f32; BLOCK], vec![0.0f32; BLOCK]);
        let (mut out_l, mut out_r) = (vec![0.0f32; BLOCK], vec![0.0f32; BLOCK]);
        let mut marks = [f32::NAN; MARKS_MS.len()];
        let mut at = 0usize;
        // The same burst `capture_noise` uses, and the same level, so this figure and
        // every width and decay figure in the crate are taken over one signal. Noise
        // rather than a tone because a tone beats against its own tail and the reading
        // then wanders by a decibel that belongs to the source and not to the window.
        let mut rng = Rng(0x9E37_79B9_7F4A_7C15);

        print!("{name:>12}");
        while at < total {
            let take = BLOCK.min(total - at);
            for slot in 0..take {
                // Both sides fed the same signal, as a mono source arrives.
                let x = rng.next_f32() * 0.25;
                fed_l[slot] = x;
                fed_r[slot] = x;
            }
            engine.process(
                &routing,
                &fed_l[..take],
                &fed_r[..take],
                &mut out_l[..take],
                &mut out_r[..take],
            );
            for k in 0..take {
                arriving.observe(fed_l[k], fed_r[k]);
                leaving.observe(out_l[k], out_r[k]);
                let ms = (at + k) as f32 * 1_000.0 / SAMPLE_RATE;
                for (mark, want) in marks.iter_mut().zip(MARKS_MS) {
                    if mark.is_nan() && ms >= want {
                        *mark = leaving.level_db() - arriving.level_db();
                    }
                }
            }
            at += take;
        }
        for mark in marks {
            print!("{mark:>+9.2}");
        }
        println!("{:>+9.2}", leaving.level_db() - arriving.level_db());
    }
}
