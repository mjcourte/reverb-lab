//! What Input Focus does under Scatter, still and moving.
//!
//! Two questions, and the second only matters because of how the first turns out.
//!
//! Focus decides where the input enters: at zero it is spread over every line, at one it
//! goes into the first line of each ring. Under rings that is the difference between a wash
//! and a circulating delay, and `--bin topology` shows it plainly. Under Scatter there is
//! one ring, so full focus means one line of sixteen, and the question this bin exists for
//! is whether that is audible at all once the matrix has mixed it, or whether a Scatter
//! network simply erases where the energy came in.
//!
//! The second question is whether *moving* it is audible when standing still is not. These
//! are not the same measurement: a static injection pattern is a fixed colouration the ear
//! stops hearing, while a moving one is a time-varying one the ear is built to notice. A
//! control can fail the first and pass the second, and if it does, the answer is to modulate
//! it rather than to remove it.
//!
//! Tone-based, like `--bin matrixmod`, and for the same reason: an LTI reverb cannot change
//! a steady sine, so period spread is pitch wobble and envelope spread is movement without
//! it. The levels come from the same settled window, so they are comparable across rows.

use dsp_core::{DensitySpine, Fdn, StereoProcessor, Topology};

const CARRIER_HZ: f32 = 4_000.0;
const SR: f32 = 48_000.0;

struct Result {
    period_spread_cents: f32,
    envelope_spread_pct: f32,
    level: f32,
    /// How far the two outputs have parted, which is what a moving injection point should
    /// change even when the mono envelope does not.
    correlation: f32,
}

fn network(focus: f32) -> Fdn {
    let mut rev = Fdn::new(SR);
    let mut density_spine = DensitySpine::new(0.9);
    density_spine.set_max_lines(16);
    density_spine.apply_to(&mut rev);
    rev.set_topology(Topology::Scatter);
    rev.set_scatter(0.5);
    rev.set_t60(3.0);
    rev.set_damping_hz(14_000.0);
    rev.set_input_focus(focus);
    rev.prepare(SR, 512);
    rev
}

/// Run a settled tone through, sweeping focus by hand between blocks if asked.
fn measure(focus: f32, sweep: Option<(f32, f32)>) -> Result {
    let mut rev = network(focus);
    let block = 512usize;
    let secs = 24.0;
    let total = (SR * secs) as usize;
    let mut phase = 0.0f32;
    let step = 2.0 * std::f32::consts::PI * CARRIER_HZ / SR;

    let mut out_l = Vec::with_capacity(total);
    let mut out_r = Vec::with_capacity(total);
    let (mut l, mut r) = (vec![0.0f32; block], vec![0.0f32; block]);
    let (mut ol, mut or_) = (vec![0.0f32; block], vec![0.0f32; block]);
    let mut t = 0.0f32;
    while out_l.len() < total {
        // The sweep is applied at block rate, which is where a modulator would sit.
        if let Some((depth, rate_hz)) = sweep {
            let m = (std::f32::consts::TAU * rate_hz * t).sin();
            rev.set_input_focus((focus + depth * (0.5 + 0.5 * m)).clamp(0.0, 1.0));
        }
        for k in 0..block {
            l[k] = phase.sin();
            r[k] = l[k];
            phase += step;
            if phase > std::f32::consts::TAU {
                phase -= std::f32::consts::TAU;
            }
        }
        rev.process(&l, &r, &mut ol, &mut or_);
        out_l.extend_from_slice(&ol);
        out_r.extend_from_slice(&or_);
        t += block as f32 / SR;
    }

    let from = (SR * 4.0) as usize;
    let tail = &out_l[from..];
    let tail_r = &out_r[from..];

    let mut crossings = Vec::new();
    for k in 1..tail.len() {
        if tail[k - 1] <= 0.0 && tail[k] > 0.0 {
            let frac = -tail[k - 1] / (tail[k] - tail[k - 1]);
            crossings.push(k as f32 - 1.0 + frac);
        }
    }
    let periods: Vec<f32> = crossings.windows(2).map(|w| w[1] - w[0]).collect();
    let pmean = periods.iter().sum::<f32>() / periods.len().max(1) as f32;
    let pvar = periods
        .iter()
        .map(|p| (p - pmean) * (p - pmean))
        .sum::<f32>()
        / periods.len().max(1) as f32;
    let period_spread_cents = 1200.0 * (1.0 + pvar.sqrt() / pmean.max(1e-20)).log2();

    let win = (SR * 0.05) as usize;
    let env: Vec<f32> = tail
        .chunks(win)
        .filter(|c| c.len() == win)
        .map(|c| (c.iter().map(|x| x * x).sum::<f32>() / win as f32).sqrt())
        .collect();
    let emean = env.iter().sum::<f32>() / env.len() as f32;
    let evar = env.iter().map(|e| (e - emean) * (e - emean)).sum::<f32>() / env.len() as f32;

    // Pearson correlation of the two outputs over the settled window.
    let n = tail.len().min(tail_r.len()) as f32;
    let (ml, mr) = (tail.iter().sum::<f32>() / n, tail_r.iter().sum::<f32>() / n);
    let (mut num, mut dl, mut dr) = (0.0f32, 0.0f32, 0.0f32);
    for (a, b) in tail.iter().zip(tail_r.iter()) {
        let (x, y) = (a - ml, b - mr);
        num += x * y;
        dl += x * x;
        dr += y * y;
    }

    Result {
        period_spread_cents,
        envelope_spread_pct: evar.sqrt() / emean.max(1e-20) * 100.0,
        level: emean,
        correlation: num / (dl.sqrt() * dr.sqrt()).max(1e-20),
    }
}

fn main() {
    println!("A settled {CARRIER_HZ:.0} Hz tone through a 16-line Scatter network, T60 3 s.");
    println!("Period spread is pitch wobble; envelope spread is movement without it.\n");

    println!("Standing still: does where the input enters survive the matrix?\n");
    println!("    focus    pitch(cents)  envelope(%)   level     L/R corr");
    for focus in [0.0, 0.25, 0.5, 0.75, 1.0] {
        let r = measure(focus, None);
        println!(
            "    {focus:5.2}    {:9.3}    {:9.3}   {:8.5}   {:+.3}",
            r.period_spread_cents, r.envelope_spread_pct, r.level, r.correlation
        );
    }

    println!("\nMoving, unipolar from full spread: what a Distribution control would ship as.");
    println!("Focus rests at 0 and the depth is how far toward one line it reaches.\n");
    println!("    depth   rate     pitch(cents)  envelope(%)   level     L/R corr");
    for (depth, rate) in [
        (0.0, 0.0),
        (0.25, 0.3),
        (0.5, 0.3),
        (1.0, 0.3),
        (1.0, 1.5),
        (1.0, 6.0),
    ] {
        let sweep = (depth > 0.0).then_some((depth, rate));
        let r = measure(0.0, sweep);
        println!(
            "    {depth:5.2}   {rate:4.1}    {:9.3}    {:9.3}   {:8.5}   {:+.3}",
            r.period_spread_cents, r.envelope_spread_pct, r.level, r.correlation
        );
    }

    println!("\n  A control that is flat in the first table and not in the second is one to");
    println!("  modulate rather than one to remove.");
}
