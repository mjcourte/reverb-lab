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

use reverb_core::{DensitySpine, Fdn, Reverb, Topology};

const SR: f32 = 48_000.0;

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

/// How much of the network a ring count actually leaves alive, and how dense it sounds.
///
/// R22's question. Rings never mix between groups, so with the input focused on line 0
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

    let ir = reverb_measure::capture_ir(&mut rev, SR, 3.0, 256);
    let profile = reverb_measure::echo_density(&ir.left, SR, 25.0, 5.0);
    let early = reverb_measure::mean_density(&profile, 0.030, 0.100).unwrap_or(0.0);
    let mid = reverb_measure::mean_density(&profile, 0.100, 0.300).unwrap_or(0.0);
    (early, mid, reverb_measure::mixing_time_secs(&profile))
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

    // R22: what the group count buys, and what it costs. Rings do not mix between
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
    println!();
}
