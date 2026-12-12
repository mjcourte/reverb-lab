//! What do more allpasses per line buy, and what do they cost? (The R16 item.)
//!
//! `DIFFUSERS_PER_LINE` has been a hard-coded 2 since the network was built, which is a
//! number nobody chose on evidence. Echo density and CPU are both already measurable, so
//! this is answerable rather than arguable.
//!
//! The count is a compile-time constant, so this binary measures whatever it was built
//! with and prints it. Sweeping means rebuilding — which is the right trade while the
//! question is still open, because making it a runtime knob is itself part of the answer
//! and should not be assumed before the measurement says it is worth having.
//!
//! For reference, the **input** diffuser chain is 4 allpasses in series (4.77, 3.59,
//! 12.73 and 9.31 ms), with a second set of 4 for the side path.

use reverb_measure::analysis::{density_at, echo_density, mixing_time_secs};
use reverb_core::{DensitySpine, Fdn, Reverb, Topology, DIFFUSERS_PER_LINE};
use std::time::Instant;

const SR: f32 = 48_000.0;

fn impulse(density: f32, lines: usize, secs: f32) -> Vec<f32> {
    let mut rev = Fdn::new(SR);
    let mut spine = DensitySpine::new(density);
    spine.set_max_lines(lines);
    spine.apply_to(&mut rev);
    rev.set_topology(Topology::Scatter);
    rev.set_t60(2.0);
    rev.set_damping_hz(18_000.0);
    rev.prepare(SR, 512);

    let n = (SR * secs) as usize;
    let block = 512usize;
    let (mut il, mut ir) = (vec![0.0f32; block], vec![0.0f32; block]);
    let (mut ol, mut or_) = (vec![0.0f32; block], vec![0.0f32; block]);
    il[0] = 1.0;
    ir[0] = 1.0;
    let mut out = Vec::with_capacity(n);
    while out.len() < n {
        rev.process(&il, &ir, &mut ol, &mut or_);
        out.extend_from_slice(&ol);
        il[0] = 0.0;
        ir[0] = 0.0;
    }
    out.truncate(n);
    out
}

fn cost(lines: usize) -> f64 {
    let mut rev = Fdn::new(SR);
    let mut spine = DensitySpine::new(1.0);
    spine.set_max_lines(lines);
    spine.apply_to(&mut rev);
    rev.set_t60(2.0);
    rev.prepare(SR, 512);
    let block = 512usize;
    let (il, ir) = (vec![0.01f32; block], vec![0.01f32; block]);
    let (mut ol, mut or_) = (vec![0.0f32; block], vec![0.0f32; block]);
    // Warm up, so the first-touch page faults are not in the figure.
    for _ in 0..200 {
        rev.process(&il, &ir, &mut ol, &mut or_);
    }
    let blocks = 4_000;
    let start = Instant::now();
    for _ in 0..blocks {
        rev.process(&il, &ir, &mut ol, &mut or_);
    }
    start.elapsed().as_secs_f64() / (blocks * block) as f64 * 1e9
}

fn main() {
    println!("\n  Built with DIFFUSERS_PER_LINE = {DIFFUSERS_PER_LINE}");
    println!("  (the input chain is a separate 4 in series, plus 4 for the side path)");

    println!("\n  Echo density build-up. Mixing time is when the response becomes");
    println!("  indistinguishable from noise; earlier is denser sooner.");
    println!("    density  lines   mixing(ms)   at 20 ms   at 50 ms   at 100 ms");
    for (d, lines) in [(0.5f32, 8usize), (0.8, 8), (0.8, 16), (1.0, 16)] {
        let ir = impulse(d, lines, 2.0);
        let profile = echo_density(&ir, SR, 20.0, 5.0);
        let mix = mixing_time_secs(&profile)
            .map(|s| format!("{:.1}", s * 1000.0))
            .unwrap_or_else(|| "none".into());
        let at = |t: f32| {
            density_at(&profile, t)
                .map(|v| format!("{v:.3}"))
                .unwrap_or_else(|| "-".into())
        };
        println!(
            "    {d:5.2}  {lines:5}   {mix:>10}   {:>8}   {:>8}   {:>9}",
            at(0.020),
            at(0.050),
            at(0.100)
        );
    }

    println!("\n  Cost, ns/sample at full density.");
    println!("    lines    ns/sample   % of one core at 48 kHz");
    for lines in [4usize, 8, 16] {
        let ns = cost(lines);
        println!("    {lines:5}    {ns:9.1}   {:21.2}", ns * 48_000.0 / 1e7);
    }
    println!();
}
