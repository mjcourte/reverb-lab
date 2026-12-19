//! What the resonance detector finds, what it invents, and what the dials cost.
//!
//! Three questions, each with an answer known in advance, because a detector can only be
//! trusted about a resonance nobody put there if it is right about one somebody did.
//!
//! * **Calibration.** A resonance of a stated gain and Q, in noise, at frequencies across
//!   the span. Is it found where it was put, and what does its prominence read?
//! * **Sensitivity.** The same resonance with its gain swept, reporting the gain at which
//!   it is first flagged. That figure is the detector's floor.
//! * **Specificity.** Signals holding no resonance at all, reporting what gets flagged
//!   anyway: flat noise, a spectral tilt, a transient train, a held chord and a slow sine
//!   sweep. The sweep is the hard case and is reported on its own, because a held tone
//!   genuinely is a narrow peak above its neighbours and only its movement says otherwise.
//!
//! Every figure is a mean over eight placements with its scatter beside it. One placement
//! is one draw: whether a resonance lands on a bin centre or between two of them is luck,
//! and a single reading moves by about 2 dB for no change in setting (ADR-0012). A
//! difference smaller than the scatter printed beside it is not an effect.
//!
//! With `--wav FILE` it reads a recording instead and writes pictures rather than a table,
//! which is the only way to judge a detector on real material. `--bank` draws the bank
//! itself. Both land in `out/`.

use dsp_core::{Analysis, Biquad, ResonanceDetector, Sensitivity};
use dsp_measure::plot::{plot_height, plot_top, Axes, Plot};
use dsp_measure::{read_wav, Rng, BLOCK, SAMPLE_RATE as SR};

/// Placements of one resonance across an octave, so each falls differently against the
/// bin centres.
const PLACEMENTS: usize = 8;
/// How long a test signal runs. Long enough for the slowest bin and the longest hold.
const SECS: f32 = 2.0;

/// Flat noise, the same every run.
fn noise(secs: f32, seed: u64, sample_rate: f32) -> Vec<f32> {
    let mut rng = Rng(seed);
    (0..(secs * sample_rate) as usize)
        .map(|_| 0.1 * rng.next_f32())
        .collect()
}

/// `signal` with a second-order peak of `gain_db` at `hz`, Q `q`.
///
/// A resonant bandpass summed back in, which is what a peaking equaliser is and what a
/// room mode does to a room: the band is still noise, it is merely louder and longer.
fn with_resonance(signal: &[f32], hz: f32, q: f32, gain_db: f32, sample_rate: f32) -> Vec<f32> {
    let mut bp = Biquad::bandpass(hz, q, sample_rate);
    let gain = 10f32.powf(gain_db / 20.0) - 1.0;
    signal.iter().map(|&x| x + gain * bp.process(x)).collect()
}

fn detector(analysis: Analysis, dials: Sensitivity, sample_rate: f32) -> ResonanceDetector {
    ResonanceDetector::new(analysis, dials, sample_rate)
}

/// Run a signal through a detector and hand back the settled detector.
fn settle(signal: &[f32], analysis: Analysis, dials: Sensitivity) -> ResonanceDetector {
    let mut d = detector(analysis, dials, SR);
    for block in signal.chunks(BLOCK) {
        d.process_mono(block);
    }
    d
}

/// The largest prominence reported within 5 % of `hz`.
fn peak_near(d: &ResonanceDetector, hz: f32) -> f32 {
    d.centres()
        .iter()
        .zip(d.prominence_db())
        .filter(|(&c, _)| (c / hz).ln().abs() < 0.05)
        .map(|(_, &db)| db)
        .fold(0.0f32, f32::max)
}

/// A round step that puts about `want` marks on an axis spanning `range`.
///
/// 1, 2 or 5 times a power of ten, which is what a reader can do arithmetic in. Without
/// it a five-minute recording gets a mark every five seconds and the axis is a smear.
fn nice_step(range: f32, want: f32) -> f32 {
    let raw = (range / want.max(1.0)).max(1e-6);
    let decade = 10f32.powf(raw.log10().floor());
    let mantissa = raw / decade;
    decade
        * if mantissa <= 1.5 {
            1.0
        } else if mantissa <= 3.5 {
            2.0
        } else if mantissa <= 7.5 {
            5.0
        } else {
            10.0
        }
}

/// Mean and half-spread of a set of readings.
fn spread(v: &[f32]) -> (f32, f32) {
    let mean = v.iter().sum::<f32>() / v.len().max(1) as f32;
    let lo = v.iter().copied().fold(f32::MAX, f32::min);
    let hi = v.iter().copied().fold(f32::MIN, f32::max);
    (mean, (hi - lo) * 0.5)
}

/// The placements of a resonance nominally at `hz`: an octave in eighths from there.
fn placements(hz: f32) -> impl Iterator<Item = f32> {
    (0..PLACEMENTS).map(move |k| hz * 2f32.powf(k as f32 / PLACEMENTS as f32))
}

/// Is a resonance found where it was put, and what does it read?
fn calibration() {
    println!("\n  CALIBRATION. An 18 dB, Q=40 resonance in noise, eight placements an octave.");
    println!("  Prominence under-reads the peak gain, by what the bin's bandwidth averages in.\n");
    println!("    band          found       error      prominence");
    for &hz in &[
        63.0f32, 125.0, 250.0, 500.0, 1_000.0, 2_000.0, 4_000.0, 8_000.0,
    ] {
        let (mut errors, mut proms, mut missed) = (Vec::new(), Vec::new(), 0);
        for at in placements(hz) {
            if at > SR * 0.4 {
                continue;
            }
            let signal = with_resonance(&noise(SECS, 0x1234_5678, SR), at, 40.0, 18.0, SR);
            let d = settle(&signal, Analysis::default(), Sensitivity::default());
            // The prominence is read at the placement whether or not the threshold was
            // passed, so a missed flag still reports a figure rather than a gap.
            proms.push(peak_near(&d, at));
            match d.strongest() {
                // In cents, which is the unit an error in a centre frequency is heard in:
                // a hertz at 60 Hz and a hertz at 6 kHz are not the same mistake.
                Some((found, _)) => errors.push(1_200.0 * (found / at).log2()),
                None => missed += 1,
            }
        }
        if errors.is_empty() {
            let (prom, prom_spread) = spread(&proms);
            println!(
                "    {hz:>6.0} Hz    never flagged                {prom:5.1} +-{prom_spread:3.1} dB"
            );
            continue;
        }
        let (err, err_spread) = spread(&errors);
        let (prom, prom_spread) = spread(&proms);
        let miss = if missed > 0 {
            format!("   ({missed} of {PLACEMENTS} missed)")
        } else {
            String::new()
        };
        println!(
            "    {hz:>6.0} Hz  {err:+7.0} +-{err_spread:3.0} cents    {prom:5.1} +-{prom_spread:3.1} dB{miss}"
        );
    }
}

/// The depth at which a resonance is first flagged, per setting.
fn sensitivity() {
    println!("\n  SENSITIVITY. The shallowest Q=40 resonance at 1 kHz that gets flagged,");
    println!("  as the three dials move. Lower is more sensitive.\n");
    println!("    sharpness   span, erb   threshold   first flagged at");
    for &sharpness in &[2.0f32, 3.0, 6.0] {
        for &span_erb in &[1.0f32, 2.5, 5.0] {
            for &threshold_db in &[4.0f32, 6.0, 9.0] {
                let analysis = Analysis {
                    sharpness,
                    ..Analysis::default()
                };
                let dials = Sensitivity {
                    span_erb,
                    threshold_db,
                    ..Sensitivity::default()
                };
                let mut floors = Vec::new();
                for at in placements(1_000.0) {
                    let mut floor = f32::NAN;
                    for gain_db in [3.0f32, 6.0, 9.0, 12.0, 15.0, 18.0, 24.0] {
                        let signal =
                            with_resonance(&noise(SECS, 0x1234_5678, SR), at, 40.0, gain_db, SR);
                        if settle(&signal, analysis, dials).strongest().is_some() {
                            floor = gain_db;
                            break;
                        }
                    }
                    floors.push(floor);
                }
                let found: Vec<f32> = floors.iter().copied().filter(|v| v.is_finite()).collect();
                let report = if found.is_empty() {
                    "  past 24 dB".to_string()
                } else {
                    let (mean, half) = spread(&found);
                    format!(
                        "{mean:5.1} +-{half:3.1} dB{}",
                        if found.len() < PLACEMENTS {
                            format!("  ({} of {PLACEMENTS} never)", PLACEMENTS - found.len())
                        } else {
                            String::new()
                        }
                    )
                };
                println!(
                    "    {sharpness:>6.0}      {span_erb:>7.1}     {threshold_db:>6.0} dB   {report}"
                );
            }
        }
    }
}

/// A signal with no resonance in it, and what the detector says about it anyway.
fn decoys(sample_rate: f32) -> Vec<(&'static str, Vec<f32>)> {
    let flat = noise(SECS, 0x1234_5678, sample_rate);
    let mut out = vec![("flat noise", flat.clone())];

    // A steep tilt: dark material, or a reverb's own damping.
    let mut lp = Biquad::lowpass(700.0, 0.707, sample_rate);
    out.push((
        "a tilt from 700 Hz",
        flat.iter().map(|&x| lp.process(x)).collect(),
    ));

    // A transient train: every hit a narrow peak that is gone a moment later.
    let mut hits = flat.clone();
    for (k, x) in hits.iter_mut().enumerate() {
        if k % (sample_rate as usize / 8) >= sample_rate as usize / 200 {
            *x = 0.0;
        }
    }
    out.push(("transients, 8 a second", hits));

    // A held chord: four partials standing still. The honest hard case, and a detector
    // acting here would dull every sustained note played through it.
    let chord: Vec<f32> = (0..(SECS * sample_rate) as usize)
        .map(|k| {
            let t = k as f32 / sample_rate;
            [220.0f32, 277.2, 329.6, 440.0]
                .iter()
                .map(|&f| 0.1 * (std::f32::consts::TAU * f * t).sin())
                .sum()
        })
        .collect();
    out.push(("a held chord", chord));

    // A slow sweep: a narrow peak that moves. Only persistence tells this from a mode.
    let sweep: Vec<f32> = (0..(SECS * sample_rate) as usize)
        .scan(0.0f32, |phase, k| {
            let t = k as f32 / sample_rate;
            let f = 200.0 * (4_000.0f32 / 200.0).powf(t / SECS);
            *phase += std::f32::consts::TAU * f / sample_rate;
            Some(0.3 * phase.sin())
        })
        .collect();
    out.push(("a sweep, 200 Hz to 4 kHz", sweep));
    out
}

/// What gets flagged in material holding no resonance.
fn specificity() {
    println!("\n  SPECIFICITY. Signals with no resonance in them, and what is flagged anyway.");
    println!("  Flagged bins are counted per block and averaged, so 0.00 is a clean pass.\n");
    println!("                                 flagged bins a block, by persistence");
    println!("    signal                        0.05 s      0.15 s      0.50 s");
    for (name, signal) in decoys(SR) {
        print!("    {name:<26}");

        for persistence_secs in [0.05f32, 0.15, 0.5] {
            let dials = Sensitivity {
                persistence_secs,
                ..Sensitivity::default()
            };
            let mut d = detector(Analysis::default(), dials, SR);
            let (mut flags, mut blocks) = (0usize, 0usize);
            for block in signal.chunks(BLOCK) {
                d.process_mono(block);
                flags += d.flagged().iter().filter(|&&f| f).count();
                blocks += 1;
            }
            print!("{:>12.2}", flags as f32 / blocks.max(1) as f32);
        }
        println!();
    }
    println!("\n  A held chord and a sweep are narrow peaks that are really there. What a");
    println!("  suppressor should do about either is a decision for its own half.");
}

/// Draw the bank: where the bins are, how wide, and how they overlap.
fn draw_bank(analysis: Analysis, out_dir: &str) -> std::io::Result<()> {
    let d = detector(analysis, Sensitivity::default(), SR);
    let span = analysis.span_hz;
    let axes = Axes::new(1_100.0, 420.0, span);

    // The responses themselves, so the overlap is visible rather than asserted.
    let mut p = Plot::new(axes, &format!(
        "the bank: {} bins, sharpness {}, order {} \u{2014} every fourth response, and the skirt they overlap on",
        d.len(), analysis.sharpness, analysis.order
    ));
    p.frame((-40.0, 3.0), "dB", &[0.0, -10.0, -20.0, -30.0, -40.0]);
    for (k, (&centre, &q)) in d.centres().iter().zip(d.q()).enumerate() {
        if !k.is_multiple_of(4) {
            continue;
        }
        // The cascade the bank actually built, read off its own coefficients.
        let share = dsp_core::primitives::bank::section_q_share(analysis.order);
        let section = Biquad::bandpass(centre, q * share, SR);
        let points: Vec<(f32, f32)> = (0..=240)
            .map(|i| {
                let hz = span.0 * (span.1 / span.0).powf(i as f32 / 240.0);
                let mag = section.magnitude_at(hz, SR).powi(analysis.order as i32);
                (hz, 20.0 * (mag + 1e-9).log10())
            })
            .collect();
        p.curve(&points, (-40.0, 3.0), "#56b4e9");
    }
    for &centre in d.centres() {
        p.tick(
            centre,
            plot_top() + plot_height(&axes) - 6.0,
            plot_top() + plot_height(&axes),
            "#e69f00",
            1.0,
        );
    }
    p.write(format!("{out_dir}/resonance-bank.svg"))?;

    // The law itself, which is the thing a reader came for.
    let axes = Axes::new(1_100.0, 360.0, span);
    let mut p = Plot::new(
        axes,
        "the Q law: effective Q per bin, and the bandwidth it comes to",
    );
    p.frame(
        (0.0, 80.0),
        "Q, and bandwidth in Hz / 10",
        &[0.0, 20.0, 40.0, 60.0, 80.0],
    );
    let q: Vec<(f32, f32)> = d
        .centres()
        .iter()
        .zip(d.q())
        .map(|(&f, &q)| (f, q))
        .collect();
    p.curve(&q, (0.0, 80.0), "#56b4e9");
    let bw: Vec<(f32, f32)> = d
        .centres()
        .iter()
        .zip(d.q())
        .map(|(&f, &q)| (f, f / q / 10.0))
        .collect();
    p.curve(&bw, (0.0, 80.0), "#e69f00");
    p.label(
        (80.0, 60.0),
        "blue: effective Q, rising through the bottom octaves and flattening",
        "#56b4e9",
    );
    p.label(
        (80.0, 76.0),
        "orange: bandwidth in hertz / 10, which is one auditory bandwidth over the sharpness",
        "#e69f00",
    );
    p.write(format!("{out_dir}/resonance-law.svg"))?;
    Ok(())
}

/// Run the detector over a recording and draw what it found over time.
#[allow(clippy::too_many_arguments)]
fn draw_wav(
    path: &str,
    analysis: Analysis,
    dials: Sensitivity,
    out_dir: &str,
    window: (f32, f32),
    floor_db: Option<f32>,
    top_db: Option<f32>,
    view_hz: (f32, f32),
    csv: Option<&str>,
) -> std::io::Result<()> {
    let mut ir = read_wav(path).map_err(std::io::Error::other)?;
    let rate = ir.sample_rate;
    // A passage rather than the whole file. Five minutes in one picture is half a second
    // a row, which smears anything played in time.
    let from = ((window.0 * rate) as usize).min(ir.len());
    let to = if window.1 > 0.0 {
        (from + (window.1 * rate) as usize).min(ir.len())
    } else {
        ir.len()
    };
    ir.left = ir.left[from..to].to_vec();
    ir.right = ir.right[from..to].to_vec();
    let mut d = detector(analysis, dials, rate);
    println!(
        "\n  {path}: {:.2} s from {:.1} s, at {:.0} Hz, through {} bins from {:.0} to {:.0} Hz.",
        ir.duration_secs(),
        window.0,
        rate,
        d.len(),
        analysis.span_hz.0,
        analysis.span_hz.1
    );

    // One row a block, decimated to something a browser will open.
    let blocks = ir.len().div_ceil(BLOCK);
    let rows = blocks.min(600);
    let keep = blocks.div_ceil(rows.max(1));
    let (mut frames, mut held) = (Vec::new(), Vec::new());
    let mut worst: Vec<(f32, f32)> = Vec::new();
    for (i, (l, r)) in ir
        .left
        .chunks(BLOCK)
        .zip(ir.right.chunks(BLOCK))
        .enumerate()
    {
        d.process(l, r);
        if let Some(hit) = d.strongest() {
            worst.push(hit);
        }
        if i.is_multiple_of(keep) {
            frames.push(d.prominence_db().to_vec());
            held.push(d.flagged().to_vec());
        }
    }

    let axes = Axes::new(1_100.0, 520.0, view_hz);
    // Scale the ramp to the material rather than to a fixed span, so a recording whose
    // worst band is 8 dB is as readable as one whose worst is 30. Floored at the
    // threshold, below which the picture would be showing structure nothing acts on.
    // The ramp runs from just under the threshold, not from zero. On dense material
    // almost every bin carries a decibel or two of prominence, so a ramp starting at zero
    // spends its whole range on what nothing will ever act on and saturates on the rest.
    // Below the floor a cell stays black, which makes the picture about what is
    // actionable rather than about how busy the spectrum is.
    let floor = floor_db.unwrap_or((dials.threshold_db - 3.0).max(0.0));
    let top = top_db.unwrap_or_else(|| {
        let mut all: Vec<f32> = frames.iter().flatten().copied().collect();
        all.sort_by(f32::total_cmp);
        let p99 = all
            .get(all.len().saturating_sub(all.len() / 100 + 1))
            .copied()
            .unwrap_or(12.0);
        p99.max(floor + 9.0)
    });
    let mut p = Plot::new(
        axes,
        &format!(
            "{path} \u{2014} prominence over time, {floor:.0} to {top:.0} dB above the local spectrum"
        ),
    );
    p.frame((0.0, 1.0), "time, seconds \u{2192} down", &[]);
    let row_h = plot_height(&axes) / frames.len().max(1) as f32;
    // A mark every second, so a streak can be read against the recording.
    let secs = ir.duration_secs();
    let step = nice_step(secs, 12.0);
    let mut t = 0.0f32;
    while t <= secs {
        p.left_tick(
            plot_top() + plot_height(&axes) * (t / secs.max(1e-6)),
            &format!("{:.0}", window.0 + t),
        );
        t += step;
    }
    for (i, row) in frames.iter().enumerate() {
        let y = plot_top() + i as f32 * row_h;
        for (k, &db) in row.iter().enumerate() {
            if db < floor {
                continue;
            }
            let lo = d.centres()[k];
            let hi = d.centres().get(k + 1).copied().unwrap_or(lo * 1.02);
            p.cell(
                (lo, hi),
                y,
                row_h + 0.5,
                (db - floor) / (top - floor).max(1e-6),
            );
            // A flagged bin gets a mark of its own, the figure alone not saying where the
            // threshold fell.
            if held[i][k] {
                p.tick(lo, y, y + row_h.min(2.0), "#ffffff", 0.6);
            }
        }
    }
    p.label(
        (64.0, axes.height - 24.0),
        "brighter is more prominent; a white mark is a bin past the threshold",
        "#9a9aa6",
    );
    p.write(format!("{out_dir}/resonance-over-time.svg"))?;

    // The time-averaged picture, which is what a suppressor would be set from.
    let mut mean = vec![0.0f32; d.len()];
    for row in &frames {
        for (m, &db) in mean.iter_mut().zip(row) {
            *m += db / frames.len().max(1) as f32;
        }
    }
    let axes = Axes::new(1_100.0, 360.0, view_hz);
    let mut p = Plot::new(axes, &format!("{path} \u{2014} mean prominence per bin"));
    p.frame(
        (0.0, 24.0),
        "dB above the local spectrum",
        &[0.0, 6.0, 12.0, 18.0, 24.0],
    );
    let curve: Vec<(f32, f32)> = d
        .centres()
        .iter()
        .copied()
        .zip(mean.iter().copied())
        .collect();
    p.curve(&curve, (0.0, 24.0), "#56b4e9");
    let t = dials.threshold_db;
    p.curve(&[(view_hz.0, t), (view_hz.1, t)], (0.0, 24.0), "#d55e00");
    p.label(
        (80.0, 56.0),
        &format!("orange: the threshold, {t:.0} dB"),
        "#d55e00",
    );
    p.write(format!("{out_dir}/resonance-mean.svg"))?;

    // Every bin, for a comparison the tables cannot make: two recordings of the same
    // performance differ bin by bin, and a top-twelve list hides whether a bin absent
    // from one is really absent or merely thirteenth.
    if let Some(csv) = csv {
        let mut out = String::from("hz,q,mean_prominence_db,peak_prominence_db\n");
        let mut peak = vec![0.0f32; d.len()];
        for row in &frames {
            for (p, &db) in peak.iter_mut().zip(row) {
                *p = p.max(db);
            }
        }
        for (((&hz, &q), &m), &pk) in d.centres().iter().zip(d.q()).zip(&mean).zip(&peak) {
            use std::fmt::Write as _;
            let _ = writeln!(out, "{hz:.2},{q:.2},{m:.3},{pk:.3}");
        }
        std::fs::write(csv, out)?;
        println!("  Per-bin figures in {csv}");
    }

    // The worst offenders, which is the list a person acts on.
    let mut tally: Vec<(f32, f32, usize)> = Vec::new();
    for (hz, db) in worst {
        match tally.iter_mut().find(|t| (t.0 / hz).ln().abs() < 0.03) {
            Some(t) => {
                t.1 = t.1.max(db);
                t.2 += 1;
            }
            None => tally.push((hz, db, 1)),
        }
    }
    tally.sort_by_key(|t| std::cmp::Reverse(t.2));
    if tally.is_empty() {
        println!("  Nothing passed the threshold.");
    } else {
        println!("\n    frequency     peak prominence    blocks it led");
        for (hz, db, count) in tally.iter().take(12) {
            println!("    {hz:>8.0} Hz   {db:>12.1} dB   {count:>12}");
        }
    }
    println!("\n  Written to {out_dir}/resonance-over-time.svg and {out_dir}/resonance-mean.svg");
    Ok(())
}

struct Args {
    wav: Option<String>,
    bank: bool,
    analysis: Analysis,
    dials: Sensitivity,
    out_dir: String,
    /// Where the drawn passage starts and how long it runs, in seconds. A length of zero
    /// is the rest of the file.
    window: (f32, f32),
    floor_db: Option<f32>,
    top_db: Option<f32>,
    /// What the pictures span, which is the analysis span unless it is set. Separate
    /// because narrowing the analysis weakens the reference at the new edges and
    /// narrowing the view costs nothing.
    view_hz: Option<(f32, f32)>,
    csv: Option<String>,
}

fn parse_args() -> Result<Args, String> {
    let mut args = Args {
        wav: None,
        bank: false,
        analysis: Analysis::default(),
        dials: Sensitivity::default(),
        out_dir: "out".into(),
        window: (0.0, 0.0),
        floor_db: None,
        top_db: None,
        view_hz: None,
        csv: None,
    };
    let argv: Vec<String> = std::env::args().skip(1).collect();
    let mut i = 0;
    while i < argv.len() {
        let key = argv[i].as_str();
        if key == "--bank" {
            args.bank = true;
            i += 1;
            continue;
        }
        if key == "-h" || key == "--help" {
            println!(
                "usage: resonance [--wav FILE] [--bank] [--out DIR]\n\
                 \x20                [--low HZ] [--high HZ] [--sharpness X] [--order N]\n\
                 \x20                [--span-erb X] [--threshold DB] [--persistence SECS]\n\
                 \x20                [--focus-low HZ] [--focus-high HZ]\n\
                 \x20                [--start SECS] [--length SECS] [--floor DB] [--top DB]\n\
                 \x20                [--view-low HZ] [--view-high HZ] [--csv FILE]\n\n\
                 --start and --length draw one passage; --floor and --top set the\n\
                 colour range, which otherwise runs from just under the threshold.\n\
                 With no flags it runs the three tables. --wav draws a recording,\n\
                 --bank draws the filter bank itself. Pictures go to the out directory."
            );
            std::process::exit(0);
        }
        let val = argv
            .get(i + 1)
            .ok_or_else(|| format!("{key} needs a value"))?;
        let num = |s: &str| s.parse::<f32>().map_err(|e| format!("{key}: {e}"));
        match key {
            "--wav" => args.wav = Some(val.clone()),
            "--out" => args.out_dir = val.clone(),
            "--low" => args.analysis.span_hz.0 = num(val)?,
            "--high" => args.analysis.span_hz.1 = num(val)?,
            "--sharpness" => args.analysis.sharpness = num(val)?,
            "--order" => args.analysis.order = num(val)? as usize,
            "--window" => args.analysis.window_secs = num(val)?,
            "--span-erb" => args.dials.span_erb = num(val)?,
            "--threshold" => args.dials.threshold_db = num(val)?,
            "--persistence" => args.dials.persistence_secs = num(val)?,
            "--focus-low" => args.dials.focus_hz.0 = num(val)?,
            "--focus-high" => args.dials.focus_hz.1 = num(val)?,
            "--start" => args.window.0 = num(val)?,
            "--length" => args.window.1 = num(val)?,
            "--csv" => args.csv = Some(val.clone()),
            "--floor" => args.floor_db = Some(num(val)?),
            "--top" => args.top_db = Some(num(val)?),
            "--view-low" => {
                args.view_hz.get_or_insert(args.analysis.span_hz).0 = num(val)?;
            }
            "--view-high" => {
                args.view_hz.get_or_insert(args.analysis.span_hz).1 = num(val)?;
            }
            other => return Err(format!("unknown flag {other}")),
        }
        i += 2;
    }
    Ok(args)
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args = parse_args().map_err(|e| format!("{e}\ntry --help"))?;
    std::fs::create_dir_all(&args.out_dir)?;

    if args.bank {
        draw_bank(args.analysis, &args.out_dir)?;
        println!(
            "  Written to {}/resonance-bank.svg and {}/resonance-law.svg",
            args.out_dir, args.out_dir
        );
    }
    if let Some(path) = &args.wav {
        return draw_wav(
            path,
            args.analysis,
            args.dials,
            &args.out_dir,
            args.window,
            args.floor_db,
            args.top_db,
            args.view_hz.unwrap_or(args.analysis.span_hz),
            args.csv.as_deref(),
        )
        .map_err(Into::into);
    }
    if args.bank {
        return Ok(());
    }

    println!(
        "\n  Resonance detection. Defaults: sharpness {}, order {}, span {:.1} erb,",
        args.analysis.sharpness, args.analysis.order, args.dials.span_erb
    );
    println!(
        "  threshold {:.0} dB, persistence {:.2} s, over {:.0} to {:.0} Hz.",
        args.dials.threshold_db,
        args.dials.persistence_secs,
        args.analysis.span_hz.0,
        args.analysis.span_hz.1
    );
    calibration();
    sensitivity();
    specificity();
    draw_bank(args.analysis, &args.out_dir)?;
    println!(
        "\n  The bank is drawn in {}/resonance-bank.svg and {}/resonance-law.svg.",
        args.out_dir, args.out_dir
    );
    println!("  For a recording: --wav FILE\n");
    Ok(())
}
