//! Voices fed back into a network: what bounds them, and what they do to a tail.
//!
//! Two questions, for the Cascade's Voice Feedback (`mjcourte/reverb-lab#152`).
//!
//! **How loud does the network make a held sine?** Read from one impulse response of the
//! Cascade's network, as the magnitude of its mid at every frequency from 200 Hz to 8 kHz,
//! at each decay. This is the gain a voice comes back at before it is voiced again, and its
//! spread across the decays is why the bound cannot be a ceiling on the voices' gain.
//!
//! **Does the lineage hold the loop?** The Cascade's chain, a network, a detector on its
//! output, the partials as bells and as voices an interval up fed back in, given a harmonic
//! note and then silence. The arms differ only in the bound on the voices:
//!
//! * **off**: no voices, the Cascade without Voice Feedback.
//! * **lineage**: each partial that is a voice's child voiced no louder than its parent
//!   sent, which is `dsp_core::Lineage` and what the plugin runs.
//! * **unbounded**: every partial voiced at its own level times the feedback, as though
//!   each were an original.
//!
//! Each is read as the tail's level in windows after the note stops, and as the level at
//! each octave of the note's fundamental, which is where the generations of an octave-up
//! chain land.

use dsp_core::{
    erb_hz, Analysis, DensitySpine, Fdn, Lineage, Partials, Resonance, ResonanceDetector, Resynth,
    Sensitivity, StereoProcessor, Voiced, MAX_PARTIALS,
};
use dsp_measure::ir::capture_ir;
use dsp_measure::{BLOCK, SAMPLE_RATE as SR};
use realfft::RealFftPlanner;

/// The plugin's stride, which is how often the partials are read and the voices told.
const STRIDE: usize = 64;
const F0: f32 = 220.0;
const HARMONICS: usize = 4;
const NOTE_SECS: f32 = 1.0;
const TAIL_SECS: f32 = 30.0;
const WINDOWS: [f32; 6] = [1.0, 2.0, 4.0, 8.0, 16.0, 29.0];

#[derive(Clone, Copy, PartialEq)]
enum Arm {
    Off,
    Lineage,
    Unbounded,
}

const ARMS: [(Arm, &str); 3] = [
    (Arm::Off, "off"),
    (Arm::Lineage, "lineage"),
    (Arm::Unbounded, "unbounded"),
];

/// (decay in seconds, length factor, feedback): a middling setting and the far corner.
const SETTINGS: [(f32, f32, f32); 2] = [(3.0, 3.0, 0.5), (20.0, 8.0, 0.9)];

fn network(t60: f32) -> Fdn {
    let mut fdn = Fdn::new(SR);
    DensitySpine::new(1.0).apply_to(&mut fdn);
    fdn.prepare(SR, BLOCK);
    fdn.set_t60(t60);
    fdn.set_damping_hz(8_000.0);
    fdn
}

fn gain_table() {
    println!("The network's gain on a held sine, its mid against the sine, 200 Hz to 8 kHz");
    println!();
    println!("| decay | energy | median | 99th percentile | peak |");
    println!("| --- | --- | --- | --- | --- |");
    for t60 in [0.3f32, 1.0, 3.0, 10.0, 20.0] {
        let mut fdn = network(t60);
        fdn.set_damping_hz(20_000.0);
        let ir = capture_ir(&mut fdn, SR, (t60 * 2.0).max(1.0), BLOCK);
        let mid: Vec<f32> = ir
            .left
            .iter()
            .zip(&ir.right)
            .map(|(l, r)| 0.5 * (l + r))
            .collect();
        let energy: f64 = mid.iter().map(|&x| f64::from(x) * f64::from(x)).sum();
        let n = mid.len().next_power_of_two();
        let fft = RealFftPlanner::<f32>::new().plan_fft_forward(n);
        let mut input = fft.make_input_vec();
        input[..mid.len()].copy_from_slice(&mid);
        let mut spectrum = fft.make_output_vec();
        fft.process(&mut input, &mut spectrum)
            .expect("buffers sized by the plan");
        let bin = |hz: f32| (hz * n as f32 / SR) as usize;
        let mut db: Vec<f32> = spectrum[bin(200.0)..bin(8_000.0)]
            .iter()
            .map(|c| 20.0 * c.norm().log10())
            .collect();
        db.sort_by(f32::total_cmp);
        let at = |q: f64| db[((db.len() - 1) as f64 * q) as usize];
        println!(
            "| {t60} s | {:+.1} dB | {:+.1} dB | {:+.1} dB | {:+.1} dB |",
            10.0 * energy.log10(),
            at(0.5),
            at(0.99),
            db[db.len() - 1]
        );
    }
    println!();
}

fn note() -> Vec<f32> {
    let n = (NOTE_SECS * SR) as usize;
    (0..n)
        .map(|i| {
            let t = i as f32 / SR;
            (1..=HARMONICS)
                .map(|h| 0.3 / h as f32 * (std::f32::consts::TAU * F0 * h as f32 * t).sin())
                .sum()
        })
        .collect()
}

/// The note, then silence, through the chain with `arm`'s bound. The mono output.
fn render(arm: Arm, (t60, factor, feedback): (f32, f32, f32), source: &[f32]) -> Vec<f32> {
    let mut fdn = network(t60);
    let mut detector = ResonanceDetector::new(Analysis::default(), Sensitivity::default(), SR);
    let mut partials = Partials::new(SR);
    let mut resynth = Resynth::new(SR);
    let mut lineage = Lineage::new();
    let gain = if arm == Arm::Off { 0.0 } else { feedback };
    resynth.set_intervals(&[(12.0, gain)]);
    let total = source.len() + (TAIL_SECS * SR) as usize;
    let mut out = Vec::with_capacity(total);
    let (mut l, mut r) = ([0.0f32; STRIDE], [0.0f32; STRIDE]);
    let (mut vl, mut vr) = ([0.0f32; STRIDE], [0.0f32; STRIDE]);
    for start in (0..total).step_by(STRIDE) {
        let n = STRIDE.min(total - start);
        resynth.process_stereo(true, &mut vl[..n], &mut vr[..n]);
        let fl: [f32; STRIDE] =
            std::array::from_fn(|k| source.get(start + k).copied().unwrap_or(0.0) + vl[k]);
        let fr: [f32; STRIDE] =
            std::array::from_fn(|k| source.get(start + k).copied().unwrap_or(0.0) + vr[k]);
        fdn.process(&fl[..n], &fr[..n], &mut l[..n], &mut r[..n]);
        out.extend((0..n).map(|k| 0.5 * (l[k] + r[k])));

        detector.process(&l[..n], &r[..n]);
        partials.update(&detector, n);
        let found = partials.partials();
        let mut order: Vec<usize> = (0..found.len()).collect();
        order.sort_unstable_by(|&a, &b| found[b].level_db.total_cmp(&found[a].level_db));
        fdn.set_resonances(order.iter().map(|&k| Resonance {
            id: found[k].id,
            hz: found[k].hz,
            bandwidth_hz: erb_hz(found[k].hz) / 3.0,
            factor,
        }));
        let mut tones: Vec<Voiced> = order
            .iter()
            .take(MAX_PARTIALS)
            .map(|&k| Voiced {
                id: found[k].id,
                hz: found[k].hz,
                level_db: found[k].level_db,
            })
            .collect();
        if arm == Arm::Lineage {
            lineage.bound(&mut tones, 2.0, gain);
        }
        resynth.listen(&l[..n], &r[..n]);
        resynth.set_tones(tones);
    }
    out
}

fn rms_db(x: &[f32]) -> f32 {
    let p = x.iter().map(|v| f64::from(*v) * f64::from(*v)).sum::<f64>() / x.len() as f64;
    (10.0 * p.log10()) as f32
}

/// The level of `hz` in `x`, by a single-bin correlation, in dB of a sine's peak.
fn level_at(x: &[f32], hz: f32) -> f32 {
    let (mut re, mut im) = (0.0f64, 0.0f64);
    for (k, &v) in x.iter().enumerate() {
        let w = std::f64::consts::TAU * f64::from(hz) * k as f64 / f64::from(SR);
        re += f64::from(v) * w.cos();
        im += f64::from(v) * w.sin();
    }
    (20.0 * (2.0 * re.hypot(im) / x.len() as f64).log10()) as f32
}

fn main() {
    gain_table();
    let source = note();
    let off = source.len();
    for setting in SETTINGS {
        let (t60, factor, feedback) = setting;
        println!(
            "Decay {t60} s, Length {factor}x, Voice Feedback {:.0} %, an octave up",
            feedback * 100.0
        );
        println!();
        println!("The tail's level, dB RMS, in the second after each time from the note's end");
        println!();
        print!("| arm |");
        for w in WINDOWS {
            print!(" {w} s |");
        }
        println!(" loudest second |");
        println!("| --- |{}", " --- |".repeat(WINDOWS.len() + 1));
        let mut octaves = Vec::new();
        for (arm, name) in ARMS {
            let out = render(arm, setting, &source);
            let second = SR as usize;
            print!("| {name} |");
            for w in WINDOWS {
                let at = off + (w * SR) as usize;
                print!(" {:.1} |", rms_db(&out[at..at + second]));
            }
            let loudest = out[off..]
                .chunks(second)
                .filter(|c| c.len() == second)
                .map(rms_db)
                .fold(f32::NEG_INFINITY, f32::max);
            println!(" {loudest:.1} |");
            // The generations, over the four seconds after the note.
            let span = &out[off..off + 4 * second];
            let row: Vec<f32> = (1..=6).map(|k| level_at(span, F0 * 2f32.powi(k))).collect();
            octaves.push((name, row));
        }
        println!();
        println!("Each octave of the fundamental over the four seconds after the note, dB");
        println!();
        print!("| arm |");
        for k in 1..=6 {
            print!(" {:.0} Hz |", F0 * 2f32.powi(k));
        }
        println!();
        println!("| --- |{}", " --- |".repeat(6));
        for (name, row) in octaves {
            print!("| {name} |");
            for v in row {
                print!(" {v:.1} |");
            }
            println!();
        }
        println!();
    }
}
