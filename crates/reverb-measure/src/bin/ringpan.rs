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
}
