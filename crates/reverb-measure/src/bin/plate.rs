//! How close the existing network gets to a plate, and where it falls short.
//!
//! Two delay lines cross-coupled by the ring, with heavy in-loop diffusion, is the
//! figure-eight's own shape expressed in this structure (R27). Measuring it says what a
//! sibling network would have to beat, and the answer is specific: the two-line
//! configuration is as dense as any of them late and almost empty early, because the
//! only place the loop is read is the end of each line.
//!
//! Echo density is averaged over seven mode layouts rather than read from one capture,
//! because the layout spread is larger than most of the differences here (ADR-0012).

use reverb_core::{DensitySpine, Fdn, Reverb, Topology};

/// Sizes used as independent mode layouts. Spread wide enough that no two share a
/// comb pattern, and all within the allocated buffer.
const LAYOUTS: [f32; 7] = [0.6, 0.75, 0.9, 1.0, 1.15, 1.3, 1.5];

struct Row {
    label: &'static str,
    lines: usize,
    topology: Topology,
    diffusion: f32,
    taps: f32,
}

fn main() {
    let sr = 48_000.0f32;
    println!(
        "plate shapes: T60 2.0 s, damping 9 kHz, input diffusion 0.25, {} mode layouts",
        LAYOUTS.len()
    );
    println!("  NED is normalised echo density, 1.0 being noise-like; mix is the mixing time,");
    println!("  with the number of layouts that had one at all.\n");
    println!(
        "  configuration                      30-100ms  100-300ms  300-800ms      mix     T60"
    );
    println!(
        "  --------------------------------  ---------  ---------  ---------  -------  ------"
    );

    let rows = [
        Row {
            label: "2 lines, ring, diffusion 0.8",
            lines: 2,
            topology: Topology::PingPong,
            diffusion: 0.8,
            taps: 0.0,
        },
        Row {
            label: "2 lines, ring, no diffusion",
            lines: 2,
            topology: Topology::PingPong,
            diffusion: 0.0,
            taps: 0.0,
        },
        Row {
            label: "2 lines, scatter, diffusion 0.8",
            lines: 2,
            topology: Topology::Scatter,
            diffusion: 0.8,
            taps: 0.0,
        },
        Row {
            label: "4 lines, ring, diffusion 0.8",
            lines: 4,
            topology: Topology::PingPong,
            diffusion: 0.8,
            taps: 0.0,
        },
        Row {
            label: "4 lines, scatter, diffusion 0.8",
            lines: 4,
            topology: Topology::Scatter,
            diffusion: 0.8,
            taps: 0.0,
        },
        Row {
            label: "8 lines, scatter, diffusion 0.8",
            lines: 8,
            topology: Topology::Scatter,
            diffusion: 0.8,
            taps: 0.0,
        },
        Row {
            label: "16 lines, scatter, diffusion 0.8",
            lines: 16,
            topology: Topology::Scatter,
            diffusion: 0.8,
            taps: 0.0,
        },
        Row {
            label: "16 lines, scatter, no diffusion",
            lines: 16,
            topology: Topology::Scatter,
            diffusion: 0.0,
            taps: 0.0,
        },
        Row {
            label: "2 lines, ring, diff 0.8, taps 0.5",
            lines: 2,
            topology: Topology::PingPong,
            diffusion: 0.8,
            taps: 0.5,
        },
        Row {
            label: "2 lines, ring, diff 0.8, taps 1.0",
            lines: 2,
            topology: Topology::PingPong,
            diffusion: 0.8,
            taps: 1.0,
        },
        Row {
            label: "4 lines, ring, diff 0.8, taps 1.0",
            lines: 4,
            topology: Topology::PingPong,
            diffusion: 0.8,
            taps: 1.0,
        },
        Row {
            label: "8 lines, scatter, diff 0.8, taps 1.0",
            lines: 8,
            topology: Topology::Scatter,
            diffusion: 0.8,
            taps: 1.0,
        },
        Row {
            label: "16 lines, scatter, diff 0.8, taps 1.0",
            lines: 16,
            topology: Topology::Scatter,
            diffusion: 0.8,
            taps: 1.0,
        },
    ];

    for row in rows {
        let mut ned = [0.0f32; 3];
        let mut mixes = Vec::new();
        let mut t60s = Vec::new();
        for &size in &LAYOUTS {
            let mut rev = Fdn::new(sr);
            rev.set_lines(row.lines);
            rev.set_t60(2.0);
            rev.set_damping_hz(9000.0);
            rev.set_size(size);
            rev.set_topology(row.topology);
            rev.set_ring_amount(1.0);
            rev.set_scatter(1.0);
            rev.set_input_diffusion(0.25);
            rev.set_diffusion(row.diffusion);
            rev.set_interior_taps(row.taps);

            let ir = reverb_measure::capture_ir(&mut rev, sr, 2.0, 64);
            let profile = reverb_measure::echo_density(&ir.left, sr, 25.0, 5.0);
            let mean = |a: f32, b: f32| reverb_measure::mean_density(&profile, a, b).unwrap_or(0.0);
            let n = LAYOUTS.len() as f32;
            ned[0] += mean(0.030, 0.100) / n;
            ned[1] += mean(0.100, 0.300) / n;
            ned[2] += mean(0.300, 0.800) / n;
            if let Some(m) = reverb_measure::mixing_time_secs(&profile) {
                mixes.push(m * 1e3);
            }
            let edc = reverb_measure::schroeder_edc(&ir.left);
            if let Some(d) = reverb_measure::decay(&edc, sr) {
                t60s.push(d.t60);
            }
        }
        let mix = if mixes.is_empty() {
            "      -".to_string()
        } else {
            format!(
                "{:>4.0}ms {}/{}",
                mixes.iter().sum::<f32>() / mixes.len() as f32,
                mixes.len(),
                LAYOUTS.len()
            )
        };
        let t60 = t60s.iter().sum::<f32>() / t60s.len().max(1) as f32;
        println!(
            "  {:<32}  {:>9.3}  {:>9.3}  {:>9.3}  {mix:>11}  {t60:>5.2}s",
            row.label, ned[0], ned[1], ned[2]
        );
    }

    what_fills_it(sr);
    on_the_spine(sr);
    level_shift(sr);
    cost(sr);

    println!("\n  Teeth, not periods. Extra reads of one line add arrivals in the same");
    println!("  pattern lap after lap, because a recirculating line has one period however");
    println!("  many places it is read. At two lines that fills a window which held nothing,");
    println!("  0.024 to 0.226. At four it costs early density, 0.493 to 0.268, the early");
    println!("  field there being aperiodic already. Only the line count buys incommensurate");
    println!("  periods, and the early window is the one window that can tell. The mid and");
    println!("  late windows and the mixing time improve at every count. The loop is");
    println!("  untouched throughout: a tap is heard and never recirculated (ADR-0039).");
}

/// What the interior taps do to the level, which is what their normalisation is for.
///
/// The taps are treated as incoherent with the line ends, so the output is divided by the
/// square root of the number of reads. They are not fully incoherent — they read the same
/// delay a little earlier — so the term under-compensates, and this is the sweep that says
/// by how much. The late window moving down is the control working rather than an error:
/// the whole response is held and some of its energy moves earlier.
fn level_shift(sr: f32) {
    println!("\n  interior taps off against full, at T60 2.0 s:");
    println!("  lines  diffusion   whole response   300-800 ms");
    for lines in [2usize, 4, 8, 16] {
        for diffusion in [0.0f32, 0.4, 0.6, 0.8] {
            let mut measured = Vec::new();
            for level in [0.0f32, 1.0] {
                let mut rev = Fdn::new(sr);
                rev.set_lines(lines);
                rev.set_pan_spread(0.0);
                rev.set_t60(2.0);
                rev.set_diffusion(diffusion);
                rev.set_interior_taps(level);
                let ir = reverb_measure::capture_ir(&mut rev, sr, 1.0, 64);
                let rms =
                    |w: &[f32]| (w.iter().map(|x| x * x).sum::<f32>() / w.len() as f32).sqrt();
                measured.push((rms(&ir.left), rms(&ir.left[14_400..38_400])));
            }
            println!(
                "  {lines:5}      {diffusion:.1}         {:+6.2} dB      {:+6.2} dB",
                20.0 * (measured[1].0 / measured[0].0).log10(),
                20.0 * (measured[1].1 / measured[0].1).log10()
            );
        }
    }
}

/// What the taps cost per sample, which is the reason they default to off.
///
/// Six cubic reads a line is more arithmetic than the rest of the line put together at
/// low line counts, and the reads are scattered through a buffer much larger than the
/// cache, so the figure is dominated by misses rather than by multiplies. Linear
/// interpolation costs about half as much and was measured too; cubic is kept because
/// `size` sweeps these positions, which is ADR-0041's rule.
fn cost(sr: f32) {
    use std::time::Instant;
    let _guard = reverb_core::DenormalGuard::new();
    println!("\n  cost per sample, diffusion 0.8, taps off against full:");
    println!("  lines   taps off   taps full   ratio");
    for lines in [2usize, 4, 8, 16] {
        let mut ns = Vec::new();
        for level in [0.0f32, 1.0] {
            let mut rev = Fdn::new(sr);
            rev.set_lines(lines);
            rev.set_t60(2.0);
            rev.set_diffusion(0.8);
            rev.set_interior_taps(level);
            let block = vec![0.0f32; 256];
            let (mut l, mut r) = (vec![0.0f32; 256], vec![0.0f32; 256]);
            let mut impulse = vec![0.0f32; 256];
            impulse[0] = 1.0;
            // Warm the tail, so the timing covers a loop doing real work rather than one
            // multiplying zeros — denormals are flushed, but an empty network is still
            // not what the host pays for.
            rev.process(&impulse, &impulse, &mut l, &mut r);
            for _ in 0..200 {
                rev.process(&block, &block, &mut l, &mut r);
            }
            const RUNS: usize = 2_000;
            let start = Instant::now();
            for _ in 0..RUNS {
                rev.process(&block, &block, &mut l, &mut r);
            }
            ns.push(start.elapsed().as_nanos() as f64 / (RUNS * block.len()) as f64);
        }
        println!(
            "  {lines:5}   {:7.1}ns   {:7.1}ns   {:.2}x",
            ns[0],
            ns[1],
            ns[1] / ns[0]
        );
    }
}

/// The three things that could fill the early window at low line counts, measured.
///
/// Only one of them does anything, and not enough: extra pickups. Input diffusion moves
/// the early window at four lines and not at all at two, which is the clue — the input
/// chain smears what arrives, and at two lines almost nothing arrives in that window to
/// smear. See the engineering log for the conclusion the three rows together force.
fn what_fills_it(sr: f32) {
    println!("\n  what fills the early window, ring topology, in-loop diffusion 0.8:");
    println!("  lines  input diff  taps   30-100ms  100-300ms      mix");
    for lines in [2usize, 4] {
        for input_diffusion in [0.0f32, 0.12, 0.25] {
            for taps in [0.0f32, 1.0] {
                let mut ned = [0.0f32; 2];
                let mut mixes = Vec::new();
                for &size in &LAYOUTS {
                    let mut rev = Fdn::new(sr);
                    rev.set_lines(lines);
                    rev.set_t60(2.0);
                    rev.set_damping_hz(9000.0);
                    rev.set_size(size);
                    rev.set_topology(Topology::PingPong);
                    rev.set_ring_amount(1.0);
                    rev.set_diffusion(0.8);
                    rev.set_input_diffusion(input_diffusion);
                    rev.set_interior_taps(taps);
                    let ir = reverb_measure::capture_ir(&mut rev, sr, 2.0, 64);
                    let profile = reverb_measure::echo_density(&ir.left, sr, 25.0, 5.0);
                    let mean = |a: f32, b: f32| {
                        reverb_measure::mean_density(&profile, a, b).unwrap_or(0.0)
                    };
                    ned[0] += mean(0.030, 0.100) / LAYOUTS.len() as f32;
                    ned[1] += mean(0.100, 0.300) / LAYOUTS.len() as f32;
                    if let Some(m) = reverb_measure::mixing_time_secs(&profile) {
                        mixes.push(m * 1e3);
                    }
                }
                let mix = if mixes.is_empty() {
                    "      -".to_string()
                } else {
                    format!(
                        "{:>4.0}ms {}/{}",
                        mixes.iter().sum::<f32>() / mixes.len() as f32,
                        mixes.len(),
                        LAYOUTS.len()
                    )
                };
                println!(
                    "  {lines:5}     {input_diffusion:.2}      {taps:.1}     {:6.3}     {:6.3}  {mix}",
                    ned[0], ned[1]
                );
            }
        }
    }
}

/// Taps against more lines, at equal cost, along the density spine.
///
/// The question wiring the taps into the spine would have to answer: for a given number
/// of nanoseconds, is early density cheaper to buy with pickups or with delay lines? The
/// answer is lines, which is why the spine does not drive this control.
fn on_the_spine(sr: f32) {
    println!("\n  along the density spine, taps against more lines:");
    println!("  density  lines  taps   30-100ms  100-300ms      mix    ns/sample");
    for (density, taps) in [
        (0.40f32, 0.0f32),
        (0.40, 1.0),
        (0.50, 0.0),
        (0.50, 1.0),
        (0.60, 0.0),
        (0.70, 0.0),
        (1.00, 0.0),
        (1.00, 1.0),
    ] {
        let mut ned = [0.0f32; 2];
        let mut mixes = Vec::new();
        let mut lines = 0;
        for &size in &LAYOUTS {
            let mut rev = Fdn::new(sr);
            rev.set_t60(2.0);
            rev.set_damping_hz(6000.0);
            DensitySpine::new(density).apply_to(&mut rev);
            rev.set_size(size);
            rev.set_interior_taps(taps);
            lines = rev.lines();
            let ir = reverb_measure::capture_ir(&mut rev, sr, 2.0, 64);
            let profile = reverb_measure::echo_density(&ir.left, sr, 25.0, 5.0);
            let mean = |a: f32, b: f32| reverb_measure::mean_density(&profile, a, b).unwrap_or(0.0);
            ned[0] += mean(0.030, 0.100) / LAYOUTS.len() as f32;
            ned[1] += mean(0.100, 0.300) / LAYOUTS.len() as f32;
            if let Some(m) = reverb_measure::mixing_time_secs(&profile) {
                mixes.push(m * 1e3);
            }
        }
        let mix = if mixes.is_empty() {
            "      -".to_string()
        } else {
            format!(
                "{:>4.0}ms {}/{}",
                mixes.iter().sum::<f32>() / mixes.len() as f32,
                mixes.len(),
                LAYOUTS.len()
            )
        };
        println!(
            "    {density:.2}  {lines:5}   {taps:.1}     {:6.3}     {:6.3}  {mix}   {:7.1}",
            ned[0],
            ned[1],
            spine_cost(sr, density, taps)
        );
    }
}

/// Nanoseconds a sample costs at one spine position, warmed so the loop is doing work.
fn spine_cost(sr: f32, density: f32, taps: f32) -> f64 {
    use std::time::Instant;
    let _guard = reverb_core::DenormalGuard::new();
    let mut rev = Fdn::new(sr);
    rev.set_t60(2.0);
    rev.set_damping_hz(6000.0);
    DensitySpine::new(density).apply_to(&mut rev);
    rev.set_interior_taps(taps);
    let block = vec![0.0f32; 256];
    let (mut left, mut right) = (vec![0.0f32; 256], vec![0.0f32; 256]);
    let mut impulse = vec![0.0f32; 256];
    impulse[0] = 1.0;
    rev.process(&impulse, &impulse, &mut left, &mut right);
    for _ in 0..200 {
        rev.process(&block, &block, &mut left, &mut right);
    }
    const RUNS: usize = 2_000;
    let start = Instant::now();
    for _ in 0..RUNS {
        rev.process(&block, &block, &mut left, &mut right);
    }
    start.elapsed().as_nanos() as f64 / (RUNS * block.len()) as f64
}
