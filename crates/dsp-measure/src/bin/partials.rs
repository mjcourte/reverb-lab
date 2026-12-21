//! How precisely a partial's frequency can be read off the resonance bank's levels, and
//! how well the follower keeps hold of one.
//!
//! The detector names the bin a peak is in, which places a cut and does not place an
//! oscillator: a sine thirty cents off its source beats several times a second. Four
//! readings of the same settled bank, side by side, each against a frequency put there:
//!
//! * **centre**, the peak bin's own centre, which is what the detector reports;
//! * **parabola**, a parabola through the peak bin and its two neighbours, in decibels
//!   against log frequency, the usual spectral-peak interpolation;
//! * **matched**, a least-squares search for the frequency at which the three bins' known
//!   responses give the level differences observed. Offline only, and the yardstick;
//! * **closed**, `BinBank::sinusoid_hz`, the same inversion in closed form, which is the
//!   one that ships. Every table after the first four reads this one.
//!
//! Then where the one-sinusoid model breaks (two partials close together, a harmonic tone's
//! upper partials), how quickly a reading settles, whether any figure from three levels can
//! say a reading is bad, a reverb tail against a reference that shares nothing with the
//! bank, and the follower's identities on a chord, a glide and a tail.
//!
//! Figures are over eight placements an octave (ADR-0012), and the worst is quoted where an
//! oscillator would be judged on it. The bar is about 5 cents above 500 Hz, below which an
//! oscillator against its source is heard as a chorus rather than a beat.

use dsp_core::primitives::bank::section_q_share;
use dsp_core::{
    erb_hz, Analysis, BinBank, Biquad, DensitySpine, Fdn, Partials, ResonanceDetector, Sensitivity,
    StereoProcessor,
};
use dsp_measure::{Rng, BLOCK, SAMPLE_RATE as SR};
use realfft::RealFftPlanner;

const PLACEMENTS: usize = 8;
const SECS: f32 = 2.0;
const BANDS: [f32; 8] = [
    63.0, 125.0, 250.0, 500.0, 1_000.0, 2_000.0, 4_000.0, 8_000.0,
];

fn noise(n: usize, seed: u64, level: f32) -> Vec<f32> {
    let mut rng = Rng(seed);
    (0..n).map(|_| level * rng.next_f32()).collect()
}

fn sine(n: usize, hz: f32, amp: f32) -> Vec<f32> {
    let w = core::f64::consts::TAU * f64::from(hz) / f64::from(SR);
    (0..n).map(|k| amp * (w * k as f64).sin() as f32).collect()
}

fn add(a: &[f32], b: &[f32]) -> Vec<f32> {
    a.iter().zip(b).map(|(x, y)| x + y).collect()
}

/// `signal` with a resonant bandpass summed back in, as `--bin resonance` builds one.
fn with_resonance(signal: &[f32], hz: f32, q: f32, gain_db: f32) -> Vec<f32> {
    let mut bp = Biquad::bandpass(hz, q, SR);
    let gain = 10f32.powf(gain_db / 20.0) - 1.0;
    signal.iter().map(|&x| x + gain * bp.process(x)).collect()
}

/// The bank the detector builds at its defaults, and a model of each bin's response.
struct Bank {
    bank: BinBank,
    /// One section per bin: a bin is `order` identical sections, so its response is this
    /// one's raised to `order`.
    model: Vec<Biquad>,
    order: usize,
}

impl Bank {
    fn new() -> Self {
        let a = Analysis::default();
        let bank = BinBank::new(a.span_hz, a.sharpness, a.order, a.window_secs, SR);
        let share = section_q_share(bank.order());
        let model = bank
            .centres()
            .iter()
            .zip(bank.q())
            .map(|(&f, &q)| Biquad::bandpass(f, q * share, SR))
            .collect();
        let order = bank.order();
        Self { bank, model, order }
    }

    fn settle(&mut self, signal: &[f32]) -> &[f32] {
        self.bank.reset();
        for block in signal.chunks(BLOCK) {
            self.bank.process(block);
        }
        self.bank.levels_db()
    }

    /// Bin `k`'s response at `hz`, in decibels.
    fn response_db(&self, k: usize, hz: f32) -> f32 {
        20.0 * self.order as f32 * self.model[k].magnitude_at(hz, SR).max(1e-12).log10()
    }
}

/// The loudest bin within a sixth of an octave of `hz`, away from the ends of the bank.
fn peak_bin(centres: &[f32], levels: &[f32], hz: f32) -> Option<usize> {
    (1..centres.len().saturating_sub(1))
        .filter(|&k| (centres[k] / hz).log2().abs() < 1.0 / 6.0)
        .max_by(|&a, &b| levels[a].total_cmp(&levels[b]))
}

/// A parabola through three points, in decibels against log2 frequency, and its vertex.
fn parabola(centres: &[f32], levels: &[f32], k: usize) -> f32 {
    let x = [centres[k - 1], centres[k], centres[k + 1]].map(f32::log2);
    let y = [levels[k - 1], levels[k], levels[k + 1]];
    // Divided differences, so unequal spacing in log frequency is carried exactly.
    let d01 = (y[1] - y[0]) / (x[1] - x[0]);
    let d12 = (y[2] - y[1]) / (x[2] - x[1]);
    let a = (d12 - d01) / (x[2] - x[0]);
    if a >= 0.0 {
        return centres[k];
    }
    let vertex = 0.5 * (x[0] + x[1]) - d01 / (2.0 * a);
    vertex.clamp(x[0], x[2]).exp2()
}

/// The frequency between the neighbours' centres at which the model's two level
/// differences best match the observed ones.
///
/// A grid over log frequency and then a golden-section polish. Offline cost does not
/// matter here; whether the answer is right does.
fn matched(bank: &Bank, levels: &[f32], k: usize) -> f32 {
    let c = bank.bank.centres();
    let seen = [levels[k] - levels[k - 1], levels[k] - levels[k + 1]];
    let cost = |hz: f32| {
        let here = bank.response_db(k, hz);
        let m = [
            here - bank.response_db(k - 1, hz),
            here - bank.response_db(k + 1, hz),
        ];
        (m[0] - seen[0]).powi(2) + (m[1] - seen[1]).powi(2)
    };
    let (lo, hi) = (c[k - 1].log2(), c[k + 1].log2());
    const GRID: usize = 400;
    let mut best = (lo, f32::MAX);
    for i in 0..=GRID {
        let x = lo + (hi - lo) * i as f32 / GRID as f32;
        let e = cost(x.exp2());
        if e < best.1 {
            best = (x, e);
        }
    }
    let step = (hi - lo) / GRID as f32;
    let (mut a, mut b) = (best.0 - step, best.0 + step);
    let g = 0.618_034f32;
    for _ in 0..40 {
        let (x1, x2) = (b - g * (b - a), a + g * (b - a));
        if cost(x1.exp2()) < cost(x2.exp2()) {
            b = x2;
        } else {
            a = x1;
        }
    }
    (0.5 * (a + b)).exp2()
}

fn spread(v: &[f32]) -> (f32, f32) {
    let mean = v.iter().sum::<f32>() / v.len().max(1) as f32;
    let lo = v.iter().copied().fold(f32::MAX, f32::min);
    let hi = v.iter().copied().fold(f32::MIN, f32::max);
    (mean, (hi - lo) * 0.5)
}

fn cents(found: f32, at: f32) -> f32 {
    1_200.0 * (found / at).log2()
}

/// Worst absolute error, which is the figure an oscillator is judged on: a mean of
/// signed errors can sit at zero while every placement is off.
fn worst(v: &[f32]) -> f32 {
    v.iter().fold(0.0f32, |m, &e| m.max(e.abs()))
}

fn table(bank: &mut Bank, title: &str, build: impl Fn(f32, usize) -> Vec<f32>) {
    println!("\n  {title}\n");
    println!("    band        centre            parabola          matched           closed");
    println!(
        "              mean   worst      mean   worst      mean   worst      mean   worst   cents"
    );
    let n = (SECS * SR) as usize;
    for &hz in &BANDS {
        let (mut ce, mut pa, mut ma, mut cl) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
        for p in 0..PLACEMENTS {
            let at = hz * 2f32.powf(p as f32 / PLACEMENTS as f32);
            let signal = build(at, n);
            let levels = bank.settle(&signal).to_vec();
            let c = bank.bank.centres();
            let Some(k) = peak_bin(c, &levels, at) else {
                continue;
            };
            ce.push(cents(c[k], at));
            pa.push(cents(parabola(c, &levels, k), at));
            ma.push(cents(matched(bank, &levels, k), at));
            cl.push(cents(bank.bank.sinusoid_hz(k).unwrap_or(c[k]), at));
        }
        let row = |v: &[f32]| {
            let (m, _) = spread(v);
            format!("{m:+6.1}  {:6.1}", worst(v))
        };
        println!(
            "    {hz:>5.0} Hz  {}    {}    {}    {}",
            row(&ce),
            row(&pa),
            row(&ma),
            row(&cl)
        );
    }
}

fn main() {
    let mut bank = Bank::new();
    println!(
        "  The detector's bank at its defaults: {} bins, order {}.",
        bank.bank.len(),
        bank.order
    );
    println!("  Errors in cents, signed mean and worst absolute over eight placements an octave.");

    table(&mut bank, "A SINE ALONE, amplitude 0.5.", |at, n| {
        sine(n, at, 0.5)
    });
    table(
        &mut bank,
        "A SINE IN NOISE, amplitude 0.5 over noise at 0.1.",
        |at, n| add(&sine(n, at, 0.5), &noise(n, 0x1234_5678, 0.1)),
    );
    table(
        &mut bank,
        "AN 18 dB, Q=40 RESONANCE IN NOISE, as --bin resonance calibrates.",
        |at, n| with_resonance(&noise(n, 0x1234_5678, 0.1), at, 40.0, 18.0),
    );
    table(
        &mut bank,
        "A WEAK SINE IN NOISE, amplitude 0.02 under noise at 0.1.",
        |at, n| add(&sine(n, at, 0.02), &noise(n, 0x1234_5678, 0.1)),
    );
    pairs(&mut bank);
    harmonics(&mut bank);
    settling(&mut bank);
    confidence(&mut bank);
    tail(&mut bank);
    tracking();
}

/// Every method's error on one partial at `at`, from levels already settled. The last is
/// the bank's own reading, which is the one that ships; the levels must be the bank's.
fn errors(bank: &Bank, levels: &[f32], at: f32) -> Option<[f32; 4]> {
    let c = bank.bank.centres();
    let k = peak_bin(c, levels, at)?;
    Some([
        cents(c[k], at),
        cents(parabola(c, levels, k), at),
        cents(matched(bank, levels, k), at),
        cents(bank.bank.sinusoid_hz(k).unwrap_or(c[k]), at),
    ])
}

/// Two sines a stated interval apart, read at the lower one and at the upper.
fn pairs(bank: &mut Bank) {
    println!("\n  TWO SINES, equal level, the lower at 1 kHz placements. Worst cents, the bank's reading.");
    println!("  A second partial inside the neighbours' skirts breaks the one-sinusoid model.\n");
    println!("    apart         lower    upper");
    let n = (SECS * SR) as usize;
    for semis in [1.0f32, 2.0, 3.0, 4.0, 7.0, 12.0] {
        let (mut lo, mut hi) = (Vec::new(), Vec::new());
        for p in 0..PLACEMENTS {
            let a = 1_000.0 * 2f32.powf(p as f32 / PLACEMENTS as f32);
            let b = a * 2f32.powf(semis / 12.0);
            let levels = bank
                .settle(&add(&sine(n, a, 0.3), &sine(n, b, 0.3)))
                .to_vec();
            lo.extend(errors(bank, &levels, a).map(|e| e[3]));
            hi.extend(errors(bank, &levels, b).map(|e| e[3]));
        }
        println!(
            "    {semis:>3.0} semis   {:6.1}   {:6.1}",
            worst(&lo),
            worst(&hi)
        );
    }
}

/// A harmonic tone, twenty partials at `1/n`, read at chosen harmonics.
fn harmonics(bank: &mut Bank) {
    println!("\n  A HARMONIC TONE, twenty partials at 1/n. Worst cents, by harmonic.");
    println!("  Harmonics are f0 apart and bins widen with frequency, so they crowd from above.\n");
    let picks = [1usize, 2, 3, 4, 6, 8, 12, 16];
    print!("    f0      ");
    for h in picks {
        print!("{h:>7}");
    }
    println!();
    let n = (SECS * SR) as usize;
    for f0 in [82.4f32, 110.0, 220.0, 440.0] {
        let mut row = vec![Vec::new(); picks.len()];
        for p in 0..PLACEMENTS {
            // An eighth of a semitone per placement, so every partial moves against the bins.
            let f = f0 * 2f32.powf(p as f32 / (12.0 * PLACEMENTS as f32));
            let mut tone = vec![0.0f32; n];
            for h in 1..=20 {
                if f * h as f32 > SR * 0.4 {
                    break;
                }
                for (t, s) in tone.iter_mut().zip(sine(n, f * h as f32, 0.3 / h as f32)) {
                    *t += s;
                }
            }
            let levels = bank.settle(&tone).to_vec();
            for (i, &h) in picks.iter().enumerate() {
                row[i].extend(errors(bank, &levels, f * h as f32).map(|e| e[3]));
            }
        }
        print!("    {f0:>5.1} Hz ");
        for v in &row {
            print!("{:7.1}", worst(v));
        }
        println!();
    }
}

/// How long after a sine starts the bank's reading is inside 5 cents and stays there.
fn settling(bank: &mut Bank) {
    println!("\n  SETTLING. Time from a sine's onset until the bank's reading is inside");
    println!("  5 cents and stays there, worst of eight placements.\n");
    let n = (0.6 * SR) as usize;
    for hz in [63.0f32, 125.0, 250.0, 500.0, 1_000.0, 4_000.0] {
        let mut slowest = 0.0f32;
        for p in 0..PLACEMENTS {
            let at = hz * 2f32.powf(p as f32 / PLACEMENTS as f32);
            let signal = sine(n, at, 0.5);
            bank.bank.reset();
            let mut last_bad = 0usize;
            for (b, block) in signal.chunks(BLOCK).enumerate() {
                bank.bank.process(block);
                let levels = bank.bank.levels_db().to_vec();
                let ok = errors(bank, &levels, at).is_some_and(|e| e[3].abs() < 5.0);
                if !ok {
                    last_bad = b + 1;
                }
            }
            slowest = slowest.max((last_bad * BLOCK) as f32 / SR);
        }
        println!("    {hz:>5.0} Hz   {:6.1} ms", slowest * 1_000.0);
    }
}

/// The power centroid of `signal` near `hz`, under the window a bin at `hz` reads with,
/// ending at sample `end`.
///
/// The reference the bank's reading is checked against. Over a window, the energy
/// weighted instantaneous frequency of a signal is its power spectrum's centroid, so this
/// is where the signal itself sits on the time scale the bin sees, by a method that shares
/// nothing with the bank. A long zero-padded transform puts its bins a fraction of a hertz
/// apart, finer than anything being asked about.
fn reference_hz(signal: &[f32], end: usize, hz: f32) -> f32 {
    let a = Analysis::default();
    let q = a.sharpness * hz / erb_hz(hz);
    let ring = 2.0 * q / (core::f32::consts::PI * hz);
    let tau = a.window_secs.max(3.0 / hz).max(ring) * SR;
    let len = ((8.0 * tau) as usize).min(end);
    const N: usize = 1 << 18;
    let mut planner = RealFftPlanner::<f32>::new();
    let fft = planner.plan_fft_forward(N);
    let mut input = fft.make_input_vec();
    let mut spectrum = fft.make_output_vec();
    for (i, x) in signal[end - len..end].iter().enumerate() {
        // The bin's one-pole weights power by age, so the signal takes its square root.
        let age = (len - 1 - i) as f32;
        input[i] = x * (-0.5 * age / tau).exp();
    }
    fft.process(&mut input, &mut spectrum)
        .expect("sized by the plan");
    let bw = erb_hz(hz) / a.sharpness;
    let (lo, hi) = (hz - 1.5 * bw, hz + 1.5 * bw);
    let (mut num, mut den) = (0.0f64, 0.0f64);
    for (k, c) in spectrum.iter().enumerate() {
        let f = k as f32 * SR / N as f32;
        if f >= lo && f <= hi {
            let p = f64::from(c.norm_sqr());
            num += f64::from(f) * p;
            den += p;
        }
    }
    (num / den.max(1e-30)) as f32
}

/// A sine into the network, read once while it is still sounding and twice in the tail.
///
/// Two figures per reading, because the tail's error against the source is two things.
/// **Estimator** is the bank's reading against [`reference_hz`] on the same signal, and is
/// the bank's own error. **Drift** is the reference against the source, and is the tail
/// genuinely sitting somewhere other than the note that started it: a network rings at its
/// own modes once the source stops, and several modes beating within a bin read as one
/// partial whose frequency wanders.
fn tail(bank: &mut Bank) {
    println!("\n  A REVERB TAIL. One second of sine into the network at density 0.8, T60 3 s,");
    println!("  then silence. Worst cents, read 0.9 s in (source still on), and 0.3 s and");
    println!("  1.0 s into the tail.\n");
    println!("    band       modulation on             modulation off");
    println!("               on     0.3 s   1.0 s      on     0.3 s   1.0 s");
    let bands = [125.0f32, 250.0, 500.0, 1_000.0, 2_000.0, 4_000.0];
    let mut drift_rows = Vec::new();
    for &hz in &bands {
        let (mut est, mut drift) = (vec![Vec::new(); 6], vec![Vec::new(); 6]);
        for p in 0..PLACEMENTS {
            let at = hz * 2f32.powf(p as f32 / PLACEMENTS as f32);
            for (m, modulated) in [true, false].into_iter().enumerate() {
                let mut rev = Fdn::new(SR);
                DensitySpine::new(0.8).apply_to(&mut rev);
                rev.set_t60(3.0);
                rev.set_damping_hz(9_000.0);
                if !modulated {
                    rev.set_modulation(0.0, 0.7);
                }
                rev.prepare(SR, BLOCK);
                bank.bank.reset();
                let total = (2.1 * SR) as usize;
                let source = sine((1.0 * SR) as usize, at, 0.5);
                let reads = [
                    (0.9 * SR) as usize,
                    (1.3 * SR) as usize,
                    (2.0 * SR) as usize,
                ];
                let (mut ol, mut or) = (vec![0.0; BLOCK], vec![0.0; BLOCK]);
                let mut out = Vec::with_capacity(total);
                let mut t = 0;
                while t < total {
                    let len = BLOCK.min(total - t);
                    let input: Vec<f32> = (t..t + len)
                        .map(|i| source.get(i).copied().unwrap_or(0.0))
                        .collect();
                    rev.process(&input, &input, &mut ol[..len], &mut or[..len]);
                    let mono: Vec<f32> = ol[..len]
                        .iter()
                        .zip(&or[..len])
                        .map(|(l, r)| 0.5 * (l + r))
                        .collect();
                    bank.bank.process(&mono);
                    out.extend_from_slice(&mono);
                    for (r, &read) in reads.iter().enumerate() {
                        if t < read && read <= t + len {
                            let levels = bank.bank.levels_db().to_vec();
                            let c = bank.bank.centres();
                            if let Some(k) = peak_bin(c, &levels, at) {
                                let found = bank.bank.sinusoid_hz(k).unwrap_or(c[k]);
                                let truth = reference_hz(&out, t + len, at);
                                est[3 * m + r].push(cents(found, truth));
                                drift[3 * m + r].push(cents(truth, at));
                            }
                        }
                    }
                    t += len;
                }
            }
        }
        let cells: Vec<String> = est.iter().map(|v| format!("{:6.1}", worst(v))).collect();
        println!(
            "    {hz:>5.0} Hz {}  {}  {}    {}  {}  {}",
            cells[0], cells[1], cells[2], cells[3], cells[4], cells[5]
        );
        drift_rows.push((hz, drift));
    }
    println!("\n  The same readings, the reference against the source: where the tail is.\n");
    println!("    band       modulation on             modulation off");
    println!("               on     0.3 s   1.0 s      on     0.3 s   1.0 s");
    for (hz, drift) in drift_rows {
        let cells: Vec<String> = drift.iter().map(|v| format!("{:6.1}", worst(v))).collect();
        println!(
            "    {hz:>5.0} Hz {}  {}  {}    {}  {}  {}",
            cells[0], cells[1], cells[2], cells[3], cells[4], cells[5]
        );
    }
}

/// Whether the fit's residual tells a good reading from a bad one.
///
/// Readings from every kind of signal above are pooled by how wrong they turned out to
/// be. If the spread among the good ones stays below the spread among the bad ones, a
/// threshold between them is a confidence figure a consumer can act on.
fn confidence(bank: &mut Bank) {
    println!("\n  CONFIDENCE. The far neighbour's level against one sinusoid's, in dB, for");
    println!("  readings within 5 cents of the truth against readings off by more than 20.\n");
    let n = (SECS * SR) as usize;
    let mut groups: Vec<(&str, Vec<(f32, f32)>)> = Vec::new();
    let mut sines = Vec::new();
    let mut weak = Vec::new();
    for &hz in &BANDS {
        for p in 0..PLACEMENTS {
            let at = hz * 2f32.powf(p as f32 / PLACEMENTS as f32);
            let levels = bank.settle(&sine(n, at, 0.5)).to_vec();
            read(bank, &levels, at, &mut sines);
            let signal = add(&sine(n, at, 0.02), &noise(n, 0x1234_5678, 0.1));
            let levels = bank.settle(&signal).to_vec();
            read(bank, &levels, at, &mut weak);
        }
    }
    groups.push(("a sine alone", sines));
    groups.push(("a weak sine in noise", weak));
    let mut pair = Vec::new();
    for semis in [1.0f32, 2.0, 3.0, 4.0, 7.0] {
        for p in 0..PLACEMENTS {
            let a = 1_000.0 * 2f32.powf(p as f32 / PLACEMENTS as f32);
            let b = a * 2f32.powf(semis / 12.0);
            let levels = bank
                .settle(&add(&sine(n, a, 0.3), &sine(n, b, 0.3)))
                .to_vec();
            read(bank, &levels, a, &mut pair);
            read(bank, &levels, b, &mut pair);
        }
    }
    groups.push(("two sines, 1 to 7 semis", pair));
    let mut harm = Vec::new();
    for f0 in [82.4f32, 110.0, 220.0, 440.0] {
        for p in 0..PLACEMENTS {
            let f = f0 * 2f32.powf(p as f32 / (12.0 * PLACEMENTS as f32));
            let mut tone = vec![0.0f32; n];
            for h in 1..=20 {
                if f * h as f32 > SR * 0.4 {
                    break;
                }
                for (t, s) in tone.iter_mut().zip(sine(n, f * h as f32, 0.3 / h as f32)) {
                    *t += s;
                }
            }
            let levels = bank.settle(&tone).to_vec();
            for h in [1usize, 2, 3, 4, 6, 8, 12, 16] {
                read(bank, &levels, f * h as f32, &mut harm);
            }
        }
    }
    groups.push(("a harmonic tone", harm));

    println!("    signal                      good   worst resid.     bad   least resid.");
    let mut all = Vec::new();
    for (name, v) in &groups {
        report_confidence(name, v);
        all.extend_from_slice(v);
    }
    report_confidence("everything", &all);
}

fn report_confidence(name: &str, v: &[(f32, f32)]) {
    let good: Vec<f32> = v.iter().filter(|r| r.0 < 5.0).map(|r| r.1).collect();
    let bad: Vec<f32> = v.iter().filter(|r| r.0 > 20.0).map(|r| r.1).collect();
    let most = good.iter().copied().fold(0.0f32, f32::max);
    let least = bad.iter().copied().fold(f32::INFINITY, f32::min);
    let least = if bad.is_empty() {
        "      -".to_string()
    } else {
        format!("{least:7.1}")
    };
    println!(
        "    {name:<26}{:>6}   {most:7.1}       {:>6}   {least}",
        good.len(),
        bad.len()
    );
}

/// The bank's reading's error against `at`, and its residual, appended to `into`.
fn read(bank: &Bank, levels: &[f32], at: f32, into: &mut Vec<(f32, f32)>) {
    let c = bank.bank.centres();
    if let Some(k) = peak_bin(c, levels, at) {
        let hz = bank.bank.sinusoid_hz(k).unwrap_or(c[k]);
        into.push((cents(hz, at).abs(), residual_db(bank, levels, k, hz)));
    }
}

/// How far the far neighbour's level sits from where one sinusoid at the near root would
/// put it, in decibels.
///
/// The level-space counterpart of the roots' spread. A spread in cents mixes the error
/// with how steep the far neighbour's response is at that frequency; this does not.
fn residual_db(bank: &Bank, levels: &[f32], k: usize, hz: f32) -> f32 {
    let far = if levels[k - 1] > levels[k + 1] {
        k + 1
    } else {
        k - 1
    };
    let predicted = bank.response_db(k, hz) - bank.response_db(far, hz);
    ((levels[k] - levels[far]) - predicted).abs()
}

/// The follower's identities over a whole signal: how many partials a block, and how many
/// are born a second once the first half second has settled.
///
/// A held signal should be born once and then hold, so a birth after the settling is a
/// dropout followed by a re-acquisition, which is what an oscillator driven from it would
/// hear as a click or a restart.
fn follow(signal: &[f32], settle_secs: f32, notes: &[f32]) -> (f32, f32, f32) {
    let mut d = ResonanceDetector::new(Analysis::default(), Sensitivity::default(), SR);
    let mut p = Partials::new(SR);
    let mut seen = std::collections::HashSet::new();
    let (mut blocks, mut count, mut births, mut held) = (0usize, 0usize, 0usize, 0usize);
    for (b, block) in signal.chunks(BLOCK).enumerate() {
        d.process_mono(block);
        p.update(&d, block.len());
        let t = (b * BLOCK) as f32 / SR;
        for q in p.partials() {
            if seen.insert(q.id) && t >= settle_secs {
                births += 1;
            }
        }
        if t >= settle_secs {
            blocks += 1;
            count += p.partials().len();
            held += notes
                .iter()
                .filter(|&&n| p.partials().iter().any(|q| cents(q.hz, n).abs() < 30.0))
                .count();
        }
    }
    let secs = blocks as f32 * BLOCK as f32 / SR;
    let per_block = count as f32 / blocks.max(1) as f32;
    let held = held as f32 / (blocks.max(1) * notes.len().max(1)) as f32;
    (per_block, births as f32 / secs.max(1e-3), held)
}

fn tracking() {
    println!("\n  TRACKING. The follower over whole signals, after half a second to settle.");
    println!("  Births a second count re-acquisitions: a held signal should have none.\n");
    println!("    signal                               partials   births/s   notes held");
    let n = (3.0 * SR) as usize;
    let floor = noise(n, 0x2545_f491, 0.005);
    let chord = [261.63f32, 329.63, 392.0, 493.88];
    let mut held_chord = floor.clone();
    for &f in &chord {
        held_chord = add(&held_chord, &sine(n, f, 0.2));
    }
    let mut harmonic = floor.clone();
    for h in 1..=20 {
        harmonic = add(&harmonic, &sine(n, 110.0 * h as f32, 0.3 / h as f32));
    }
    let glide = |semis_per_sec: f32| -> Vec<f32> {
        let mut phase = 0.0f32;
        (0..n)
            .map(|k| {
                let hz = 300.0 * 2f32.powf(semis_per_sec * k as f32 / SR / 12.0);
                phase = (phase + hz / SR).fract();
                floor[k] + 0.3 * (core::f32::consts::TAU * phase).sin()
            })
            .collect()
    };
    let rows: [(&str, Vec<f32>, &[f32]); 4] = [
        ("a held chord, four notes", held_chord.clone(), &chord),
        (
            "a harmonic tone, 110 Hz",
            harmonic,
            &[110.0, 220.0, 330.0, 440.0],
        ),
        ("a glide, one semitone a second", glide(1.0), &[]),
        ("a glide, eight semitones a second", glide(8.0), &[]),
    ];
    for (name, signal, notes) in rows {
        let (per, births, held) = follow(&signal, 0.5, notes);
        let held = if notes.is_empty() {
            "       -".to_string()
        } else {
            format!("{:7.0} %", 100.0 * held)
        };
        println!("    {name:<36} {per:8.1}   {births:8.1}   {held}");
    }

    // The same chord into the network for a second, then the tail alone.
    let mut rev = Fdn::new(SR);
    DensitySpine::new(0.8).apply_to(&mut rev);
    rev.set_t60(3.0);
    rev.set_damping_hz(9_000.0);
    rev.prepare(SR, BLOCK);
    let total = (3.0 * SR) as usize;
    let source = (1.0 * SR) as usize;
    let mut out = Vec::with_capacity(total);
    let (mut ol, mut or) = (vec![0.0; BLOCK], vec![0.0; BLOCK]);
    let mut t = 0;
    while t < total {
        let len = BLOCK.min(total - t);
        let input: Vec<f32> = (t..t + len)
            .map(|i| if i < source { held_chord[i] } else { 0.0 })
            .collect();
        rev.process(&input, &input, &mut ol[..len], &mut or[..len]);
        out.extend(ol[..len].iter().zip(&or[..len]).map(|(l, r)| 0.5 * (l + r)));
        t += len;
    }
    let tail = &out[source..];
    let (per, births, held) = follow(tail, 0.1, &chord);
    println!(
        "    {:<36} {per:8.1}   {births:8.1}   {:7.0} %",
        "that chord's reverb tail, 2 s",
        100.0 * held
    );
}
