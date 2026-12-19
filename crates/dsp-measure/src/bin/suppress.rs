//! What the resonance suppressor takes out, and what it costs the rest of the sound.
//!
//! The detector's own bin answers whether a band is ringing. This one answers the
//! question after it: having found the band, does pulling it down help, and at what
//! setting does it stop helping.
//!
//! Two questions, and the second is the one that matters.
//!
//! * **The sweep.** Amount from nothing to everything, reporting what came out of the
//!   band and, beside it, **the prominence still left in the band afterwards**, taken by
//!   running a second detector over the output. A suppressor whose cut deepens while the
//!   prominence stays where it was is moving level and not fixing anything. That second
//!   detector is held at [`yardstick`] and never at the dials under test, so a sweep of a
//!   detector dial cannot flatter itself.
//! * **What it costs elsewhere.** The same sweep's effect outside the band, because a
//!   figure for the band alone cannot tell a surgical cut from a blanket one.
//!
//! With `--wav FILE` it works on a recording, which is the only way to judge this on real
//! material, and `--out-wav FILE` renders the treated take so it can be heard. `--csv`
//! writes the per-bell cut. Pictures go to `out/`.

use dsp_core::{Analysis, Biquad, ResonanceDetector, Sensitivity, Suppressor};
use dsp_measure::plot::{plot_height, plot_top, Axes, Plot};
use dsp_measure::{read_wav, write_wav, Ir, Rng, BLOCK, SAMPLE_RATE as SR};

/// The Amount settings every table here walks.
const SWEEP: [f32; 6] = [0.0, 0.2, 0.4, 0.6, 0.8, 1.0];

/// How long a synthetic take runs. Long enough for the slowest bell and the longest hold.
const SECS: f32 = 4.0;

/// The dials the judging detector is held at, whatever the suppressor was driven with.
///
/// A fixed yardstick, and the bin is wrong without one. The figure that says whether a
/// setting helped is a detector's reading of the output, so letting that detector inherit
/// the dials under test makes the measurement move with the thing being measured: a
/// persistence sweep then reports a band getting flatter mostly because the judge stopped
/// looking for what it had stopped being told to find. Prominence does not depend on the
/// threshold, which only gates the verdict, so only the span and the hold need pinning.
fn yardstick() -> Sensitivity {
    Sensitivity {
        persistence_secs: 0.15,
        span_erb: 2.5,
        ..Sensitivity::default()
    }
}

/// Flat noise, the same every run.
fn noise(secs: f32, seed: u64, sample_rate: f32) -> Vec<f32> {
    let mut rng = Rng(seed);
    (0..(secs * sample_rate) as usize)
        .map(|_| 0.1 * rng.next_f32())
        .collect()
}

/// `signal` with a second-order peak of `gain_db` at `hz`, Q `q`.
fn with_resonance(signal: &[f32], hz: f32, q: f32, gain_db: f32, sample_rate: f32) -> Vec<f32> {
    let mut bp = Biquad::bandpass(hz, q, sample_rate);
    let gain = 10f32.powf(gain_db / 20.0) - 1.0;
    signal.iter().map(|&x| x + gain * bp.process(x)).collect()
}

/// What a run of the pair left behind.
struct Run {
    /// The treated signal.
    out: Vec<f32>,
    /// What each bell cut on average while it was live, in decibels.
    mean_cut: Vec<f32>,
    /// The deepest any bell reached, in decibels.
    peak_cut: f32,
    /// Bells live on an average block.
    live: f32,
    /// The bell centres, for a picture or a CSV.
    centres: Vec<f32>,
}

/// Drive the pair over a mono signal and hand back what happened.
///
/// The wiring, written once: analyse, drive from what was just analysed, then cut. The
/// detector sees the **input**, which is what a suppressor in a signal path sees; judging
/// the result means a second detector over the output, which is what `prominence_in`
/// below is for.
fn run(
    signal: &[f32],
    analysis: Analysis,
    dials: Sensitivity,
    amount: f32,
    speed: f32,
    band: (f32, f32),
    rate: f32,
) -> Run {
    let mut d = ResonanceDetector::new(analysis, dials, rate);
    let mut s = Suppressor::new(&d, rate);
    s.set_amount(amount);
    s.set_speed(speed);
    s.set_band(band);

    let mut out = Vec::with_capacity(signal.len());
    let mut total = vec![0.0f64; s.len()];
    let mut live_total = 0usize;
    let mut peak_cut = 0.0f32;
    let mut blocks = 0usize;
    for block in signal.chunks(BLOCK) {
        let mut work = block.to_vec();
        d.process_mono(block);
        s.drive(&d, block.len());
        s.process_mono(&mut work);
        out.extend_from_slice(&work);
        for (sum, &cut) in total.iter_mut().zip(s.cut_db()) {
            *sum += f64::from(cut);
            peak_cut = peak_cut.min(cut);
        }
        live_total += s.cut_db().iter().filter(|&&c| c < -0.01).count();
        blocks += 1;
    }
    let n = blocks.max(1) as f64;
    Run {
        out,
        mean_cut: total.iter().map(|&t| (t / n) as f32).collect(),
        peak_cut: -peak_cut,
        live: live_total as f32 / blocks.max(1) as f32,
        centres: s.centres().to_vec(),
    }
}

/// What a detector reads inside a band over a whole signal, as a mean and a worst case.
///
/// The figures that say whether the thing worked. A cut that deepens while these stay put
/// has moved the band's level and left its shape alone, which is an equaliser and not a
/// suppressor.
///
/// **Both, because the mean alone is too blunt for real material.** Most bins in a band
/// hold no resonance most of the time, so a deep cut on a few of them for part of a take
/// moves the mean by a tenth of a decibel while fixing the thing somebody complained
/// about. The high percentile is what that cut shows up in, and the mean beside it is
/// what says the rest of the band was left alone.
fn prominence_in(signal: &[f32], analysis: Analysis, band: (f32, f32), rate: f32) -> (f32, f32) {
    let mut d = ResonanceDetector::new(analysis, yardstick(), rate);
    let mut seen: Vec<f32> = Vec::new();
    let mut total = 0.0f64;
    for block in signal.chunks(BLOCK) {
        d.process_mono(block);
        for (&hz, &db) in d.centres().iter().zip(d.prominence_db()) {
            if hz >= band.0 && hz <= band.1 {
                total += f64::from(db);
                seen.push(db);
            }
        }
    }
    if seen.is_empty() {
        return (0.0, 0.0);
    }
    seen.sort_by(f32::total_cmp);
    let high = seen[(seen.len() as f32 * 0.99) as usize % seen.len()];
    ((total / seen.len() as f64) as f32, high)
}

/// The level of one band of a signal, in decibels, over its second half.
///
/// The first half is skipped because the detector has to hear a resonance before the
/// suppressor can act on it, so the start of any take is the untreated sound.
fn band_db(signal: &[f32], hz: f32, rate: f32) -> f32 {
    let mut bp = Biquad::bandpass(hz, 12.0, rate);
    let (mut sum, mut count) = (0.0f64, 0usize);
    for (k, &x) in signal.iter().enumerate() {
        let y = bp.process(x);
        if k >= signal.len() / 2 {
            sum += f64::from(y) * f64::from(y);
            count += 1;
        }
    }
    20.0 * ((sum / count.max(1) as f64).sqrt().max(1e-30) as f32).log10()
}

/// The Amount sweep over a synthetic resonance of known depth.
///
/// Run at two depths on purpose. A 24 dB resonance reads far enough past the threshold to
/// hold the knee wide open, so the cut there is the depth and nothing else; a 12 dB one
/// sits inside the knee, which is where the dial's shape is actually visible.
fn sweep_table(analysis: Analysis, dials: Sensitivity, gain: f32, q: f32) {
    let hz = 1_000.0f32;
    let signal = with_resonance(&noise(SECS, 0x1234_5678, SR), hz, q, gain, SR);
    let band = (hz / 2.0, hz * 2.0);
    let before = band_db(&signal, hz, SR);
    let (mean_before, high_before) = prominence_in(&signal, analysis, band, SR);

    println!(
        "\n  A {gain:.0} dB Q {q:.0} resonance at {hz:.0} Hz, band {:.0} to {:.0} Hz.",
        band.0, band.1
    );
    println!(
        "  Prominence in the band before treatment: {mean_before:.2} dB mean, \
         {high_before:.2} dB worst.\n\n  \
         {:>7} {:>9} {:>9} {:>10} {:>10} {:>9} {:>7}",
        "amount", "depth dB", "cut dB", "mean dB", "worst dB", "peak dB", "bells"
    );
    for &amount in &SWEEP {
        let r = run(&signal, analysis, dials, amount, 0.0, band, SR);
        let cut = before - band_db(&r.out, hz, SR);
        let (mean, high) = prominence_in(&r.out, analysis, band, SR);
        println!(
            "  {amount:>7.1} {:>9.1} {cut:>9.2} {mean:>10.2} {high:>10.2} {:>9.2} {:>7.1}",
            amount * dsp_core::dynamics::resonance::DEPTH_MAX_DB,
            r.peak_cut,
            r.live
        );
    }
}

/// What the same sweep does to material with nothing in it to find.
fn cost_table(analysis: Analysis, dials: Sensitivity) {
    println!(
        "\n  Flat noise, nothing to find. What a sweep costs it, in decibels moved.\n\n  \
         {:>7} {:>9} {:>9} {:>9} {:>9} {:>9}",
        "amount", "80 Hz", "250 Hz", "1 kHz", "4 kHz", "12 kHz"
    );
    let probes = [80.0f32, 250.0, 1_000.0, 4_000.0, 12_000.0];
    let signal = noise(SECS, 0x90ab_cdef, SR);
    let before: Vec<f32> = probes.iter().map(|&p| band_db(&signal, p, SR)).collect();
    for &amount in &SWEEP {
        let r = run(&signal, analysis, dials, amount, 0.0, analysis.span_hz, SR);
        print!("  {amount:>7.1}");
        for (&p, &was) in probes.iter().zip(&before) {
            print!(" {:>9.2}", was - band_db(&r.out, p, SR));
        }
        println!();
    }
}

/// Treat a recording, draw what happened, and optionally render the result.
#[allow(clippy::too_many_arguments)]
fn draw_wav(
    path: &str,
    analysis: Analysis,
    dials: Sensitivity,
    amount: f32,
    speed: f32,
    band: (f32, f32),
    window: (f32, f32),
    out_dir: &str,
    out_wav: Option<&str>,
    csv: Option<&str>,
) -> std::io::Result<()> {
    let mut ir = read_wav(path).map_err(std::io::Error::other)?;
    let rate = ir.sample_rate;
    let from = ((window.0 * rate) as usize).min(ir.len());
    let to = if window.1 > 0.0 {
        (from + (window.1 * rate) as usize).min(ir.len())
    } else {
        ir.len()
    };
    ir.left = ir.left[from..to].to_vec();
    ir.right = ir.right[from..to].to_vec();

    // The mono sum, which is what detection is linked on anyway.
    let mono: Vec<f32> = ir
        .left
        .iter()
        .zip(&ir.right)
        .map(|(&l, &r)| 0.5 * (l + r))
        .collect();
    let r = run(&mono, analysis, dials, amount, speed, band, rate);
    println!(
        "\n  {path}: {:.2} s from {:.1} s at {:.0} Hz, amount {amount:.2}, speed {speed:+.2},\n  \
         band {:.0} to {:.0} Hz, through {} bells.",
        ir.duration_secs(),
        window.0,
        rate,
        band.0,
        band.1,
        r.centres.len()
    );

    let (mean_before, high_before) = prominence_in(&mono, analysis, band, rate);
    let (mean_after, high_after) = prominence_in(&r.out, analysis, band, rate);
    println!(
        "  Prominence in the band, mean {mean_before:.2} -> {mean_after:.2} dB \
         ({:+.2}), worst {high_before:.2} -> {high_after:.2} dB ({:+.2}).",
        mean_after - mean_before,
        high_after - high_before
    );
    println!(
        "  Deepest cut {:.2} dB, {:.1} bells live on an average block.",
        r.peak_cut, r.live
    );

    if let Some(out) = out_wav {
        let treated = Ir {
            left: r.out.clone(),
            right: r.out.clone(),
            sample_rate: rate,
        };
        write_wav(out, &treated).map_err(std::io::Error::other)?;
        println!("  Rendered to {out}.");
    }
    if let Some(path) = csv {
        let mut text = String::from("hz,mean_cut_db\n");
        for (&hz, &cut) in r.centres.iter().zip(&r.mean_cut) {
            text.push_str(&format!("{hz:.2},{cut:.4}\n"));
        }
        std::fs::write(path, text)?;
        println!("  Per-bell cut written to {path}.");
    }

    let axes = Axes::new(1_100.0, 420.0, analysis.span_hz);
    let deepest = r.mean_cut.iter().copied().fold(0.0f32, f32::min).min(-1.0);
    let range = (deepest * 1.1, 0.0);
    let mut plot = Plot::new(axes, &format!("Mean cut, amount {amount:.2}"));
    plot.frame(range, "dB", &[0.0, deepest * 0.5, deepest]);
    let curve: Vec<(f32, f32)> = r
        .centres
        .iter()
        .zip(&r.mean_cut)
        .map(|(&hz, &cut)| (hz, cut))
        .collect();
    plot.curve(&curve, range, "#8ad1ff");
    for bound in [band.0, band.1] {
        plot.tick(
            bound,
            plot_top(),
            plot_top() + plot_height(&axes),
            "#ff8a5c",
            1.0,
        );
    }
    let file = format!("{out_dir}/suppress-cut.svg");
    plot.write(&file)?;
    println!("  Written to {file}.");
    Ok(())
}

struct Args {
    wav: Option<String>,
    analysis: Analysis,
    dials: Sensitivity,
    amount: f32,
    speed: f32,
    band: Option<(f32, f32)>,
    window: (f32, f32),
    out_dir: String,
    out_wav: Option<String>,
    csv: Option<String>,
    /// The Q of the synthetic resonance the sweep table is run against. A resonance
    /// narrower or wider than one detector bin spreads across bins unevenly, which is
    /// what the max-over-bins rule is judged on.
    resonance_q: f32,
}

fn parse_args() -> Result<Args, String> {
    let mut args = Args {
        wav: None,
        analysis: Analysis::default(),
        dials: Sensitivity::default(),
        amount: 0.5,
        speed: 0.0,
        band: None,
        window: (0.0, 0.0),
        resonance_q: 20.0,
        out_dir: "out".into(),
        out_wav: None,
        csv: None,
    };
    let argv: Vec<String> = std::env::args().skip(1).collect();
    let mut i = 0;
    while i < argv.len() {
        let key = argv[i].as_str();
        if key == "-h" || key == "--help" {
            println!(
                "usage: suppress [--wav FILE] [--out-wav FILE] [--out DIR] [--csv FILE]\n\
                 \x20               [--amount X] [--speed X] [--low HZ] [--high HZ]\n\
                 \x20               [--sharpness X] [--order N] [--span-erb X]\n\
                 \x20               [--threshold DB] [--persistence SECS]\n\
                 \x20               [--start SECS] [--length SECS] [--resonance-q X]\n\n\
                 --low and --high are the band acted on, not the span analysed.\n\
                 With no --wav it runs the sweep and cost tables."
            );
            std::process::exit(0);
        }
        let val = argv
            .get(i + 1)
            .ok_or_else(|| format!("{key} needs a value"))?;
        let num = |s: &str| s.parse::<f32>().map_err(|e| format!("{key}: {e}"));
        let mut band = args.band.unwrap_or(args.analysis.span_hz);
        match key {
            "--wav" => args.wav = Some(val.clone()),
            "--out-wav" => args.out_wav = Some(val.clone()),
            "--out" => args.out_dir = val.clone(),
            "--csv" => args.csv = Some(val.clone()),
            "--amount" => args.amount = num(val)?,
            "--speed" => args.speed = num(val)?,
            "--low" => {
                band.0 = num(val)?;
                args.band = Some(band);
            }
            "--high" => {
                band.1 = num(val)?;
                args.band = Some(band);
            }
            "--sharpness" => args.analysis.sharpness = num(val)?,
            "--resonance-q" => args.resonance_q = num(val)?,
            "--order" => {
                args.analysis.order = val.parse::<usize>().map_err(|e| format!("{key}: {e}"))?
            }
            "--span-erb" => args.dials.span_erb = num(val)?,
            "--threshold" => args.dials.threshold_db = num(val)?,
            "--persistence" => args.dials.persistence_secs = num(val)?,
            "--start" => args.window.0 = num(val)?,
            "--length" => args.window.1 = num(val)?,
            _ => return Err(format!("unknown flag {key}")),
        }
        i += 2;
    }
    Ok(args)
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args = parse_args().map_err(|e| format!("{e}\ntry --help"))?;
    std::fs::create_dir_all(&args.out_dir)?;
    let band = args.band.unwrap_or(args.analysis.span_hz);

    if let Some(path) = &args.wav {
        return draw_wav(
            path,
            args.analysis,
            args.dials,
            args.amount,
            args.speed,
            band,
            args.window,
            &args.out_dir,
            args.out_wav.as_deref(),
            args.csv.as_deref(),
        )
        .map_err(Into::into);
    }

    println!(
        "\n  Resonance suppression. Threshold {:.1} dB, persistence {:.2} s, \
         sharpness {:.1}.",
        args.dials.threshold_db, args.dials.persistence_secs, args.analysis.sharpness
    );
    for gain in [24.0, 12.0] {
        sweep_table(args.analysis, args.dials, gain, args.resonance_q);
    }
    println!(
        "\n  `mean` is what a second detector reads inside the band afterwards, and it is\n  \
         the figure that says the shape was fixed and not just the level moved. `worst`\n  \
         is the 99th percentile across bins and blocks, which is where a cut on a few\n  \
         bands for part of a take shows up at all."
    );
    cost_table(args.analysis, args.dials);
    Ok(())
}
