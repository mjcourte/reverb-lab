//! Capture and analyse the impulse response of the reference FDN.
//!
//!     cargo run --release -p dsp-measure -- --t60 2.0 --damping 6000 --out out
//!
//! Prints measured T60 per octave band against the requested value, writes the IR as a
//! WAV you can drop into any editor, and dumps the broadband EDC as CSV for plotting.

use dsp_core::{util, DenormalGuard, Fdn, Reverb};
use dsp_measure::{capture_ir, write_wav};
use dsp_measure::{decay, octave_band, schroeder_edc, OCTAVE_CENTERS};
use std::time::Instant;

/// Below this, a fitted T60 is describing a curve rather than a decay, so the figure is
/// reported with a warning instead of silently.
///
/// Applies to the broadband row as well as the bands, which is the point: broadband is
/// where the fit actually bends, and it was the one row the check used to skip. At
/// 192 kHz it reads 0.9796 against 0.999 or better for most bands.
const STRAIGHT_ENOUGH: f32 = 0.98;

struct Args {
    sample_rate: f32,
    t60: f32,
    damping_hz: f32,
    size: f32,
    diffusion: f32,
    block: usize,
    lines: usize,
    scatter: f32,
    line_diffusion: f32,
    density_sweep: bool,
    regions: bool,
    bass_multiply: f32,
    lf_crossover: f32,
    tail_secs: f32,
    out_dir: String,
}

impl Default for Args {
    fn default() -> Self {
        Self {
            sample_rate: 48_000.0,
            t60: 2.0,
            damping_hz: 6_000.0,
            size: 1.0,
            diffusion: 0.7,
            block: 64,
            lines: 16,
            scatter: 1.0,
            line_diffusion: 0.6,
            density_sweep: false,
            regions: false,
            bass_multiply: 1.0,
            lf_crossover: 400.0,
            tail_secs: 0.0, // 0 means "t60 * 2, at least 2 s"
            out_dir: "out".into(),
        }
    }
}

fn parse_args() -> Result<Args, String> {
    let mut args = Args::default();
    let argv: Vec<String> = std::env::args().skip(1).collect();
    let mut i = 0;
    while i < argv.len() {
        let key = argv[i].as_str();
        if key == "--regions" {
            args.regions = true;
            i += 1;
            continue;
        }
        if key == "--density-sweep" {
            args.density_sweep = true;
            i += 1;
            continue;
        }
        if key == "-h" || key == "--help" {
            println!(
                "usage: measure [--sr HZ] [--t60 SECS] [--damping HZ] [--size X] \
                 [--diffusion G] [--block N] [--tail SECS] [--out DIR] \
                 [--lines N] [--scatter S] [--line-diffusion G] \
                 [--density-sweep] [--regions] \
                 [--bass-mult X] [--lf-crossover HZ]"
            );
            std::process::exit(0);
        }
        let val = argv
            .get(i + 1)
            .ok_or_else(|| format!("{key} needs a value"))?;
        let num = |s: &str| s.parse::<f32>().map_err(|e| format!("{key}: {e}"));
        match key {
            "--sr" => args.sample_rate = num(val)?,
            "--t60" => args.t60 = num(val)?,
            "--damping" => args.damping_hz = num(val)?,
            "--size" => args.size = num(val)?,
            "--diffusion" => args.diffusion = num(val)?,
            "--block" => args.block = num(val)? as usize,
            "--lines" => args.lines = num(val)? as usize,
            "--bass-mult" => args.bass_multiply = num(val)?,
            "--lf-crossover" => args.lf_crossover = num(val)?,
            "--scatter" => args.scatter = num(val)?,
            "--line-diffusion" => args.line_diffusion = num(val)?,
            "--tail" => args.tail_secs = num(val)?,
            "--out" => args.out_dir = val.clone(),
            other => return Err(format!("unknown flag {other}")),
        }
        i += 2;
    }
    Ok(args)
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args = parse_args().map_err(|e| format!("{e}\ntry --help"))?;
    if args.regions {
        return regions(&args);
    }
    if args.density_sweep {
        return density_sweep(&args);
    }
    let tail = if args.tail_secs > 0.0 {
        args.tail_secs
    } else {
        // Bass multiply is the one setting that makes a band outlast the request, so the
        // capture has to follow it. Left out, a Schroeder fit over a truncated tail reads
        // low: at multiplier 4 the 125 Hz band read 6.02 s on a 4 s capture against 6.43 s
        // on a long one, and 6.89 against 7.76 with the crossover up, understating the
        // control by up to a ninth of its effect. R34 was nearly answered on those figures.
        (args.t60 * 2.0 * args.bass_multiply.max(1.0)).max(2.0)
    };

    let mut rev = Fdn::new(args.sample_rate);
    rev.set_t60(args.t60);
    rev.set_damping_hz(args.damping_hz);
    rev.set_size(args.size);
    rev.set_lines(args.lines);
    rev.set_scatter(args.scatter);
    rev.set_input_diffusion(args.diffusion);
    rev.set_diffusion(args.line_diffusion);
    rev.set_bass_multiply(args.bass_multiply);
    rev.set_lf_crossover_hz(args.lf_crossover);

    println!("FDN: {} lines, scatter {:.2}", rev.lines(), rev.scatter());
    println!("  sample rate      {:.0} Hz", args.sample_rate);
    println!("  requested T60    {:.2} s", args.t60);
    println!("  damping          {:.0} Hz", args.damping_hz);
    println!(
        "  delays           {:?} samples",
        rev.delays().iter().map(|&d| d as usize).collect::<Vec<_>>()
    );
    println!("  per-line diffusion {:.2}", args.line_diffusion);
    println!(
        "  bass multiply    {:.2}x below {:.0} Hz",
        rev.bass_multiply(),
        rev.lf_crossover_hz()
    );
    let total = rev.total_delay_secs();
    let required = util::min_total_delay_secs(args.t60);
    println!(
        "  total delay      {:.1} ms (Jot wants >= {:.1} ms for this T60){}",
        total * 1e3,
        required * 1e3,
        if total < required { "  <-- UNDER" } else { "" }
    );
    println!("  denormal flush   {}", DenormalGuard::is_active());

    let ir = capture_ir(&mut rev, args.sample_rate, tail, args.block);
    println!(
        "\ncaptured {:.2} s, peak {:.4}",
        ir.duration_secs(),
        ir.peak()
    );

    // Per octave band, which is the quotable figure. The requested T60 applies at DC, so
    // with damping engaged the high bands are expected to come in short; that gradient is
    // the point. Broadband follows the table rather than heading it, because it is not
    // comparable across sample rates: see `decay` and ADR-0023.
    let edc = schroeder_edc(&ir.left);
    println!("\n  band        T60      vs req    r^2");
    for fc in OCTAVE_CENTERS {
        let banded = octave_band(&ir.left, fc, args.sample_rate);
        let band_edc = schroeder_edc(&banded);
        match decay(&band_edc, args.sample_rate) {
            Some(d) => println!(
                "  {:>5.0} Hz  {:6.3} s  {:+6.1} %  {:.4}{}",
                fc,
                d.t60,
                100.0 * (d.t60 / args.t60 - 1.0),
                d.r_squared,
                if d.r_squared < STRAIGHT_ENOUGH {
                    "  <-- not a straight line"
                } else {
                    ""
                }
            ),
            None => println!("  {fc:>5.0} Hz      --     (no usable decay range)"),
        }
    }
    match decay(&edc, args.sample_rate) {
        Some(d) => {
            println!(
                "\n  broadband  {:6.3} s  {:+6.1} %  {:.4}{}",
                d.t60,
                100.0 * (d.t60 / args.t60 - 1.0),
                d.r_squared,
                if d.r_squared < STRAIGHT_ENOUGH {
                    "  <-- not a straight line"
                } else {
                    ""
                }
            );
            // No figure here on purpose: the drift is not a fixed fraction. Measured
            // 44.1 kHz against 192 kHz it is 20.4 % at a 1 s request, 14.5 % at 2 s and
            // 10.1 % at 3 s, so any single number printed under every request would be
            // wrong under most of them.
            println!(
                "  Not comparable across sample rates: one exponential fitted to bands that\n  \
                 decay at different rates. The same request reads 10-20 % shorter at\n  \
                 192 kHz than at 44.1 kHz, by an amount that depends on the request.\n  \
                 Quote the bands."
            );
        }
        None => println!("\n  broadband      --     (no usable decay range)"),
    }

    // Denormal cost, measured rather than asserted: process silence into the decaying
    // tail with and without flush-to-zero.
    let silence = vec![0.0f32; args.block];
    let mut out_l = vec![0.0f32; args.block];
    let mut out_r = vec![0.0f32; args.block];
    let blocks = (10.0 * args.sample_rate / args.block as f32) as usize;
    let mut bench = |flush: bool| -> f64 {
        rev.reset();
        let mut strike = vec![0.0f32; args.block];
        strike[0] = 1.0;
        rev.process(&strike, &strike, &mut out_l, &mut out_r);
        let guard = flush.then(DenormalGuard::new);
        let start = Instant::now();
        for _ in 0..blocks {
            rev.process(&silence, &silence, &mut out_l, &mut out_r);
        }
        let elapsed = start.elapsed().as_secs_f64();
        drop(guard);
        elapsed / (blocks * args.block) as f64 * 1e9
    };
    let with_flush = bench(true);
    let without_flush = bench(false);
    // Named for what it does rather than for the bits that do it, because those differ by
    // architecture: FTZ and DAZ in MXCSR, FZ in FPCR.
    println!("\ndecaying into silence, ns/sample:");
    println!("  flush on   {with_flush:6.2}");
    println!(
        "  flush off  {without_flush:6.2}   ({:.1}x)",
        without_flush / with_flush
    );

    std::fs::create_dir_all(&args.out_dir)?;
    let wav_path = format!("{}/ir.wav", args.out_dir);
    write_wav(&wav_path, &ir)?;

    let csv_path = format!("{}/edc.csv", args.out_dir);
    let mut csv = String::from("time_s,edc_db\n");
    // One row per millisecond is plenty for a decay curve.
    let step = (args.sample_rate / 1000.0) as usize;
    for (i, v) in edc.iter().enumerate().step_by(step.max(1)) {
        csv.push_str(&format!("{:.4},{:.3}\n", i as f32 / args.sample_rate, v));
    }
    std::fs::write(&csv_path, csv)?;

    println!("\nwrote {wav_path} and {csv_path}");
    Ok(())
}

/// Walk the density spine and measure what it actually does.
///
/// This is the instrument the spine is tuned against. Echo density is the number that
/// matters: a macro control is only worth having if every position on it is a usable
/// sound, and the way that fails is by stalling — a stretch of the knob where nothing
/// perceptually changes — or by jumping. Both are visible here and neither is reliably
/// audible by sweeping a knob and listening.
fn density_sweep(args: &Args) -> Result<(), Box<dyn std::error::Error>> {
    const STEPS: usize = 11;
    const CAPTURE_SECS: f32 = 2.0;

    println!(
        "density spine sweep: {} Hz, T60 {:.2} s, damping {:.0} Hz, line ceiling {}",
        args.sample_rate, args.t60, args.damping_hz, args.lines
    );
    println!("  NED = mean normalised echo density over each window range (1.0 = noise-like)\n");
    println!(
        "  dens  lines  scat  ldiff  idiff   pan     30-100ms 100-300ms  300-800ms   mix    T60"
    );
    println!(
        "  ----  -----  ----  -----  -----  ----   --------  --------  ---------  -----  -----"
    );

    let mut previous_ned: Option<f32> = None;
    let mut stalls = 0;
    for step in 0..STEPS {
        let density = step as f32 / (STEPS - 1) as f32;
        let mut density_spine = dsp_core::DensitySpine::new(density);
        density_spine.set_max_lines(args.lines);

        let mut rev = Fdn::new(args.sample_rate);
        rev.set_t60(args.t60);
        rev.set_damping_hz(args.damping_hz);
        rev.set_size(args.size);
        density_spine.apply_to(&mut rev);

        let ir = dsp_measure::capture_ir(&mut rev, args.sample_rate, CAPTURE_SECS, args.block);
        let profile = dsp_measure::echo_density(&ir.left, args.sample_rate, 25.0, 5.0);
        let mean = |a: f32, b: f32| dsp_measure::mean_density(&profile, a, b).unwrap_or(0.0);
        let mix = dsp_measure::mixing_time_secs(&profile);
        let edc = dsp_measure::schroeder_edc(&ir.left);
        let decay = dsp_measure::decay(&edc, args.sample_rate);

        let ned_mid = mean(0.100, 0.300);
        println!(
            "  {:.2}  {:>5}  {:.2}  {:.3}  {:.3}  {:.2}   {:>8.3}  {:>8.3}  {:>9.3}  {}  {}",
            density,
            density_spine.lines(),
            density_spine.scatter(),
            density_spine.line_diffusion(),
            density_spine.input_diffusion(),
            density_spine.pan_spread(),
            mean(0.030, 0.100),
            ned_mid,
            mean(0.300, 0.800),
            mix.map(|m| format!("{:>5.0}ms", m * 1e3))
                .unwrap_or_else(|| "    -".to_string()),
            decay
                .map(|d| format!("{:>5.2}", d.t60))
                .unwrap_or_else(|| "    -".to_string()),
        );

        if let Some(prev) = previous_ned {
            if (ned_mid - prev).abs() < 0.01 && density > 0.0 {
                stalls += 1;
            }
        }
        previous_ned = Some(ned_mid);
    }

    println!();
    if stalls > 2 {
        println!("  {stalls} stalled steps mid-tail: the curve has a flat stretch, retune it");
    } else {
        println!(
            "  no stalled stretch mid-tail ({stalls} flat steps of {})",
            STEPS - 1
        );
    }
    Ok(())
}

/// One region's measured signature.
struct Signature {
    early: f32,
    mid: f32,
    /// Measured brightness. Part of the signature because brightness is an axis of the
    /// space, and the density and timing measures cannot see a post filter at all.
    bright: f32,
    late: Option<f32>,
    mixing: Option<f32>,
    t60: Option<f32>,
}

/// Independent mode layouts, as fractional nudges to Size.
///
/// A capture is one draw of a lottery: the exact set of modes a network happens to put
/// in the band being measured moves several of these metrics by more than the difference
/// between two neighbouring regions. Nudging Size re-rolls the layout without leaving the
/// region — the nudges are a few per cent against region extents of 0.6 octaves — which
/// is the same trick `ringing.rs` uses, the lesson of ADR-0012 and of the null result in
/// `dsp-core/src/controls/README.md`.
const LAYOUT_SPREAD: [f32; 5] = [-0.06, -0.03, 0.0, 0.03, 0.06];

/// Mean and half-spread of a set of readings.
fn spread(values: &[f32]) -> (f32, f32) {
    if values.is_empty() {
        return (0.0, 0.0);
    }
    let mean = values.iter().sum::<f32>() / values.len() as f32;
    let lo = values.iter().cloned().fold(f32::INFINITY, f32::min);
    let hi = values.iter().cloned().fold(f32::NEG_INFINITY, f32::max);
    (mean, 0.5 * (hi - lo))
}

/// One region, one mode layout.
fn signature_at(region: &dsp_core::Region, args: &Args, size_scale: f32) -> Signature {
    let mut rev = Fdn::new(args.sample_rate);
    // Decay first, then the region: apply_to deliberately leaves it alone.
    rev.set_t60(args.t60);
    // The loop holds only the part of a region's brightness above its own floor, so
    // the rest has to be applied to the capture. Leaving it out measured the dark
    // landmarks as though they were bright.
    let post_lp_hz = region.apply_to(&mut rev);
    // After apply_to, so it nudges what the region set rather than being overwritten.
    rev.set_size(region.centre.size * size_scale);

    let capture = (args.t60 * 0.7).clamp(1.5, 9.0);
    let ir = dsp_measure::capture_ir(&mut rev, args.sample_rate, capture, args.block);
    let wet = dsp_measure::post_lowpass(&ir.left, args.sample_rate, post_lp_hz);
    let profile = dsp_measure::echo_density(&wet, args.sample_rate, 25.0, 5.0);
    let mean = |a: f32, b: f32| dsp_measure::mean_density(&profile, a, b).unwrap_or(0.0);
    let edc = dsp_measure::schroeder_edc(&wet);
    let decay = dsp_measure::decay(&edc, args.sample_rate);

    Signature {
        early: mean(0.030, 0.100),
        mid: mean(0.100, 0.300),
        bright: dsp_measure::hf_share(&wet, args.sample_rate),
        late: dsp_measure::mean_density(&profile, 0.300, 0.800),
        mixing: dsp_measure::mixing_time_secs(&profile),
        t60: decay.map(|d| d.t60),
    }
}

/// Are these two close enough to be one region with two names?
///
/// Brightness counts as a difference. Without it Hall and Cathedral read as one region:
/// what separated them was in-loop damping, and the brightness axis moved the dark end of it
/// outside the loop, where neither echo density nor mixing time can see it. The 0.05
/// there is load-bearing — Hall and Cathedral differ by 0.076, so at 0.08 they would
/// merge. Mixing time replaces decay: it is the structural measure of how fast a region
/// becomes diffuse, and unlike T60 it is not a user setting.
fn collides(a: &Signature, b: &Signature) -> bool {
    let d_mix = match (a.mixing, b.mixing) {
        (Some(x), Some(y)) => (x - y).abs(),
        (None, None) => 0.0,
        _ => f32::INFINITY,
    };
    (a.early - b.early).abs() < 0.08
        && (a.mid - b.mid).abs() < 0.08
        && d_mix < 0.060
        && (a.bright - b.bright).abs() < 0.05
}

/// Measure every named region and check that the names are earned.
///
/// A region is only real if it measures differently from its neighbours. If two
/// landmarks produce the same echo density, mixing time and decay then they are one
/// region with two names, and naming them separately misleads rather than helps. This is
/// the check that keeps the landmark table honest, and it is the whole reason the echo
/// density estimator had to exist before the regions could be drawn.
///
/// Every figure here is meaned over `LAYOUT_SPREAD`, and a pair is only reported when it
/// collides in **most** of those layouts. R64 is why: the shipped settings collided at
/// 88.2 kHz and were clean at three other rates, so a single capture reported a result
/// that a re-roll of the same settings did not reproduce.
fn regions(args: &Args) -> Result<(), Box<dyn std::error::Error>> {
    println!(
        "named regions of the parameter space ({} Hz)\n",
        args.sample_rate
    );
    println!(
        "  every region measured at the SAME decay, T60 {:.2} s, because decay is not part",
        args.t60
    );
    println!("  of a region's identity. The 'sugg' column is only a starting point.");
    println!(
        "  meaned over {} mode layouts; +/- is the half-spread across them.\n",
        LAYOUT_SPREAD.len()
    );
    println!(
        "  region      dens  size  brgt   sugg     NED early   mid   late     mix          T60"
    );
    println!(
        "  ---------  -----  ----  -----  -----    ---------  ------  ------------  ------------"
    );

    // Indexed by layout, then by region, so a pair can be compared within one layout.
    let mut layouts: Vec<Vec<Signature>> = Vec::new();
    for scale in LAYOUT_SPREAD {
        let mut row = Vec::new();
        for region in dsp_core::REGIONS {
            row.push(signature_at(region, args, 1.0 + scale));
        }
        layouts.push(row);
    }

    for (r, region) in dsp_core::REGIONS.iter().enumerate() {
        let c = region.centre;
        let pick = |f: fn(&Signature) -> f32| -> (f32, f32) {
            let v: Vec<f32> = layouts.iter().map(|l| f(&l[r])).collect();
            spread(&v)
        };
        let (early, _) = pick(|s| s.early);
        let late: Vec<f32> = layouts.iter().filter_map(|l| l[r].late).collect();
        let (late_mean, _) = spread(&late);
        let (mid, _) = pick(|s| s.mid);
        let (bright, _) = pick(|s| s.bright);
        let mix: Vec<f32> = layouts
            .iter()
            .filter_map(|l| l[r].mixing)
            .map(|m| m * 1e3)
            .collect();
        let (mix_mean, mix_spread) = spread(&mix);
        let t60: Vec<f32> = layouts.iter().filter_map(|l| l[r].t60).collect();
        let (t60_mean, t60_spread) = spread(&t60);

        println!(
            "  {:<9}  {:.2}  {:.2}  {:>5.0}  {:>5.1}     {:>6.3} {:>6.3} {:>6.3}  {:>4.0}+/-{:<4.0}  \
             {:>4.2}+/-{:<4.2}   (brgt {:.3})",
            region.name,
            c.density,
            c.size,
            c.brightness_hz,
            region.suggested_t60,
            early,
            mid,
            late_mean,
            mix_mean,
            mix_spread,
            t60_mean,
            t60_spread,
            bright,
        );
    }

    // Pairwise, counted across layouts rather than decided by one of them.
    println!(
        "\n  distinctness at equal decay (echo density AND mixing time AND brightness all \
         match, in most layouts):"
    );
    let n = dsp_core::REGIONS.len();
    let mut flagged = 0;
    let majority = LAYOUT_SPREAD.len() / 2 + 1;
    for i in 0..n {
        for j in (i + 1)..n {
            let hits = layouts.iter().filter(|l| collides(&l[i], &l[j])).count();
            if hits >= majority {
                println!(
                    "    {} and {} are too close: they collide in {hits} of {} layouts",
                    dsp_core::REGIONS[i].name,
                    dsp_core::REGIONS[j].name,
                    LAYOUT_SPREAD.len()
                );
                flagged += 1;
            } else if hits > 0 {
                println!(
                    "    ({} and {} collide in {hits} of {} layouts, which is not most of \
                     them: not flagged)",
                    dsp_core::REGIONS[i].name,
                    dsp_core::REGIONS[j].name,
                    LAYOUT_SPREAD.len()
                );
            }
        }
    }
    if flagged == 0 {
        println!("    none: all {n} regions are measurably distinct in most layouts");
    }

    // The notation, which is the point of naming regions at all: every position in the
    // space gets a description, including the positions between landmarks.
    println!("\n  notation examples:");
    let show = |label: &str, c: dsp_core::Coord| {
        println!("    {label:<34} {}", dsp_core::notate(c));
    };
    for region in ["Plate", "Hall", "Plex"] {
        let r = dsp_core::by_name(region).unwrap();
        show(&format!("{region} centre"), r.centre);
    }
    show(
        "halfway Chamber to Hall",
        dsp_core::Coord {
            density: 0.825,
            size: 1.33,
            brightness_hz: 4472.0,
        },
    );
    show(
        "hall-sized but plate-bright",
        dsp_core::Coord {
            density: 0.90,
            size: 1.6,
            brightness_hz: 9500.0,
        },
    );
    show(
        "dense, small, bright",
        dsp_core::Coord {
            density: 0.95,
            size: 0.4,
            brightness_hz: 7000.0,
        },
    );
    show(
        "nowhere in particular",
        dsp_core::Coord {
            density: 0.5,
            size: 0.3,
            brightness_hz: 15000.0,
        },
    );
    Ok(())
}
