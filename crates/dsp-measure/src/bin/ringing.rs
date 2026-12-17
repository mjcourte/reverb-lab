//! Is the allpass diffusion enough, or does the tail ring?
//!
//! A first attempt at this measured T60 in sixth-octave *steps* using `octave_band`,
//! which filters an octave *wide*. Adjacent bands were then almost the same signal, so
//! comparing each with its neighbours' median returned 0.0 % roughness at every setting
//! tested, including settings that should plainly have differed. Resolution comes from
//! the filter's bandwidth, not from how finely you step the centre frequency. That run
//! measured nothing and is kept here as the reason this one is built differently.
//!
//! **Every figure here is a mean over several nearby sizes, with its scatter beside it.**
//! One capture is one draw: size sets every prime delay length, so whether a given mode
//! lands inside a Q=30 band is luck, and a single reading moves by about four points for
//! no change in setting. This tool used to print single draws. That is how asynchronous
//! per-line modulation rates appeared to win six points at one operating point when they
//! do nothing at all: averaged, the win was 1.6 points against a scatter of 3.4. A
//! difference smaller than the scatter printed beside it is not an effect.
//! `dsp-core/src/controls/README.md`.
//!
//! Ringing is a few modes standing out from their neighbours in the late tail, so:
//! narrow filters (Q 30, cascaded, roughly a thirtieth of an octave), late-tail energy
//! per band, then the smooth frequency tilt from the damping filter divided out with a
//! running median. What is left is peakiness, and its spread is the number that matters.

use dsp_core::{Biquad, DensitySpine, Fdn, Reverb};
use dsp_measure::capture_ir;

const Q: f32 = 30.0;
const TAIL_FROM: f32 = 0.30;
const TAIL_TO: f32 = 1.50;
/// Half-width of the running median used to remove the damping tilt, in bands.
const TREND: usize = 6;

fn centres() -> Vec<f32> {
    let mut v = Vec::new();
    let mut f = 300.0f32;
    while f <= 4_000.0 {
        v.push(f);
        f *= 2f32.powf(1.0 / 24.0);
    }
    v
}

fn median(mut v: Vec<f32>) -> f32 {
    v.sort_by(|a, b| a.partial_cmp(b).unwrap());
    v[v.len() / 2]
}

/// Per-band late energy, with the smooth tilt removed.
///
/// Returns (coefficient of variation, worst single peak), both as percentages.
fn peakiness(ir: &[f32], sr: f32) -> (f32, f32) {
    let (from, to) = ((TAIL_FROM * sr) as usize, (TAIL_TO * sr) as usize);
    let energies: Vec<f32> = centres()
        .iter()
        .map(|&c| {
            let mut a = Biquad::bandpass(c, Q, sr);
            let mut b = Biquad::bandpass(c, Q, sr);
            let mut e = 0.0f32;
            for (n, &x) in ir.iter().enumerate() {
                let y = b.process(a.process(x));
                if n >= from && n < to.min(ir.len()) {
                    e += y * y;
                }
            }
            e.max(1e-30)
        })
        .collect();

    // Divide out the damping tilt: a reverb is meant to be darker up top, and that is
    // not ringing. Only the departure from the local trend is.
    let mut residual = Vec::new();
    for i in 0..energies.len() {
        let lo = i.saturating_sub(TREND);
        let hi = (i + TREND + 1).min(energies.len());
        let trend = median(energies[lo..hi].to_vec());
        residual.push(energies[i] / trend);
    }
    let mean = residual.iter().sum::<f32>() / residual.len() as f32;
    let var = residual
        .iter()
        .map(|r| (r - mean) * (r - mean))
        .sum::<f32>()
        / residual.len() as f32;
    let worst = residual.iter().fold(0.0f32, |m, &r| m.max(r));
    (var.sqrt() / mean * 100.0, worst * 100.0)
}

/// Sizes the average is taken over, as fractions either side of the stated one. Each
/// moves every prime delay length, so each gives an independent mode layout.
const SIZE_SPREAD: [f32; 5] = [-0.06, -0.03, 0.0, 0.03, 0.06];

/// One reading: peakiness at a setting, meaned over `SIZE_SPREAD`, with its own spread.
fn at(diffusion: Option<f32>, mod_ms: Option<f32>) -> (f32, f32, f32) {
    at_density(0.97, 0.70, diffusion, mod_ms)
}

/// The same reading at a stated point on the density axis.
///
/// Separated out for R65: `ringing` only ever measured the top of the axis, so "the
/// middle is starved" was a hypothesis about a region nothing had looked at.
fn at_density(
    density: f32,
    size: f32,
    diffusion: Option<f32>,
    mod_ms: Option<f32>,
) -> (f32, f32, f32) {
    let sr = 48_000.0;
    let mut cvs = Vec::new();
    let mut worsts = Vec::new();
    for frac in SIZE_SPREAD {
        let mut rev = Fdn::new(sr);
        DensitySpine::new(density).apply_to(&mut rev);
        rev.set_t60(2.2);
        rev.set_size(size * (1.0 + frac));
        rev.set_damping_hz(9_500.0);
        // Left alone when `None`, so the spine's own value stands and the line cannot
        // go stale against it. The shipped reading used to pass 0.0375 ms by hand, a
        // figure the spine stopped using when MAX_MOD_DEPTH_MS went to 0.5.
        if let Some(d) = diffusion {
            rev.set_diffusion(d);
        }
        if let Some(m) = mod_ms {
            rev.set_modulation(m, 0.7);
        }
        rev.prepare(sr, 512);
        let ir = capture_ir(&mut rev, sr, 4.0, 256);
        let (cv, worst) = peakiness(&ir.left, sr);
        cvs.push(cv);
        worsts.push(worst);
    }
    let mean = cvs.iter().sum::<f32>() / cvs.len() as f32;
    let var = cvs.iter().map(|x| (x - mean) * (x - mean)).sum::<f32>() / (cvs.len() - 1) as f32;
    let worst = worsts.iter().sum::<f32>() / worsts.len() as f32;
    (mean, var.sqrt(), worst)
}

fn measure(label: &str, diffusion: Option<f32>, mod_ms: Option<f32>) {
    let (cv, scatter, worst) = at(diffusion, mod_ms);
    let d = diffusion.map_or("spine".to_string(), |v| format!("{v:.2}"));
    let m = mod_ms.map_or("spine".to_string(), |v| format!("{v:.3}"));
    println!(
        "  {label:<20} diff {d:>5}  mod {m:>5} ms   spread {cv:5.1} +/- {scatter:4.1} %   worst {worst:4.0} %"
    );
}

/// An ideally diffuse tail: Gaussian noise with the same exponential decay.
///
/// The calibration this metric needs. In narrow bands the energy of a diffuse random
/// field fluctuates on its own, so some spread is natural and says nothing about
/// ringing. Without knowing what ideal reads, a reading from the network cannot be
/// called good or bad.
fn reference(sr: f32, t60: f32, secs: f32) -> Vec<f32> {
    let n = (secs * sr) as usize;
    let mut state = 0x1234_5678u32;
    let mut rng = move || {
        state ^= state << 13;
        state ^= state >> 17;
        state ^= state << 5;
        state as f32 / u32::MAX as f32 - 0.5
    };
    (0..n)
        .map(|i| {
            // Irwin-Hall for an approximately Gaussian sample, as the echo-density
            // calibration does, then the same decay envelope.
            let g: f32 = (0..12).map(|_| rng()).sum();
            let t = i as f32 / sr;
            g * 10f32.powf(-3.0 * t / t60)
        })
        .collect()
}

fn main() {
    println!("Late-tail peakiness, Q=30 bands, 300 Hz - 4 kHz, {TAIL_FROM}-{TAIL_TO} s.");
    println!("Damping tilt removed. Lower spread is a smoother tail.\n");

    let sr = 48_000.0;
    let (ref_cv, ref_worst) = peakiness(&reference(sr, 2.2, 4.0), sr);
    println!(
        "  {:<24} {:>24}   spread {ref_cv:5.1} %   worst peak {:5.0} % of local",
        "ideal diffuse tail", "(reference)", ref_worst
    );
    println!();

    // Nothing overridden, so this cannot drift from what the spine actually asks for.
    println!("As shipped, the spine's own values at density 0.97:");
    measure("shipped", None, None);

    println!("\nDiffusion alone, modulation left at the spine's:");
    for d in [0.30, 0.50, 0.70, 0.80] {
        measure("diffusion", Some(d), None);
    }

    println!("\nModulation alone:");
    for m in [0.0, 0.15, 0.35, 0.70, 1.50] {
        measure("modulation", Some(0.63), Some(m));
    }

    println!("\nBoth raised:");
    measure("both", Some(0.78), Some(0.35));
    measure("both, more", Some(0.80), Some(0.80));

    // R65: is the middle of the axis genuinely worse, or merely unmeasured? The
    // modulation ramp starts at 0.55, so everything below that gets none at all and the
    // shoulder just above it gets very little.
    println!("\nAcross the density axis, the spine's own values at each point:");
    println!("  density   lines   mod ms    spread            worst");
    println!("  -------   -----   ------    --------------    -----");
    for step in 0..=10 {
        let d = step as f32 / 10.0;
        let spine = DensitySpine::new(d);
        let (cv, scatter, worst) = at_density(d, 0.80, None, None);
        println!(
            "  {d:>5.2}     {:>5}   {:>6.3}    {cv:5.1} +/- {scatter:4.1} %    {worst:4.0} %",
            spine.lines(),
            spine.mod_depth(),
        );
    }
    println!("\n  the ideal diffuse reference is {ref_cv:.1} % spread, {ref_worst:.0} % worst.");

    // The spike wants localising: the line count steps somewhere in here and the
    // modulation ramp has only just left zero, so the two candidate causes are adjacent.
    println!("\nAround the step, the spine's own values:");
    for step in 0..=8 {
        let d = 0.50 + step as f32 * 0.025;
        let spine = DensitySpine::new(d);
        let (cv, scatter, worst) = at_density(d, 0.80, None, None);
        println!(
            "  {d:>5.3}     {:>5} lines   mod {:>6.3} ms   {cv:5.1} +/- {scatter:4.1} %   {worst:4.0} %",
            spine.lines(),
            spine.mod_depth(),
        );
    }

    // And the experiment R65 actually asks for: at the worst point, is it the missing
    // modulation? Everything else is left at the spine's, so only the depth moves.
    println!("\nAt the spike, modulation forced to what nearby densities get:");
    for m in [0.0, 0.078, 0.15, 0.233, 0.35, 0.50] {
        let (cv, scatter, worst) = at_density(0.60, 0.80, None, Some(m));
        println!("  mod {m:>5.3} ms   {cv:5.1} +/- {scatter:4.1} %   worst {worst:4.0} %");
    }
}
