//! Does cross-feeding the Mega's two engines reach a delay, or a reverb?
//!
//! The Dual Delay cross-feeds its two lines and stays a delay. This asks whether the same
//! move between two *tap grids* stays one, by the criterion `--bin diffusers` uses: a
//! structure has stopped being a delay when its echo density reaches the 0.9 a Gaussian
//! tail gives, because at that point the arrivals are no longer countable.
//!
//! The capture length is load-bearing. At four seconds the table said cross 0.75 was fine;
//! at eight it says that setting diverges and had only been climbing slowly. Any claim of
//! stability from this bin is a claim about the window it was taken in.

use dsp_core::controls::delay::DelaySetting;
use dsp_core::{StereoDelay, Tap};
use dsp_measure::echo_density;
use dsp_measure::SAMPLE_RATE as SR;

/// Two tap engines in parallel, optionally feeding each other's input.
///
/// The cross path is a block boundary late, which is what a plugin can actually do with two
/// separate `StereoDelay`s — a sample-accurate cross would need them to be one object, and
/// that object is the FDN this project already has.
fn render(cross: f32, feedback: f32, taps_each: usize, secs: f32) -> Vec<f32> {
    let mut a = StereoDelay::new(SR, 3.0);
    let mut b = StereoDelay::new(SR, 3.0);

    let grid = |n: usize| {
        let mut taps = [Tap::default(); 4];
        for (k, t) in taps.iter_mut().enumerate() {
            t.spacing = k as f32;
            t.gain = if k < n { 1.0 } else { 0.0 };
            t.send = if k < n { 0.35 } else { 0.0 };
            t.pan = if k % 2 == 0 { -0.6 } else { 0.6 };
        }
        taps
    };

    for (d, time) in [(&mut a, 290.0f32), (&mut b, 410.0f32)] {
        DelaySetting {
            time_ms: (time, time),
            feedback: (feedback, feedback),
            damping_hz: 9_000.0,
            tap_count: taps_each,
            taps: grid(taps_each),
            tap_spread: 1.0,
            ..DelaySetting::default()
        }
        .apply_to(d);
    }

    let n = (SR * secs) as usize;
    let block = 64;
    let mut out = Vec::with_capacity(n);
    let (mut fa, mut fb) = (vec![0.0f32; block], vec![0.0f32; block]);
    let (mut al, mut ar) = (vec![0.0f32; block], vec![0.0f32; block]);
    let (mut bl, mut br) = (vec![0.0f32; block], vec![0.0f32; block]);
    // What each engine fed the other on the previous block.
    let (mut from_a, mut from_b) = (vec![0.0f32; block], vec![0.0f32; block]);

    let mut written = 0;
    while written < n {
        for k in 0..block {
            let imp = if written + k == 0 { 1.0 } else { 0.0 };
            fa[k] = imp + cross * from_b[k];
            fb[k] = imp + cross * from_a[k];
        }
        a.process(&fa, &fa, &mut al, &mut ar);
        b.process(&fb, &fb, &mut bl, &mut br);
        for k in 0..block {
            from_a[k] = (al[k] + ar[k]) * 0.5;
            from_b[k] = (bl[k] + br[k]) * 0.5;
            out.push((al[k] + bl[k] + ar[k] + br[k]) * 0.25);
        }
        written += block;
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

fn knee() {
    println!("--- where it runs away: 4 taps, send 0.35 each ---");
    println!("  feedback   highest stable cross");
    for feedback in [0.3f32, 0.5, 0.7, 0.9] {
        let mut highest = 0.0f32;
        let mut c = 0.0f32;
        while c <= 1.0 {
            let ir = render(c, feedback, 4, 6.0);
            let ok = ir.iter().all(|x| x.is_finite() && x.abs() <= 50.0);
            if ok {
                highest = c;
            } else {
                break;
            }
            c += 0.02;
        }
        println!("   {feedback:.2}        {highest:.2}");
    }
    println!();
}

fn main() {
    knee();
    println!("Two tap engines at 290 and 410 ms, impulse in, 4 s of tail.");
    println!("Mixing is density >= 0.9: the point arrivals stop being countable.\n");

    for taps_each in [1usize, 2, 4] {
        println!("--- {taps_each} tap(s) per engine ---");
        println!("  feedback  cross   peak density   mixes?");
        for feedback in [0.3f32, 0.5, 0.7] {
            for cross in [0.0f32, 0.25, 0.5, 0.75, 1.0] {
                let ir = render(cross, feedback, taps_each, 8.0);
                let d = peak_density(&ir);
                let blew_up = ir.iter().any(|x| !x.is_finite() || x.abs() > 50.0);
                println!(
                    "   {feedback:.2}     {cross:.2}      {d:.3}         {}",
                    if blew_up {
                        "RUNAWAY"
                    } else if d >= 0.9 {
                        "yes"
                    } else {
                        "no"
                    }
                );
            }
        }
        println!();
    }
}
