//! Envelope fluctuation in the tail: "throbbing".
//!
//! Distinct from the per-band peakiness `ringing` measures, which asks whether some
//! frequencies ring longer than others. This asks whether the tail's level wobbles over
//! time, a temporal property no spectral measure can see.
//!
//! The method and the reference it is read against are `../analysis/throb.rs`.

use dsp_core::{DensitySpine, Fdn, StereoProcessor};
use dsp_measure::{capture_ir, diffuse_tail, throb};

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

    let r = diffuse_tail(sr, secs, 6.0);
    let ideal = throb(&r, sr, 1.0, 5.0);
    println!("\n  Cathedral: envelope fluctuation in the tail, 1-5 s.");
    println!("  An ideally diffuse tail of the same decay reads {ideal:.1} %.\n");

    // Read from the spine rather than written here, so a hand-copied depth cannot go stale
    // against it. At full density the ramp is complete, so this is the ceiling.
    let shipped = DensitySpine::new(1.0).mod_depth();

    println!("  Modulation depth, at the shipped 0.7 Hz rate:");
    println!("    depth(ms)   throb%   vs ideal");
    for depth in [0.0f32, 0.0375, 0.15, 0.35, 0.5, shipped, 1.0] {
        let mut rev = cathedral(depth, 0.7, 2_500.0, sr);
        let ir = capture_ir(&mut rev, sr, secs, 256);
        let t = throb(&ir.left, sr, 1.0, 5.0);
        println!("    {depth:9.4}   {t:6.1}   {:+6.1}", t - ideal);
    }

    println!("\n  Modulation rate, at the shipped {shipped} ms depth:");
    println!("    rate(Hz)    throb%   vs ideal");
    for rate in [0.07f32, 0.2, 0.7, 2.0, 5.0] {
        let mut rev = cathedral(shipped, rate, 2_500.0, sr);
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
            dsp_measure::post_lowpass(&ir.left, sr, lp)
        } else {
            ir.left.clone()
        };
        let t = throb(&sig, sr, 1.0, 5.0);
        let c = dsp_measure::hf_share(&sig, sr);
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
        let sig = dsp_measure::post_lowpass(&ir.left, sr, lp);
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
                dsp_measure::post_lowpass(&ir.left, sr, lp)
            } else {
                ir.left.clone()
            };
            throb(&sig, sr, 0.2, t60 * 0.7 + 0.2)
        };
        let before = run(old_damp, 20_000.0, 1.0, 400.0);
        let t = dsp_core::Tone::new(tone);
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
