//! How loud each character flavour's own noise is, against the amount.
//!
//! Reported from playing: Tape and Digital hiss audibly at about a third of the way up,
//! where some noise at the top of the range would be expected and this much would not.
//! So the floor is read three ways: with nothing ever played, which is noise the blocks
//! make on their own; in the tail of a note, after the echoes have died below it, which is
//! noise the signal leaves behind; and with the note still going, as a share of the output
//! that is not the note.

use dsp_core::controls::character::Flavour;
use dsp_core::controls::delay::DelaySetting;
use dsp_core::effects::stereo_delay::StereoDelay;
use dsp_measure::SAMPLE_RATE as SR;

const BLOCK: usize = 256;

/// A delay set the way the plugins set one, through `DelaySetting`, so a medium brings its
/// transport's wow with it as it does on the panel: `CharacterSpine::apply_to` alone does
/// not, and the first run of this, built that way, heard no wow at all.
fn delay_with(flavour: Flavour, amount: f32, fb: f32) -> StereoDelay {
    let mut d = StereoDelay::new(SR, 2.0);
    DelaySetting {
        time_ms: (300.0, 300.0),
        feedback: (fb, fb),
        flavour,
        character: amount,
        ..DelaySetting::default()
    }
    .apply_to(&mut d);
    d.snap_times();
    d
}

fn run(d: &mut StereoDelay, input: &[f32]) -> Vec<f32> {
    let mut out = Vec::with_capacity(input.len());
    let (mut l, mut r) = (vec![0.0f32; BLOCK], vec![0.0f32; BLOCK]);
    for chunk in input.chunks(BLOCK) {
        let n = chunk.len();
        d.process(chunk, chunk, &mut l[..n], &mut r[..n]);
        out.extend_from_slice(&l[..n]);
    }
    out
}

fn db(x: &[f32]) -> f32 {
    let ms = x.iter().map(|v| v * v).sum::<f32>() / x.len() as f32;
    10.0 * ms.max(1e-30).log10()
}

/// A note of `secs` at -12 dBFS, then silence to `total`.
fn note(hz: f32, secs: f32, total: f32) -> Vec<f32> {
    note_at(-12.0, hz, secs, total)
}

/// The same note at `dbfs`.
fn note_at(dbfs: f64, hz: f32, secs: f32, total: f32) -> Vec<f32> {
    let a = 10f64.powf(dbfs / 20.0);
    (0..(total * SR) as usize)
        .map(|n| {
            // In double precision: a phase in f32 seconds drifts by a few milliradians
            // over the eight seconds a note runs, which is a noise floor of its own.
            let t = n as f64 / SR as f64;
            if t < secs as f64 {
                (a * (std::f64::consts::TAU * hz as f64 * t).sin()) as f32
            } else {
                0.0
            }
        })
        .collect()
}

fn main() {
    let second = SR as usize;
    let amounts = [0.0, 0.2, 0.35, 0.5, 0.7, 1.0];
    for fb in [0.35, 0.7] {
        println!(
            "\nFeedback {:.0} %, 300 ms, in the loop. dBFS over one second.",
            fb * 100.0
        );
        println!(
            "{:<10} {:>6}  {:>10}  {:>10}  {:>10}  {:>12}  {:>8}",
            "flavour", "amount", "unplayed", "tail", "under note", "inharmonic", ">4 kHz"
        );
        for flavour in Flavour::ALL {
            for amount in amounts {
                // Nothing ever played: four seconds, the last read.
                let mut d = delay_with(flavour, amount, fb);
                let quiet = run(&mut d, &vec![0.0; 4 * second]);
                let unplayed = db(&quiet[3 * second..]);

                // A note for half a second, then eight seconds for the echoes to die; at
                // 70 % a 300 ms echo has fallen over 200 dB by then.
                let mut d = delay_with(flavour, amount, fb);
                let out = run(&mut d, &note(440.0, 0.5, 9.0));
                let tail = db(&out[8 * second..]);

                // The note held, and the output with a clean run of the same patch taken
                // away: what is left is everything the flavour added, noise and harmonics.
                let held = note(440.0, 6.0, 6.0);
                let mut d = delay_with(flavour, amount, fb);
                let dirty = run(&mut d, &held);
                let mut c = delay_with(flavour, 0.0, fb);
                let clean = run(&mut c, &held);
                let diff: Vec<f32> = dirty[5 * second..]
                    .iter()
                    .zip(&clean[5 * second..])
                    .map(|(a, b)| a - b)
                    .collect();
                let under = db(&diff);
                let (off, off_high) = inharmonic(&dirty, 440.0);

                println!(
                    "{:<10} {:>5.0}%  {:>10.1}  {:>10.1}  {:>10.1}  {:>12.1}  {:>8.1}",
                    format!("{flavour:?}"),
                    amount * 100.0,
                    unplayed,
                    tail,
                    under,
                    off,
                    off_high
                );
            }
        }
    }

    // A tail spends most of its life quiet, and a hysteresis loop or a quantiser is a
    // larger share of a quiet signal than a loud one, so the same reading by level.
    println!("\nBy level, Feedback 35 %. Broadband above 4 kHz against the output, dB.");
    let levels = [-12.0, -24.0, -36.0, -48.0, -60.0];
    print!("{:<10} {:>6}", "flavour", "amount");
    for l in levels {
        print!("  {:>7}", format!("{l:.0} dB"));
    }
    println!();
    for flavour in [Flavour::Analog, Flavour::Tape, Flavour::Digital] {
        for amount in [0.0, 0.35, 0.7] {
            print!("{:<10} {:>5.0}%", format!("{flavour:?}"), amount * 100.0);
            for l in levels {
                let mut d = delay_with(flavour, amount, 0.35);
                let out = run(&mut d, &note_at(l, 440.0, 3.0, 3.0));
                print!("  {:>7.1}", inharmonic(&out, 440.0).1);
            }
            println!();
        }
    }

    // Distortion of a sine lands on its harmonics, which the reading above leaves out. On
    // real material the products are dense and are heard as hiss, so a source with
    // nothing above 4 kHz, and what each flavour puts there.
    println!("\nNoise rolled off from 600 Hz, Feedback 35 %. Power above 4 kHz against the");
    println!("whole output, dB, by the source's level.");
    print!("{:<10} {:>6}", "flavour", "amount");
    for l in levels {
        print!("  {:>7}", format!("{l:.0} dB"));
    }
    println!();
    for flavour in Flavour::ALL {
        for amount in [0.0, 0.2, 0.35, 0.5, 0.7] {
            print!("{:<10} {:>5.0}%", format!("{flavour:?}"), amount * 100.0);
            for l in levels {
                let mut d = delay_with(flavour, amount, 0.35);
                let out = run(&mut d, &dull_noise(l, 3.0));
                print!("  {:>7.1}", above(&out, 4_000.0));
            }
            println!();
        }
    }

    // Tape's reading does not move with level, which a saturator's or a hysteresis loop's
    // would. So the same patch without the transport, through the spine alone, which sets
    // every block of the medium and leaves the wow to a caller that is not here.
    println!("\nTape without its wow, the same source, -24 dB.");
    for amount in [0.2, 0.35, 0.5, 0.7] {
        let mut d = StereoDelay::new(SR, 2.0);
        DelaySetting {
            time_ms: (300.0, 300.0),
            feedback: (0.35, 0.35),
            ..DelaySetting::default()
        }
        .apply_to(&mut d);
        dsp_core::controls::character::CharacterSpine::new(Flavour::Tape, amount)
            .apply_to(&mut d, 8_000.0);
        d.snap_times();
        let out = run(&mut d, &dull_noise(-24.0, 3.0));
        println!(
            "Tape       {:>5.0}%  {:>7.1}",
            amount * 100.0,
            above(&out, 4_000.0)
        );
    }
}

/// Noise with nothing above 4 kHz, at `dbfs` RMS: eight one-pole sections at 600 Hz, so over
/// 100 dB down by 4 kHz and nothing there a flavour could be blamed for.
fn dull_noise(dbfs: f64, secs: f32) -> Vec<f32> {
    let n = (secs * SR) as usize;
    let a = (-std::f64::consts::TAU * 600.0 / SR as f64).exp();
    let mut seed = 0x9e37_79b9u32;
    let mut s = [0.0f64; 8];
    let mut raw: Vec<f64> = (0..n)
        .map(|_| {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            let mut v = seed as f64 / u32::MAX as f64 - 0.5;
            for st in &mut s {
                *st = v * (1.0 - a) + *st * a;
                v = *st;
            }
            v
        })
        .collect();
    let rms = (raw.iter().map(|v| v * v).sum::<f64>() / n as f64).sqrt();
    let g = 10f64.powf(dbfs / 20.0) / rms;
    raw.iter_mut().for_each(|v| *v *= g);
    raw.into_iter().map(|v| v as f32).collect()
}

/// Power above `hz` over the last 32768 samples, against the whole, in dB.
fn above(x: &[f32], hz: f32) -> f32 {
    let len = 32_768usize;
    let x = &x[x.len() - len..];
    let mut planner = realfft::RealFftPlanner::<f32>::new();
    let r2c = planner.plan_fft_forward(len);
    let mut input = r2c.make_input_vec();
    let mut spec = r2c.make_output_vec();
    for (i, slot) in input.iter_mut().enumerate() {
        let w = 0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / len as f32).cos();
        *slot = x[i] * w;
    }
    r2c.process(&mut input, &mut spec).unwrap();
    let (mut total, mut high) = (0.0f64, 0.0f64);
    for (i, c) in spec.iter().enumerate().skip(1) {
        let m = (c.re * c.re + c.im * c.im) as f64;
        total += m;
        if i as f32 * SR / len as f32 > hz {
            high += m;
        }
    }
    (10.0 * (high / total).max(1e-30).log10()) as f32
}

/// What part of a held note's output is neither the note nor its harmonics, in dB against
/// the whole, and how much of that sits above 4 kHz: the hiss, as against the colour.
///
/// Power more than `GUARD_HZ` from every multiple of the note. Wow moves a partial by a
/// few cents, a fraction of a hertz at the note, so the guard keeps its sidebands on the
/// harmonic side and what is left is broadband.
fn inharmonic(x: &[f32], hz: f32) -> (f32, f32) {
    const GUARD_HZ: f32 = 20.0;
    let len = 32_768usize;
    let x = &x[x.len() - len..];
    let mut planner = realfft::RealFftPlanner::<f32>::new();
    let r2c = planner.plan_fft_forward(len);
    let mut input = r2c.make_input_vec();
    let mut spec = r2c.make_output_vec();
    for (i, slot) in input.iter_mut().enumerate() {
        let w = 0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / len as f32).cos();
        *slot = x[i] * w;
    }
    r2c.process(&mut input, &mut spec).unwrap();
    let (mut total, mut off, mut off_high) = (0.0f64, 0.0f64, 0.0f64);
    for (i, c) in spec.iter().enumerate().skip(1) {
        let f = i as f32 * SR / len as f32;
        let m = (c.re * c.re + c.im * c.im) as f64;
        total += m;
        let nearest = (f / hz).round() * hz;
        if (f - nearest).abs() > GUARD_HZ {
            off += m;
            if f > 4_000.0 {
                off_high += m;
            }
        }
    }
    let rel = |p: f64| (10.0 * (p / total).max(1e-30).log10()) as f32;
    (rel(off), rel(off_high))
}
