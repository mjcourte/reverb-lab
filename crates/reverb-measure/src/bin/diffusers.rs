//! What do more allpasses per line buy, and what do they cost? (The R16 item.)
//!
//! `DIFFUSERS_PER_LINE` is 4 and `INPUT_DIFFUSERS` is 4, neither chosen on evidence at the
//! time. Cost has since answered half of it: doubling the input chain is free, and doubling
//! the per-line chain costs about 77 %, because the per-line stages are inside the loop and
//! there are four of them per line (R66). Echo density and CPU are both already measurable, so
//! this is answerable rather than arguable. The same applies to the input chain (R66).
//!
//! The count is a compile-time constant, so this binary measures whatever it was built
//! with and prints it. Sweeping means rebuilding — which is the right trade while the
//! question is still open, because making it a runtime knob is itself part of the answer
//! and should not be assumed before the measurement says it is worth having.
//!
//! For reference, the **input** diffuser chain is 4 allpasses in series (4.77, 3.59,
//! 12.73 and 9.31 ms), with a second set of 4 for the side path.

use reverb_core::{
    DensitySpine, Fdn, Reverb, Topology, DIFFUSERS_PER_LINE, INPUT_DIFFUSERS, INPUT_DIFFUSER_MS,
};
use reverb_measure::analysis::{density_at, echo_density, mixing_time_secs};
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

/// Sizes the input-chain average is taken over. Each moves every line length, so each is
/// an independent mode layout — one capture of an early-density figure scatters by more
/// than the effect being looked for, which is ADR-0012.
const SIZE_SPREAD: [f32; 5] = [-0.06, -0.03, 0.0, 0.03, 0.06];

/// Early echo density with the input chain at a given diffusion amount, meaned over
/// `SIZE_SPREAD`, with the spread beside it.
///
/// Early rather than late on purpose: the input diffusers sit outside the feedback loop,
/// so they cannot change the tail's density or its decay. All they can do is smear what
/// arrives before the network has mixed, which is the first few tens of milliseconds.
fn input_chain_density(density: f32, at_ms: f32) -> (f32, f32) {
    let mut values = Vec::new();
    for frac in SIZE_SPREAD {
        let mut rev = Fdn::new(SR);
        let mut spine = DensitySpine::new(density);
        spine.set_max_lines(16);
        spine.apply_to(&mut rev);
        rev.set_topology(Topology::Scatter);
        rev.set_t60(2.0);
        rev.set_size(1.0 * (1.0 + frac));
        rev.set_damping_hz(18_000.0);
        rev.prepare(SR, 512);

        let n = (SR * 0.5) as usize;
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
        let profile = echo_density(&out, SR, 20.0, 5.0);
        if let Some(v) = density_at(&profile, at_ms * 1e-3) {
            values.push(v);
        }
    }
    let mean = values.iter().sum::<f32>() / values.len() as f32;
    let var =
        values.iter().map(|x| (x - mean) * (x - mean)).sum::<f32>() / (values.len() - 1) as f32;
    (mean, var.sqrt())
}

fn main() {
    println!("\n  Built with DIFFUSERS_PER_LINE = {DIFFUSERS_PER_LINE}");

    let chain_ms: f32 = INPUT_DIFFUSER_MS.iter().sum();
    println!(
        "\n  Built with INPUT_DIFFUSERS = {INPUT_DIFFUSERS}, {chain_ms:.1} ms nominal in series"
    );
    println!("  (R66: the count is a compile-time constant, so this is answered by rebuilding)");
    println!(
        "\n  Early echo density, meaned over {} mode layouts.",
        SIZE_SPREAD.len()
    );
    println!("  The input chain is outside the loop, so only the early figures can move.");
    println!("    density    at 10 ms         at 20 ms         at 50 ms");
    for d in [0.3f32, 0.6, 1.0] {
        let a = input_chain_density(d, 10.0);
        let b = input_chain_density(d, 20.0);
        let c = input_chain_density(d, 50.0);
        println!(
            "    {d:5.2}    {:5.3} +/- {:4.3}   {:5.3} +/- {:4.3}   {:5.3} +/- {:4.3}",
            a.0, a.1, b.0, b.1, c.0, c.1
        );
    }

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
