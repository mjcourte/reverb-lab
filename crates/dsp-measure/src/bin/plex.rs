//! Does the network keep the image moving, where the delay's repeats pin? (R72)
//!
//! The delay's own answer is in `taps`: with the loop running, the stereo balance of
//! successive arrivals reads +1.00, -0.48, -0.15, -0.15, -0.15 and never moves again,
//! because this engine recirculates the base tap alone
//! (`dsp-core/src/primitives/multitap/README.md`) so the circulating
//! signal is a fixed mixture that only decays. R72's last question is whether the FDN,
//! which re-mixes everything it circulates, does better at the plex end of the density
//! axis — and whether R27's interior taps change it.
//!
//! **The metric is per arrival, not per window.** A 50 ms window is coarser than one
//! arrival at these delay lengths, so it averages away the alternation it is meant to
//! measure; a first attempt at this did exactly that and reported a settled image at
//! every setting. Arrivals are found as local maxima and weighed as the signed area over
//! a window around each, per channel, combined as a magnitude — the same reasoning as
//! `taps`, where the peak understates a fractional arrival and the energy mis-weights it,
//! and only the area is both preserved by the interpolation kernel and pan-invariant.

use dsp_core::{DensitySpine, Fdn, Reverb, Topology};
use dsp_measure::SAMPLE_RATE as SR;

struct Arrival {
    ms: f32,
    balance: f32,
}

/// Arrivals in one impulse response, with the stereo balance of each.
///
/// `balance` is +1 hard right and -1 hard left, matching `taps`.
fn arrivals(density: f32, focus: f32, taps: f32, size: f32, secs: f32) -> Vec<Arrival> {
    let mut rev = Fdn::new(SR);
    let mut spine = DensitySpine::new(density);
    spine.set_max_lines(4);
    spine.apply_to(&mut rev);
    // One ring, so energy walks the lines and the pan pattern is what it walks through.
    rev.set_topology(Topology::PingPong);
    rev.set_ring_amount(1.0);
    rev.set_t60(2.0);
    rev.set_damping_hz(12_000.0);
    rev.set_size(size);
    rev.set_input_focus(focus);
    rev.set_interior_taps(taps);

    let n = (SR * secs) as usize;
    let mut input = vec![0.0f32; n];
    input[0] = 1.0;
    let (mut left, mut right) = (vec![0.0f32; n], vec![0.0f32; n]);
    let mut at = 0;
    let (mut bl, mut br) = ([0.0f32; 64], [0.0f32; 64]);
    for chunk in input.chunks(64) {
        let count = chunk.len();
        rev.process(chunk, chunk, &mut bl[..count], &mut br[..count]);
        left[at..at + count].copy_from_slice(&bl[..count]);
        right[at..at + count].copy_from_slice(&br[..count]);
        at += count;
    }

    let peak = left
        .iter()
        .zip(right.iter())
        .map(|(l, r)| l.abs() + r.abs())
        .fold(0.0f32, f32::max);
    // Relative to the response's own peak: the network normalises by line count, so an
    // absolute floor would find a different number of arrivals at every setting and the
    // comparison would be between different thresholds rather than between settings.
    let floor = 0.02 * peak;
    let guard = (1e-3 * SR) as usize;

    let mut found: Vec<Arrival> = Vec::new();
    let mut last = 0usize;
    for k in 1..n - 1 {
        let mag = left[k].abs() + right[k].abs();
        if mag < floor {
            continue;
        }
        let rising = mag >= left[k - 1].abs() + right[k - 1].abs();
        let falling = mag > left[k + 1].abs() + right[k + 1].abs();
        if rising && falling && (found.is_empty() || k - last > guard) {
            let lo = k.saturating_sub(guard);
            let hi = (k + guard).min(n - 1);
            let (mut sum_l, mut sum_r) = (0.0f32, 0.0f32);
            for i in lo..=hi {
                sum_l += left[i];
                sum_r += right[i];
            }
            let (al, ar) = (sum_l.abs(), sum_r.abs());
            found.push(Arrival {
                ms: k as f32 * 1e3 / SR,
                balance: if al + ar > 0.0 {
                    (ar - al) / (ar + al)
                } else {
                    0.0
                },
            });
            last = k;
        }
    }
    found
}

/// How much the image moves over the first arrivals: mean absolute balance, and how
/// often successive arrivals land on opposite sides of centre.
fn movement(found: &[Arrival], take: usize) -> (f32, usize, usize) {
    let head: Vec<f32> = found.iter().take(take).map(|a| a.balance).collect();
    let mean = head.iter().map(|b| b.abs()).sum::<f32>() / head.len().max(1) as f32;
    let crossings = head
        .windows(2)
        .filter(|p| p[0] * p[1] < 0.0 && p[0].abs() > 0.2 && p[1].abs() > 0.2)
        .count();
    (mean, crossings, head.len())
}

fn main() {
    const TAKE: usize = 12;
    const SIZES: [f32; 3] = [0.9, 1.1, 1.35];
    println!("arrival-by-arrival stereo balance, four lines, one ring, ring amount 1.0");
    println!("balance is +1 hard right, -1 hard left; crossings are side changes among the");
    println!("first {TAKE} arrivals, counting only those clear of centre.\n");

    for density in [0.22f32, 0.35] {
        for focus in [0.0f32, 1.0] {
            for taps in [0.0f32, 1.0] {
                let mut line = format!("  dens {density:.2} focus {focus:.1} taps {taps:.1}:");
                let (mut mean_sum, mut cross_sum, mut count_sum) = (0.0f32, 0usize, 0usize);
                for &size in &SIZES {
                    let found = arrivals(density, focus, taps, size, 1.0);
                    let (mean, crossings, count) = movement(&found, TAKE);
                    mean_sum += mean / SIZES.len() as f32;
                    cross_sum += crossings;
                    count_sum += count;
                }
                line.push_str(&format!(
                    " mean |balance| {mean_sum:.2}, {cross_sum} crossings over {count_sum} arrivals"
                ));
                println!("{line}");
            }
        }
    }

    println!("\n  one response in full, density 0.22, focus 1.0, size 1.1:");
    for taps in [0.0f32, 1.0] {
        let found = arrivals(0.22, 1.0, taps, 1.1, 1.0);
        print!("    taps {taps:.1}: ");
        for a in found.iter().take(TAKE) {
            print!("{:.0}ms{:+.2}  ", a.ms, a.balance);
        }
        println!();
    }
}
