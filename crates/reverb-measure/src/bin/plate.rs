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

use reverb_core::{Fdn, Topology};

/// Sizes used as independent mode layouts. Spread wide enough that no two share a
/// comb pattern, and all within the allocated buffer.
const LAYOUTS: [f32; 7] = [0.6, 0.75, 0.9, 1.0, 1.15, 1.3, 1.5];

struct Row {
    label: &'static str,
    lines: usize,
    topology: Topology,
    diffusion: f32,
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
        },
        Row {
            label: "2 lines, ring, no diffusion",
            lines: 2,
            topology: Topology::PingPong,
            diffusion: 0.0,
        },
        Row {
            label: "2 lines, scatter, diffusion 0.8",
            lines: 2,
            topology: Topology::Scatter,
            diffusion: 0.8,
        },
        Row {
            label: "4 lines, ring, diffusion 0.8",
            lines: 4,
            topology: Topology::PingPong,
            diffusion: 0.8,
        },
        Row {
            label: "4 lines, scatter, diffusion 0.8",
            lines: 4,
            topology: Topology::Scatter,
            diffusion: 0.8,
        },
        Row {
            label: "8 lines, scatter, diffusion 0.8",
            lines: 8,
            topology: Topology::Scatter,
            diffusion: 0.8,
        },
        Row {
            label: "16 lines, scatter, diffusion 0.8",
            lines: 16,
            topology: Topology::Scatter,
            diffusion: 0.8,
        },
        Row {
            label: "16 lines, scatter, no diffusion",
            lines: 16,
            topology: Topology::Scatter,
            diffusion: 0.0,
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

    println!("\n  The gap R27 is about is the first column. Two cross-coupled lines reach the");
    println!("  late density of sixteen and arrive with nothing in the early window, because");
    println!("  each line is read only at its end. Interior pickup taps are the mechanism a");
    println!("  figure-eight uses to fill it, and ADR-0039 already says a tap is heard and");
    println!("  never recirculated, so the loop and its stability are untouched.");
}
