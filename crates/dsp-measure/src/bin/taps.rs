//! Where a tap pattern actually puts its echoes (the R74 item, and R72's check).
//!
//! Taps are read positions outside the feedback loop, so the thing to measure is simply
//! the impulse response: each tap is one peak, and its time, level and stereo balance
//! are the three claims the engine makes about it. Feedback is zero throughout, because
//! with feedback the repeats land on top of the taps and no peak is attributable to one
//! or the other.
//!
//! The PCM70 case is the point of the exercise. R72 asks whether the engine can reach
//! Lexicon's Circular Delays — three taps at 292, 584 and 888 ms, panned right, left and
//! centre, the third of which is heard but never recirculated. Every tap here is heard
//! and never recirculated, so the layout is a pattern rather than a feature: this bin is
//! how we find out whether the numbers come out where they were asked for.

use dsp_core::effects::stereo_delay::StereoDelay;
use dsp_core::primitives::multitap::{Tap, TapSpine};
use dsp_core::util::lin_to_db;
use dsp_measure::SAMPLE_RATE as SR;

/// One echo found in the response.
struct Echo {
    ms: f32,
    db: f32,
    /// -1 hard left, +1 hard right.
    balance: f32,
}

/// Impulse in, echoes out.
///
/// The delay time glides, so the line is run on silence for longer than the glide before
/// the impulse goes in; without that every tap is measured against a base time that is
/// still moving and the whole pattern reads early.
fn echoes(base_ms: f32, taps: &[Tap], spread: f32, secs: f32) -> Vec<Echo> {
    echoes_fb(base_ms, taps, spread, secs, 0.0)
}

fn echoes_fb(base_ms: f32, taps: &[Tap], spread: f32, secs: f32, fb: f32) -> Vec<Echo> {
    let mut d = StereoDelay::new(SR, 4.0);
    d.set_times_ms(base_ms, base_ms);
    d.set_feedback(fb);
    d.set_crossfeed(0.0);
    d.set_taps(taps);
    d.set_tap_spread(spread);

    let warm = (SR * 0.4) as usize;
    let quiet = vec![0.0f32; warm];
    let (mut wl, mut wr) = (vec![0.0; warm], vec![0.0; warm]);
    d.process(&quiet, &quiet, &mut wl, &mut wr);

    let n = (SR * secs) as usize;
    let mut input = vec![0.0f32; n];
    input[0] = 1.0;
    let silence = vec![0.0f32; n];
    let (mut l, mut r) = (vec![0.0; n], vec![0.0; n]);
    d.process(&input, &silence, &mut l, &mut r);

    // A tap is a single arrival smeared only by the cubic interpolator, so a local
    // maximum of |L|+|R| above a floor is an echo, and anything within a millisecond of
    // one already counted is the same echo's skirt.
    let mut found: Vec<Echo> = Vec::new();
    let guard = (1e-3 * SR) as usize;
    let mut last = 0usize;
    for k in 1..n - 1 {
        let mag = l[k].abs() + r[k].abs();
        if mag < 1e-3 {
            continue;
        }
        let rising = mag >= l[k - 1].abs() + r[k - 1].abs();
        let falling = mag > l[k + 1].abs() + r[k + 1].abs();
        if rising && falling && (found.is_empty() || k - last > guard) {
            // The signed area over a window, not the peak and not the energy. A tap sits
            // at a fractional position, so the cubic interpolator spreads one arrival
            // over several samples: the peak then understates it by a decibel or two
            // depending only on where it fell, and so does the energy, because the
            // interpolation kernel sums to one but its squares do not. The area is what
            // the kernel preserves. Taking it per channel and combining as a magnitude
            // also makes it pan-invariant, which the peak of |L|+|R| is not — that reads
            // a centre tap 3 dB hot.
            let lo = k.saturating_sub(guard);
            let hi = (k + guard).min(n - 1);
            let (mut sl, mut sr) = (0.0f32, 0.0f32);
            for i in lo..=hi {
                sl += l[i];
                sr += r[i];
            }
            let (al, ar) = (sl.abs(), sr.abs());
            found.push(Echo {
                ms: k as f32 * 1e3 / SR,
                db: lin_to_db((sl * sl + sr * sr).sqrt()),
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

fn side(balance: f32) -> &'static str {
    if balance < -0.5 {
        "left"
    } else if balance > 0.5 {
        "right"
    } else {
        "centre"
    }
}

/// The same, with the loop running.
///
/// This is the part of R72 that the zero-feedback capture cannot speak to. The PCM70
/// sums its first two taps into the feedback bus; this engine recirculates the base tap
/// only, because a tap is by definition not recirculated (ADR-0039). Both land their
/// arrivals on multiples of the base time, so the difference is not where the echoes are
/// but how loud each one is and which way it is panned.
fn report_fb(title: &str, base_ms: f32, taps: &[Tap], spread: f32, secs: f32, fb: f32) {
    println!("\n{title}");
    println!("  base {base_ms} ms, spread {spread:.2}, feedback {fb:.2}");
    for (k, e) in echoes_fb(base_ms, taps, spread, secs, fb)
        .iter()
        .enumerate()
        .take(10)
    {
        println!(
            "  arrival {k}: {:8.1} ms  {:7.2} dB  {:>6} (balance {:+.2})",
            e.ms,
            e.db,
            side(e.balance),
            e.balance
        );
    }
}

fn report(title: &str, base_ms: f32, taps: &[Tap], spread: f32, secs: f32) {
    println!("\n{title}");
    println!("  base {base_ms} ms, spread {spread:.2}");
    for (k, e) in echoes(base_ms, taps, spread, secs).iter().enumerate() {
        println!(
            "  tap {k}: {:8.1} ms  {:7.2} dB  {:>6} (balance {:+.2})",
            e.ms,
            e.db,
            side(e.balance),
            e.balance
        );
    }
}

fn main() {
    println!("Tap layouts, impulse response, feedback zero.");
    cost();

    for count in 1..=4 {
        report(
            &format!("Even train, {count} tap(s), 3 dB a tap"),
            100.0,
            &TapSpine::new(count, 1.0, 3.0).taps(),
            0.0,
            1.0,
        );
    }

    report(
        "Half-time train: taps between the repeats",
        100.0,
        &TapSpine::new(4, 0.5, 2.0).taps(),
        0.0,
        1.0,
    );

    report(
        "Alternating train, image made by the taps",
        100.0,
        &TapSpine::new(4, 1.0, 3.0).taps(),
        1.0,
        1.0,
    );

    // R72: Lexicon PCM70 Circular Delays. 292 right and 3 dB down, 584 left, 888 centre.
    // Written out rather than generated, because the centre tap and the first tap's trim
    // are exactly what a spine does not produce — which is the reason `set_taps` takes a
    // slice.
    let base = 292.0;
    let pcm70 = [
        Tap {
            spacing: 0.0,
            gain: dsp_core::util::db_to_lin(-3.0),
            pan: 1.0,
            send: 0.0,
        },
        Tap {
            spacing: 1.0,
            gain: 1.0,
            pan: -1.0,
            send: 0.0,
        },
        Tap {
            spacing: 2.0,
            gain: 1.0,
            pan: 0.0,
            send: 0.0,
        },
    ];
    report(
        "PCM70 Circular Delays (R72), feedback 0",
        base,
        &pcm70,
        1.0,
        1.5,
    );
    report_fb(
        "PCM70 Circular Delays (R72), feedback 0.5",
        base,
        &pcm70,
        1.0,
        2.5,
        0.5,
    );

    // The same layout with the second tap sending into the feedback bus, which is the
    // preset's own routing: its first two taps feed back and the third does not. The
    // sequence above pins because the loop carries one arrival; this one should keep
    // changing side because the loop carries a blend and the taps re-pan it each pass.
    let mut circular = pcm70;
    circular[1].send = 1.0;
    report_fb(
        "PCM70 Circular Delays (R72), feedback 0.5, second tap sending",
        base,
        &circular,
        1.0,
        2.5,
        0.5,
    );
    // The other way to reach the preset: make the LOOP the whole pattern rather than its
    // first step. The base read sits at the cluster's end, 876 ms, and the two earlier
    // arrivals are taps at negative spacings — shorter reads on the same line, which is
    // causal and costs nothing. Then what recirculates is the pattern, so the pattern
    // repeats, which is what "circular" means.
    let cluster = [
        Tap {
            spacing: 0.0,
            gain: 1.0,
            pan: 0.0,
            send: 0.0,
        },
        Tap {
            spacing: -2.0 / 3.0,
            gain: dsp_core::util::db_to_lin(-3.0),
            pan: 1.0,
            send: 0.0,
        },
        Tap {
            spacing: -1.0 / 3.0,
            gain: 1.0,
            pan: -1.0,
            send: 0.0,
        },
    ];
    report_fb(
        "PCM70 Circular Delays (R72), loop is the cluster, feedback 0.5",
        3.0 * base,
        &cluster,
        1.0,
        2.5,
        0.5,
    );

    let mut half = pcm70;
    half[1].send = 0.4;
    report_fb(
        "PCM70 Circular Delays (R72), feedback 0.5, second tap sending 0.4",
        base,
        &half,
        1.0,
        2.5,
        0.5,
    );
    println!(
        "\n  asked for: {base} right -3 dB, {} left 0 dB, {} centre 0 dB",
        base * 2.0,
        base * 3.0
    );
    // The preset itself is 292/584/888, and 888 is not 3 x 292 but 3.041 x it. The
    // second tap is an exact double and the third is not, so a spine of evenly spaced
    // taps reaches two of the three and the layout needs the slice either way.
    println!("  the real preset is 292/584/888, so the third tap is 3.041 bases, not 3");
}

/// What a send costs, which is one interpolated read a channel for each tap that has one.
///
/// Measured rather than counted because the reads land on cache lines the feedback tap
/// has just touched, so the arithmetic is the price and the memory is not.
fn cost() {
    use dsp_core::DenormalGuard;
    use std::time::Instant;
    let _guard = DenormalGuard::new();
    println!("\nCost of a send, nanoseconds a sample:");
    for sending in 0..=3 {
        let mut d = StereoDelay::new(SR, 1.0);
        d.set_times_ms(300.0, 300.0);
        d.snap_times();
        d.set_feedback(0.7);
        let mut taps = [Tap::default(); 4];
        for (k, tap) in taps.iter_mut().enumerate() {
            tap.spacing = k as f32;
            tap.send = if k > 0 && k <= sending { 1.0 } else { 0.0 };
        }
        d.set_taps(&taps);

        let block = vec![0.0f32; 256];
        let (mut l, mut r) = (vec![0.0f32; 256], vec![0.0f32; 256]);
        let mut impulse = vec![0.0f32; 256];
        impulse[0] = 1.0;
        d.process(&impulse, &impulse, &mut l, &mut r);
        for _ in 0..200 {
            d.process(&block, &block, &mut l, &mut r);
        }
        const RUNS: usize = 4_000;
        let start = Instant::now();
        for _ in 0..RUNS {
            d.process(&block, &block, &mut l, &mut r);
        }
        let ns = start.elapsed().as_nanos() as f64 / (RUNS * block.len()) as f64;
        println!("  four taps, {sending} of them sending: {ns:6.1} ns");
    }
}
