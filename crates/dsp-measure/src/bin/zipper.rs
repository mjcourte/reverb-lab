//! Which of the density macro's targets actually zipper?
//!
//! A smoother cannot fix every kind of stepping, so the target has to be identified
//! first: where one quantises, an allpass delay snapping to a whole sample, the step is
//! the same height however slowly the control approaches it, and smoothing only makes the
//! clicks rarer.
//!
//! Method: feed a steady sine, which an LTI network turns into a steady sine, so any
//! discontinuity stands out. Sweep density across blocks and compare each block boundary's
//! sample against the exact recurrence for a sampled sinusoid, which a settled output
//! satisfies to numerical noise. Smooth parameter motion leaves almost no error and a step
//! leaves a spike, reported as a percentage of output RMS.
//!
//! The settle is held at the density the sweep starts from, so the first measured block
//! continues a settled network instead of stepping into one, and the worst boundary's
//! position is reported beside its height. Both are there because of readings the bin's
//! own setup produced: `../../DEAD-ENDS.md`.

use dsp_core::{DensitySpine, Fdn, StereoProcessor};
use dsp_measure::SAMPLE_RATE as SR;

const BLOCK: usize = 64;
const TONE_HZ: f32 = 1_000.0;
/// Decay the network is measured at, and so the time any discontinuity takes to ring out.
const T60_SECS: f32 = 2.0;
/// One decay, which is what the fill from zero state needs. Nothing steps at the first
/// measured block beyond that, since the sweep starts from the density the settle held,
/// and the floor row is what shows it is long enough.
const SETTLE_SECS: f32 = T60_SECS;
/// Density the targets that are *not* being swept are held at.
const FIXED_DENSITY: f32 = 0.5;
/// Boundary error, as a percentage of RMS, counted as a step rather than as the floor.
const THRESHOLD_PCT: f32 = 1.0;
/// Sweep lengths, an octave and two apart: rate-independence tells a quantisation from
/// ordinary per-block motion, and one length cannot show it.
const SWEEP_SECS: [f32; 3] = [1.0, 4.0, 16.0];

/// Jumps the limiter section below is measured over.
///
/// All four inside one line-count band. `DensitySpine::lines` steps at density 0.0025,
/// 0.0300, 0.1423 and 0.5356, and a jump across one restarts lines from zero state, which
/// takes most of a T60 to re-settle and swamps anything a limiter on density can do.
const JUMPS: [(f32, f32); 4] = [(0.20, 0.22), (0.20, 0.30), (0.25, 0.50), (0.60, 0.95)];

/// How the jump is allowed to travel. The plugin's choice is a compile-time constant
/// over there, so this sweeps the candidates rather than importing one.
#[derive(Clone, Copy)]
enum Limit {
    /// The parameter straight through, which is what a host sends.
    None,
    /// Fractions of the density axis per second, whatever the distance.
    Rate(f32),
    /// The whole distance over a fixed time, nice-plug's `SmoothingStyle::Linear` read
    /// once a block. Here because it is the one that comes for free.
    FixedTime(f32),
}

const LIMITS: [Limit; 7] = [
    Limit::None,
    Limit::Rate(2.0),
    Limit::Rate(1.0),
    Limit::Rate(0.5),
    Limit::Rate(0.25),
    Limit::FixedTime(50.0),
    Limit::FixedTime(200.0),
];

impl Limit {
    fn label(self) -> String {
        match self {
            Limit::None => "none".into(),
            Limit::Rate(r) => format!("{r:.2} /s"),
            Limit::FixedTime(ms) => format!("linear {ms:.0}ms"),
        }
    }

    /// Where the control stands after one block, given where it stands now and where the
    /// parameter is. `from` is the value the jump started at, which a fixed-time ramp
    /// needs and a rate limit does not.
    fn step(self, now: f32, target: f32, from: f32) -> f32 {
        match self {
            Limit::None => target,
            Limit::Rate(per_sec) => {
                let step = per_sec * BLOCK as f32 / SR;
                now + (target - now).clamp(-step, step)
            }
            Limit::FixedTime(ms) => {
                let step = (target - from) / (ms * SR / 1000.0).max(1.0) * BLOCK as f32;
                if (target - now).abs() <= step.abs() {
                    target
                } else {
                    now + step
                }
            }
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Target {
    /// Nothing swept: the measurement's own noise floor.
    Static,
    All,
    Lines,
    Scatter,
    LineDiffusion,
    InputDiffusion,
    PanSpread,
    Modulation,
}

impl Target {
    fn label(self) -> &'static str {
        match self {
            Target::Static => "nothing swept",
            Target::All => "all six together",
            Target::Lines => "lines",
            Target::Scatter => "scatter",
            Target::LineDiffusion => "line diffusion",
            Target::InputDiffusion => "input diffusion",
            Target::PanSpread => "pan spread",
            Target::Modulation => "modulation",
        }
    }
}

/// What one sweep of one target measured.
struct Run {
    /// Tallest block boundary, as a percentage of output RMS.
    worst: f32,
    /// Boundaries over [`THRESHOLD_PCT`].
    over: usize,
    /// The density the tallest boundary landed at. A quantisation lands at the density it
    /// quantises at, whatever the sweep rate; ordinary motion lands anywhere.
    at_density: f32,
}

/// Apply the fixed spine everywhere, then let the swept one drive a single target.
fn apply(target: Target, swept: &DensitySpine, fixed: &DensitySpine, fdn: &mut Fdn) {
    if target == Target::All {
        swept.apply_to(fdn);
        return;
    }
    fixed.apply_to(fdn);
    match target {
        Target::All => unreachable!(),
        Target::Static => {}
        Target::Lines => fdn.set_lines(swept.lines()),
        Target::Scatter => fdn.set_scatter(swept.scatter()),
        Target::LineDiffusion => fdn.set_diffusion(swept.line_diffusion()),
        Target::InputDiffusion => fdn.set_input_diffusion(swept.input_diffusion()),
        Target::PanSpread => fdn.set_pan_spread(swept.pan_spread()),
        Target::Modulation => fdn.set_modulation(swept.mod_depth(), 0.7),
    }
}

/// Sweep density from 0 to 1 over `secs`, driving one target, and return the output.
fn run(target: Target, secs: f32) -> Vec<f32> {
    let mut rev = Fdn::new(SR);
    rev.set_t60(T60_SECS);
    rev.set_damping_hz(9_000.0);
    rev.prepare(SR, BLOCK);
    let fixed = DensitySpine::new(FIXED_DENSITY);

    let total = (secs * SR) as usize;
    let settle = (SETTLE_SECS * SR) as usize;
    let mut out = Vec::with_capacity(total);
    let (mut il, mut ir) = (vec![0.0f32; BLOCK], vec![0.0f32; BLOCK]);
    let (mut ol, mut or) = (vec![0.0f32; BLOCK], vec![0.0f32; BLOCK]);

    let mut n = 0usize;
    while n < settle + total {
        // Read once a block, as the plugin reads it. The saturating subtraction holds the
        // settle at the sweep's own start, reading zero until the sweep begins.
        let density = if target == Target::Static {
            FIXED_DENSITY
        } else {
            n.saturating_sub(settle) as f32 / total as f32
        };
        apply(target, &DensitySpine::new(density), &fixed, &mut rev);

        for k in 0..BLOCK {
            let t = (n + k) as f32 / SR;
            let s = (std::f32::consts::TAU * TONE_HZ * t).sin() * 0.25;
            il[k] = s;
            ir[k] = s;
        }
        rev.process(&il, &ir, &mut ol, &mut or);
        if n >= settle {
            out.extend_from_slice(&ol);
        }
        n += BLOCK;
    }
    out
}

/// Largest glitch at a block boundary, as a percentage of the output's RMS, with the
/// count over the threshold and the index of the sample it landed on.
///
/// Normalised against the signal, not against the run's own median, which is not
/// comparable across targets (`../../DEAD-ENDS.md`).
fn glitch(x: &[f32]) -> (f32, usize, usize) {
    // The exact recurrence for a sampled sinusoid: an LTI network fed a sine puts out a
    // sine at the same frequency, so this predicts a settled output to numerical noise.
    let k = 2.0 * (std::f32::consts::TAU * TONE_HZ / SR).cos();
    let err = |i: usize| (x[i] - (k * x[i - 1] - x[i - 2])).abs();
    let rms = (x.iter().map(|v| v * v).sum::<f32>() / x.len() as f32)
        .sqrt()
        .max(1e-12);

    let (mut worst, mut over, mut at) = (0.0f32, 0usize, 0usize);
    let mut i = BLOCK.max(2);
    while i < x.len() {
        let r = 100.0 * err(i) / rms;
        if r > worst {
            worst = r;
            at = i;
        }
        // Roughly where a tick becomes audible on a sustained tone: a threshold for
        // counting, not a claim about hearing.
        if r > THRESHOLD_PCT {
            over += 1;
        }
        i += BLOCK;
    }
    (worst, over, at)
}

/// One sweep, measured. The sample index becomes a density because the measured region
/// starts where the sweep starts, so position along it *is* the control's value.
fn sweep(target: Target, secs: f32) -> Run {
    let (worst, over, at) = glitch(&run(target, secs));
    Run {
        worst,
        over,
        at_density: at as f32 / (secs * SR),
    }
}

/// A one-block jump in density, optionally rate-limited the way the plugin limits it.
///
/// Returns the worst boundary over the whole second after the jump as a percentage of
/// RMS, and when the control arrived. Every limit here arrives inside that second, so a
/// limiter's own ramp is counted against it rather than hidden past the window's end.
fn jump(from: f32, to: f32, limit: Limit) -> (f32, f32) {
    let mut rev = Fdn::new(SR);
    rev.set_t60(T60_SECS);
    rev.set_damping_hz(9_000.0);
    rev.prepare(SR, BLOCK);

    let settle = (SETTLE_SECS * SR) as usize;
    let total = SR as usize;
    // Two blocks before the change, so the boundary the new value lands on is scanned.
    let capture_from = settle - 2 * BLOCK;
    let (mut il, mut ir) = (vec![0.0f32; BLOCK], vec![0.0f32; BLOCK]);
    let (mut ol, mut or) = (vec![0.0f32; BLOCK], vec![0.0f32; BLOCK]);
    let mut out = Vec::with_capacity(total);
    let mut now = from;
    let mut arrived = f32::NAN;

    let mut n = 0usize;
    while n < settle + total {
        let target = if n < settle { from } else { to };
        now = limit.step(now, target, from);
        if n >= settle && arrived.is_nan() && (now - to).abs() < 1e-5 {
            arrived = (n - settle) as f32 / SR * 1e3;
        }
        DensitySpine::new(now).apply_to(&mut rev);
        for k in 0..BLOCK {
            let t = (n + k) as f32 / SR;
            let s = (std::f32::consts::TAU * TONE_HZ * t).sin() * 0.25;
            il[k] = s;
            ir[k] = s;
        }
        rev.process(&il, &ir, &mut ol, &mut or);
        if n >= capture_from {
            out.extend_from_slice(&ol);
        }
        n += BLOCK;
    }
    (glitch(&out).0, arrived)
}

fn main() {
    println!("Density zippering per target, {TONE_HZ} Hz tone, {BLOCK}-sample blocks.");
    println!("Boundary error as a percentage of output RMS; steps counts boundaries over");
    println!("{THRESHOLD_PCT} %. One sweep of the whole axis in each case.\n");
    // The floor: same network, same blocks, density never moving. Anything at this level
    // is the sine's curvature and the measurement, and it is where too short a settle
    // would show first, the fill being the only transient left.
    let (floor4, fo4, _) = glitch(&run(Target::Static, 4.0));
    println!(
        "  floor (density held still): worst {floor4:.3} % of RMS, {fo4} over the threshold\n"
    );

    let measured: Vec<(Target, [Run; 3])> = [
        Target::All,
        Target::Lines,
        Target::Scatter,
        Target::LineDiffusion,
        Target::InputDiffusion,
        Target::PanSpread,
        Target::Modulation,
    ]
    .into_iter()
    .map(|t| (t, SWEEP_SECS.map(|secs| sweep(t, secs))))
    .collect();

    println!("  target                 1 s sweep            4 s sweep            16 s sweep");
    println!(
        "  ------------------     -----------------    -----------------    -----------------"
    );
    for (target, r) in &measured {
        println!(
            "  {:<20}   {:>6.2} % /{:>5}      {:>6.2} % /{:>5}      {:>6.2} % /{:>5}",
            target.label(),
            r[0].worst,
            r[0].over,
            r[1].worst,
            r[1].over,
            r[2].worst,
            r[2].over,
        );
    }

    // Height says how bad, position says what kind: a target that quantises puts its
    // worst boundary at the same density however fast the sweep passes through it.
    println!("\n  Density the worst boundary landed at:\n");
    println!("  target                 1 s      4 s      16 s");
    println!("  ------------------     -----    -----    -----");
    for (target, r) in &measured {
        println!(
            "  {:<20}   {:>5.3}    {:>5.3}    {:>5.3}",
            target.label(),
            r[0].at_density,
            r[1].at_density,
            r[2].at_density,
        );
    }

    // What a rate limit on the parameter buys, measured on a jump rather than a sweep: a
    // knob release, a typed value and a preset recall all jump, and the steps are tallest
    // there.
    println!("\n\nA one-block jump in density, whole spine, every boundary in the second");
    println!("after it scanned. Worst as a percentage of RMS, and when the control got");
    println!("there. A rate is fractions of the axis per second; a linear row is the whole");
    println!("distance over a fixed time, which is what nice-plug offers for free.\n");
    print!("  limit        ");
    for (a, b) in JUMPS {
        print!("   {a:.2}->{b:.2}   ");
    }
    println!();
    println!("  -----------  {}", "-".repeat(16 * JUMPS.len()));
    for limit in LIMITS {
        print!("  {:<13}", limit.label());
        for (a, b) in JUMPS {
            let (worst, arrived) = jump(a, b, limit);
            if arrived.is_nan() {
                print!("  {worst:>6.2} / --- ");
            } else {
                print!("  {worst:>6.2} /{arrived:>4.0}ms");
            }
        }
        println!();
    }
    println!(
        "\n  A limit on the *rate* rather than nice-plug's Linear, which ramps over a fixed\n  \
         time and so lets the step grow with the size of the jump: the guarantee here does\n  \
         not depend on how far the control is asked to travel. What none of this reaches is\n  \
         a jump across a line-count boundary — see JUMPS."
    );
}
