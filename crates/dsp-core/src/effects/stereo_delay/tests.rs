//! What the delay owes: its timing, its taps, its loop and its first block.

/// A symmetric cross-feed cannot be heard through a spread tap, and the reason is
/// arithmetic rather than a bug: it preserves the sum of the two lines, and a spread
/// tap places itself by panning that sum. `README.md`.
#[test]
fn a_symmetric_crossfeed_is_invisible_through_a_spread_tap() {
    let fs = 48_000.0;
    let run = |cf: (f32, f32), spread: f32| {
        let mut d = StereoDelay::new(fs, 3.0);
        d.set_times_ms(400.0, 400.0);
        d.set_feedback_lr(0.6, 0.6);
        d.set_crossfeed_lr(cf.0, cf.1);
        d.set_damping_hz(9_000.0);
        d.set_tap_spread(spread);
        d.set_taps(&[
            Tap {
                spacing: 0.0,
                gain: 1.0,
                pan: -1.0,
                send: 0.0,
                cross: 0.0,
                depth_scale: 1.0,
                phase_turns: 0.0,
            },
            Tap {
                spacing: 0.5,
                gain: 1.0,
                pan: 1.0,
                send: 0.0,
                cross: 0.0,
                depth_scale: 1.0,
                phase_turns: 0.0,
            },
        ]);
        d.snap_times();
        let n = (fs * 2.5) as usize;
        // One side only: with the same signal in both lines they are identical whatever
        // the cross-feed does, which is the stronger null and not the one under test.
        let (mut il, ir) = (vec![0.0f32; n], vec![0.0f32; n]);
        il[0] = 1.0;
        let (mut ol, mut or_) = (vec![0.0f32; n], vec![0.0f32; n]);
        d.process(&il, &ir, &mut ol, &mut or_);
        (ol, or_)
    };
    let moved = |a: (Vec<f32>, Vec<f32>), b: (Vec<f32>, Vec<f32>)| {
        a.0.iter()
            .zip(b.0.iter())
            .chain(a.1.iter().zip(b.1.iter()))
            .fold(0.0f32, |m, (x, y)| m.max((x - y).abs()))
    };

    let symmetric = moved(run((0.0, 0.0), 1.0), run((1.0, 1.0), 1.0));
    assert!(
        symmetric < 1e-6,
        "a symmetric cross-feed moved a fully spread output by {symmetric}, so the tap \
         is no longer reading the sum"
    );

    // The same patch with the sides disagreeing, which is the control that survives.
    let asymmetric = moved(run((0.0, 0.0), 1.0), run((1.0, 0.0), 1.0));
    assert!(
        asymmetric > 0.1,
        "an asymmetric cross-feed moved the output by only {asymmetric}"
    );

    // And with the taps not placing, the symmetric pair is live again.
    let unspread = moved(run((0.0, 0.0), 0.0), run((1.0, 1.0), 0.0));
    assert!(
        unspread > 0.1,
        "a symmetric cross-feed at zero spread moved the output by only {unspread}"
    );
}
use super::*;
use crate::primitives::lfo::LfoShape;
use crate::primitives::multitap::{Tap, TapSpine, MAX_TAPS};

fn run(d: &mut StereoDelay, len: usize) -> (Vec<f32>, Vec<f32>) {
    let mut input = vec![0.0f32; len];
    input[0] = 1.0;
    let mut l = Vec::new();
    let mut r = Vec::new();
    let mut ol = [0.0f32; 32];
    let mut or_ = [0.0f32; 32];
    for chunk in input.chunks(32) {
        let n = chunk.len();
        d.process(chunk, chunk, &mut ol[..n], &mut or_[..n]);
        l.extend_from_slice(&ol[..n]);
        r.extend_from_slice(&or_[..n]);
    }
    (l, r)
}

#[test]
fn impulse_appears_at_the_delay_time() {
    let fs = 48_000.0;
    let mut d = StereoDelay::new(fs, 1.0);
    d.set_times_ms(10.0, 10.0);
    d.snap_times();
    let (l, _) = run(&mut d, 2_000);
    let expected = (0.010 * fs) as usize;
    let peak = l
        .iter()
        .enumerate()
        .max_by(|a, b| a.1.abs().partial_cmp(&b.1.abs()).unwrap())
        .unwrap()
        .0;
    assert!(
        (peak as i64 - expected as i64).abs() <= 2,
        "peak at {peak}, expected ~{expected}"
    );
}

#[test]
fn feedback_produces_decaying_repeats() {
    let fs = 48_000.0;
    let mut d = StereoDelay::new(fs, 1.0);
    d.set_times_ms(10.0, 10.0);
    d.set_feedback(0.5);
    d.set_damping_hz(20_000.0);
    d.snap_times();
    let (l, _) = run(&mut d, 48_000);
    let step = (0.010 * fs) as usize;
    let first = l[step].abs();
    let second = l[step * 2].abs();
    let third = l[step * 3].abs();
    assert!(first > 0.9, "first repeat {first}");
    assert!(
        (second / first - 0.5).abs() < 0.05,
        "ratio {}",
        second / first
    );
    assert!(third < second);
}

#[test]
fn full_crossfeed_is_stable_at_high_feedback() {
    let mut d = StereoDelay::new(48_000.0, 1.0);
    d.set_times_ms(7.0, 11.0);
    d.set_feedback(0.99);
    d.set_crossfeed(1.0);
    d.snap_times();
    let (l, r) = run(&mut d, 48_000 * 2);
    let peak = l.iter().chain(r.iter()).fold(0.0f32, |m, x| m.max(x.abs()));
    assert!(peak.is_finite() && peak < 4.0, "peak {peak}");
}

#[test]
fn zero_feedback_gives_a_single_repeat() {
    let fs = 48_000.0;
    let mut d = StereoDelay::new(fs, 1.0);
    d.set_times_ms(5.0, 5.0);
    d.snap_times();
    let (l, _) = run(&mut d, 48_000);
    let step = (0.005 * fs) as usize;
    assert!(l[step].abs() > 0.9);
    assert!(l[step * 2].abs() < 1e-6, "unexpected second repeat");
}

/// Modulation must actually sweep the read pointer by about +/- the set depth,
/// which is what a flanger's moving notch depends on.
#[test]
fn modulation_sweeps_the_read_pointer() {
    let fs = 48_000.0;
    let mut d = StereoDelay::new(fs, 1.0);
    d.set_times_ms(5.0, 5.0);
    d.snap_times();
    // 2 ms depth at 2 Hz: one full cycle in 24 000 samples.
    d.set_modulation(2.0, 2.0, LfoShape::Sine, 0.0);
    let expected_depth = 2.0 * 1e-3 * fs;

    let silence = [0.0f32; 32];
    let mut ol = [0.0f32; 32];
    let mut or_ = [0.0f32; 32];
    let (mut lo, mut hi) = (f32::INFINITY, f32::NEG_INFINITY);
    for _ in 0..(24_000 / 32) {
        d.process(&silence, &silence, &mut ol, &mut or_);
        let read = d.last_delays()[0];
        lo = lo.min(read);
        hi = hi.max(read);
    }
    let span = hi - lo;
    assert!(
        (span - 2.0 * expected_depth).abs() < expected_depth * 0.05,
        "swept {span} samples, expected ~{}",
        2.0 * expected_depth
    );
}

#[test]
fn unmodulated_read_pointer_is_static() {
    let mut d = StereoDelay::new(48_000.0, 1.0);
    d.set_times_ms(5.0, 5.0);
    d.snap_times();
    let silence = [0.0f32; 32];
    let mut ol = [0.0f32; 32];
    let mut or_ = [0.0f32; 32];
    d.process(&silence, &silence, &mut ol, &mut or_);
    let first = d.last_delays();
    for _ in 0..100 {
        d.process(&silence, &silence, &mut ol, &mut or_);
    }
    assert_eq!(first, d.last_delays());
}

/// A flanger is a short modulated delay summed with dry and fed back. That corner
/// must stay bounded, including where the sweep bottoms out against zero delay.
#[test]
fn flanger_settings_stay_stable() {
    let fs = 48_000.0;
    let mut d = StereoDelay::new(fs, 1.0);
    d.set_times_ms(1.0, 1.0);
    d.set_feedback(0.9);
    d.set_crossfeed(0.3);
    d.set_damping_hz(20_000.0);
    d.set_modulation(3.0, 0.5, LfoShape::Triangle, 0.5);
    d.snap_times();
    let mut ol = [0.0f32; 64];
    let mut or_ = [0.0f32; 64];
    let mut peak = 0.0f32;
    let mut seed = 0x9E37_79B9u32;
    for _ in 0..(48_000 * 4 / 64) {
        let noise: Vec<f32> = (0..64)
            .map(|_| {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                ((seed >> 8) as f32 / 8_388_608.0 - 1.0) * 0.25
            })
            .collect();
        d.process(&noise, &noise, &mut ol, &mut or_);
        // The flanger sums dry with wet; check that sum, not the wet alone.
        for k in 0..64 {
            peak = peak
                .max((noise[k] + ol[k]).abs())
                .max((noise[k] + or_[k]).abs());
        }
    }
    assert!(peak.is_finite() && peak < 8.0, "peak {peak}");
}

/// Mid is untouched by a symmetric cross-feed and side is scaled by `1 - 2c`, applied
/// on *every* pass, so the two get genuinely different decay times rather than a
/// one-off level change. At `c = 0.5` the side component is annihilated outright.
#[test]
fn crossfeed_gives_mid_and_side_different_decays() {
    let fs = 48_000.0;
    let step = (0.010 * fs) as usize;

    let run = |cf: f32, l0: f32, r0: f32| -> Vec<f32> {
        let mut d = StereoDelay::new(fs, 1.0);
        d.set_times_ms(10.0, 10.0);
        d.set_feedback(0.8);
        d.set_crossfeed(cf);
        d.set_damping_hz(20_000.0);
        d.snap_times();
        let mut in_l = vec![0.0f32; step * 5];
        let mut in_r = vec![0.0f32; step * 5];
        in_l[0] = l0;
        in_r[0] = r0;
        let mut out = Vec::with_capacity(in_l.len());
        let mut ol = [0.0f32; 32];
        let mut or_ = [0.0f32; 32];
        for (cl, cr) in in_l.chunks(32).zip(in_r.chunks(32)) {
            let n = cl.len();
            d.process(cl, cr, &mut ol[..n], &mut or_[..n]);
            out.extend_from_slice(&ol[..n]);
        }
        out
    };
    // Peak magnitude in a small window around the k-th repeat.
    let at = |v: &Vec<f32>, k: usize| -> f32 {
        v[step * k - 3..step * k + 4]
            .iter()
            .fold(0.0f32, |m, x| m.max(x.abs()))
    };
    let ratio = |v: &Vec<f32>| at(v, 2) / at(v, 1);

    let mid_0 = run(0.0, 1.0, 1.0);
    let side_0 = run(0.0, 1.0, -1.0);
    let mid_half = run(0.5, 1.0, 1.0);
    let side_half = run(0.5, 1.0, -1.0);
    let mid_full = run(1.0, 1.0, 1.0);
    let side_full = run(1.0, 1.0, -1.0);

    println!("repeat-to-repeat ratio (feedback = 0.8)");
    println!(
        "  c=0.0  mid {:.4}  side {:.4}",
        ratio(&mid_0),
        ratio(&side_0)
    );
    println!(
        "  c=0.5  mid {:.4}  side {:.4}",
        ratio(&mid_half),
        ratio(&side_half)
    );
    println!(
        "  c=1.0  mid {:.4}  side {:.4}",
        ratio(&mid_full),
        ratio(&side_full)
    );

    // With no cross-feed the channels are independent, so mid and side are alike.
    assert!(
        (ratio(&mid_0) - ratio(&side_0)).abs() < 0.01,
        "c=0 should be symmetric: {} vs {}",
        ratio(&mid_0),
        ratio(&side_0)
    );
    // Mid is untouched by cross-feed: its eigenvalue is 1 for every c.
    assert!(
        (ratio(&mid_half) - ratio(&mid_0)).abs() < 0.01,
        "mid decay moved with cross-feed: {} vs {}",
        ratio(&mid_half),
        ratio(&mid_0)
    );
    // Side is destroyed at c = 0.5: one repeat, then nothing.
    assert!(at(&side_half, 1) > 0.9, "first side repeat missing");
    assert!(
        ratio(&side_half) < 1e-3,
        "side survived c=0.5: ratio {}",
        ratio(&side_half)
    );
    // At c = 1 the matrix is a permutation, hence orthogonal again, and the side
    // component decays at the same rate as mid once more.
    assert!(
        (ratio(&side_full) - ratio(&mid_full)).abs() < 0.01,
        "c=1 should be lossless: {} vs {}",
        ratio(&side_full),
        ratio(&mid_full)
    );
}

/// One side may keep its own train while the other only echoes it, which is what the
/// pair buys that a scalar cannot reach. At `(0, 1)` the left circulates and the right
/// is a copy one lap behind with no train of its own. `README.md`.
#[test]
fn crossfeed_may_be_asymmetric_so_one_side_only_echoes_the_other() {
    let fs = 48_000.0;
    let run = |cf: (f32, f32)| -> (Vec<f32>, Vec<f32>) {
        let mut d = StereoDelay::new(fs, 1.0);
        d.set_times_ms(100.0, 100.0);
        d.set_feedback(0.8);
        d.set_crossfeed_lr(cf.0, cf.1);
        d.snap_times();
        let n = (fs * 0.45) as usize;
        let (mut il, ir) = (vec![0.0f32; n], vec![0.0f32; n]);
        il[0] = 1.0;
        let (mut ol, mut or_) = (vec![0.0f32; n], vec![0.0f32; n]);
        d.process(&il, &ir, &mut ol, &mut or_);
        (ol, or_)
    };
    let peak = |v: &[f32], around_ms: f32| {
        let c = (around_ms * 1e-3 * fs) as usize;
        let (lo, hi) = (c.saturating_sub(64), (c + 64).min(v.len()));
        v[lo..hi].iter().fold(0.0f32, |a, &x| a.max(x.abs()))
    };

    // The input is written to the left line, so the first arrival is on the left
    // whatever the cross-feed is: it acts on what goes *back*, not on the way in.
    // Symmetric and full, the train then alternates.
    let (bl, br) = run((1.0, 1.0));
    assert!(
        peak(&bl, 100.0) > peak(&br, 100.0),
        "the input did not land left"
    );
    assert!(
        peak(&br, 200.0) > peak(&bl, 200.0),
        "the train did not cross"
    );
    assert!(peak(&bl, 300.0) > peak(&br, 300.0), "it did not come back");

    // The left written from itself and the right from the left: the left keeps its own
    // train and the right carries the same train a lap later, so from the second
    // arrival on, both sides have it and neither alternates.
    let (ol, or_) = run((0.0, 1.0));
    assert!(peak(&or_, 100.0) < 1e-6, "the right led the left");
    for ms in [200.0f32, 300.0] {
        let (l, r) = (peak(&ol, ms), peak(&or_, ms));
        assert!(l > 1e-3 && r > 1e-3, "at {ms} ms: left {l}, right {r}");
        assert!(
            (l - r).abs() < l * 0.1,
            "at {ms} ms the sides disagree: {l} against {r}"
        );
    }
}

/// An asymmetric pair is as stable as a symmetric one.
///
/// The whole of the generalisation's safety argument: each side's written gain is still
/// `(1 - c) + c == 1` times its own feedback, so the criterion is per side and a pair
/// cannot reach past what one side alone could.
#[test]
fn an_asymmetric_crossfeed_is_as_stable_as_a_symmetric_one() {
    let fs = 48_000.0;
    for cf in [(0.0, 1.0), (1.0, 0.0), (0.2, 0.9), (1.0, 1.0)] {
        let mut d = StereoDelay::new(fs, 1.0);
        d.set_times_ms(37.0, 53.0);
        d.set_feedback(0.95);
        d.set_crossfeed_lr(cf.0, cf.1);
        d.snap_times();
        let n = (fs * 6.0) as usize;
        let (mut il, mut ir) = (vec![0.0f32; n], vec![0.0f32; n]);
        il[0] = 1.0;
        ir[0] = 1.0;
        let (mut ol, mut or_) = (vec![0.0f32; n], vec![0.0f32; n]);
        d.process(&il, &ir, &mut ol, &mut or_);

        let sixth = n / 6;
        let early = ol[..sixth].iter().fold(0.0f32, |a, &x| a.max(x.abs()));
        let late = ol[n - sixth..].iter().fold(0.0f32, |a, &x| a.max(x.abs()));
        assert!(late.is_finite(), "{cf:?} diverged");
        assert!(late <= early, "{cf:?} grew: {early} early, {late} late");
    }
}

/// With equal delay times and one channel's output tap offset by half the delay,
/// the two channels interleave and stay interleaved, because the offset is outside
/// the feedback loop and so does not change the repeat spacing.
#[test]
fn output_offset_interleaves_repeats_without_crossfeed() {
    let fs = 48_000.0;
    let time_ms = 20.0;
    let step = (time_ms * 1e-3 * fs) as usize;
    let mut d = StereoDelay::new(fs, 1.0);
    d.set_times_ms(time_ms, time_ms);
    d.set_offsets_ms(0.0, time_ms / 2.0);
    d.set_feedback(0.7);
    d.set_crossfeed(0.0);
    d.set_damping_hz(20_000.0);
    d.snap_times();

    let mut input = vec![0.0f32; step * 8];
    input[0] = 1.0;
    let (mut left, mut right) = (Vec::new(), Vec::new());
    let mut ol = [0.0f32; 32];
    let mut or_ = [0.0f32; 32];
    for chunk in input.chunks(32) {
        let n = chunk.len();
        d.process(chunk, chunk, &mut ol[..n], &mut or_[..n]);
        left.extend_from_slice(&ol[..n]);
        right.extend_from_slice(&or_[..n]);
    }
    let peak_near = |v: &Vec<f32>, centre: usize| -> f32 {
        v[centre - 3..centre + 4]
            .iter()
            .fold(0.0f32, |m, x| m.max(x.abs()))
    };

    // Left repeats land on multiples of the delay time.
    for k in 1..=3 {
        assert!(peak_near(&left, step * k) > 0.2, "left repeat {k} missing");
        // ...and the left channel is quiet halfway between them.
        assert!(
            peak_near(&left, step * k + step / 2) < 0.02,
            "left has energy at the half-step after repeat {k}"
        );
    }
    // Right repeats land halfway between the left ones, and keep the same spacing
    // for the whole train rather than drifting.
    for k in 1..=3 {
        assert!(
            peak_near(&right, step * k + step / 2) > 0.2,
            "right repeat {k} missing at the half-step"
        );
        assert!(
            peak_near(&right, step * k) < 0.02,
            "right has energy on left's repeat {k}"
        );
    }
}

#[test]
fn zero_offset_leaves_the_channels_aligned() {
    let fs = 48_000.0;
    let mut d = StereoDelay::new(fs, 1.0);
    d.set_times_ms(10.0, 10.0);
    d.set_offsets_ms(0.0, 0.0);
    d.set_feedback(0.5);
    d.snap_times();
    let (l, r) = run(&mut d, 20_000);
    for k in 0..l.len() {
        assert!((l[k] - r[k]).abs() < 1e-6, "channels diverged at {k}");
    }
}

#[test]
fn a_ping_pong_alternates_sides_and_needs_all_three_conditions() {
    // A ping-pong delay is three things at once: a mono source, feedback that goes
    // across rather than to itself, and the signal entering ONE side to begin with.
    // Drop any one and it stops alternating, so each is checked.
    let sr = 48_000.0;
    let taps = |focus: f32, crossfeed: f32| -> Vec<(f32, char)> {
        let mut d = StereoDelay::new(sr, 2.0);
        d.set_times_ms(300.0, 300.0);
        d.set_feedback(0.8);
        d.set_crossfeed(crossfeed);
        d.set_damping_hz(18_000.0);
        let n = (sr * 1.6) as usize;
        // A mono source, then routed by the focus control the plugin applies.
        let mono = 1.0f32;
        let mut in_l = vec![0.0f32; n];
        let mut in_r = vec![0.0f32; n];
        in_l[0] = (1.0 - focus) * mono + focus * mono;
        in_r[0] = (1.0 - focus) * mono;
        let (mut ol, mut or_) = (vec![0.0f32; n], vec![0.0f32; n]);
        d.process(&in_l, &in_r, &mut ol, &mut or_);
        let peak = ol
            .iter()
            .chain(or_.iter())
            .fold(0.0f32, |m, &x| m.max(x.abs()));
        let mut out = Vec::new();
        let mut last = 0usize;
        for k in 0..n {
            let (l, r) = (ol[k].abs(), or_[k].abs());
            if l.max(r) > peak * 0.15 && k > last + 2_400 {
                out.push((k as f32 / sr * 1e3, if l > r { 'L' } else { 'R' }));
                last = k;
            }
        }
        out
    };

    let proper = taps(1.0, 1.0);
    println!("  focus 1, crossfeed 1 (ping-pong):");
    for (ms, side) in &proper {
        println!("    {ms:7.1} ms  {side}");
    }
    assert!(
        proper.len() >= 4,
        "expected several repeats, got {proper:?}"
    );
    // The defining property: consecutive repeats land on opposite sides.
    for w in proper.windows(2) {
        assert_ne!(
            w[0].1, w[1].1,
            "repeats at {:.1} and {:.1} ms are on the same side; not alternating",
            w[0].0, w[1].0
        );
    }
    // And they are spaced one delay apart, not two.
    let gap = proper[1].0 - proper[0].0;
    assert!(
        (gap - 300.0).abs() < 15.0,
        "repeats should be one delay apart, got {gap:.1} ms"
    );

    // Without the input focus both lines are fed equally, so both sides sound at
    // once and there is nothing to alternate.
    let unfocused = taps(0.0, 1.0);
    println!("  focus 0, crossfeed 1 (both sides fed):");
    for (ms, side) in unfocused.iter().take(4) {
        println!("    {ms:7.1} ms  {side}");
    }
    let same_side = unfocused.windows(2).all(|w| w[0].1 == w[1].1);
    assert!(
        same_side,
        "with both lines fed equally the output is symmetric, so one side cannot lead"
    );
}

#[test]
fn per_line_feedback_can_match_the_tails_of_unequal_delays() {
    // A quarter note against a dotted eighth: the right line is 0.75 as long, so it
    // repeats more often and would die sooner at equal feedback. The exponent rule
    // should bring both to -60 dB at the same moment.
    let sr = 48_000.0;
    let (tau_l, tau_r) = (500.0f32, 375.0f32);
    let g_l = 0.6f32;
    let g_r = g_l.powf(tau_r / tau_l);

    let decay_to_60db = |fb_l: f32, fb_r: f32| -> (f32, f32) {
        let mut d = StereoDelay::new(sr, 2.0);
        d.set_times_ms(tau_l, tau_r);
        d.set_feedback_lr(fb_l, fb_r);
        d.set_crossfeed(0.0);
        d.set_damping_hz(20_000.0);
        let n = (sr * 20.0) as usize;
        let mut in_l = vec![0.0f32; n];
        let mut in_r = vec![0.0f32; n];
        in_l[0] = 1.0;
        in_r[0] = 1.0;
        let (mut ol, mut or_) = (vec![0.0f32; n], vec![0.0f32; n]);
        d.process(&in_l, &in_r, &mut ol, &mut or_);
        let last_above = |v: &[f32]| {
            let peak = v.iter().fold(0.0f32, |m, &x| m.max(x.abs()));
            let floor = peak * 0.001;
            v.iter()
                .enumerate()
                .filter(|(_, &x)| x.abs() > floor)
                .map(|(k, _)| k as f32 / sr)
                .fold(0.0f32, f32::max)
        };
        (last_above(&ol), last_above(&or_))
    };

    let (ml, mr) = decay_to_60db(g_l, g_r);
    println!("  matched   : L {ml:.3} s  R {mr:.3} s");
    let ratio = (ml / mr).max(mr / ml);
    assert!(
        ratio < 1.08,
        "matched feedback still gave tails {ml:.3} s and {mr:.3} s ({ratio:.3}x apart)"
    );

    // And without the correction the shorter line plainly dies first, so the test
    // cannot pass by the delays being too similar to tell apart.
    let (ul, ur) = decay_to_60db(g_l, g_l);
    println!("  unmatched : L {ul:.3} s  R {ur:.3} s");
    assert!(
        ur < ul * 0.85,
        "equal feedback should leave the shorter line's tail shorter: {ul:.3} vs {ur:.3}"
    );
}

#[test]
fn grain_in_the_loop_cannot_be_faked_outside_it() {
    // The distinguishing quantity is the *absolute* noise energy per repeat, not the
    // noise-to-signal ratio, whose rise as the tail decays proves nothing about
    // either placement. `README.md`.
    let sr = 48_000.0;
    let bits = 8.0;
    let feedback = 0.8f32;
    let run = |placement: Option<Placement>| -> Vec<f32> {
        let mut d = StereoDelay::new(sr, 1.0);
        d.set_times_ms(100.0, 100.0);
        d.snap_times();
        d.set_feedback(feedback);
        d.set_crossfeed(0.0);
        d.set_damping_hz(20_000.0);
        if let Some(p) = placement {
            d.set_placement(p);
            d.character_mut().set_bits(bits);
        }
        // A short noise burst: broadband, so it exercises the quantiser properly,
        // and deterministic, so the three runs differ only in the quantiser.
        let total = (sr * 1.0) as usize;
        let mut seed = 0x12345678u32;
        let mut input = vec![0.0f32; total];
        for v in input.iter_mut().take((sr * 0.05) as usize) {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            *v = ((seed >> 8) as f32 / 8388608.0 - 1.0) * 0.5;
        }
        let block = 256usize;
        let mut out = Vec::with_capacity(total);
        let mut ol = vec![0.0f32; block];
        let mut or_ = vec![0.0f32; block];
        for chunk in input.chunks(block) {
            let n = chunk.len();
            d.process(chunk, chunk, &mut ol[..n], &mut or_[..n]);
            out.extend_from_slice(&ol[..n]);
        }
        out
    };

    let clean = run(None);
    let looped = run(Some(Placement::InLoop));
    let posted = run(Some(Placement::Post));

    let noise_in_repeat = |q: &[f32], k: usize| -> f32 {
        let from = (sr * 0.1 * k as f32) as usize;
        let to = from + (sr * 0.05) as usize;
        q[from..to]
            .iter()
            .zip(&clean[from..to])
            .map(|(a, b)| (a - b) * (a - b))
            .sum::<f32>()
    };

    // Repeat 2 is the first both placements have touched: repeat 1 bypasses an
    // in-loop quantiser entirely, which makes a ramp measured from it infinite.
    println!("  repeat   in-loop noise   post noise   difference");
    let mut loop_first = 0.0f32;
    let mut loop_last = 0.0f32;
    let mut post_first = 0.0f32;
    let mut post_last = 0.0f32;
    for k in 1..=6 {
        let l = noise_in_repeat(&looped, k);
        let p = noise_in_repeat(&posted, k);
        println!(
            "  {k:>6}   {l:13.3e}   {p:10.3e}   {:+6.2} dB",
            10.0 * (l / p).max(1e-30).log10()
        );
        if k == 2 {
            loop_first = l;
            post_first = p;
        }
        loop_last = l;
        post_last = p;
    }

    assert_eq!(
        noise_in_repeat(&looped, 1),
        0.0,
        "the first repeat never enters the feedback path, so it must be untouched"
    );
    assert!(
        noise_in_repeat(&posted, 1) > 0.0,
        "a post quantiser shapes every repeat including the first"
    );

    let loop_ramp = 10.0 * (loop_last / loop_first).max(1e-30).log10();
    let post_ramp = 10.0 * (post_last / post_first).max(1e-30).log10();
    println!("  ramp from repeat 2 to 6: in-loop {loop_ramp:+.2} dB, post {post_ramp:+.2} dB");

    assert!(
        post_ramp.abs() < 3.0,
        "a post quantiser's noise should be flat across repeats, but it moved \
         {post_ramp:+.2} dB; the measurement is not isolating what it claims"
    );
    assert!(
        loop_ramp > post_ramp + 3.0,
        "in-loop noise ramped {loop_ramp:+.2} dB against post's {post_ramp:+.2} dB. \
         The accumulation is the claim; without it placement would not matter."
    );
}

#[test]
fn a_quantised_loop_still_dies() {
    // Quantisation in a feedback path is how limit cycles happen: an error that
    // quantises back to itself sustains forever, and in an audio loop that is a tone
    // that never stops. Mid-tread rounding is what prevents it, since anything below
    // half a step goes to exact zero.
    let sr = 48_000.0;
    for (bits, fb) in [(4.0f32, 0.9f32), (8.0, 0.95), (2.0, 0.99), (12.0, 0.999)] {
        let mut d = StereoDelay::new(sr, 1.0);
        d.set_times_ms(50.0, 50.0);
        d.snap_times();
        d.set_feedback(fb);
        d.set_damping_hz(20_000.0);
        d.character_mut().set_bits(bits);
        d.character_mut().set_drive(4.0);
        let block = 256usize;
        let mut l = vec![0.0f32; block];
        let mut r = vec![0.0f32; block];
        let mut ol = vec![0.0f32; block];
        let mut or_ = vec![0.0f32; block];
        l[0] = 1.0;
        r[0] = 1.0;
        d.process(&l, &r, &mut ol, &mut or_);
        l[0] = 0.0;
        r[0] = 0.0;
        // Long enough that any genuine decay is finished many times over.
        let mut peak = 0.0f32;
        let blocks = (sr * 120.0) as usize / block;
        for b in 0..blocks {
            d.process(&l, &r, &mut ol, &mut or_);
            if b > blocks / 2 {
                for v in &ol {
                    peak = peak.max(v.abs());
                }
            }
        }
        assert!(
            peak == 0.0,
            "{bits} bits at feedback {fb} left {peak:e} circulating after two \
             minutes: the quantiser has a limit cycle"
        );
    }
}

#[test]
fn an_in_loop_saturator_earns_feedback_past_unity() {
    // Why MAX_FEEDBACK exists. A nonlinearity inside the feedback path cuts the loop
    // gain it is inside as level rises, so the loop finds a level and sits there.
    // Without one the ceiling has to stay below unity, and the engine holds it there
    // even when a higher figure is asked for.
    let sr = 48_000.0;
    let ms = 150.0f32;
    let secs = 6.0f32;
    let repeats = secs / (ms * 1e-3);
    let run = |in_loop: bool, drive: f32, fb: f32| -> f32 {
        let mut d = StereoDelay::new(sr, 2.0);
        d.set_times_ms(ms, ms);
        d.snap_times();
        d.set_feedback(fb);
        d.set_crossfeed(0.0);
        d.set_damping_hz(20_000.0);
        d.set_placement(if in_loop {
            Placement::InLoop
        } else {
            Placement::Post
        });
        d.character_mut().set_drive(drive);
        let block = 256usize;
        let burst = (sr * 0.08) as usize;
        let total = (sr * secs) as usize;
        let mut input = vec![0.0f32; total];
        for (k, v) in input.iter_mut().enumerate().take(burst) {
            let env = (std::f32::consts::PI * k as f32 / burst as f32).sin();
            *v = (std::f32::consts::TAU * 500.0 * k as f32 / sr).sin() * env * 0.8;
        }
        let mut ol = vec![0.0f32; block];
        let mut or_ = vec![0.0f32; block];
        let mut peak = 0.0f32;
        for chunk in input.chunks(block) {
            let n = chunk.len();
            d.process(chunk, chunk, &mut ol[..n], &mut or_[..n]);
            for v in &ol[..n] {
                peak = peak.max(v.abs());
            }
        }
        peak
    };

    // What a linear loop would do over the same span, for scale.
    let unbounded = 1.5f32.powf(repeats);
    assert!(
        unbounded > 1e6,
        "the comparison should be stark: {unbounded:e}"
    );

    let saturated = run(true, 0.9, 1.5);
    assert!(
        saturated.is_finite() && saturated < 4.0,
        "an in-loop saturator at feedback 1.5 reached {saturated}, against a linear \
         loop's {unbounded:e}; it is supposed to bound the loop"
    );

    // Past unity must still build *something*, or the ceiling is pointless.
    let modest = run(true, 0.9, 1.0);
    assert!(
        saturated > modest,
        "feedback 1.5 ({saturated}) should exceed 1.0 ({modest})"
    );

    // After the delay, the saturator bounds the output and not the loop, so the
    // engine must hold the feedback below unity whatever is asked for.
    let posted_high = run(false, 0.9, 1.5);
    let posted_safe = run(false, 0.9, 0.995);
    assert!(
        (posted_high - posted_safe).abs() < 1e-3,
        "post placement at 1.5 gave {posted_high} and at 0.995 gave {posted_safe}; \
         the lower ceiling is supposed to still apply"
    );

    // And with no saturator at all, likewise.
    let clean_high = run(true, 0.0, 1.5);
    let clean_safe = run(true, 0.0, 0.995);
    assert!(
        (clean_high - clean_safe).abs() < 1e-3,
        "no saturator, but 1.5 gave {clean_high} and 0.995 gave {clean_safe}"
    );
}
/// Four taps stacked at one position must be exactly four times one tap, sample for
/// sample, through a long feedback tail. If any fed back, the two would diverge on the
/// second repeat and keep diverging: four times the energy round a loop at 0.7 is a
/// different decay, not a louder one.
#[test]
fn stacked_taps_are_louder_and_change_nothing_in_the_loop() {
    let sr = 48_000.0;
    let make = |count: usize| {
        let mut d = StereoDelay::new(sr, 1.0);
        d.set_times_ms(50.0, 50.0);
        d.set_feedback(0.7);
        d.set_crossfeed(0.0);
        d.set_taps(&vec![Tap::default(); count]);
        d
    };
    let mut one = make(1);
    let mut four = make(4);

    let n = (sr * 0.6) as usize;
    let mut input = vec![0.0f32; n];
    input[0] = 1.0;
    let silence = vec![0.0f32; n];
    let (mut a_l, mut a_r) = (vec![0.0; n], vec![0.0; n]);
    let (mut b_l, mut b_r) = (vec![0.0; n], vec![0.0; n]);
    one.process(&input, &silence, &mut a_l, &mut a_r);
    four.process(&input, &silence, &mut b_l, &mut b_r);

    let mut worst = 0.0f32;
    for k in 0..n {
        worst = worst.max((b_l[k] - 4.0 * a_l[k]).abs());
    }
    assert!(
        worst < 1e-5,
        "four stacked taps differed from four times one by {worst}"
    );
}

/// The train lands where the spacing says, in multiples of the base time.
///
/// Feedback is zero so the only thing in the output is the taps themselves; with
/// feedback the repeats would land on top of them and the peaks would not be
/// attributable.
#[test]
fn taps_land_at_multiples_of_the_base_time() {
    let sr = 48_000.0;
    let base_ms = 40.0;
    let spacing = 0.5;
    let mut d = StereoDelay::new(sr, 1.0);
    d.set_times_ms(base_ms, base_ms);
    d.set_feedback(0.0);
    d.set_crossfeed(0.0);
    d.set_taps(&TapSpine::new(4, spacing, 0.0).taps());

    // Let the time glide settle before measuring, or the first tap is still on its
    // way to the base time and every position below is read against the wrong base.
    let warm = (sr * 0.4) as usize;
    let quiet = vec![0.0f32; warm];
    let (mut wl, mut wr) = (vec![0.0; warm], vec![0.0; warm]);
    d.process(&quiet, &quiet, &mut wl, &mut wr);

    let n = (sr * 0.5) as usize;
    let mut input = vec![0.0f32; n];
    input[0] = 1.0;
    let silence = vec![0.0f32; n];
    let (mut out_l, mut out_r) = (vec![0.0; n], vec![0.0; n]);
    d.process(&input, &silence, &mut out_l, &mut out_r);

    let peak_at = |around: f32| {
        let centre = (around * 1e-3 * sr) as usize;
        let span = (2e-3 * sr) as usize;
        let lo = centre.saturating_sub(span);
        let hi = (centre + span).min(n - 1);
        let mut best = (lo, 0.0f32);
        for (i, v) in out_l.iter().enumerate().take(hi).skip(lo) {
            if v.abs() > best.1 {
                best = (i, v.abs());
            }
        }
        best
    };

    for k in 0..4 {
        let expected = base_ms * (1.0 + k as f32 * spacing);
        let (_, level) = peak_at(expected);
        assert!(
            level > 0.5,
            "no tap found near {expected} ms, the strongest was {level}"
        );
    }
    // And nothing between them: 1.25 base times is halfway between taps 0 and 1.
    let (_, between) = peak_at(base_ms * 1.25);
    assert!(
        between < 0.1,
        "something sits between the taps at {between}"
    );
}

/// Spread crossfades the image from the channels to the taps.
///
/// With a left-only input and no cross-feed, a spread of zero leaves the right output
/// silent. Turning spread up puts the odd taps on the right because their pan says so,
/// which is the only way a mono source can be given a moving train.
#[test]
fn spread_moves_the_odd_taps_across_and_zero_leaves_the_channels_alone() {
    let sr = 48_000.0;
    let run = |spread: f32| {
        let mut d = StereoDelay::new(sr, 1.0);
        d.set_times_ms(40.0, 40.0);
        d.set_feedback(0.0);
        d.set_crossfeed(0.0);
        d.set_taps(&TapSpine::new(2, 1.0, 0.0).taps());
        d.set_tap_spread(spread);

        let n = (sr * 0.3) as usize;
        let mut input = vec![0.0f32; n];
        input[0] = 1.0;
        let silence = vec![0.0f32; n];
        let (mut l, mut r) = (vec![0.0; n], vec![0.0; n]);
        d.process(&input, &silence, &mut l, &mut r);
        let energy = |v: &[f32]| v.iter().map(|x| x * x).sum::<f32>();
        (energy(&l), energy(&r))
    };

    let (left_only, right_at_zero) = run(0.0);
    assert!(left_only > 0.1, "the left output was empty");
    assert!(
        right_at_zero < 1e-9,
        "a spread of zero leaked {right_at_zero} into the right channel"
    );

    let (_, right_at_full) = run(1.0);
    assert!(
        right_at_full > 0.1,
        "a full spread left only {right_at_full} on the right"
    );
}
/// Balance of the arrivals at multiples of `base_ms`, +1 right and -1 left, by the
/// signed area over a window around each — the reasoning is in `taps` and
/// `../../primitives/multitap/README.md`.
fn arrival_balances(d: &mut StereoDelay, base_ms: f32, sr: f32, count: usize) -> Vec<f32> {
    let step = (base_ms * 1e-3 * sr) as usize;
    let (l, r) = run(d, step * (count + 2));
    let guard = (1e-3 * sr) as usize;
    (1..=count)
        .map(|k| {
            let at = k * step;
            let (mut sum_l, mut sum_r) = (0.0f32, 0.0f32);
            for i in at.saturating_sub(guard)..(at + guard).min(l.len() - 1) {
                sum_l += l[i];
                sum_r += r[i];
            }
            let (al, ar) = (sum_l.abs(), sum_r.abs());
            if al + ar > 1e-9 {
                (ar - al) / (ar + al)
            } else {
                0.0
            }
        })
        .collect()
}

/// The property every other claim about sends rests on: a pattern that sends nothing
/// is the delay as it was, and a send that tends to zero tends to that.
#[test]
fn a_pattern_that_sends_nothing_is_the_loop_as_it_always_was() {
    let sr = 48_000.0;
    let make = |send: f32| {
        let mut d = StereoDelay::new(sr, 1.0);
        d.set_times_ms(37.0, 37.0);
        d.snap_times();
        d.set_feedback(0.8);
        d.set_crossfeed(0.0);
        let mut taps = TapSpine::new(3, 1.0, 3.0).taps();
        taps[1].send = send;
        d.set_taps(&taps[..3]);
        d
    };
    let (plain_l, _) = run(&mut make(0.0), (sr * 0.4) as usize);
    let (zero_l, _) = run(&mut make(0.0), (sr * 0.4) as usize);
    assert_eq!(plain_l, zero_l, "two identical delays differed");

    // A vanishing send takes the sending path, so this is the normalisation being
    // continuous at zero and not the branch being skipped. Were the shares divided
    // by the tap count rather than weighed against a pinned base, this would be 6 dB
    // out rather than within a whisker.
    let (tiny_l, _) = run(&mut make(1e-6), (sr * 0.4) as usize);
    let worst = plain_l
        .iter()
        .zip(tiny_l.iter())
        .map(|(a, b)| (a - b).abs())
        .fold(0.0f32, f32::max);
    assert!(worst < 1e-4, "a vanishing send moved the output by {worst}");
}

/// Sends are shares of the feedback gain, not additions to it, so no pattern of them
/// can make the loop grow. This is the whole stability argument
/// (`../../primitives/multitap/README.md`).
#[test]
fn the_sends_share_the_feedback_gain_rather_than_adding_to_it() {
    let sr = 48_000.0;
    let mut d = StereoDelay::new(sr, 1.0);
    d.set_times_ms(23.0, 29.0);
    d.snap_times();
    d.set_feedback(0.95);
    d.set_crossfeed(0.5);
    let mut taps = [Tap::default(); MAX_TAPS];
    for (k, tap) in taps.iter_mut().enumerate() {
        tap.spacing = k as f32;
        tap.send = 1.0;
    }
    d.set_taps(&taps);

    let (l, r) = run(&mut d, (sr * 4.0) as usize);
    let peak_in = |v: &[f32], from: f32, to: f32| {
        let (a, b) = ((from * sr) as usize, (to * sr) as usize);
        v[a..b].iter().fold(0.0f32, |m, x| m.max(x.abs()))
    };
    let early = peak_in(&l, 0.2, 0.4).max(peak_in(&r, 0.2, 0.4));
    let late = peak_in(&l, 3.6, 3.9).max(peak_in(&r, 3.6, 3.9));
    assert!(
        late < early,
        "four taps sending at feedback 0.95 grew: {early} early, {late} late"
    );
    assert!(
        late.is_finite() && late < 10.0,
        "the loop ran away to {late}"
    );
}

/// A send measures from the feedback tap, so moving the output tap cannot move the
/// loop length. The repeats stay on the grid the base time sets.
#[test]
fn a_send_reads_from_the_feedback_tap_and_not_the_output_offset() {
    let sr = 48_000.0;
    let make = |offset_ms: f32| {
        let mut d = StereoDelay::new(sr, 1.0);
        d.set_times_ms(40.0, 40.0);
        d.snap_times();
        d.set_feedback(0.7);
        d.set_crossfeed(0.0);
        d.set_offsets_ms(offset_ms, offset_ms);
        let mut taps = [Tap::default(); 2];
        taps[1].spacing = 1.0;
        taps[1].send = 1.0;
        d.set_taps(&taps);
        d
    };
    // The shifted response is the plain one delayed by exactly the offset. A send
    // reading from the output tap would lengthen the loop by it, changing the
    // spacing and not only the position.
    let (plain, _) = run(&mut make(0.0), (sr * 0.5) as usize);
    let (shifted, _) = run(&mut make(7.0), (sr * 0.5) as usize);
    let shift = (7e-3 * sr) as usize;
    let mut worst = 0.0f32;
    for k in 0..plain.len() - shift {
        worst = worst.max((plain[k] - shifted[k + shift]).abs());
    }
    assert!(
        // A thousandth: the two runs read the same positions but not the same
        // fractional parts of them, and the cubic kernel leaves a residue of about
        // a ten-thousandth. A loop that had moved with the offset would be out by
        // order one, not by this.
        worst < 1e-3,
        "offsetting the output tap changed the train by {worst}, so the loop length \
         moved with it"
    );
}

/// A circular pattern needs no sends at all: base read at the end of the pattern,
/// earlier arrivals at negative spacings, so what recirculates is the whole pattern
/// (`../../primitives/multitap/README.md`).
#[test]
fn a_cluster_that_is_the_loop_repeats_its_pattern_instead_of_averaging_it() {
    let sr = 48_000.0;
    let base = 90.0;
    let mut d = StereoDelay::new(sr, 1.0);
    d.set_times_ms(base, base);
    d.snap_times();
    d.set_feedback(0.5);
    d.set_crossfeed(0.0);
    d.set_tap_spread(1.0);
    d.set_taps(&[
        Tap {
            spacing: 0.0,
            pan: 0.0,
            ..Tap::default()
        },
        Tap {
            spacing: -2.0 / 3.0,
            pan: 1.0,
            ..Tap::default()
        },
        Tap {
            spacing: -1.0 / 3.0,
            pan: -1.0,
            ..Tap::default()
        },
    ]);

    let third = base / 3.0;
    let balances = arrival_balances(&mut d, third, sr, 6);
    for (k, b) in balances.iter().enumerate() {
        let want = match k % 3 {
            0 => 1.0,
            1 => -1.0,
            _ => 0.0,
        };
        assert!(
            (b - want).abs() < 0.1,
            "arrival {k} read {b} where the pattern wants {want}: {balances:?}"
        );
    }
}

/// A voice with no depth stays where it is put while the rest of the sweep carries
/// on. An identity rather than a tolerance, which would pass for a tap that merely
/// moved a little: both paths compute `centre + 0 * m`.
#[test]
fn a_voice_with_no_depth_does_not_move_while_the_others_sweep() {
    let still = {
        let mut d = StereoDelay::new(48_000.0, 0.2);
        d.set_times_ms(14.0, 14.0);
        d.snap_times();
        d.set_modulation(2.0, 1.0, LfoShape::Sine, 0.0);
        d.set_taps(&[Tap {
            depth_scale: 0.0,
            ..Tap::default()
        }]);
        run(&mut d, 4_096)
    };
    let unmodulated = {
        let mut d = StereoDelay::new(48_000.0, 0.2);
        d.set_times_ms(14.0, 14.0);
        d.snap_times();
        d.set_modulation(0.0, 1.0, LfoShape::Sine, 0.0);
        run(&mut d, 4_096)
    };
    assert_eq!(
        still.0, unmodulated.0,
        "a tap at zero depth moved with the sweep"
    );

    // And the delay really was sweeping, or the claim is vacuous: the base read is
    // what the loop follows, and it is not the tap.
    let mut sweeping = StereoDelay::new(48_000.0, 0.2);
    sweeping.set_times_ms(14.0, 14.0);
    sweeping.snap_times();
    sweeping.set_modulation(2.0, 1.0, LfoShape::Sine, 0.0);
    sweeping.set_taps(&[Tap {
        depth_scale: 0.0,
        ..Tap::default()
    }]);
    let centre = 14.0 * 1e-3 * 48_000.0;
    let mut base_moved = 0.0f32;
    let mut tap_moved = 0.0f32;
    for _ in 0..64 {
        let (mut ol, mut or_) = ([0.0f32; 32], [0.0f32; 32]);
        sweeping.process(&[0.0; 32], &[0.0; 32], &mut ol, &mut or_);
        base_moved = base_moved.max((sweeping.last_delays()[0] - centre).abs());
        tap_moved = tap_moved.max((sweeping.last_tap_delays()[0][0] - centre).abs());
    }
    assert!(
        base_moved > 1.0,
        "the base read did not sweep: {base_moved}"
    );
    assert!(tap_moved < 1e-3, "the tap swept after all: {tap_moved}");
}

/// Two voices half a turn apart sit on opposite sides of the centre, which is the
/// Dimension relationship and the one a shared sweep could never produce.
#[test]
fn voices_half_a_turn_apart_straddle_the_centre() {
    let mut d = StereoDelay::new(48_000.0, 0.2);
    d.set_times_ms(14.0, 14.0);
    d.snap_times();
    d.set_modulation(2.0, 1.0, LfoShape::Sine, 0.0);
    d.set_taps(&[
        Tap::default(),
        Tap {
            phase_turns: 0.5,
            ..Tap::default()
        },
    ]);
    let centre = 14.0 * 1e-3 * 48_000.0;

    // Far enough into the cycle that both are well off the centre, and checked at
    // several points so the claim is not a coincidence of one instant.
    let mut checked = 0;
    for _ in 0..64 {
        let (mut ol, mut or_) = ([0.0f32; 64], [0.0f32; 64]);
        d.process(&[0.0; 64], &[0.0; 64], &mut ol, &mut or_);
        let taps = d.last_tap_delays()[0];
        let (a, b) = (taps[0] - centre, taps[1] - centre);
        if a.abs() > 1.0 {
            assert!(
                a * b < 0.0,
                "both voices are the same side of centre: {a} and {b}"
            );
            // Opposed, so they are as far apart as the sweep is wide.
            assert!((a + b).abs() < 1e-2, "{a} and {b} are not opposed");
            checked += 1;
        }
    }
    assert!(checked > 8, "the sweep never left the centre");
}

/// Three voices a third of a turn apart, which is what a tri-chorus is described by
/// and what the line count could not reach. Each with its own depth, because that is
/// the control the hardware has.
#[test]
fn three_voices_can_differ_in_depth_and_still_be_evenly_spread() {
    let mut d = StereoDelay::new(48_000.0, 0.2);
    d.set_times_ms(14.0, 14.0);
    d.snap_times();
    d.set_modulation(3.0, 4.0, LfoShape::Sine, 0.0);
    d.set_taps(&[
        Tap {
            depth_scale: 1.0,
            pan: -1.0,
            ..Tap::default()
        },
        Tap {
            phase_turns: 1.0 / 3.0,
            depth_scale: 0.6,
            pan: 0.0,
            ..Tap::default()
        },
        Tap {
            phase_turns: 2.0 / 3.0,
            depth_scale: 0.3,
            pan: 1.0,
            ..Tap::default()
        },
    ]);
    let centre = 14.0 * 1e-3 * 48_000.0;

    let mut reach = [0.0f32; 3];
    // Several full cycles at this rate: the oscillator is read at block edges, so a
    // run shorter than a cycle reads a voice before it has reached its own peak and
    // reports the depth it had got to rather than the depth it has.
    for _ in 0..400 {
        let (mut ol, mut or_) = ([0.0f32; 64], [0.0f32; 64]);
        d.process(&[0.0; 64], &[0.0; 64], &mut ol, &mut or_);
        let taps = d.last_tap_delays()[0];
        for (r, t) in reach.iter_mut().zip(taps.iter()) {
            *r = r.max((t - centre).abs());
        }
    }

    // Each voice reaches its own share of the depth, in the proportion it was given.
    let depth_samples = 3.0 * 1e-3 * 48_000.0;
    for (k, (got, want)) in reach.iter().zip([1.0f32, 0.6, 0.3].iter()).enumerate() {
        let expected = want * depth_samples;
        assert!(
            (got - expected).abs() < 0.05 * depth_samples,
            "voice {k} reached {got} samples where its depth asks for {expected}"
        );
    }
}

/// Pinned because the two calls look independent and are not: swapped, the knob is
/// silently replaced by whichever landmark the preset path passed, and nothing about
/// the sound says which is heard.
#[test]
fn the_shape_axis_has_to_be_set_after_the_call_that_takes_a_landmark() {
    let mut delay = StereoDelay::new(48_000.0, 0.5);

    delay.set_modulation(1.0, 1.0, LfoShape::Sine, 0.0);
    delay.set_mod_shape_axis(-0.4);
    assert_eq!(
        delay.mod_shape_axis(),
        -0.4,
        "the axis the caller asked for"
    );

    // The other order is the trap, and it is a quiet one: no error, no discontinuity,
    // just the landmark back.
    delay.set_mod_shape_axis(-0.4);
    delay.set_modulation(1.0, 1.0, LfoShape::Sine, 0.0);
    assert_eq!(
        delay.mod_shape_axis(),
        LfoShape::Sine.position(),
        "the landmark overwrote the axis, which is why the order is fixed"
    );
}
/// With nothing circulating, an in-loop character block is inaudible: the blocks
/// touch only what goes back on the line, and at zero feedback nothing goes back. A
/// chorus is exactly that case, so a front end wiring Flavour to the in-loop blocks
/// has a Flavour control that does nothing until the feedback comes up.
#[test]
fn in_loop_character_is_silent_when_nothing_circulates() {
    let sr = 48_000.0;
    let run = |bits: f32, placement: Placement| -> Vec<f32> {
        let mut d = StereoDelay::new(sr, 1.0);
        d.set_times_ms(8.0, 8.0);
        d.snap_times();
        d.set_feedback(0.0);
        d.set_crossfeed(0.0);
        d.set_damping_hz(2_000.0);
        d.set_placement(placement);
        if bits > 0.0 {
            d.character_mut().set_bits(bits);
            d.character_mut().set_drive(0.8);
        }
        let total = (sr * 0.1) as usize;
        let mut seed = 0x12345678u32;
        let mut input = vec![0.0f32; total];
        for v in input.iter_mut() {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            *v = ((seed >> 8) as f32 / 8388608.0 - 1.0) * 0.5;
        }
        let mut out = Vec::with_capacity(total);
        let (mut ol, mut or_) = (vec![0.0f32; 256], vec![0.0f32; 256]);
        for chunk in input.chunks(256) {
            let n = chunk.len();
            d.process(chunk, chunk, &mut ol[..n], &mut or_[..n]);
            out.extend_from_slice(&ol[..n]);
        }
        out
    };

    let clean = run(0.0, Placement::InLoop);
    let looped = run(4.0, Placement::InLoop);
    let posted = run(4.0, Placement::Post);

    let diff = |a: &[f32], b: &[f32]| -> f32 {
        a.iter()
            .zip(b)
            .map(|(x, y)| (x - y).abs())
            .fold(0.0, f32::max)
    };
    assert_eq!(
        diff(&clean, &looped),
        0.0,
        "an in-loop block changed the output with the feedback at zero"
    );
    assert!(
        diff(&clean, &posted) > 0.01,
        "a post block changed nothing either, so this test proves nothing"
    );
}

/// The claim [`StereoDelay::feedback_lead`] exists to make: a dotted eighth stays a
/// dotted eighth at every diffusion amount.
///
/// By energy centroid rather than peak, a diffused repeat being a smear tens of
/// milliseconds wide whose brightest sample wanders inside it. The first repeat is
/// held tighter, being read from the line and not the loop: if it moves, the
/// correction has been taken off the base time instead.
#[test]
fn diffusion_leaves_the_repeats_where_the_time_knob_put_them() {
    let fs = 48_000.0;
    const T: f32 = 300.0;

    let centroid = |x: &[f32], from_ms: f32, to_ms: f32| {
        let a = (from_ms * 1e-3 * fs) as usize;
        let b = ((to_ms * 1e-3 * fs) as usize).min(x.len());
        let energy: f32 = x[a..b].iter().map(|v| v * v).sum();
        assert!(energy > 0.0, "no energy between {from_ms} and {to_ms} ms");
        x[a..b]
            .iter()
            .enumerate()
            .map(|(i, v)| ((a + i) as f32 / fs * 1000.0) * v * v)
            .sum::<f32>()
            / energy
    };

    for amount in [0.0f32, 0.25, 0.5, 0.75, 1.0] {
        let mut d = StereoDelay::new(fs, 3.0);
        d.set_times_ms(T, T);
        d.set_feedback(0.75);
        d.set_crossfeed(0.0);
        d.set_damping_hz(18_000.0);
        d.set_diffusion(amount);
        d.clear();

        let n = (fs * 1.1) as usize;
        let (mut il, silence) = (vec![0.0f32; n], vec![0.0f32; n]);
        il[0] = 1.0;
        let (mut ol, mut or_) = (vec![0.0f32; n], vec![0.0f32; n]);
        d.process(&il, &silence, &mut ol, &mut or_);

        let first = centroid(&ol, T * 0.5, T * 1.5);
        assert!(
            (first - T).abs() < 1.0,
            "at diffusion {amount} the first repeat is at {first:.1} ms, not {T}: the \
             correction has been taken off the base time rather than the feedback read"
        );

        for k in 2..=3 {
            let want = T * k as f32;
            let got = centroid(&ol, want - T * 0.5, want + T * 0.5);
            assert!(
                (got - want).abs() < T * 0.04,
                "at diffusion {amount} repeat {k} is at {got:.1} ms, not {want:.1}: the \
                 loop is the diffuser chain's length out"
            );
        }
    }
}

/// Zero amount takes the chain out, and the bypass has to agree with the path it
/// stands in for or it is itself the artefact. The loop length is the part that must
/// match exactly, that being what the correction holds.
#[test]
fn taking_the_chain_out_at_zero_does_not_move_the_loop() {
    let fs = 48_000.0;
    let run = |amount: f32| {
        let mut d = StereoDelay::new(fs, 3.0);
        d.set_times_ms(250.0, 250.0);
        d.set_feedback(0.7);
        d.set_damping_hz(18_000.0);
        d.set_diffusion(amount);
        d.clear();
        let n = (fs * 0.8) as usize;
        let (mut il, silence) = (vec![0.0f32; n], vec![0.0f32; n]);
        il[0] = 1.0;
        let (mut ol, mut or_) = (vec![0.0f32; n], vec![0.0f32; n]);
        d.process(&il, &silence, &mut ol, &mut or_);
        ol
    };

    let off = run(0.0);
    assert_eq!(
        StereoDelay::new(fs, 3.0).feedback_lead(),
        [0.0; 2],
        "the chain is out at zero, so there is nothing to correct for"
    );

    // The second repeat, which is the first one the loop produced rather than the line.
    let peak_near = |x: &[f32], ms: f32| {
        let a = ((ms - 20.0) * 1e-3 * fs) as usize;
        let b = (((ms + 20.0) * 1e-3 * fs) as usize).min(x.len());
        x[a..b]
            .iter()
            .enumerate()
            .max_by(|p, q| p.1.abs().partial_cmp(&q.1.abs()).unwrap())
            .map(|(i, _)| (a + i) as f32 / fs * 1000.0)
            .unwrap()
    };
    assert!(
        (peak_near(&off, 500.0) - 500.0).abs() < 0.1,
        "the undiffused loop does not close at the time it was asked for, so the rest \
         of this test has no reference"
    );

    // And a faint amount, where the chain is present but barely, lands in the same place.
    let faint = run(0.02);
    assert!(
        (peak_near(&faint, 500.0) - 500.0).abs() < 1.0,
        "the loop steps as the amount leaves zero, which is the boundary the allpass \
         about and the one the floor-scaled lengths were supposed to remove"
    );
}

/// A chain longer than the delay it sits in cannot be corrected for: a correction
/// bigger than the delay would read the feedback tap through the write pointer.
#[test]
fn the_diffuser_chain_never_outgrows_the_delay_it_sits_in() {
    let fs = 48_000.0;
    let nominal = DIFFUSER_MS.iter().sum::<f32>() * 1e-3 * fs;
    for ms in [5.0f32, 10.0, 20.0, 50.0, 120.0, 400.0, 1_500.0] {
        let mut d = StereoDelay::new(fs, 3.0);
        d.set_times_ms(ms, ms);
        d.set_diffusion(1.0);
        let lead = d.feedback_lead();
        let samples = ms * 1e-3 * fs;
        for (line, &l) in lead.iter().enumerate() {
            // Half, not `MAX_DIFFUSER_SHARE`. Reading the constant under test back out
            // of the code is how the first version of this passed with the cap removed:
            // the bound moved with the thing it was bounding. Half the delay is the
            // criterion the cap exists to satisfy and is true of any cap worth having.
            assert!(
                l <= samples * 0.5,
                "at {ms} ms line {line} wants {l:.1} samples of diffuser against a \
                 {samples:.1}-sample delay, which cannot be corrected for"
            );
            assert!(l > 0.0, "at {ms} ms line {line} has no chain at all");
        }
        // And the cap has to be what is doing it: below the point where the nominal
        // chain stops fitting, the chain must actually be shorter than nominal.
        if samples * 0.5 < nominal {
            assert!(
                lead[0] < nominal,
                "at {ms} ms the chain is still its full {nominal:.0} samples, so it is \
                 fitting by luck rather than by the cap"
            );
        }
    }

    // Different times per line, the only way the cap's own choice shows: taken
    // against the shorter of the two, so both sides get one chain. Per line, a short
    // delay's diffuser would be heard as a width rather than a smear.
    let mut d = StereoDelay::new(fs, 3.0);
    d.set_times_ms(20.0, 900.0);
    d.set_diffusion(1.0);
    let lead = d.feedback_lead();
    assert!(
        (lead[0] - lead[1]).abs() < 1.0,
        "a 20 ms line got {:.1} samples of diffuser and a 900 ms line {:.1}, so the cap \
         is per line and audible as a width",
        lead[0],
        lead[1]
    );
}

mod first_block_tests {
    use super::*;

    /// A delay that has never processed audio arrives at its time rather than gliding.
    ///
    /// The glide is right for a hand on the Time knob and wrong for the first block of a
    /// patch, where it sweeps every read up from one sample and is heard as a zip. Host
    /// order exposes it: `activate` and `reset` both run before the plugin has seen a
    /// parameter.
    #[test]
    fn a_delay_that_has_not_run_yet_arrives_at_its_time_instead_of_sweeping_up_to_it() {
        let mut d = StereoDelay::new(48_000.0, 2.0);
        d.clear();

        // What a plugin's first `configure` does, after `activate` and `reset`.
        d.set_times_ms(400.0, 400.0);
        let want = 0.4 * 48_000.0;
        assert!(
            (d.times_samples()[0] - want).abs() < 1.0,
            "the time was still gliding before a block ran: {} samples, not {want}",
            d.times_samples()[0]
        );

        // And once audio has run, the knob glides again rather than jumping.
        let mut out = ([0.0f32; 64], [0.0f32; 64]);
        d.process(&[0.0; 64], &[0.0; 64], &mut out.0, &mut out.1);
        d.set_times_ms(50.0, 50.0);
        assert!(
            d.times_samples()[0] > want * 0.9,
            "the time jumped mid-audio instead of gliding: {} samples",
            d.times_samples()[0]
        );
    }
}
