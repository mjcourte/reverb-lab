//! Lengthening the tail's own resonances: how much longer a lengthened band rings, against
//! the bands beside it, and against a boost on the output that only makes it louder.
//!
//! A harmonic note into the network, then silence, and each band's decay read from the
//! moment the note stops. The arms differ only in what the bells follow:
//!
//! * **plain**: no bells, the network as it ships.
//! * **tail**: the partials the detector reads off the network's own output, each a bell a
//!   third of an ERB wide at its own frequency. A partial is whatever the tail holds, so
//!   this lengthens what already rings, which is `mjcourte/reverb-lab#151`'s brief.
//! * **grid**: the same partials snapped to a fixed grid one ERB apart, each a bell one ERB
//!   wide, which is the shape `#151` was filed with.
//! * **input**: the partials of what goes in rather than what comes out, so the bells let
//!   go a hold time after the note does.
//! * **output**: no bells in the loop, and a 6 dB bell on the output at each tail partial
//!   instead: the suppressor with its sign flipped, which `#151` expects to lose.
//!
//! Decay is per band, never broadband (ADR-0023), by two methods (ADR-0012): a fit to the
//! backward-integrated energy, and a straight line through the band's level in 20 ms
//! windows. Each figure is a mean over three network sizes, with the spread beside it,
//! because one size is one draw of every delay length.

use dsp_core::{
    erb_hz, Analysis, Biquad, Fdn, Partials, Resonance, ResonanceDetector, Sensitivity,
    StereoProcessor, MAX_PARTIALS,
};
use dsp_measure::{BLOCK, SAMPLE_RATE as SR};

const F0: f32 = 220.0;
const HARMONICS: usize = 8;
const NOTE_SECS: f32 = 1.0;
const TAIL_SECS: f32 = 8.0;
const T60: f32 = 2.0;
const FACTOR: f32 = 3.0;
const OUTPUT_BOOST_DB: f32 = 6.0;
const SIZES: [f32; 3] = [0.9, 1.0, 1.1];

#[derive(Clone, Copy, PartialEq)]
enum Arm {
    Plain,
    Tail,
    Grid,
    Input,
    Output,
}

const ARMS: [(Arm, &str); 5] = [
    (Arm::Plain, "plain"),
    (Arm::Tail, "tail"),
    (Arm::Grid, "grid"),
    (Arm::Input, "input"),
    (Arm::Output, "output"),
];

fn network(size: f32) -> Fdn {
    let mut fdn = Fdn::new(SR);
    fdn.set_lines(16);
    fdn.set_size(size);
    fdn.set_t60(T60);
    fdn.set_diffusion(0.6);
    // The size moves the delay lengths only once the network recomputes them, which a
    // prepare does.
    fdn.prepare(SR, BLOCK);
    fdn
}

/// A grid one ERB apart from 40 Hz, as the suppressor's is.
fn grid() -> Vec<f32> {
    let mut v = vec![40.0f32];
    while *v.last().unwrap() < 16_000.0 {
        let f = *v.last().unwrap();
        v.push(f + erb_hz(f));
    }
    v
}

/// Bells on the output, one a partial, each a unity-peak bandpass summed in at a fixed
/// boost. Keyed by the partial's id so a bell keeps its state while its partial lasts.
struct OutputBells {
    slots: Vec<(u32, Biquad, bool)>,
    gain: f32,
}

impl OutputBells {
    fn new() -> Self {
        Self {
            slots: Vec::new(),
            gain: 10f32.powf(OUTPUT_BOOST_DB / 20.0) - 1.0,
        }
    }

    fn set(&mut self, partials: &[(u32, f32)]) {
        self.slots.retain(|s| partials.iter().any(|p| p.0 == s.0));
        for &(id, hz) in partials {
            let q = hz / (erb_hz(hz) / 3.0);
            match self.slots.iter_mut().find(|s| s.0 == id) {
                Some(s) => s.1.set_bandpass(hz, q, SR),
                None => self.slots.push((id, Biquad::bandpass(hz, q, SR), true)),
            }
        }
    }

    fn process(&mut self, x: f32) -> f32 {
        let mut y = x;
        for s in &mut self.slots {
            y += self.gain * s.1.process(y);
        }
        y
    }
}

/// What the bells were told, block by block: the network's resonances and the output's.
type Trajectory = Vec<(Vec<Resonance>, Vec<(u32, f32)>)>;

/// `source`, then silence, through the network with `arm`'s bells. The mono output, the
/// mean count of bells live over the tail, and what the bells were told.
///
/// With `replay`, the bells are told what they were told then instead of what the detector
/// hears now. Given its bells, the network is linear, so this is the same filter run over a
/// different signal.
fn render(
    arm: Arm,
    size: f32,
    source: &[f32],
    replay: Option<&Trajectory>,
) -> (Vec<f32>, f32, Trajectory) {
    let mut told = Trajectory::new();
    let mut fdn = network(size);
    let mut detector = ResonanceDetector::new(Analysis::default(), Sensitivity::default(), SR);
    let mut partials = Partials::new(SR);
    let mut output = OutputBells::new();
    let grid = grid();
    let total = source.len() + (TAIL_SECS * SR) as usize;
    let mut out = Vec::with_capacity(total);
    let (mut l, mut r) = ([0.0f32; BLOCK], [0.0f32; BLOCK]);
    let (mut live, mut blocks) = (0usize, 0usize);
    for start in (0..total).step_by(BLOCK) {
        let n = BLOCK.min(total - start);
        let x: [f32; BLOCK] =
            std::array::from_fn(|k| source.get(start + k).copied().unwrap_or(0.0));
        fdn.process(&x[..n], &x[..n], &mut l[..n], &mut r[..n]);
        let y: [f32; BLOCK] = std::array::from_fn(|k| 0.5 * (l[k] + r[k]));

        let heard = if arm == Arm::Input { &x[..n] } else { &y[..n] };
        detector.process_mono(heard);
        partials.update(&detector, n);
        let mut found: Vec<(u32, f32, f32)> = partials
            .partials()
            .iter()
            .map(|p| (p.id, p.hz, p.level_db))
            .collect();
        found.sort_by(|a, b| b.2.total_cmp(&a.2));
        found.truncate(MAX_PARTIALS);

        let mut wanted: Vec<Resonance> = match arm {
            Arm::Tail | Arm::Input => found
                .iter()
                .map(|&(id, hz, _)| Resonance {
                    id,
                    hz,
                    bandwidth_hz: erb_hz(hz) / 3.0,
                    factor: FACTOR,
                })
                .collect(),
            Arm::Grid => {
                let mut v: Vec<Resonance> = Vec::new();
                for &(_, hz, _) in &found {
                    let k = (0..grid.len())
                        .min_by(|&a, &b| (grid[a] - hz).abs().total_cmp(&(grid[b] - hz).abs()))
                        .unwrap();
                    if v.iter().all(|r| r.id != k as u32) {
                        v.push(Resonance {
                            id: k as u32,
                            hz: grid[k],
                            bandwidth_hz: erb_hz(grid[k]),
                            factor: FACTOR,
                        });
                    }
                }
                v
            }
            Arm::Plain | Arm::Output => Vec::new(),
        };
        let mut ids: Vec<(u32, f32)> = if arm == Arm::Output {
            found.iter().map(|&(id, hz, _)| (id, hz)).collect()
        } else {
            Vec::new()
        };
        if let Some(then) = replay {
            (wanted, ids) = then[told.len()].clone();
        }
        fdn.set_resonances(wanted.iter().copied());
        output.set(&ids);
        told.push((wanted, ids));
        for &v in &y[..n] {
            out.push(if arm == Arm::Output {
                output.process(v)
            } else {
                v
            });
        }
        if start >= source.len() {
            live += fdn.resonances_live().max(if arm == Arm::Output {
                output.slots.len()
            } else {
                0
            });
            blocks += 1;
        }
    }
    (out, live as f32 / blocks.max(1) as f32, told)
}

/// The band around `hz` in `signal`, through two cascaded Q 30 bandpasses run from the
/// start, so the filters have settled by the time the note stops.
fn band(signal: &[f32], hz: f32) -> Vec<f32> {
    let (mut a, mut b) = (
        Biquad::bandpass(hz, 30.0, SR),
        Biquad::bandpass(hz, 30.0, SR),
    );
    signal.iter().map(|&x| b.process(a.process(x))).collect()
}

/// Decay time from the backward-integrated energy, fitted from 5 to 25 dB down.
fn t60_edc(tail: &[f32]) -> Option<f32> {
    let mut edc = vec![0.0f64; tail.len()];
    let mut acc = 0.0;
    for k in (0..tail.len()).rev() {
        acc += f64::from(tail[k]).powi(2);
        edc[k] = acc;
    }
    let db = |k: usize| 10.0 * (edc[k] / edc[0]).log10();
    let from = (0..edc.len()).find(|&k| db(k) < -5.0)?;
    let to = (from..edc.len()).find(|&k| db(k) < -25.0)?;
    Some(3.0 * (to - from) as f32 / SR)
}

/// Decay time from a straight line through the band's level in 100 ms windows, over every
/// window between the first to fall 5 dB under the first window and the first to fall 25.
///
/// Every window in that span and not only the ones still above the lower bound, so a
/// notch where two modes beat does not end the fit early.
fn t60_slope(tail: &[f32]) -> Option<f32> {
    const WINDOW: f32 = 0.1;
    let w = (WINDOW * SR) as usize;
    let levels: Vec<f32> = tail
        .chunks_exact(w)
        .map(|c| {
            10.0 * (c.iter().map(|x| x * x).sum::<f32>() / w as f32)
                .max(1e-30)
                .log10()
        })
        .collect();
    let first = *levels.first()?;
    let from = levels.iter().position(|&v| v < first - 5.0)?;
    let to = levels.iter().position(|&v| v < first - 25.0)?;
    if to < from + 3 {
        return None;
    }
    let pts: Vec<(f32, f32)> = (from..=to)
        .map(|i| (i as f32 * WINDOW, levels[i]))
        .collect();
    let n = pts.len() as f32;
    let (mx, my) = (
        pts.iter().map(|p| p.0).sum::<f32>() / n,
        pts.iter().map(|p| p.1).sum::<f32>() / n,
    );
    let sxy: f32 = pts.iter().map(|p| (p.0 - mx) * (p.1 - my)).sum();
    let sxx: f32 = pts.iter().map(|p| (p.0 - mx).powi(2)).sum();
    let slope = sxy / sxx;
    (slope < 0.0).then(|| -60.0 / slope)
}

/// The band's level over the last 300 ms of the note, in dB.
fn held_db(band: &[f32], note_end: usize) -> f32 {
    let from = note_end - (0.3 * SR) as usize;
    let p = band[from..note_end].iter().map(|x| x * x).sum::<f32>() / (note_end - from) as f32;
    10.0 * p.max(1e-30).log10()
}

fn mean_spread(v: &[f32]) -> (f32, f32) {
    let m = v.iter().sum::<f32>() / v.len() as f32;
    let lo = v.iter().copied().fold(f32::INFINITY, f32::min);
    let hi = v.iter().copied().fold(f32::NEG_INFINITY, f32::max);
    (m, hi - lo)
}

fn note() -> Vec<f32> {
    let n = (NOTE_SECS * SR) as usize;
    (0..n)
        .map(|k| {
            let t = k as f32 / SR;
            (1..=HARMONICS)
                .map(|h| 0.3 / h as f32 * (core::f32::consts::TAU * F0 * h as f32 * t).sin())
                .sum()
        })
        .collect()
}

fn noise() -> Vec<f32> {
    let mut seed = 0x2545_f491u32;
    (0..(NOTE_SECS * SR) as usize)
        .map(|_| {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            0.2 * ((seed >> 8) as f32 / (1u32 << 24) as f32 - 0.5)
        })
        .collect()
}

/// Every arm at every size: the output and the bells live over the tail, for `source`,
/// with the bells either listening or replaying what `then` told them.
type Runs = Vec<Vec<(Vec<f32>, f32, Trajectory)>>;

fn renders(source: &[f32], then: Option<&Runs>) -> Runs {
    ARMS.iter()
        .enumerate()
        .map(|(a, &(arm, _))| {
            SIZES
                .iter()
                .enumerate()
                .map(|(s, &size)| render(arm, size, source, then.map(|t| &t[a][s].2)))
                .collect()
        })
        .collect()
}

/// One row per band: the plain decay, and each other arm's as a ratio of it.
fn decay_table(runs: &Runs, bands: &[(String, f32)], note_end: usize) {
    print!("  {:>10} {:>8}", "band", "plain s");
    for (_, name) in &ARMS[1..] {
        print!(" {:>16}", format!("{name} x"));
    }
    println!();
    for (label, hz) in bands {
        let per_arm: Vec<(Vec<f32>, Vec<f32>)> = runs
            .iter()
            .map(|arm| {
                let (mut edc, mut slope) = (Vec::new(), Vec::new());
                for (out, _, _) in arm {
                    let b = band(out, *hz);
                    edc.push(t60_edc(&b[note_end..]).unwrap_or(f32::NAN));
                    slope.push(t60_slope(&b[note_end..]).unwrap_or(f32::NAN));
                }
                (edc, slope)
            })
            .collect();
        print!("  {label:>10} {:>8.2}", mean_spread(&per_arm[0].0).0);
        for arm in &per_arm[1..] {
            let ratio = |of: &[f32], to: &[f32]| -> Vec<f32> {
                of.iter().zip(to).map(|(a, p)| a / p).collect()
            };
            let (m, s) = mean_spread(&ratio(&arm.0, &per_arm[0].0));
            let (m2, _) = mean_spread(&ratio(&arm.1, &per_arm[0].1));
            print!(" {:>16}", format!("{m:.2}±{:.2} / {m2:.2}", s / 2.0));
        }
        println!();
    }
}

fn main() {
    println!(
        "  A {F0} Hz note of {HARMONICS} harmonics for {NOTE_SECS} s into 16 lines at {T60} s, \
         diffusion 0.6; bells at {FACTOR}x."
    );
    println!("  Each cell: decay against plain, mean ± half the spread over sizes {SIZES:?} by");
    println!("  the energy fit, then / the mean of the same by the level slope.");
    println!();

    let source = note();
    let note_end = source.len();
    let runs = renders(&source, None);

    println!("Decay at each harmonic, which the bells should lengthen");
    let on: Vec<(String, f32)> = (1..=HARMONICS)
        .map(|h| (format!("h{h} {:.0}", F0 * h as f32), F0 * h as f32))
        .collect();
    decay_table(&runs, &on, note_end);
    println!();

    println!("The same bells replayed over a noise burst, so every band has a decay of its own");
    println!("  At the harmonics, where they were told to act:");
    let replayed = renders(&noise(), Some(&runs));
    decay_table(&replayed, &on, note_end);
    println!("  Between them, which nothing should move:");
    let off: Vec<(String, f32)> = (1..HARMONICS)
        .map(|h| {
            let hz = F0 * (h as f32 + 0.5);
            (format!("{hz:.0}"), hz)
        })
        .collect();
    decay_table(&replayed, &off, note_end);
    println!();

    println!("Level of each harmonic over the last 300 ms of the note, against plain, dB");
    print!("  {:>10}", "band");
    for (_, name) in &ARMS[1..] {
        print!(" {:>12}", name);
    }
    println!();
    for h in 1..=HARMONICS {
        let hz = F0 * h as f32;
        print!("  {:>10}", format!("h{h} {hz:.0}"));
        let plain: Vec<f32> = runs[0]
            .iter()
            .map(|(o, _, _)| held_db(&band(o, hz), note_end))
            .collect();
        for arm in &runs[1..] {
            let d: Vec<f32> = arm
                .iter()
                .zip(&plain)
                .map(|((o, _, _), p)| held_db(&band(o, hz), note_end) - p)
                .collect();
            let (m, s) = mean_spread(&d);
            print!(" {:>12}", format!("{m:+.1}±{:.1}", s / 2.0));
        }
        println!();
    }
    println!();

    println!("What the tail arm was lengthening when the note stopped, at size 1.0");
    let stop = note_end / BLOCK;
    let (told, _) = &runs[1][1].2[stop];
    let mut hz: Vec<f32> = told.iter().map(|r| r.hz).collect();
    hz.sort_by(f32::total_cmp);
    let named: Vec<String> = hz
        .iter()
        .map(|f| format!("{f:.0} ({:.2} f0)", f / F0))
        .collect();
    println!("  {}", named.join(", "));
    println!();

    println!("Share of the tail's first two seconds each harmonic held a bell, tail arm, and how");
    println!("many different ids held it: a new id is a bell starting again from unity");
    let span = stop..(stop + (2.0 * SR) as usize / BLOCK);
    for h in 1..=HARMONICS {
        let hz = F0 * h as f32;
        let (mut held, mut ids) = (Vec::new(), Vec::new());
        for (_, _, told) in &runs[1] {
            let mut seen: Vec<u32> = Vec::new();
            let mut count = 0;
            for (wanted, _) in &told[span.clone()] {
                if let Some(r) = wanted
                    .iter()
                    .find(|r| (r.hz - hz).abs() < r.bandwidth_hz / 2.0)
                {
                    count += 1;
                    if !seen.contains(&r.id) {
                        seen.push(r.id);
                    }
                }
            }
            held.push(count as f32 / span.len() as f32);
            ids.push(seen.len() as f32);
        }
        println!(
            "  {:>10} {:>4.0} % {:>5.1} ids",
            format!("h{h} {hz:.0}"),
            100.0 * mean_spread(&held).0,
            mean_spread(&ids).0
        );
    }
    println!();

    println!("Bells live over the tail, on average");
    for ((_, name), arm) in ARMS.iter().zip(&runs).skip(1) {
        let live: Vec<f32> = arm.iter().map(|(_, l, _)| *l).collect();
        println!("  {name:>8} {:.1}", mean_spread(&live).0);
    }
    println!();

    println!(
        "White noise for {NOTE_SECS} s instead, the bells listening: what they find in a tail \
         with no note in it"
    );
    let noisy = renders(&noise(), None);
    for ((_, name), arm) in ARMS.iter().zip(&noisy).skip(1) {
        let live: Vec<f32> = arm.iter().map(|(_, l, _)| *l).collect();
        println!(
            "  {name:>8} {:.1} bells live on average",
            mean_spread(&live).0
        );
    }
    println!("  Decay at every twelfth of an octave from 200 Hz to 4 kHz, worst band:");
    let fine: Vec<(String, f32)> = (0..=52)
        .map(|k| {
            let hz = 200.0 * 2f32.powf(k as f32 / 12.0);
            (format!("{hz:.0}"), hz)
        })
        .collect();
    worst_table(&noisy, &fine, note_end);
}

/// For each arm, the band whose decay moved most against plain, by the energy fit.
fn worst_table(runs: &Runs, bands: &[(String, f32)], note_end: usize) {
    for (a, (_, name)) in ARMS.iter().enumerate().skip(1) {
        let mut worst = (1.0f32, String::new());
        let mut sum = 0.0;
        for (label, hz) in bands {
            let ratios: Vec<f32> = runs[a]
                .iter()
                .zip(&runs[0])
                .map(|((o, _, _), (p, _, _))| {
                    let t = |x: &[f32]| t60_edc(&band(x, *hz)[note_end..]).unwrap_or(f32::NAN);
                    t(o) / t(p)
                })
                .collect();
            let m = mean_spread(&ratios).0;
            sum += m;
            if (m - 1.0).abs() > (worst.0 - 1.0).abs() {
                worst = (m, label.clone());
            }
        }
        println!(
            "  {name:>8} mean {:.3}x, worst {:.2}x at {} Hz",
            sum / bands.len() as f32,
            worst.0,
            worst.1
        );
    }
}
