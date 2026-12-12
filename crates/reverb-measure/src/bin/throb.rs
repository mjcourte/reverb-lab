//! Envelope fluctuation in the tail: "throbbing".
//!
//! Distinct from the per-band peakiness `ringing` measures. That asks whether some
//! frequencies ring longer than others, and found the network already as smooth as ideal
//! noise. This asks whether the tail's *level* wobbles over time, which is a temporal
//! property no spectral measure can see.
//!
//! Method: short-window RMS, the exponential decay removed by a running median in the log
//! domain, then the coefficient of variation of what is left. Calibrated against
//! exponentially-decaying Gaussian noise, because a diffuse tail is a random field and
//! fluctuates on its own — without the reference there is no way to tell an excessive
//! wobble from the irreducible one.

use reverb_core::{DensitySpine, Fdn, Reverb};
use reverb_measure::capture_ir;

const WINDOW_MS: f32 = 20.0;
/// Median window, in envelope frames: wide enough to be the decay trend, not the wobble.
const TREND_FRAMES: usize = 25;

fn throb(signal: &[f32], sr: f32, from_s: f32, to_s: f32) -> f32 {
    let win = (WINDOW_MS * 1e-3 * sr) as usize;
    let (a, b) = (
        (from_s * sr) as usize,
        ((to_s * sr) as usize).min(signal.len()),
    );
    let mut env = Vec::new();
    let mut k = a;
    while k + win <= b {
        let e: f32 = signal[k..k + win].iter().map(|x| x * x).sum();
        // Log domain, so removing an exponential decay is removing a straight line.
        env.push((e / win as f32).max(1e-20).ln());
        k += win;
    }
    if env.len() < TREND_FRAMES * 2 {
        return f32::NAN;
    }
    // Running median as the trend, so a few loud frames cannot drag it.
    let mut residual = Vec::with_capacity(env.len());
    for i in 0..env.len() {
        let lo = i.saturating_sub(TREND_FRAMES / 2);
        let hi = (i + TREND_FRAMES / 2 + 1).min(env.len());
        let mut w: Vec<f32> = env[lo..hi].to_vec();
        w.sort_by(|x, y| x.partial_cmp(y).unwrap());
        residual.push(env[i] - w[w.len() / 2]);
    }
    // Spread of the log residual, converted to a percentage of level.
    let mean = residual.iter().sum::<f32>() / residual.len() as f32;
    let var = residual
        .iter()
        .map(|r| (r - mean) * (r - mean))
        .sum::<f32>()
        / residual.len() as f32;
    // Half the log-energy spread is the amplitude spread.
    (var.sqrt() * 0.5).exp_m1() * 100.0
}

/// An ideally diffuse tail: Gaussian noise with the same exponential decay.
fn reference(sr: f32, secs: f32, t60: f32) -> Vec<f32> {
    let n = (sr * secs) as usize;
    let mut state = 0x5eed_1234u32;
    let mut out = Vec::with_capacity(n);
    for k in 0..n {
        // Irwin-Hall: twelve uniforms sum to very nearly Gaussian.
        let mut s = 0.0f32;
        for _ in 0..12 {
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            s += (state >> 8) as f32 / 16_777_216.0 - 0.5;
        }
        let t = k as f32 / sr;
        out.push(s * 10f32.powf(-3.0 * t / t60));
    }
    out
}

fn cathedral(mod_depth: f32, mod_rate: f32, damping: f32, sr: f32) -> Fdn {
    let mut rev = Fdn::new(sr);
    let mut density_spine = DensitySpine::new(0.95);
    density_spine.set_max_lines(16);
    density_spine.apply_to(&mut rev);
    rev.set_size(2.0);
    rev.set_t60(6.0);
    rev.set_damping_hz(damping);
    rev.set_bass_multiply(1.6);
    rev.set_lf_crossover_hz(300.0);
    rev.set_modulation(mod_depth, mod_rate);
    rev.prepare(sr, 512);
    rev
}

fn main() {
    landmarks_before_and_after();
    cathedral_versus_cloud();
    darkness_inside_versus_outside();
    let sr = 48_000.0;
    let secs = 8.0;

    let r = reference(sr, secs, 6.0);
    let ideal = throb(&r, sr, 1.0, 5.0);
    println!("\n  Cathedral: envelope fluctuation in the tail, 1-5 s.");
    println!("  An ideally diffuse tail of the same decay reads {ideal:.1} %.\n");

    println!("  Modulation depth, at the shipped 0.7 Hz rate:");
    println!("    depth(ms)   throb%   vs ideal");
    for depth in [0.0f32, 0.0375, 0.15, 0.35, 0.5, 1.0] {
        let mut rev = cathedral(depth, 0.7, 2_500.0, sr);
        let ir = capture_ir(&mut rev, sr, secs, 256);
        let t = throb(&ir.left, sr, 1.0, 5.0);
        println!("    {depth:9.4}   {t:6.1}   {:+6.1}", t - ideal);
    }

    println!("\n  Modulation rate, at the shipped 0.5 ms depth:");
    println!("    rate(Hz)    throb%   vs ideal");
    for rate in [0.07f32, 0.2, 0.7, 2.0, 5.0] {
        let mut rev = cathedral(0.5, rate, 2_500.0, sr);
        let ir = capture_ir(&mut rev, sr, secs, 256);
        let t = throb(&ir.left, sr, 1.0, 5.0);
        println!("    {rate:8.2}    {t:6.1}   {:+6.1}", t - ideal);
    }

    println!("\n  Damping, with modulation off, to separate darkness from wobble:");
    println!("    damping(Hz) throb%   vs ideal");
    for d in [2_500.0f32, 5_000.0, 9_000.0, 18_000.0] {
        let mut rev = cathedral(0.0, 0.7, d, sr);
        let ir = capture_ir(&mut rev, sr, secs, 256);
        let t = throb(&ir.left, sr, 1.0, 5.0);
        println!("    {d:9.0}   {t:6.1}   {:+6.1}", t - ideal);
    }
}

/// One-pole low-pass, to stand in for the plugin's post filter.
fn post_lp(signal: &[f32], sr: f32, hz: f32) -> Vec<f32> {
    let a = (-2.0 * std::f32::consts::PI * hz / sr).exp();
    let mut y = 0.0f32;
    signal
        .iter()
        .map(|&x| {
            y = x * (1.0 - a) + y * a;
            y
        })
        .collect()
}

/// Energy-weighted mean frequency, as a stand-in for perceived brightness.
fn centroid(signal: &[f32], sr: f32) -> f32 {
    // Crude but adequate: compare zero-crossing-ish energy in two halves via a split
    // filter, which is enough to say whether two tails are equally dark.
    let hi: Vec<f32> = signal
        .iter()
        .zip(post_lp(signal, sr, 1_000.0))
        .map(|(x, l)| x - l)
        .collect();
    let eh: f32 = hi.iter().map(|x| x * x).sum();
    let et: f32 = signal.iter().map(|x| x * x).sum();
    if et > 0.0 {
        eh / et
    } else {
        0.0
    }
}

/// Is the darkness better taken outside the loop than inside it?
///
/// In-loop damping shortens the HF decay, so the surviving tail is narrowband and its
/// envelope fluctuates by nature. A post filter darkens the timbre without narrowing the
/// band that is still decaying, so it should buy the same darkness for less throb.
fn darkness_inside_versus_outside() {
    let sr = 48_000.0;
    let secs = 8.0;
    println!("\n\n  Same darkness, taken inside the loop or outside it.");
    println!("    in-loop   post-LP    throb%   HF share   note");
    for (damp, lp, note) in [
        (2_500.0f32, 0.0f32, "as shipped"),
        (5_000.0, 2_500.0, "milder loop + post"),
        (9_000.0, 2_200.0, "mild loop + post"),
        (14_000.0, 1_800.0, "open loop + post"),
    ] {
        let mut rev = cathedral(0.35, 0.7, damp, sr);
        let ir = capture_ir(&mut rev, sr, secs, 256);
        let sig = if lp > 0.0 {
            post_lp(&ir.left, sr, lp)
        } else {
            ir.left.clone()
        };
        let t = throb(&sig, sr, 1.0, 5.0);
        let c = centroid(&sig, sr);
        let lps = if lp > 0.0 {
            format!("{lp:7.0}")
        } else {
            "   none".to_string()
        };
        println!("    {damp:7.0}   {lps}    {t:6.1}   {:7.4}   {note}", c);
    }
}

/// Cathedral as retuned against Cloud, which holds the same space far longer.
fn cathedral_versus_cloud() {
    let sr = 48_000.0;
    let secs = 18.0;
    println!("\n\n  The retuned presets. Jot's criterion allows T60 to 17.9 s at size 2.0.");
    println!("    preset      T60   in-loop  post-LP   throb%");
    for (name, t60, damp, lp, depth) in [
        ("Cathedral", 6.0f32, 9_000.0f32, 2_200.0f32, 0.35f32),
        ("Cloud", 14.0, 9_000.0, 3_500.0, 0.5),
    ] {
        let mut rev = cathedral(depth, 0.25, damp, sr);
        rev.set_t60(t60);
        let ir = capture_ir(&mut rev, sr, secs, 256);
        let sig = post_lp(&ir.left, sr, lp);
        // Measure over the first half of the decay, so both are judged on the same part
        // of their own tail rather than one being judged on its last gasp.
        let t = throb(&sig, sr, 1.0, (t60 * 0.5).min(secs - 1.0));
        println!("    {name:10} {t60:5.1}  {damp:7.0}  {lp:7.0}   {t:6.1}");
    }
}

/// The dark landmarks, before and after the tone macro moved their darkness out of the
/// loop. These were the presets reaching for heavy loop damping, so they were the ones
/// throbbing; the macro keeps loop damping in the safe band by construction.
fn landmarks_before_and_after() {
    let sr = 48_000.0;
    println!("\n\n  Dark landmarks: loop damping before, tone macro after.");
    println!("    preset     T60   before(damp/postLP)  after(damp/postLP)   throb before  after");
    for (name, t60, size, old_damp, tone, new_lp) in [
        ("Hall", 2.6f32, 1.3f32, 4_000.0f32, 0.25f32, 6_000.0f32),
        ("Chamber", 1.5, 0.9, 5_000.0, 0.40, 8_000.0),
        ("Room", 0.9, 0.6, 6_000.0, 0.50, 11_000.0),
    ] {
        let run = |damp: f32, lp: f32, bass: f32, xover: f32| -> f32 {
            let mut rev = Fdn::new(sr);
            let mut density_spine = DensitySpine::new(0.9);
            density_spine.set_max_lines(16);
            density_spine.apply_to(&mut rev);
            rev.set_size(size);
            rev.set_t60(t60);
            rev.set_damping_hz(damp);
            rev.set_bass_multiply(bass);
            rev.set_lf_crossover_hz(xover);
            rev.prepare(sr, 512);
            let ir = capture_ir(&mut rev, sr, t60 * 1.5 + 2.0, 256);
            let sig = if lp < 19_000.0 {
                post_lp(&ir.left, sr, lp)
            } else {
                ir.left.clone()
            };
            throb(&sig, sr, 0.2, t60 * 0.7 + 0.2)
        };
        let before = run(old_damp, 20_000.0, 1.0, 400.0);
        let t = reverb_core::Tone::new(tone);
        let after = run(
            t.damping_hz(),
            new_lp,
            t.bass_multiply(),
            t.lf_crossover_hz(),
        );
        // A tail shorter than the median window cannot be detrended, so say so rather
        // than print NaN: the measure needs about a second of tail to mean anything.
        let show = |v: f32| {
            if v.is_nan() {
                "  n/a".to_string()
            } else {
                format!("{v:6.1}")
            }
        };
        println!(
            "    {name:9} {t60:4.1}   {old_damp:7.0} / open      {:7.0} / {new_lp:6.0}        {}  {}",
            t.damping_hz(),
            show(before),
            show(after)
        );
    }
}
