//! Two delays wired to each other's cross bus: does the share normalisation hold them?
//!
//! `--bin megacross` measured the obvious coupling — each engine's output into the other's
//! input — and found it diverging above about 0.4. A scalar added on top of loops that
//! already spend gain on feedback and four sends is element-wise control of a two-line
//! feedback matrix, which is what `fdn/mixer.rs` will not expose.
//!
//! [`Tap::cross`] is the other shape. It is weighed in the *same* sum as [`Tap::send`] and
//! the base read, so routing a tap out of its delay takes from what circulates there; and
//! what crosses joins the other delay's feedback write rather than its input, so it goes
//! round at Feedback once rather than twice. The pair's column sums are then still one and
//! the round trip is still Feedback, whatever the eight knobs say. That is a claim about a
//! structure, so it gets a sweep rather than an argument.
//!
//! The capture length is load-bearing; `--bin megacross` called a slow divergence stable
//! because the window ended before it cleared the threshold.

use dsp_core::controls::delay::DelaySetting;
use dsp_core::{StereoDelay, Tap};
use dsp_measure::echo_density;
use dsp_measure::SAMPLE_RATE as SR;

/// Long enough that a slow divergence has cleared the threshold.
const SECS: f32 = 12.0;
const BLOCK: usize = 64;

fn engine(time: f32, feedback: f32, send: f32, cross: f32, taps: usize) -> StereoDelay {
    let mut d = StereoDelay::new(SR, 3.0);
    let mut grid = [Tap::default(); 4];
    for (k, t) in grid.iter_mut().enumerate() {
        t.spacing = k as f32;
        t.gain = if k < taps { 1.0 } else { 0.0 };
        t.send = if k < taps { send } else { 0.0 };
        t.cross = if k < taps { cross } else { 0.0 };
        t.pan = if k % 2 == 0 { -0.6 } else { 0.6 };
    }
    DelaySetting {
        time_ms: (time, time),
        feedback: (feedback, feedback),
        damping_hz: 9_000.0,
        tap_count: taps,
        taps: grid,
        tap_spread: 1.0,
        ..DelaySetting::default()
    }
    .apply_to(&mut d);
    d
}

/// The Mega's own wiring: two engines, each reading what the other wrote last block.
fn render(cross: f32, feedback: f32, send: f32, taps: usize) -> Vec<f32> {
    let mut a = engine(290.0, feedback, send, cross, taps);
    let mut b = engine(410.0, feedback, send, cross, taps);

    let n = (SR * SECS) as usize;
    let mut out = Vec::with_capacity(n);
    let z = || vec![0.0f32; BLOCK];
    let (mut il, mut ir) = (z(), z());
    let (mut al, mut ar, mut bl, mut br) = (z(), z(), z(), z());
    let (mut xa, mut xa1, mut xb, mut xb1) = (z(), z(), z(), z());
    let (mut na, mut na1, mut nb, mut nb1) = (z(), z(), z(), z());

    let mut written = 0;
    while written < n {
        for (k, (l, r)) in il.iter_mut().zip(ir.iter_mut()).enumerate() {
            let imp = if written + k == 0 { 1.0 } else { 0.0 };
            *l = imp;
            *r = imp;
        }
        a.process_crossed(
            &il,
            &ir,
            Some((&xb, &xb1)),
            &mut al,
            &mut ar,
            Some((&mut na, &mut na1)),
        );
        b.process_crossed(
            &il,
            &ir,
            Some((&xa, &xa1)),
            &mut bl,
            &mut br,
            Some((&mut nb, &mut nb1)),
        );
        std::mem::swap(&mut xa, &mut na);
        std::mem::swap(&mut xa1, &mut na1);
        std::mem::swap(&mut xb, &mut nb);
        std::mem::swap(&mut xb1, &mut nb1);
        for k in 0..BLOCK {
            out.push((al[k] + bl[k] + ar[k] + br[k]) * 0.25);
        }
        written += BLOCK;
    }
    out.truncate(n);
    out
}

fn peak_density(ir: &[f32]) -> f32 {
    echo_density(ir, SR, 20.0, 10.0)
        .iter()
        .filter(|d| d.valid)
        .map(|d| d.normalised)
        .fold(0.0f32, f32::max)
}

fn runaway(ir: &[f32]) -> bool {
    ir.iter().any(|x| !x.is_finite() || x.abs() > 50.0)
}

fn main() {
    println!("Two engines at 290 and 410 ms, each tap's Cross weighed against its Send.");
    println!("Mixing is density >= 0.9. Capture {SECS} s.\n");

    for (taps, send) in [(2usize, 0.35f32), (4, 0.35), (4, 0.8)] {
        println!("--- {taps} taps per engine, send {send:.2} ---");
        println!("  feedback  cross   peak density   stable?");
        for feedback in [0.3f32, 0.7, 0.95, 1.5] {
            for cross in [0.0f32, 0.25, 0.5, 1.0] {
                let ir = render(cross, feedback, send, taps);
                println!(
                    "   {feedback:.2}     {cross:.2}      {:.3}         {}",
                    peak_density(&ir),
                    if runaway(&ir) { "RUNAWAY" } else { "yes" }
                );
            }
        }
        println!();
    }

    // Does it do anything? A control that is stable because it is inert is not a win.
    println!("--- is the control live, and is energy conserved? ---");
    println!("  cross   energy vs cross 0   largest difference");
    let base = render(0.0, 0.7, 0.5, 4);
    let base_e: f32 = base.iter().map(|x| x * x).sum();
    for cross in [0.25f32, 0.5, 0.75, 1.0] {
        let ir = render(cross, 0.7, 0.5, 4);
        let e: f32 = ir.iter().map(|x| x * x).sum();
        let diff = ir
            .iter()
            .zip(&base)
            .map(|(x, y)| (x - y).abs())
            .fold(0.0f32, f32::max);
        println!(
            "   {cross:.2}        {:.3}x              {diff:.6}",
            e / base_e
        );
    }
    println!();

    // The claim the structure rests on: routing moves the share, it does not make one.
    // Feedback below unity should be stable at every cross; at 1.5 the delay is already
    // self-oscillating by design and the cross cannot be blamed for it.
    println!("--- the sweep the guarantee has to survive ---");
    let mut bad = Vec::new();
    for feedback in [0.5f32, 0.9, 0.99] {
        for send in [0.0f32, 0.5, 1.0] {
            let mut cross = 0.0f32;
            while cross <= 1.0 {
                if runaway(&render(cross, feedback, send, 4)) {
                    bad.push((feedback, send, cross));
                    break;
                }
                cross += 0.1;
            }
        }
    }
    if bad.is_empty() {
        println!("  stable at every cross for feedback below unity, which is the claim");
    } else {
        for (f, s, c) in bad {
            println!("  diverges at feedback {f:.2}, send {s:.2}, cross {c:.2}");
        }
    }
}
