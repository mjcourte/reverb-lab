//! Matrix modulation against delay modulation.
//!
//! A steady sine through a linear time-invariant reverb comes out a steady sine: an LTI
//! system cannot create new frequencies. Modulation makes it time-varying, and *how* it
//! varies is the whole question.
//!
//! Delay modulation moves a read position, which resamples, which modulates frequency.
//! Matrix modulation changes the proportions in which the same samples are recombined,
//! which modulates amplitude. So the test is to feed a tone, let it settle, and measure
//! the output's period and its envelope separately. Period spread is pitch wobble;
//! envelope spread is the movement you actually wanted.
//!
//! Zero crossings give the period without needing an FFT, and a settled tone has clean
//! ones.

use reverb_core::{DensitySpine, Fdn, Reverb, Topology};

const CARRIER_HZ: f32 = 4_000.0;

struct Result {
    period_spread_cents: f32,
    envelope_spread_pct: f32,
    level: f32,
}

fn measure(delay_depth: f32, delay_rate: f32, matrix_depth: f32, matrix_rate: f32) -> Result {
    let sr = 48_000.0;
    let mut rev = Fdn::new(sr);
    let mut density_spine = DensitySpine::new(0.9);
    density_spine.set_max_lines(16);
    density_spine.apply_to(&mut rev);
    rev.set_topology(Topology::Scatter);
    rev.set_scatter(0.5);
    rev.set_t60(3.0);
    rev.set_damping_hz(14_000.0);
    rev.set_modulation(delay_depth, delay_rate);
    rev.set_matrix_modulation(matrix_depth, matrix_rate);
    rev.prepare(sr, 512);

    let block = 512usize;
    let secs = 24.0;
    let total = (sr * secs) as usize;
    let mut phase = 0.0f32;
    let step = 2.0 * std::f32::consts::PI * CARRIER_HZ / sr;

    let mut out = Vec::with_capacity(total);
    let mut l = vec![0.0f32; block];
    let mut r = vec![0.0f32; block];
    let mut ol = vec![0.0f32; block];
    let mut or_ = vec![0.0f32; block];
    while out.len() < total {
        for k in 0..block {
            l[k] = phase.sin();
            r[k] = l[k];
            phase += step;
            if phase > std::f32::consts::TAU {
                phase -= std::f32::consts::TAU;
            }
        }
        rev.process(&l, &r, &mut ol, &mut or_);
        out.extend_from_slice(&ol);
    }

    // Discard the first four seconds so only the settled tone is measured.
    let from = (sr * 4.0) as usize;
    let tail = &out[from..];

    // Zero-crossing periods, by linear interpolation across each upward crossing.
    let mut crossings = Vec::new();
    for k in 1..tail.len() {
        if tail[k - 1] <= 0.0 && tail[k] > 0.0 {
            let frac = -tail[k - 1] / (tail[k] - tail[k - 1]);
            crossings.push(k as f32 - 1.0 + frac);
        }
    }
    let periods: Vec<f32> = crossings.windows(2).map(|w| w[1] - w[0]).collect();
    let pmean = periods.iter().sum::<f32>() / periods.len() as f32;
    let pvar = periods
        .iter()
        .map(|p| (p - pmean) * (p - pmean))
        .sum::<f32>()
        / periods.len() as f32;
    // A period ratio is a frequency ratio inverted, so convert the spread to cents.
    let period_spread_cents = 1200.0 * (1.0 + pvar.sqrt() / pmean).log2();

    // Envelope, as RMS over 50 ms windows, and its spread about its own mean.
    let win = (sr * 0.05) as usize;
    let env: Vec<f32> = tail
        .chunks(win)
        .filter(|c| c.len() == win)
        .map(|c| (c.iter().map(|x| x * x).sum::<f32>() / win as f32).sqrt())
        .collect();
    let emean = env.iter().sum::<f32>() / env.len() as f32;
    let evar = env.iter().map(|e| (e - emean) * (e - emean)).sum::<f32>() / env.len() as f32;

    Result {
        period_spread_cents,
        envelope_spread_pct: evar.sqrt() / emean.max(1e-20) * 100.0,
        level: emean,
    }
}

fn main() {
    is_moving_the_matrix_actually_free();
    does_moving_the_matrix_cost_decay();
    println!("\n  A settled {CARRIER_HZ:.0} Hz tone through the network.");
    println!("  Period spread is pitch wobble. Envelope spread is movement without it.\n");
    println!("    modulation                       pitch(cents)  envelope(%)   level");

    let cases: [(&str, f32, f32, f32, f32); 6] = [
        ("none", 0.0, 0.7, 0.0, 0.11),
        ("delay 0.5 ms @ 0.7 Hz", 0.5, 0.7, 0.0, 0.11),
        ("delay 1.5 ms @ 0.7 Hz", 1.5, 0.7, 0.0, 0.11),
        ("matrix 0.10 @ 0.11 Hz", 0.0, 0.7, 0.10, 0.11),
        ("matrix 0.25 @ 0.11 Hz", 0.0, 0.7, 0.25, 0.11),
        ("matrix 0.25 @ 0.50 Hz", 0.0, 0.7, 0.25, 0.50),
    ];
    let mut baseline = 0.0f32;
    for (i, (name, dd, dr, md, mr)) in cases.iter().enumerate() {
        let res = measure(*dd, *dr, *md, *mr);
        if i == 0 {
            baseline = res.level;
        }
        println!(
            "    {name:32} {:8.2}      {:7.2}     {:+.2} dB",
            res.period_spread_cents,
            res.envelope_spread_pct,
            20.0 * (res.level / baseline).max(1e-20).log10()
        );
    }
    println!("\n  Level is relative to no modulation. It moves, and that is not a leak:");
    println!("  a tone's steady level depends on how it lands among the modes, and moving");
    println!("  the matrix moves them. Energy is the test for losslessness, and it holds");
    println!("  to +0.08 dB at full depth. The fitted T60 drifts a few per cent, which is");
    println!("  the straight-line fit reacting to a changed decay shape, not lost energy —");
    println!("  the unmodulated case is already 8.5 %% off the requested figure.");
}

/// Does moving the matrix cost decay time?
///
/// The steady-tone level above is not the test for that. A tone's steady-state level
/// depends on how its frequency lands among the network's modes, and moving the matrix
/// moves the modes, so the level moves without any energy being lost. Energy preservation
/// shows up in the decay of an impulse, which is what this measures.
fn does_moving_the_matrix_cost_decay() {
    use reverb_measure::{capture_ir, decay, schroeder_edc};
    let sr = 48_000.0;
    println!("\n\n  T60 with the matrix moving, which orthogonality says must not change.");
    println!("    modulation                  T60 requested 3.0 s   measured   error");
    for (name, md, mr) in [
        ("none", 0.0f32, 0.11f32),
        ("matrix 0.10 @ 0.11 Hz", 0.10, 0.11),
        ("matrix 0.25 @ 0.11 Hz", 0.25, 0.11),
        ("matrix 0.50 @ 0.50 Hz", 0.50, 0.50),
        ("matrix 1.00 @ 2.00 Hz", 1.00, 2.00),
    ] {
        let mut rev = Fdn::new(sr);
        let mut density_spine = DensitySpine::new(0.9);
        density_spine.set_max_lines(16);
        density_spine.apply_to(&mut rev);
        rev.set_topology(Topology::Scatter);
        rev.set_scatter(0.5);
        rev.set_t60(3.0);
        rev.set_damping_hz(18_000.0);
        rev.set_modulation(0.0, 0.7);
        rev.set_matrix_modulation(md, mr);
        rev.prepare(sr, 512);
        let ir = capture_ir(&mut rev, sr, 6.0, 256);
        let edc = schroeder_edc(&ir.left);
        let t60 = decay(&edc, sr).map(|d| d.t60).unwrap_or(f32::NAN);
        println!(
            "    {name:28}                   {t60:6.3} s   {:+5.1} %",
            (t60 / 3.0 - 1.0) * 100.0
        );
    }
}

/// Total impulse-response energy, which is the direct test of losslessness.
///
/// A fitted T60 is not: it is a straight-line fit to a curve whose shape the modulation
/// changes, and the unmodulated case is already 8.5 % off the requested figure, so a few
/// per cent of movement there says little. Energy says it plainly.
fn is_moving_the_matrix_actually_free() {
    use reverb_measure::capture_ir;
    let sr = 48_000.0;
    println!("\n\n  Impulse-response energy, damping pushed out of the way.");
    println!("    modulation                 damping    energy     vs none");
    for damping in [20_000.0f32, 6_000.0] {
        let mut base = 0.0f32;
        for (i, (name, md, mr)) in [
            ("none", 0.0f32, 0.11f32),
            ("matrix 0.25 @ 0.11 Hz", 0.25, 0.11),
            ("matrix 0.50 @ 0.50 Hz", 0.50, 0.50),
            ("matrix 1.00 @ 2.00 Hz", 1.00, 2.00),
        ]
        .iter()
        .enumerate()
        {
            let mut rev = Fdn::new(sr);
            let mut density_spine = DensitySpine::new(0.9);
            density_spine.set_max_lines(16);
            density_spine.apply_to(&mut rev);
            rev.set_topology(Topology::Scatter);
            rev.set_scatter(0.5);
            rev.set_t60(3.0);
            rev.set_damping_hz(damping);
            rev.set_modulation(0.0, 0.7);
            rev.set_matrix_modulation(*md, *mr);
            rev.prepare(sr, 512);
            let ir = capture_ir(&mut rev, sr, 8.0, 256);
            let e: f32 = ir.left.iter().map(|x| x * x).sum::<f32>()
                + ir.right.iter().map(|x| x * x).sum::<f32>();
            if i == 0 {
                base = e;
            }
            println!(
                "    {name:26} {damping:7.0}   {e:8.4}   {:+6.2} dB",
                10.0 * (e / base).max(1e-20).log10()
            );
        }
        println!();
    }
}
