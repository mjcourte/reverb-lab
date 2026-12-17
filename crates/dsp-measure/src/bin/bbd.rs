//! Where does the character of a bucket-brigade chorus actually come from?
//!
//! Two candidates make the pitch sweep asymmetric, so "it sounds lopsided" cannot tell
//! them apart. What distinguishes them is which asymmetry:
//!
//! * A skewed LFO, the CE-2's RC triangle, reaches the same two delay times as an unskewed
//!   one and takes different lengths of time getting between them, so the excursion is
//!   symmetric and the pitch deviation is not.
//! * A clock-mapped sweep reaches different delay times, so the excursion is asymmetric
//!   and the peak pitch deviation is not
//!   (`dsp-core/src/primitives/README.md`, and the retraction beside it).
//!
//! So the bin prints both ratios per setting, position and velocity, and a mechanism shows
//! in one or in both. Reading only whether the result is lopsided would confirm the
//! hypothesis by finding an asymmetry of the wrong kind (ADR-0012).
//!
//! The clock-coupled anti-alias filter is the third candidate and is not measured here,
//! being a brightness claim where this reads pitch alone (`--bin character`).
//!
//! Pitch is read as `--bin cents` reads it, from upward zero crossings of a settled tone,
//! but per interval rather than over the window: what is wanted is the instantaneous
//! deviation at the extremes, and the average is zero for any sweep that returns.

use dsp_core::{LfoShape, ModMapping, StereoDelay};
use dsp_measure::SAMPLE_RATE as SR;

/// High enough that one cycle is a short time next to the sweep, so an interval between
/// crossings reads as an instantaneous pitch rather than an average over the sweep.
const CARRIER: f32 = 1_000.0;
/// The delay time every setting is centred on, in milliseconds. A chorus, not a flange:
/// the flange end of the range is where the floor clamp starts deciding things.
const CENTRE_MS: f32 = 14.0;
const RATE_HZ: f32 = 0.8;
/// Long enough to hold several cycles after the start is discarded.
const SECS: f32 = 12.0;

struct Reading {
    /// Delay excursion away from the centre, in milliseconds, out and back.
    out_ms: f32,
    back_ms: f32,
    /// Pitch deviation at the extremes, in cents. Flat while the delay lengthens.
    flat_cents: f32,
    sharp_cents: f32,
}

impl Reading {
    /// Both asymmetries as ratios: position and velocity.
    fn excursion_ratio(&self) -> f32 {
        self.out_ms / self.back_ms.max(1e-9)
    }

    fn deviation_ratio(&self) -> f32 {
        self.flat_cents / self.sharp_cents.max(1e-9)
    }
}

fn measure(mapping: ModMapping, depth_ms: f32, skew: f32, shape: LfoShape) -> Reading {
    let mut d = StereoDelay::new(SR, 0.2);
    d.set_times_ms(CENTRE_MS, CENTRE_MS);
    d.snap_times();
    d.set_feedback(0.0);
    d.set_damping_hz(20_000.0);
    d.set_mod_mapping(mapping);
    d.set_modulation(depth_ms, RATE_HZ, shape, 0.0);
    d.set_mod_skew(skew);

    let block = 64usize;
    let total = (SR * SECS) as usize;
    let mut phase = 0.0f32;
    let step = core::f32::consts::TAU * CARRIER / SR;
    let (mut il, mut ir) = (vec![0.0f32; block], vec![0.0f32; block]);
    let (mut ol, mut or_) = (vec![0.0f32; block], vec![0.0f32; block]);

    let mut wet: Vec<f32> = Vec::with_capacity(total);
    // The read position per block, so the excursion comes from the delay rather than from
    // the parameters it was set from.
    let mut reads: Vec<f32> = Vec::with_capacity(total / block);
    while wet.len() < total {
        for k in 0..block {
            il[k] = phase.sin();
            ir[k] = il[k];
            phase += step;
            if phase > core::f32::consts::TAU {
                phase -= core::f32::consts::TAU;
            }
        }
        d.process(&il, &ir, &mut ol, &mut or_);
        wet.extend_from_slice(&ol);
        reads.push(d.last_delays()[0]);
    }

    // Discard the first second: the line has to fill and the sweep has to settle.
    let skip_blocks = (SR as usize / block).min(reads.len());
    let settled = &reads[skip_blocks..];
    let centre = CENTRE_MS * 1e-3 * SR;
    let longest = settled.iter().copied().fold(f32::MIN, f32::max);
    let shortest = settled.iter().copied().fold(f32::MAX, f32::min);

    // Instantaneous cents, interval by interval.
    let from = SR as usize;
    let tone = &wet[from..];
    let mut crossings = Vec::new();
    for k in 1..tone.len() {
        if tone[k - 1] <= 0.0 && tone[k] > 0.0 {
            let frac = -tone[k - 1] / (tone[k] - tone[k - 1]);
            crossings.push(k as f32 - 1.0 + frac);
        }
    }
    let mut flat = 0.0f32;
    let mut sharp = 0.0f32;
    // Over several periods: one period at this carrier is 48 samples, and the crossing
    // interpolation's own error is a sizeable share of the deviation at chorus depths.
    const SPAN: usize = 16;
    for w in crossings.windows(SPAN + 1) {
        let period = (w[SPAN] - w[0]) / SPAN as f32;
        let cents = 1200.0 * ((SR / period) / CARRIER).log2();
        // A lengthening delay is a falling pitch, which is the negative side here.
        flat = flat.max(-cents);
        sharp = sharp.max(cents);
    }

    Reading {
        out_ms: (longest - centre) / SR * 1000.0,
        back_ms: (centre - shortest) / SR * 1000.0,
        flat_cents: flat,
        sharp_cents: sharp,
    }
}

fn main() {
    println!("BBD character: which asymmetry, and how much of it");
    println!(
        "centre {CENTRE_MS} ms, rate {RATE_HZ} Hz, carrier {CARRIER} Hz, wet only, no feedback\n"
    );

    println!("Excursion is where the sweep reaches; deviation is how fast it gets there.");
    println!("A mechanism that only bends time shows in the second column pair alone.\n");
    println!(
        "{:<26} {:>8} {:>8} {:>7}   {:>7} {:>7} {:>7}",
        "setting", "out ms", "back ms", "ratio", "flat c", "sharp c", "ratio"
    );

    let depths = [0.04f32, 0.11, 0.25, 0.40];
    let mut rows: Vec<(String, Reading)> = Vec::new();

    for frac in depths {
        let depth = frac * CENTRE_MS;
        rows.push((
            format!("linear, {:.0}% depth", frac * 100.0),
            measure(ModMapping::Linear, depth, 0.0, LfoShape::Sine),
        ));
    }
    for frac in depths {
        let depth = frac * CENTRE_MS;
        rows.push((
            format!("clock, {:.0}% depth", frac * 100.0),
            measure(ModMapping::Clock, depth, 0.0, LfoShape::Sine),
        ));
    }
    // Full skew, further than any real RC network goes, so it is the mapping's most
    // generous rival.
    for skew in [0.5f32, 1.0] {
        rows.push((
            format!("linear, 11% depth, skew {skew}"),
            measure(ModMapping::Linear, 0.11 * CENTRE_MS, skew, LfoShape::Sine),
        ));
    }
    rows.push((
        "clock, 11%, skew 1".to_string(),
        measure(ModMapping::Clock, 0.11 * CENTRE_MS, 1.0, LfoShape::Sine),
    ));

    for (name, r) in &rows {
        println!(
            "{:<26} {:>8.3} {:>8.3} {:>7.3}   {:>7.2} {:>7.2} {:>7.3}",
            name,
            r.out_ms,
            r.back_ms,
            r.excursion_ratio(),
            r.flat_cents,
            r.sharp_cents,
            r.deviation_ratio()
        );
    }
}
