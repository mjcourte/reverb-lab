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

use dsp_core::{
    DensitySpine, Fdn, Reverb, Topology, DIFFUSERS_PER_LINE, INPUT_DIFFUSERS, INPUT_DIFFUSER_MS,
};
use dsp_measure::SAMPLE_RATE as SR;
use dsp_measure::{density_at, echo_density, mixing_time_secs};
use std::time::Instant;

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

    delay::report();
}

/// The delay's own chain, which is a different question from the network's.
///
/// `StereoDelay` diffuses in the feedback path (`dsp-core/src/effects/stereo_delay/README.md`), so the
/// thing to ask is not how
/// much density it buys — the network's four lines already answer that — but whether a
/// diffused delay becomes a reverb. ADR-0028's founding table makes diffusion one of four
/// coordinates and puts the delay in the two rows where it reads "none"; filling that
/// column is movement along the table's own axis, and this is where the delay lands when
/// it moves.
mod delay {
    use super::*;
    use dsp_core::effects::stereo_delay::{StereoDelay, DIFFUSER_MS};

    pub fn ir(time_ms: f32, diffusion: f32, fb: f32, secs: f32) -> Vec<f32> {
        let mut d = StereoDelay::new(SR, 4.0);
        d.set_times_ms(time_ms, time_ms);
        d.set_feedback(fb);
        d.set_crossfeed(0.0);
        d.set_damping_hz(18_000.0);
        d.set_diffusion(diffusion);
        // Snap rather than glide: the correction moves the feedback read, and a read
        // still gliding towards it reports a loop length that is not the one under test.
        d.clear();

        let n = (SR * secs) as usize;
        let mut input = vec![0.0f32; n];
        input[0] = 1.0;
        let silence = vec![0.0f32; n];
        let (mut l, mut r) = (vec![0.0; n], vec![0.0; n]);
        d.process(&input, &silence, &mut l, &mut r);
        l
    }

    /// Peak density reached anywhere in the response, and whether it ever mixed.
    pub fn ceiling(time_ms: f32, diffusion: f32, fb: f32) -> (f32, Option<f32>) {
        let ir = ir(time_ms, diffusion, fb, 3.0);
        let profile = echo_density(&ir, SR, 25.0, 5.0);
        let top = profile
            .iter()
            .filter(|d| d.valid)
            .fold(0.0f32, |m, d| m.max(d.normalised));
        (top, mixing_time_secs(&profile))
    }

    /// How far below the repeat the straight-through copy of it sits, in dB.
    ///
    /// This is the figure that sets `MAX_DIFFUSION` in the delay, and the reason that
    /// ceiling is a third of the network's. A Schroeder section passes `-g` of its input
    /// with no delay at all, so the chain passes `g^4`; the loop-length correction then
    /// lands that copy a chain-length ahead of the repeat, as a pre-echo. Above the
    /// masking threshold it stops being a smear and becomes a flam.
    pub fn pre_echo_db(time_ms: f32, amount: f32) -> f32 {
        let lead_ms = {
            let mut d = StereoDelay::new(SR, 4.0);
            d.set_times_ms(time_ms, time_ms);
            d.set_diffusion(amount);
            d.feedback_lead()[0] / SR * 1000.0
        };
        if lead_ms <= 0.5 {
            return f32::NEG_INFINITY;
        }
        let x = ir(time_ms, amount, 0.75, time_ms * 1e-3 * 3.0);
        let at = |ms: f32, half: f32| -> f32 {
            let a = ((ms - half) * 1e-3 * SR).max(0.0) as usize;
            let b = (((ms + half) * 1e-3 * SR) as usize).min(x.len());
            x[a..b].iter().fold(0.0f32, |m, &v| m.max(v.abs()))
        };
        // The window follows the chain rather than sitting at one offset: the lead is a
        // quarter of its full length at a quarter amount, and a fixed window misses it.
        let pre = at(time_ms * 2.0 - lead_ms, lead_ms * 0.4);
        let main = at(time_ms * 2.0 + lead_ms * 0.4, lead_ms * 0.4);
        20.0 * (pre / main).log10()
    }

    pub fn cost(diffusion: f32) -> f64 {
        let mut d = StereoDelay::new(SR, 4.0);
        d.set_times_ms(400.0, 400.0);
        d.set_feedback(0.7);
        d.set_diffusion(diffusion);
        d.clear();
        let block = 512usize;
        let (il, ir_) = (vec![0.01f32; block], vec![0.01f32; block]);
        let (mut ol, mut or_) = (vec![0.0f32; block], vec![0.0f32; block]);
        for _ in 0..400 {
            d.process(&il, &ir_, &mut ol, &mut or_);
        }
        let blocks = 8_000;
        let start = Instant::now();
        for _ in 0..blocks {
            d.process(&il, &ir_, &mut ol, &mut or_);
        }
        start.elapsed().as_secs_f64() / (blocks * block) as f64 * 1e9
    }

    /// The repeat period, in ms, read off the envelope's autocorrelation.
    ///
    /// Not off the peaks. A diffused repeat is a smear tens of milliseconds long, so the
    /// first sample over a threshold sits on its leading edge and the brightest sample
    /// wanders inside it: picking peaks reports a period that shortens with diffusion and
    /// the shortening is the peak-finder's, not the loop's. Autocorrelation of `|x|` asks
    /// the question the loop actually answers — at what lag does the response repeat —
    /// and a smear that repeats every `T` still correlates at `T`.
    pub fn period_ms(time_ms: f32, diffusion: f32) -> f32 {
        let x = ir(time_ms, diffusion, 0.75, time_ms * 1e-3 * 6.0 + 0.2);
        let env: Vec<f32> = x.iter().map(|v| v.abs()).collect();
        let mean = env.iter().sum::<f32>() / env.len() as f32;
        let min_lag = (time_ms * 0.4 * 1e-3 * SR) as usize;
        let max_lag = (time_ms * 2.5 * 1e-3 * SR) as usize;
        let mut best = (0usize, f32::MIN);
        for lag in min_lag..max_lag.min(env.len() - 1) {
            let n = env.len() - lag;
            let r: f32 = (0..n)
                .map(|i| (env[i] - mean) * (env[i + lag] - mean))
                .sum();
            if r > best.1 {
                best = (lag, r);
            }
        }
        best.0 as f32 / SR * 1000.0
    }

    pub fn report() {
        println!("\n  === The delay's chain, which is not the network's ===");
        println!(
            "\n  Built with {} stages a line, {:.1} ms nominal in series.",
            DIFFUSER_MS.len(),
            DIFFUSER_MS.iter().sum::<f32>()
        );

        println!("\n  Does the correction hold? The repeat period must not move with the amount.");
        println!("    asked      diffusion 0.00   0.25   0.50   0.75   1.00   (ms, measured)");
        for &t in &[60.0f32, 120.0, 400.0, 800.0] {
            let got: Vec<String> = [0.0f32, 0.25, 0.5, 0.75, 1.0]
                .iter()
                .map(|&g| format!("{:6.1}", period_ms(t, g)))
                .collect();
            println!("    {t:5.0} ms             {}", got.join(" "));
        }

        println!("\n  What each amount buys, and what it costs. The ceiling is set here:");
        println!("  density has to be bought before the precursor reaches masking.");
        println!("    amount   pre-echo   peak density");
        for &g in &[0.2f32, 0.4, 0.6, 0.8, 1.0] {
            let pre = pre_echo_db(400.0, g);
            let (dens, _) = ceiling(400.0, g, 0.70);
            println!("     {g:.2}    {pre:7.1} dB      {dens:6.3}");
        }

        println!("\n  Does a diffused delay become a reverb? Peak echo density and mixing time.");
        println!(
            "  Undiffused first, so the figure is what diffusion ADDS and not what was there."
        );
        println!("    time      feedback   diffusion   peak density   mixes");
        for &fb in &[0.70f32, 0.95] {
            for &t in &[20.0f32, 80.0, 160.0, 400.0] {
                for &g in &[0.0f32, 1.0] {
                    let (top, mix) = ceiling(t, g, fb);
                    println!(
                        "    {t:5.0} ms     {fb:.2}        {g:.2}          {top:6.3}       {}",
                        match mix {
                            Some(s) => format!("at {s:.3} s"),
                            None => "never".into(),
                        }
                    );
                }
            }
        }

        println!("\n  Cost, ns/sample for the stereo pair.");
        let off = cost(0.0);
        let on = cost(1.0);
        println!("    diffusion off {off:7.2}");
        println!(
            "    diffusion on  {on:7.2}   +{:.0} % — which is why zero takes the chain out",
            (on / off - 1.0) * 100.0
        );
        println!();
    }
}
