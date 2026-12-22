//! Does raising the ring count skew the image? (Reported from the Circulating preset.)
//!
//! The mean of the per-line pans is zero at every ring count, which is why the first
//! attempt at this found nothing. A mean over all lines is the wrong statistic: what
//! reaches the ear first is weighted by where the input enters and how soon each line is
//! heard, and on a ring with input focus that is the first member of each ring.
//!
//! `ring_pan(0, m) = cos(0) = +1`, so every ring *starts* hard right. Raising the ring
//! count puts more lines at position 0, all of them at +1, all of them near the input.
//! This renders the actual impulse response and measures the stereo balance over time.

use dsp_core::{DenormalGuard, DensitySpine, Fdn, StereoProcessor, Topology};
use dsp_measure::SAMPLE_RATE as SR;

fn balance(groups: usize, focus: f32, window_ms: f32) -> (f32, usize) {
    balance_in(groups, focus, window_ms, true)
}

fn balance_in(groups: usize, focus: f32, window_ms: f32, both: bool) -> (f32, usize) {
    let mut rev = Fdn::new(SR);
    let mut spine = DensitySpine::new(0.35);
    spine.set_max_lines(8);
    spine.apply_to(&mut rev);
    rev.set_topology(Topology::Rings { groups });
    rev.set_lines(8);
    rev.set_input_focus(focus);
    rev.set_t60(3.0);
    rev.set_damping_hz(12_000.0);
    rev.set_size(1.6);
    rev.prepare(SR, 512);

    let n = (SR * window_ms / 1000.0) as usize;
    let block = 512usize;
    let (mut il, mut ir) = (vec![0.0f32; block], vec![0.0f32; block]);
    let (mut ol, mut or_) = (vec![0.0f32; block], vec![0.0f32; block]);
    il[0] = 1.0;
    ir[0] = if both { 1.0 } else { 0.0 };
    let (mut el, mut er) = (0.0f32, 0.0f32);
    let mut done = 0;
    while done < n {
        rev.process(&il, &ir, &mut ol, &mut or_);
        let take = block.min(n - done);
        for k in 0..take {
            el += ol[k] * ol[k];
            er += or_[k] * or_[k];
        }
        done += take;
        il[0] = 0.0;
        ir[0] = 0.0;
    }
    // Positive means right-heavy.
    let total = el + er;
    let skew = if total > 0.0 { (er - el) / total } else { 0.0 };
    (skew, rev.lines())
}

/// How much of the network a ring count actually leaves alive and how dense it sounds.
///
/// Rings never mix between groups, so with the input focused on line 0
/// the other groups can only be fed by the input vector focus has just zeroed.
///
/// Read the last row with care: at `groups == lines` the ring length is 1, the shift wraps
/// to zero and `build_rings` emits the identity, so that row is a bank of independent
/// delays and at full focus only one of them sounds. Echo density over a single periodic
/// comb is not comparable with density over a mixed network, which is why that row reads
/// highest rather than lowest.
fn liveness(groups: usize, focus: f32) -> (f32, f32, Option<f32>) {
    let mut rev = Fdn::new(SR);
    let mut spine = DensitySpine::new(0.35);
    spine.set_max_lines(8);
    spine.apply_to(&mut rev);
    rev.set_topology(Topology::Rings { groups });
    rev.set_lines(8);
    rev.set_input_focus(focus);
    rev.set_t60(3.0);
    rev.set_damping_hz(12_000.0);
    rev.set_size(1.6);
    rev.prepare(SR, 512);

    let ir = dsp_measure::capture_ir(&mut rev, SR, 3.0, 256);
    let profile = dsp_measure::echo_density(&ir.left, SR, 25.0, 5.0);
    let early = dsp_measure::mean_density(&profile, 0.030, 0.100).unwrap_or(0.0);
    let mid = dsp_measure::mean_density(&profile, 0.100, 0.300).unwrap_or(0.0);
    (early, mid, dsp_measure::mixing_time_secs(&profile))
}

/// Lean and early width of the scattered network at one density, averaged over sizes.
///
/// One mode layout scatters by as much as the lean being read. Returns right over left in
/// decibels over the first 5, 20 and 100 ms from the first arrival and over the whole
/// capture, then the width of the first 100 ms.
fn scatter_onset(density: f32, right_in: f32) -> [f32; 5] {
    const SIZES: usize = 12;
    let mut mean = [0.0f32; 5];
    for s in 0..SIZES {
        let mut rev = Fdn::new(SR);
        DensitySpine::new(density).apply_to(&mut rev);
        rev.set_t60(3.0);
        rev.set_damping_hz(9_000.0);
        rev.set_size(0.5 + 0.137 * s as f32);
        rev.set_input_stereo(1.0);
        rev.prepare(SR, 256);

        let len = 3 * SR as usize;
        let (mut il, mut ir) = (vec![0.0f32; len], vec![0.0f32; len]);
        il[0] = 1.0;
        ir[0] = right_in;
        let (mut l, mut r) = (vec![0.0f32; len], vec![0.0f32; len]);
        let _guard = DenormalGuard::new();
        for at in (0..len).step_by(256) {
            let span = at..(at + 256).min(len);
            let (out_l, out_r) = (&mut l[span.clone()], &mut r[span.clone()]);
            rev.process(&il[span.clone()], &ir[span], out_l, out_r);
        }

        let peak = l.iter().chain(&r).fold(0.0f32, |m, x| m.max(x.abs()));
        let from = (0..len)
            .find(|&k| l[k].abs().max(r[k].abs()) > 0.02 * peak)
            .unwrap_or(0);
        let ratio_db = |to: usize, f: fn(f32, f32) -> (f32, f32)| {
            let (mut a, mut b) = (1e-20f64, 1e-20f64);
            for k in from..to.min(len) {
                let (x, y) = f(l[k], r[k]);
                a += (x as f64).powi(2);
                b += (y as f64).powi(2);
            }
            (10.0 * (a / b).log10()) as f32
        };
        let ms = |ms: usize| from + ms * SR as usize / 1000;
        let read = [
            ratio_db(ms(5), |l, r| (r, l)),
            ratio_db(ms(20), |l, r| (r, l)),
            ratio_db(ms(100), |l, r| (r, l)),
            ratio_db(len, |l, r| (r, l)),
            ratio_db(ms(100), |l, r| (l - r, l + r)),
        ];
        for (m, x) in mean.iter_mut().zip(read) {
            *m += x / SIZES as f32;
        }
    }
    mean
}

fn main() {
    println!("\n  Stereo balance of the impulse response, 8 lines, input focus 1.0.");
    println!("  Positive is right-heavy. A circulating field should sit near zero at");
    println!("  every ring count and in every window.");
    println!("    rings    first 250 ms   first 1 s      full 4 s");
    for groups in [1usize, 2, 4, 8] {
        let a = balance(groups, 1.0, 250.0).0;
        let b = balance(groups, 1.0, 1_000.0).0;
        let c = balance(groups, 1.0, 4_000.0).0;
        println!("    {groups:5}    {a:+11.3}   {b:+9.3}   {c:+11.3}");
    }

    println!("\n  The same without input focus, which spreads the input over all lines.");
    println!("    rings    first 250 ms   first 1 s      full 4 s");
    for groups in [1usize, 2, 4, 8] {
        let a = balance(groups, 0.0, 250.0).0;
        let b = balance(groups, 0.0, 1_000.0).0;
        let c = balance(groups, 0.0, 4_000.0).0;
        println!("    {groups:5}    {a:+11.3}   {b:+9.3}   {c:+11.3}");
    }
    println!("\n  Left channel only, input focus 1.0. If feeding both channels is what");
    println!("  skews the image, this column is the one that tells us.");
    println!("    rings    first 250 ms   first 1 s      full 4 s");
    for groups in [1usize, 2, 4, 8] {
        let a = balance_in(groups, 1.0, 250.0, false).0;
        let b = balance_in(groups, 1.0, 1_000.0, false).0;
        let c = balance_in(groups, 1.0, 4_000.0, false).0;
        println!("    {groups:5}    {a:+11.3}   {b:+9.3}   {c:+11.3}");
    }
    println!();

    // What the group count buys and costs. Rings do not mix between
    // groups, so with the input focused on one line the other groups have nothing to
    // feed them.
    for focus in [1.0f32, 0.0] {
        println!("\n  Echo density and mixing time at input focus {focus:.1}, 8 lines.");
        println!("    rings    early     mid      mixing");
        for groups in [1usize, 2, 4, 8] {
            let (early, mid, mix) = liveness(groups, focus);
            let m = mix
                .map(|v| format!("{:>5.0} ms", v * 1e3))
                .unwrap_or_else(|| "    -   ".to_string());
            println!("    {groups:5}   {early:>6.3}   {mid:>6.3}   {m}");
        }
    }

    println!("\n  Scatter, along the density spine: right over left in dB from the first");
    println!("  arrival, and the width of the first 100 ms. Mean over twelve sizes.");
    for (source, right_in) in [("a mono source", 1.0), ("a hard left source", 0.0)] {
        println!("\n  From {source}:");
        println!("    density     5 ms    20 ms   100 ms      all    width");
        for density in [0.01f32, 0.05, 0.15, 0.35, 0.5, 0.7, 0.85, 1.0] {
            let [a, b, c, all, width] = scatter_onset(density, right_in);
            println!("    {density:7.2}  {a:+7.2}  {b:+7.2}  {c:+7.2}  {all:+7.2}  {width:+7.2}");
        }
    }
    println!();
}
