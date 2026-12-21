//! Sines voiced from the partials a source holds: how far off the source they sound, how
//! loud, and how late.
//!
//! The whole path a front end would run, and nothing else: the source into a resonance
//! detector, its partials into the follower, the follower's partials into the oscillator
//! bank. The source is the dry signal, as `mjcourte/reverb-lab#152` plans, so the network is
//! not in this bin at all; what it does to the voices is the network's business.
//!
//! * **Pitch.** Each voice against the partial it was voiced from, in cents, worst over eight
//!   placements an octave. A voice at unison beats against its source at the error, so 1
//!   cent at 440 Hz is a beat every four seconds.
//! * **Level.** A voice against its source, which at unison and unit gain should be equal.
//! * **Timing.** How long after a source starts its voice reaches half its level, and how
//!   long after the source stops the voice is 40 dB down. The first is the detector's
//!   persistence plus the voice's glide; the second is the detector's hold.

use dsp_core::{Analysis, Partials, ResonanceDetector, Resynth, Sensitivity, Voiced, MAX_PARTIALS};
use dsp_measure::{BLOCK, SAMPLE_RATE as SR};
use realfft::RealFftPlanner;

const PLACEMENTS: usize = 8;

fn sine(n: usize, hz: f32, amp: f32) -> Vec<f32> {
    let w = core::f64::consts::TAU * f64::from(hz) / f64::from(SR);
    (0..n).map(|k| amp * (w * k as f64).sin() as f32).collect()
}

/// The source through the whole path, and the voices that came out.
fn voice(source: &[f32], intervals: &[(f32, f32)]) -> Vec<f32> {
    let mut d = ResonanceDetector::new(Analysis::default(), Sensitivity::default(), SR);
    let mut p = Partials::new(SR);
    let mut r = Resynth::new(SR);
    r.set_intervals(intervals);
    let mut out = vec![0.0; source.len()];
    let mut tones = [Voiced {
        id: 0,
        hz: 0.0,
        level_db: 0.0,
    }; MAX_PARTIALS];
    for (block, o) in source.chunks(BLOCK).zip(out.chunks_mut(BLOCK)) {
        d.process_mono(block);
        p.update(&d, block.len());
        let n = p.partials().len();
        for (t, q) in tones.iter_mut().zip(p.partials()) {
            *t = Voiced {
                id: q.id,
                hz: q.hz,
                level_db: q.level_db,
            };
        }
        r.set_tones(tones[..n].iter().copied());
        r.process(o);
    }
    out
}

fn cents(found: f32, wanted: f32) -> f32 {
    1_200.0 * (found / wanted).log2()
}

fn worst(v: &[f32]) -> f32 {
    v.iter().fold(0.0f32, |m, &e| m.max(e.abs()))
}

fn rms_db(signal: &[f32]) -> f32 {
    let p = signal.iter().map(|x| x * x).sum::<f32>() / signal.len().max(1) as f32;
    10.0 * p.max(1e-30).log10()
}

/// The power centroid of `signal` within a semitone of `hz`, from one long transform.
///
/// Where the energy near a partial sits, which for a voice that holds still is its
/// frequency, and which a transform this long resolves to a small fraction of a hertz.
fn centroid_hz(signal: &[f32], hz: f32) -> f32 {
    centroid(signal, hz).0
}

/// [`centroid_hz`], and the power within the semitone, in decibels.
fn centroid(signal: &[f32], hz: f32) -> (f32, f32) {
    const N: usize = 1 << 19;
    let mut planner = RealFftPlanner::<f32>::new();
    let fft = planner.plan_fft_forward(N);
    let mut input = fft.make_input_vec();
    let mut spectrum = fft.make_output_vec();
    let len = signal.len().min(N);
    for (i, x) in signal[..len].iter().enumerate() {
        let hann = 0.5 - 0.5 * (core::f32::consts::TAU * i as f32 / len as f32).cos();
        input[i] = x * hann;
    }
    fft.process(&mut input, &mut spectrum)
        .expect("sized by the plan");
    let (lo, hi) = (hz * 2f32.powf(-1.0 / 12.0), hz * 2f32.powf(1.0 / 12.0));
    let (mut num, mut den) = (0.0f64, 0.0f64);
    for (k, c) in spectrum.iter().enumerate() {
        let f = k as f32 * SR / N as f32;
        if f >= lo && f <= hi {
            let p = f64::from(c.norm_sqr());
            num += f64::from(f) * p;
            den += p;
        }
    }
    (
        (num / den.max(1e-30)) as f32,
        (10.0 * den.max(1e-30).log10()) as f32,
    )
}

fn pitch() {
    println!("\n  PITCH. A sine, voiced at unison and an octave up. Worst cents over eight");
    println!("  placements, read over the last two seconds of three.\n");
    println!("    band        unison    octave");
    let n = (3.0 * SR) as usize;
    let steady = (1.0 * SR) as usize;
    for hz in [63.0f32, 125.0, 250.0, 500.0, 1_000.0, 2_000.0, 4_000.0] {
        let (mut uni, mut oct) = (Vec::new(), Vec::new());
        for p in 0..PLACEMENTS {
            let at = hz * 2f32.powf(p as f32 / PLACEMENTS as f32);
            let out = voice(&sine(n, at, 0.3), &[(0.0, 1.0), (12.0, 1.0)]);
            uni.push(cents(centroid_hz(&out[steady..], at), at));
            oct.push(cents(centroid_hz(&out[steady..], 2.0 * at), 2.0 * at));
        }
        println!(
            "    {hz:>5.0} Hz  {:7.2}   {:7.2}",
            worst(&uni),
            worst(&oct)
        );
    }
}

fn harmonic() {
    println!("\n  A HARMONIC TONE, twenty partials at 1/n, voiced at unison. Worst cents by");
    println!("  harmonic; a dash is a harmonic with no voice near it. Stray is the voices'");
    println!("  power more than 30 cents from every harmonic, worst placement.\n");
    let picks = [1usize, 2, 3, 4, 6, 8];
    print!("    f0      ");
    for h in picks {
        print!("{h:>7}");
    }
    println!("     stray");
    let n = (3.0 * SR) as usize;
    let steady = (1.0 * SR) as usize;
    for f0 in [110.0f32, 220.0, 440.0] {
        let mut strays = Vec::new();
        let mut cols = vec![Vec::new(); picks.len()];
        let mut missing = vec![0usize; picks.len()];
        for p in 0..PLACEMENTS {
            let f = f0 * 2f32.powf(p as f32 / (12.0 * PLACEMENTS as f32));
            let mut source = vec![0.0f32; n];
            for h in 1..=20 {
                for (s, x) in source.iter_mut().zip(sine(n, f * h as f32, 0.3 / h as f32)) {
                    *s += x;
                }
            }
            let out = voice(&source, &[(0.0, 1.0)]);
            strays.push(stray_db(&out[steady..], f));
            for (i, &h) in picks.iter().enumerate() {
                let want = f * h as f32;
                // A harmonic with no voice reads leakage in its semitone, so it counts as
                // voiced only within 20 dB of the source there.
                let (found, voiced_db) = centroid(&out[steady..], want);
                let (_, source_db) = centroid(&source[steady..], want);
                if voiced_db < source_db - 20.0 {
                    missing[i] += 1;
                    continue;
                }
                cols[i].push(cents(found, want));
            }
        }
        print!("    {f0:>5.0} Hz ");
        for (v, &m) in cols.iter().zip(&missing) {
            if m == PLACEMENTS {
                print!("{:>7}", "-");
            } else {
                print!("{:7.2}", worst(v));
            }
        }
        let stray = strays.iter().copied().fold(f32::MIN, f32::max);
        println!("   {stray:6.1} dB");
    }
}

fn level() {
    println!("\n  LEVEL. A sine voiced at unison and unit gain, against the sine.\n");
    println!("    band       voice - source");
    let n = (2.0 * SR) as usize;
    let steady = (1.0 * SR) as usize;
    for hz in [125.0f32, 500.0, 2_000.0, 8_000.0] {
        let mut diffs = Vec::new();
        for p in 0..PLACEMENTS {
            let at = hz * 2f32.powf(p as f32 / PLACEMENTS as f32);
            let source = sine(n, at, 0.3);
            let out = voice(&source, &[(0.0, 1.0)]);
            diffs.push(rms_db(&out[steady..]) - rms_db(&source[steady..]));
        }
        let mean = diffs.iter().sum::<f32>() / diffs.len() as f32;
        println!("    {hz:>5.0} Hz   {mean:+6.2} dB, worst {:+.2}", {
            diffs
                .iter()
                .copied()
                .fold(0.0f32, |m, d| if d.abs() > m.abs() { d } else { m })
        });
    }
}

fn timing() {
    println!("\n  TIMING. A sine for one second, then silence. Onset is the voice reaching half");
    println!("  its held level; release is the voice 40 dB under it. Worst of eight placements.\n");
    println!("    band        onset     release");
    let n = (2.5 * SR) as usize;
    let on = SR as usize;
    // Levels over short windows, so the times are read to a few milliseconds.
    let hop = BLOCK;
    for hz in [125.0f32, 500.0, 2_000.0, 8_000.0] {
        let (mut onset, mut release) = (0.0f32, 0.0f32);
        for p in 0..PLACEMENTS {
            let at = hz * 2f32.powf(p as f32 / PLACEMENTS as f32);
            let mut source = sine(on, at, 0.3);
            source.resize(n, 0.0);
            let out = voice(&source, &[(0.0, 1.0)]);
            let held = rms_db(&out[on - SR as usize / 4..on]);
            let window = |k: usize| rms_db(&out[k..(k + 4 * hop).min(out.len())]);
            let first = (0..on)
                .step_by(hop)
                .find(|&k| window(k) > held - 6.0)
                .unwrap_or(on);
            let gone = (on..n - 4 * hop)
                .step_by(hop)
                .find(|&k| window(k) < held - 40.0)
                .unwrap_or(n);
            onset = onset.max(first as f32 / SR);
            release = release.max((gone - on) as f32 / SR);
        }
        println!(
            "    {hz:>5.0} Hz   {:6.0} ms   {:6.0} ms",
            onset * 1_000.0,
            release * 1_000.0
        );
    }
}

fn main() {
    println!("  Source into the detector at its defaults, the follower, and the voices.");
    pitch();
    harmonic();
    level();
    timing();
}

/// How much of the voices' power sits more than 30 cents from every harmonic, in decibels
/// under the whole.
///
/// The voices the harmonic table cannot see: one placed between two harmonics the bank
/// could not resolve is near neither and is a wrong note, however right the voiced ones are.
fn stray_db(signal: &[f32], f0: f32) -> f32 {
    const N: usize = 1 << 19;
    let mut planner = RealFftPlanner::<f32>::new();
    let fft = planner.plan_fft_forward(N);
    let mut input = fft.make_input_vec();
    let mut spectrum = fft.make_output_vec();
    let len = signal.len().min(N);
    for (i, x) in signal[..len].iter().enumerate() {
        let hann = 0.5 - 0.5 * (core::f32::consts::TAU * i as f32 / len as f32).cos();
        input[i] = x * hann;
    }
    fft.process(&mut input, &mut spectrum)
        .expect("sized by the plan");
    let (mut all, mut stray) = (0.0f64, 0.0f64);
    for (k, c) in spectrum.iter().enumerate().skip(1) {
        let f = k as f32 * SR / N as f32;
        let p = f64::from(c.norm_sqr());
        all += p;
        let h = (f / f0).round().max(1.0);
        if cents(f, h * f0).abs() > 30.0 {
            stray += p;
        }
    }
    (10.0 * (stray / all.max(1e-30)).max(1e-30).log10()) as f32
}
