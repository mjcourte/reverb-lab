//! Where does the character of a bucket-brigade chorus actually come from?
//!
//! Three candidates were on the table, and the folklore ranks them in the order this bin
//! is built to disagree with:
//!
//! * **The clock mapping.** A BBD has no read pointer, only a clock, and its delay is
//!   `tau = N / 2 f_clock`. So the LFO modulates the clock and the *time* moves as the
//!   reciprocal of it — further out than it moves in, for a symmetric swing.
//! * **Up/down rate asymmetry.** The CE-2's LFO is an RC triangle whose charge and
//!   discharge paths differ, which this project already models as `Lfo::set_skew` (R78).
//! * **Delay-time darkening.** The clock-coupled anti-alias filter, which
//!   `bbd_cutoff_hz` already has. Not measured here: it is a brightness claim and this
//!   bin only reads pitch.
//!
//! **The two pitch candidates are separable, and that is the whole design of this bin.**
//! Both of them make the sweep asymmetric, so "it sounds lopsided" cannot tell them apart.
//! What distinguishes them is *which* asymmetry:
//!
//! * A **skewed** LFO reaches the same two delay times as an unskewed one and takes
//!   different lengths of time getting between them. So the excursion is symmetric and the
//!   pitch deviation is not.
//! * A **clock-mapped** sweep reaches different delay times. So the excursion is
//!   asymmetric — and the pitch deviation, it turns out, is not.
//!
//! **That last clause is a retraction, and it is why this bin reads two figures instead of
//! one.** The clock mapping was expected to lean the pitch over as well, on the argument
//! that `d tau / dt` carries a factor of `1/(1 - delta m)^2` and that factor is larger on
//! the long side. It is — but the *peak* deviation does not happen on the long side. It
//! happens where `dm/dt` is largest, which is at `m = 0`, and `m = 0` is exactly where
//! that factor is one. Both crossings of zero, rising and falling, see a factor of one. So
//! the mapping moves where the sweep reaches and leaves the peak deviation where it was,
//! and the asymmetric *pitch* a bucket brigade is described by comes from the LFO's own
//! rise-and-fall asymmetry rather than from the clock.
//!
//! The mapping earns its place for a different reason, which the depth sweep below shows:
//! at the same nominal depth the long side reaches much further, so there is more total
//! pitch movement for the same setting. It is a depth effect, not a shape one.
//!
//! Reading both figures per setting says which mechanism is in play, rather than asking
//! whether the result is lopsided at all. Reading only the second one would have confirmed
//! the hypothesis by finding an asymmetry and not asking which kind. ADR-0012.
//!
//! Pitch is read the way `--bin cents` reads it — upward zero crossings of a settled tone,
//! no FFT — but per interval rather than over the whole window, because the quantity
//! wanted here is the *instantaneous* deviation at the extremes of the sweep and not its
//! average, which is zero by construction for any sweep that returns to where it started.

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
    /// Both asymmetries as ratios, which is the pair of numbers this bin exists to print.
    /// One is the position and the other is the velocity, and a mechanism shows in one or
    /// in both.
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
    // The read position per block, so the excursion is read from the thing itself rather
    // than recomputed from the parameters it was set from.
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
    // Over several periods rather than one: a single period at this carrier is 48
    // samples, and the crossing interpolation's own error is a sizeable share of the
    // deviation being chased at chorus depths. ADR-0012's rule, applied in the small.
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
    // The candidate this bin is built to rank against the mapping. Full skew, which is
    // further than any real RC network goes, so it is the most generous case for it.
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
