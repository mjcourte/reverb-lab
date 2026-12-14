//! Which of the density macro's targets actually zipper? (The R19 item.)
//!
//! The ticket's guess was "probably a missing smoother". That is worth testing rather
//! than acting on, because a smoother cannot fix every kind of stepping: where a target
//! quantises — an allpass delay snapping to a whole sample — the step has the same height
//! however slowly the control approaches it, so smoothing makes the clicks rarer and not
//! one decibel smaller. Identifying the target matters more than smoothing by reflex.
//!
//! Method: feed a steady sine, which an LTI network turns into a steady sine, so the
//! output is smooth to within its own curvature and any discontinuity stands out. Sweep
//! density across blocks, and at each block boundary compare the sample against the exact
//! recurrence for a sampled sinusoid. A settled output satisfies that recurrence to
//! numerical noise, so smooth parameter motion leaves almost no error and a step leaves a
//! spike. Reported as a percentage of output RMS, which is absolute and comparable across
//! targets — an earlier version divided by the run's own median and flattered whichever
//! target left the tone cleanest between its steps.
//!
//! The settle is held at the density the sweep *starts* from, and that is the whole point
//! of having one. An earlier version settled at [`FIXED_DENSITY`] and then stepped to the
//! sweep's start in the first measured block, so part of what it reported was the wake of
//! its own setup rather than the sweep: scatter read 2.13-2.33 % of RMS that way, and
//! settled at the sweep's start it reads the floor instead. Inflated figures are the
//! smaller cost. A bin that measures its own setup makes a fix that worked look like one
//! that did not, since the artifact stays the same size once the real mechanism is gone —
//! which is why the worst boundary's position is now reported next to its height.

use reverb_core::{DensitySpine, Fdn, Reverb};

const SR: f32 = 48_000.0;
const BLOCK: usize = 64;
const TONE_HZ: f32 = 1_000.0;
/// Decay the network is measured at, and so the time any discontinuity takes to ring out.
const T60_SECS: f32 = 2.0;
/// One decay, which is what the fill from zero state needs. Nothing steps at the first
/// measured block for the settle to cover beyond that, since the sweep starts from the
/// density the settle held; the floor row is what shows it is long enough.
const SETTLE_SECS: f32 = T60_SECS;
/// Density the targets that are *not* being swept are held at.
const FIXED_DENSITY: f32 = 0.5;
/// Boundary error, as a percentage of RMS, counted as a step rather than as the floor.
const THRESHOLD_PCT: f32 = 1.0;
/// Sweep lengths. Three of them, an octave and two apart, because rate-independence is
/// what tells a quantisation from ordinary per-block motion and one length cannot show it.
const SWEEP_SECS: [f32; 3] = [1.0, 4.0, 16.0];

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
        // The parameter is read once a block, exactly as the plugin reads it. The
        // saturating subtraction is what holds the settle at the sweep's own start: it
        // reads zero until the sweep begins, so the first measured block continues a
        // settled network instead of stepping into one. See the module docs for what the
        // version that settled at FIXED_DENSITY was really measuring.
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
/// Normalised against the signal and not against the run's own median, which was the
/// first attempt and was wrong: a target that leaves the tone otherwise untouched has a
/// tiny median, so dividing by it inflated that target's ratios and made the targets
/// incomparable — `lines` scored 222x partly for being clean between its steps. A
/// fraction of RMS is absolute, comparable, and the quantity audibility follows.
fn glitch(x: &[f32]) -> (f32, usize, usize) {
    // The exact recurrence for a sampled sinusoid, not a linear extrapolation. An LTI
    // network fed a sine puts out a sine at the same frequency, so this predicts a settled
    // output to numerical noise; linear extrapolation instead carries the sine's own
    // curvature, which at 1 kHz is a 2.8 % floor and buried the quieter targets.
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
        // A step of a per cent of the signal is about where a tick becomes audible on a
        // sustained tone; it is a threshold for counting, not a claim about hearing.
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

fn main() {
    println!("Density zippering per target, {TONE_HZ} Hz tone, {BLOCK}-sample blocks.");
    println!("Boundary error as a percentage of output RMS; steps counts boundaries over");
    println!("{THRESHOLD_PCT} %. One sweep of the whole axis in each case.\n");
    // The floor: the same network, same blocks, density never moving. Anything at this
    // level is the sine's own curvature and the measurement, not the control. It is also
    // where too short a settle would show first, since the fill is the only transient left.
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

    // Height says how bad; position says what kind. A target that quantises puts its
    // worst boundary at the same density however fast the sweep passes through it, which
    // is the same evidence rate-independence gives and localises the mechanism as well.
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
}
