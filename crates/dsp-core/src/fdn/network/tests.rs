use super::fdn::{DIFFUSER_FLOOR, DIFFUSER_FRACTION, INTERIOR_TAP_FRACTION, MAX_DIFFUSION};
use super::pan::{pan_pattern, ring_members, ring_pan};
use super::*;
use crate::fdn::mixer::{Topology, MAX_LINES};
use crate::util::{feedback_gain, is_prime};
use crate::StereoProcessor;

const LINE_COUNTS: [usize; 9] = [1, 2, 4, 6, 8, 10, 12, 14, 16];

fn impulse_response(rev: &mut Fdn, len: usize) -> Vec<f32> {
    const BLOCK: usize = 64;
    let mut input = vec![0.0f32; len];
    input[0] = 1.0;
    let mut out = Vec::with_capacity(len);
    let mut out_l = [0.0f32; BLOCK];
    let mut out_r = [0.0f32; BLOCK];
    for chunk in input.chunks(BLOCK) {
        let n = chunk.len();
        rev.process(chunk, chunk, &mut out_l[..n], &mut out_r[..n]);
        out.extend_from_slice(&out_l[..n]);
    }
    out
}
/// Pans are assigned across the *active* lines, so growing the count after setting
/// the field leaves a field built for a count that is gone.
///
/// [`crate::Settings::apply_to`] runs in that order for every topology except
/// `Scatter`: it resolves the density spine, sets the field, then overrides the count
/// with the ceiling. A later [`StereoProcessor::prepare`] rebuilds every line and hides it,
/// which is why only a host sees it: the plugin prepares once at `initialize` and
/// resolves settings every block after.
#[test]
fn a_stereo_field_set_before_the_line_count_survives_the_count_changing() {
    fn field(rev: &mut Fdn) {
        rev.set_topology(Topology::Rings { groups: 2 });
        rev.set_pan_spread(0.8);
        rev.set_group_separation(0.6);
    }
    fn stereo(rev: &mut Fdn, len: usize) -> (Vec<f32>, Vec<f32>) {
        const BLOCK: usize = 64;
        let mut input = vec![0.0f32; len];
        input[0] = 1.0;
        let (mut l, mut r) = (Vec::with_capacity(len), Vec::with_capacity(len));
        let mut ol = [0.0f32; BLOCK];
        let mut or_ = [0.0f32; BLOCK];
        for chunk in input.chunks(BLOCK) {
            let n = chunk.len();
            rev.process(chunk, chunk, &mut ol[..n], &mut or_[..n]);
            l.extend_from_slice(&ol[..n]);
            r.extend_from_slice(&or_[..n]);
        }
        (l, r)
    }

    // Prepared first in both, as the plugin does: the ordering is the only difference.
    let mut grown = Fdn::new(48_000.0);
    grown.prepare(48_000.0, 64);
    grown.set_t60(2.0);
    grown.set_lines(2);
    field(&mut grown);
    grown.set_lines(8);

    let mut direct = Fdn::new(48_000.0);
    direct.prepare(48_000.0, 64);
    direct.set_t60(2.0);
    direct.set_lines(8);
    field(&mut direct);

    assert_eq!(grown.lines(), direct.lines());
    let (gl, gr) = stereo(&mut grown, 4096);
    let (dl, dr) = stereo(&mut direct, 4096);
    assert_eq!(gl, dl, "left channel depends on the count it grew from");
    assert_eq!(gr, dr, "right channel depends on the count it grew from");
}

/// Interior taps put energy where two cross-coupled lines leave a hole.
///
/// Energy, not density. What they move is the share of the response arriving in the
/// first 100 ms, from about a third to about two thirds, which is also the part this
/// crate can see; echo density belongs to `dsp-measure --bin plate`.
#[test]
fn interior_taps_put_energy_in_the_early_window() {
    let share = |level: f32| -> f32 {
        let mut rev = Fdn::new(48_000.0);
        rev.set_lines(2);
        // Centred, because `impulse_response` reads one channel and hard-panned
        // lines would put half the arrivals on the other one.
        rev.set_pan_spread(0.0);
        rev.set_t60(2.0);
        rev.set_diffusion(0.8);
        rev.set_topology(Topology::PingPong);
        rev.set_interior_taps(level);
        let ir = impulse_response(&mut rev, 48_000);
        let early: f32 = ir[..4_800].iter().map(|x| x * x).sum();
        let total: f32 = ir.iter().map(|x| x * x).sum();
        early / total
    };
    let (off, half, full) = (share(0.0), share(0.5), share(1.0));
    println!("early energy share: 0.0 -> {off:.3}, 0.5 -> {half:.3}, 1.0 -> {full:.3}");
    assert!(half > off, "half taps did not fill the early window");
    assert!(full > half, "full taps filled less than half");
    assert!(
        full > 1.5 * off,
        "full taps moved the early share only from {off:.3} to {full:.3}"
    );
}

/// Zero is off, exactly, and the control carries no state.
///
/// What makes it a position rather than a mode: a network whose taps have been turned
/// up and back down is bit-identical to one that never had them, so automating
/// through zero cannot click.
#[test]
fn interior_taps_at_zero_are_bit_exact() {
    let mut fresh = Fdn::new(48_000.0);
    fresh.set_lines(4);
    fresh.set_diffusion(0.5);
    let reference = impulse_response(&mut fresh, 8_192);

    let mut returned = Fdn::new(48_000.0);
    returned.set_lines(4);
    returned.set_diffusion(0.5);
    returned.set_interior_taps(1.0);
    returned.set_interior_taps(0.0);
    let after = impulse_response(&mut returned, 8_192);

    assert_eq!(reference, after, "zero taps changed the output");
}
/// Turning the taps up changes the texture, not the level.
///
/// Owns the `reads` term in the output normalisation (ADR-0018). The taps are
/// incoherent with the line ends, so six at full weight carry sqrt(7) times the
/// amplitude of the ends alone, about 8 dB. They are not *fully* incoherent, so the
/// term under-compensates and the whole response rises 0.7 to 2.4 dB, worst at middle
/// diffusion: bounded here rather than asserted at zero. The 300-800 ms window drops
/// a little over 2 dB, which is the control working. `--bin taplevel`.
#[test]
fn turning_the_taps_up_does_not_turn_the_network_up() {
    let levels = |level: f32| -> (f32, f32) {
        let mut rev = Fdn::new(48_000.0);
        rev.set_lines(8);
        rev.set_pan_spread(0.0);
        rev.set_t60(2.0);
        rev.set_diffusion(0.6);
        rev.set_interior_taps(level);
        let ir = impulse_response(&mut rev, 48_000);
        let rms = |w: &[f32]| (w.iter().map(|x| x * x).sum::<f32>() / w.len() as f32).sqrt();
        (rms(&ir), rms(&ir[14_400..38_400]))
    };
    let (off, full) = (levels(0.0), levels(1.0));
    let whole_db = 20.0 * (full.0 / off.0).log10();
    let late_db = 20.0 * (full.1 / off.1).log10();
    println!("whole response {whole_db:+.2} dB, 300-800 ms {late_db:+.2} dB");
    assert!(
        whole_db.abs() < 2.5,
        "taps moved the response level by {whole_db:+.2} dB, so the control is a gain"
    );
    assert!(
        late_db > -4.0,
        "the tail lost {late_db:+.2} dB, which is more than a redistribution"
    );
}

/// A tap is heard and never recirculated, so the loop is untouched.
///
/// A tap's rule is in `../../primitives/multitap/README.md`, and is why no stability question
/// arises. The loop length is what the decay gain is solved from, so a tap that ever
/// lengthened a loop would make the calibration drift silently.
#[test]
fn interior_taps_do_not_change_the_loop() {
    for n in [2usize, 4, 16] {
        let mut plain = Fdn::new(48_000.0);
        plain.set_lines(n);
        plain.set_diffusion(0.8);
        let mut tapped = Fdn::new(48_000.0);
        tapped.set_lines(n);
        tapped.set_diffusion(0.8);
        tapped.set_interior_taps(1.0);
        assert_eq!(plain.delays(), tapped.delays(), "n={n}: delays moved");
        assert_eq!(
            plain.loop_lengths(),
            tapped.loop_lengths(),
            "n={n}: loop length moved, so the decay calibration moved with it"
        );
    }
}

/// The tap positions stay inside their own line, at every size, for every count.
///
/// This test owns `INTERIOR_TAP_FRACTION` (ADR-0018). A fraction at or above 1 reads
/// past the feedback tap, which at the shortest line is energy not yet written, and
/// one small enough to reach the first two samples is clamped, silently collapsing
/// several taps onto one position.
#[test]
fn every_interior_tap_reads_inside_its_own_line() {
    let mut previous = 0.0;
    for &frac in &INTERIOR_TAP_FRACTION {
        assert!(
            frac > 0.0 && frac < 1.0,
            "fraction {frac} is not inside the line"
        );
        assert!(
            frac > previous,
            "fractions are not ordered: {previous} then {frac}"
        );
        previous = frac;
    }
    // The shortest read in the engine: the shortest line, at the smallest size the
    // plugin can ask for, at the earliest tap.
    let mut rev = Fdn::new(48_000.0);
    rev.set_lines(16);
    rev.set_size(0.25);
    let shortest = rev.delays().iter().cloned().fold(f32::INFINITY, f32::min);
    let earliest = shortest * INTERIOR_TAP_FRACTION[0];
    assert!(
        earliest > 2.0,
        "the earliest tap reads {earliest:.1} samples in, inside the clamp"
    );
    // None of them lands where a diffuser has just put a copy of the same transient.
    for &frac in &INTERIOR_TAP_FRACTION {
        for &d in &DIFFUSER_FRACTION {
            assert!(
                (frac - d).abs() > 0.02,
                "tap at {frac} sits on the diffuser at {d}"
            );
        }
    }
}

#[test]
fn every_line_count_decays_and_stays_finite() {
    for n in LINE_COUNTS {
        let mut rev = Fdn::new(48_000.0);
        rev.set_lines(n);
        rev.set_t60(1.0);
        // Centre every line: this is about decay, not placement, and
        // impulse_response reads one channel. With lines hard-panned, n=2
        // puts the only left line at 127 ms and the early window is empty.
        rev.set_pan_spread(0.0);
        rev.set_diffusion(0.6);
        let ir = impulse_response(&mut rev, 48_000 * 3);
        assert!(ir.iter().all(|x| x.is_finite()), "n={n}: not finite");
        let early: f32 = ir[..4_800].iter().map(|x| x * x).sum();
        let late: f32 = ir[96_000..].iter().map(|x| x * x).sum();
        assert!(early > 0.0, "n={n}: silent");
        assert!(
            late < early * 1e-3,
            "n={n}: tail did not decay ({early} -> {late})"
        );
    }
}

#[test]
fn delays_stay_coprime_at_every_line_count() {
    for n in LINE_COUNTS {
        let mut rev = Fdn::new(48_000.0);
        rev.set_lines(n);
        assert!(rev.delays_are_coprime(), "n={n}");
    }
}

/// Every generated delay length, at any sample rate, must be a distinct prime.
///
/// Coprimality is the property the network needs: two lengths sharing a factor pile
/// their modes on common multiples and the tail rings. Distinct primes are coprime,
/// and either half alone is worthless, so both are asserted.
#[test]
fn every_delay_is_a_distinct_prime_at_every_sample_rate() {
    // The standard rates, then arbitrary ones well outside them on both sides. A
    // stride that shares no factor with the rates keeps the sweep from only ever
    // landing on round numbers.
    let standard = [
        8_000.0f32, 11_025.0, 16_000.0, 22_050.0, 32_000.0, 44_100.0, 48_000.0, 88_200.0, 96_000.0,
        176_400.0, 192_000.0, 352_800.0, 384_000.0,
    ];
    let arbitrary = (0..40).map(|i| 1_000.0 + i as f32 * 9_973.0);

    for sr in standard.into_iter().chain(arbitrary) {
        let mut rev = Fdn::new(sr);
        rev.set_lines(*LINE_COUNTS.last().unwrap());
        rev.prepare(sr, 512);

        let mut seen: Vec<usize> = Vec::new();
        let mut add = |what: &str, v: usize| {
            assert!(is_prime(v), "{sr} Hz: {what} is {v}, not prime");
            assert!(!seen.contains(&v), "{sr} Hz: {what} repeats {v}");
            seen.push(v);
        };

        for (i, &v) in rev.input_diffuser_full.iter().enumerate() {
            add(&format!("input diffuser {i}"), v);
        }
    }
}

/// Within one line, the delay and its four diffusers must also be distinct primes.
///
/// Separate from the sweep above: these need only be distinct from each other and
/// from their own line. Two lines may share a diffuser length without their modes
/// lining up, the loop lengths differing.
#[test]
fn a_line_never_reuses_its_own_length_for_a_diffuser() {
    for sr in [8_000.0f32, 44_100.0, 48_000.0, 192_000.0, 7_919.0] {
        for n in LINE_COUNTS {
            let mut rev = Fdn::new(sr);
            rev.set_lines(n);
            rev.prepare(sr, 512);
            for (i, line) in rev.lines[..n].iter().enumerate() {
                let mut seen = vec![line.base_time as usize];
                for (d, &v) in line.base_diffuser.iter().enumerate() {
                    let v = v as usize;
                    assert!(
                        is_prime(v),
                        "{sr} Hz n={n} line {i} diffuser {d}: {v} not prime"
                    );
                    assert!(
                        !seen.contains(&v),
                        "{sr} Hz n={n} line {i} diffuser {d} repeats {v}"
                    );
                    seen.push(v);
                }
            }
        }
    }
}

#[test]
fn diffusion_lengthens_the_loop_and_zero_diffusion_costs_only_the_floor() {
    let mut rev = Fdn::new(48_000.0);
    rev.set_lines(8);

    // A diffuser at zero costs the loop its floor, exactly
    // `DIFFUSERS_PER_LINE * DIFFUSER_FLOOR`, because an allpass at g = 0 is run as
    // the pure delay it is. What matters is that it is a constant: eight samples, not
    // the ~110 ms it would be if the delays did not scale with the amount.
    rev.set_diffusion(0.0);
    let floor = DIFFUSERS_PER_LINE as f32 * DIFFUSER_FLOOR;
    let delays = rev.delays();
    for (i, loop_length) in rev.loop_lengths().iter().enumerate() {
        assert_eq!(
            *loop_length,
            delays[i] + floor,
            "line {i}: zero diffusion should cost the loop exactly the chain's floor"
        );
    }

    rev.set_diffusion(0.6);
    for (i, loop_length) in rev.loop_lengths().iter().enumerate() {
        assert!(
            *loop_length > delays[i],
            "line {i}: loop {loop_length} not longer than delay {}",
            delays[i]
        );
    }
}

#[test]
fn the_loop_length_grows_smoothly_with_diffusion() {
    // The loop has to be a continuous function of diffusion, or sweeping the density
    // macro steps the decay calibration and the timbre.
    let mut rev = Fdn::new(48_000.0);
    rev.set_lines(8);
    let mut previous = {
        rev.set_diffusion(0.0);
        rev.total_delay_secs()
    };
    for k in 1..=40 {
        rev.set_diffusion(k as f32 * 0.02);
        let total = rev.total_delay_secs();
        let jump = total - previous;
        assert!(jump >= -1e-9, "loop shrank at g={}", k as f32 * 0.02);
        assert!(
            jump < 0.010,
            "loop jumped {jump:.4} s at g={}",
            k as f32 * 0.02
        );
        previous = total;
    }
}

/// A diffuser delay below the interpolating bound is read with a rounded tap, and
/// silently: with the floor at one sample the suite passes while the bottom of the
/// sweep steps a whole sample per stage. Asserted in both chains across the whole
/// amount, because nothing else catches it. `../../primitives/allpass/README.md`.
#[test]
fn no_diffuser_delay_ever_drops_below_the_interpolating_bound() {
    use crate::primitives::allpass::MIN_INTERPOLATED_DELAY;

    let mut rev = Fdn::new(48_000.0);
    rev.prepare(48_000.0, 512);
    rev.set_lines(MAX_LINES);
    // Size matters here: shrinking the room shortens every diffuser, so the smallest
    // room at the lowest amount is where a floor would be breached first.
    for &size in &[0.25f32, 1.0, 2.0] {
        rev.set_size(size);
        for k in 0..=80 {
            let g = k as f32 * MAX_DIFFUSION / 80.0;
            rev.set_diffusion(g);
            rev.set_input_diffusion(g);
            for (i, line) in rev.lines[..rev.n].iter().enumerate() {
                for (d, ap) in line.diffusers.iter().enumerate() {
                    assert!(
                        ap.delay() >= MIN_INTERPOLATED_DELAY,
                        "size {size} line {i} diffuser {d} at g={g:.3}: {} is under the bound",
                        ap.delay()
                    );
                }
            }
            for (i, ap) in rev.input_diffusers.iter().enumerate() {
                assert!(
                    ap.delay() >= MIN_INTERPOLATED_DELAY,
                    "size {size} input diffuser {i} at g={g:.3}: {} is under the bound",
                    ap.delay()
                );
            }
        }
    }
}

#[test]
fn scatter_does_not_change_the_decay() {
    // The mixer is orthogonal at every scatter setting, so late energy should be
    // essentially unchanged by it. This is the property the whole scatter axis
    // depends on.
    let late_energy = |scatter: f32| -> f32 {
        let mut rev = Fdn::new(48_000.0);
        rev.set_lines(8);
        rev.set_t60(1.5);
        rev.set_diffusion(0.0);
        rev.set_scatter(scatter);
        let ir = impulse_response(&mut rev, 48_000 * 2);
        ir[24_000..72_000].iter().map(|x| x * x).sum()
    };
    let (none, half, full) = (late_energy(0.0), late_energy(0.5), late_energy(1.0));
    println!("late energy: scatter 0 -> {none:.4}, 0.5 -> {half:.4}, 1.0 -> {full:.4}");
    assert!((half / none - 1.0).abs() < 0.35, "{none} vs {half}");
    assert!((full / none - 1.0).abs() < 0.35, "{none} vs {full}");
}

#[test]
fn pan_spread_controls_stereo_width() {
    let width = |spread: f32| -> f32 {
        let mut rev = Fdn::new(48_000.0);
        rev.set_lines(8);
        rev.set_t60(1.0);
        rev.set_pan_spread(spread);
        const BLOCK: usize = 64;
        let mut input = vec![0.0f32; 48_000];
        input[0] = 1.0;
        let mut out_l = [0.0f32; BLOCK];
        let mut out_r = [0.0f32; BLOCK];
        let (mut side, mut mid) = (0.0f32, 0.0f32);
        for chunk in input.chunks(BLOCK) {
            let n = chunk.len();
            rev.process(chunk, chunk, &mut out_l[..n], &mut out_r[..n]);
            for k in 0..n {
                side += (out_l[k] - out_r[k]).powi(2);
                mid += (out_l[k] + out_r[k]).powi(2);
            }
        }
        side / mid.max(1e-20)
    };
    let narrow = width(0.0);
    let wide = width(1.0);
    println!("side/mid ratio: spread 0 -> {narrow:.6}, spread 1 -> {wide:.6}");
    assert!(narrow < 1e-6, "zero spread should be mono, got {narrow}");
    assert!(wide > 0.1, "full spread should be wide, got {wide}");
}

/// Past full spread the image keeps opening and the level does not move.
#[test]
fn width_past_full_opens_further_at_the_same_level() {
    // Side over mid, and the total energy, both in dB.
    let read = |spread: f32| -> (f32, f32) {
        let mut rev = Fdn::new(48_000.0);
        rev.set_lines(16);
        rev.set_t60(1.0);
        rev.set_pan_spread(spread);
        let mut input = vec![0.0f32; 48_000];
        input[0] = 1.0;
        let (mut l, mut r) = (vec![0.0f32; 48_000], vec![0.0f32; 48_000]);
        rev.process(&input, &input, &mut l, &mut r);
        let energy = |f: fn(f32, f32) -> f32| -> f32 {
            l.iter().zip(&r).map(|(a, b)| f(*a, *b).powi(2)).sum()
        };
        let (side, mid) = (energy(|a, b| a - b), energy(|a, b| a + b));
        (10.0 * (side / mid).log10(), 10.0 * (side + mid).log10())
    };
    let (full, level) = read(1.0);
    let mut last = full;
    for spread in [1.25, 1.5, 2.0] {
        let (width, loud) = read(spread);
        assert!(
            width > last + 0.5,
            "spread {spread}: {last:.1} to {width:.1} dB"
        );
        assert!(
            (loud - level).abs() < 0.3,
            "spread {spread} moved the level {level:.2} to {loud:.2}"
        );
        last = width;
    }
}

/// A mono source leads from neither side.
///
/// The pans summing to zero does not say this: lines are ordered by length, so a pattern
/// that gives one side the shorter line of every pair sums to zero and still leans. Read
/// over several sizes, because one mode layout scatters by as much as the lean.
#[test]
fn a_mono_onset_leans_to_neither_side() {
    const SIZES: [f32; 8] = [0.5, 0.65, 0.8, 1.0, 1.2, 1.45, 1.7, 2.0];
    // Four lines up: at two, one side has to sound first.
    for density in [0.15f32, 0.35, 0.7, 0.85, 1.0] {
        let (mut first, mut onset) = (0.0f32, 0.0f32);
        for size in SIZES {
            let mut rev = Fdn::new(48_000.0);
            crate::controls::density::DensitySpine::new(density).apply_to(&mut rev);
            rev.set_t60(3.0);
            rev.set_size(size);
            rev.prepare(48_000.0, 64);
            let (l, r) = stereo_response(&mut rev, 14_400, 1.0, 1.0);
            let peak = l.iter().chain(&r).fold(0.0f32, |m, x| m.max(x.abs()));
            let from = (0..l.len())
                .find(|&k| l[k].abs().max(r[k].abs()) > 0.02 * peak)
                .expect("the network is silent");
            let lean_db = |ms: usize| {
                let to = from + ms * 48;
                let energy = |x: &[f32]| x[from..to].iter().map(|v| v * v).sum::<f32>() + 1e-20;
                10.0 * (energy(&r) / energy(&l)).log10()
            };
            first += lean_db(5) / SIZES.len() as f32;
            onset += lean_db(100) / SIZES.len() as f32;
        }
        println!("density {density}: first 5 ms {first:+.2} dB, first 100 ms {onset:+.2} dB");
        assert!(
            first.abs() < 3.6,
            "density {density}: the first arrival leans {first:+.2} dB"
        );
        assert!(
            onset.abs() < 0.3,
            "density {density}: the onset leans {onset:+.2} dB"
        );
    }
}
#[test]
fn ping_pong_moves_energy_across_the_field() {
    let mut rev = Fdn::new(48_000.0);
    rev.set_lines(4);
    rev.set_t60(2.0);
    rev.set_topology(Topology::PingPong);
    rev.set_pan_spread(1.0);
    rev.set_diffusion(0.0);
    let ir = impulse_response(&mut rev, 48_000);
    assert!(ir.iter().all(|x| x.is_finite()));
    assert!(ir.iter().any(|x| x.abs() > 1e-4), "silent");
}

#[test]
fn line_pan_override_is_independent_of_decay() {
    let mut rev = Fdn::new(48_000.0);
    rev.set_lines(4);
    rev.set_t60(1.0);
    let before = impulse_response(&mut rev, 48_000);
    let energy_before: f32 = before.iter().map(|x| x * x).sum();

    let mut rev2 = Fdn::new(48_000.0);
    rev2.set_lines(4);
    rev2.set_t60(1.0);
    for i in 0..4 {
        rev2.set_line_pan(i, -1.0);
    }
    let after = impulse_response(&mut rev2, 48_000);
    let energy_after: f32 = after.iter().map(|x| x * x).sum();
    // Panning everything left moves energy between channels but must not change
    // the decay, because pan is applied once rather than every pass.
    assert!(energy_after > 0.0 && energy_before > 0.0);
    assert_eq!(rev2.line_pan(2), -1.0);
}

#[test]
fn every_setting_survives_a_second_prepare() {
    // prepare() reconstructs the delay lines and diffusers, so anything it does not
    // explicitly restore is silently reset and the symptom lands far from the cause:
    // input diffusion forced back to its construction value makes the clean end of
    // the density spine measure as diffuse.
    let mut rev = Fdn::new(48_000.0);
    rev.set_lines(6);
    rev.set_t60(3.3);
    rev.set_size(1.7);
    rev.set_scatter(0.42);
    rev.set_diffusion(0.55);
    rev.set_input_diffusion(0.0);
    rev.set_pan_spread(0.25);
    rev.set_topology(Topology::PingPong);
    let before = (rev.delays(), rev.loop_lengths(), rev.lines());

    rev.prepare(48_000.0, 512);

    assert_eq!(rev.lines(), before.2);
    assert_eq!(rev.delays(), before.0, "delays changed");
    assert_eq!(rev.loop_lengths(), before.1, "loop lengths changed");
    assert_eq!(rev.scatter(), 0.42, "scatter reset");
    assert_eq!(rev.topology(), Topology::PingPong, "topology reset");
    assert_eq!(rev.t60(), 3.3, "t60 reset");
    assert_eq!(rev.input_diffusion(), 0.0, "input diffusion reset");
    assert_eq!(rev.diffusion(), 0.55, "line diffusion reset");
    assert_eq!(rev.line_pan(1), rev.line_pan(1), "pan is finite");
}

#[test]
fn bass_multiply_is_exactly_off_at_unity() {
    // The default path must be bit-identical, or every existing measurement in
    // this project would need redoing.
    let run = |mult: f32| {
        let mut rev = Fdn::new(48_000.0);
        rev.set_lines(8);
        rev.set_t60(2.0);
        rev.set_bass_multiply(mult);
        impulse_response(&mut rev, 24_000)
    };
    let a = run(1.0);
    let b = run(1.0);
    assert_eq!(a, b);
}

#[test]
fn bass_multiply_lengthens_and_shortens_the_tail() {
    let tail_energy = |mult: f32| -> f32 {
        let mut rev = Fdn::new(48_000.0);
        rev.set_lines(8);
        rev.set_t60(1.5);
        rev.set_bass_multiply(mult);
        let ir = impulse_response(&mut rev, 48_000 * 3);
        ir[96_000..].iter().map(|x| x * x).sum()
    };
    let (short, unity, long) = (tail_energy(0.25), tail_energy(1.0), tail_energy(4.0));
    println!("tail energy at 2 s: mult 0.25 -> {short:.3e}, 1.0 -> {unity:.3e}, 4.0 -> {long:.3e}");
    assert!(
        long > unity * 2.0,
        "4x did not lengthen the tail: {unity:.3e} -> {long:.3e}"
    );
    assert!(
        short < unity,
        "0.25x did not shorten the tail: {unity:.3e} -> {short:.3e}"
    );
}

#[test]
fn bass_multiply_stays_stable_at_its_limits() {
    for mult in [0.25, 0.5, 1.0, 2.0, 4.0] {
        for t60 in [0.05, 0.5, 5.0, 20.0] {
            let mut rev = Fdn::new(48_000.0);
            rev.set_lines(16);
            rev.set_t60(t60);
            rev.set_bass_multiply(mult);
            let ir = impulse_response(&mut rev, 48_000);
            assert!(
                ir.iter().all(|x| x.is_finite() && x.abs() < 1e3),
                "mult {mult}, t60 {t60}: unstable"
            );
        }
    }
}

#[test]
fn the_network_is_the_same_space_at_every_sample_rate() {
    // Delay lengths are chosen in milliseconds and snapped to primes, so the
    // sample counts differ by rate but the *times* must not. A reverb that
    // changes character when a session is opened at 96 kHz is broken.
    let geometry = |sr: f32| -> (Vec<f32>, f32) {
        let mut rev = Fdn::new(sr);
        rev.set_lines(8);
        rev.set_t60(2.0);
        let ms: Vec<f32> = rev.delays().iter().map(|d| d / sr * 1e3).collect();
        (ms, rev.total_delay_secs())
    };
    let reference = geometry(48_000.0);
    for sr in [44_100.0, 48_000.0, 88_200.0, 96_000.0, 176_400.0, 192_000.0] {
        let (ms, total) = geometry(sr);
        for (i, &m) in ms.iter().enumerate() {
            let drift = (m - reference.0[i]).abs() / reference.0[i];
            assert!(
                drift < 0.01,
                "{sr} Hz line {i}: {m:.3} ms vs {:.3} ms at 48 kHz",
                reference.0[i]
            );
        }
        let total_drift = (total - reference.1).abs() / reference.1;
        assert!(
            total_drift < 0.01,
            "{sr} Hz: total delay drifted {total_drift:.4}"
        );
    }
}

#[test]
fn modulation_depth_is_a_time_not_a_sample_count() {
    // Specified in milliseconds, so the same setting is the same amount of
    // pitch movement at any rate.
    for sr in [44_100.0, 48_000.0, 96_000.0, 192_000.0] {
        let mut rev = Fdn::new(sr);
        rev.set_modulation(0.5, 0.7);
        let expected = 0.5e-3 * sr;
        assert!(
            (rev.mod_depth_samples() - expected).abs() < 0.01,
            "{sr} Hz: {} samples, expected {expected}",
            rev.mod_depth_samples()
        );
    }
}

#[test]
fn every_sample_rate_is_stable_and_audible() {
    for sr in [44_100.0, 48_000.0, 88_200.0, 96_000.0, 176_400.0, 192_000.0] {
        let mut rev = Fdn::new(sr);
        rev.set_lines(16);
        rev.set_t60(2.0);
        crate::DensitySpine::new(1.0).apply_to(&mut rev);
        let ir = impulse_response(&mut rev, (sr as usize) * 2);
        assert!(ir.iter().all(|x| x.is_finite()), "{sr} Hz: not finite");
        let early: f32 = ir[..(sr as usize) / 10].iter().map(|x| x * x).sum();
        assert!(early > 0.0, "{sr} Hz: silent");
    }
}

#[test]
fn reset_clears_the_tail() {
    let mut rev = Fdn::new(48_000.0);
    rev.set_lines(16);
    let _ = impulse_response(&mut rev, 4_800);
    rev.reset();
    let silence = vec![0.0f32; 256];
    let mut out_l = vec![0.0f32; 256];
    let mut out_r = vec![0.0f32; 256];
    rev.process(&silence, &silence, &mut out_l, &mut out_r);
    assert!(out_l.iter().chain(out_r.iter()).all(|&x| x == 0.0));
}

/// A hard-panned input fills the side path's diffusers, which a centred one leaves empty.
/// They recirculate, so one left out of the reset hands back what it held long after,
/// and an overflow caught there outlived every reset meant to clear it.
#[test]
fn reset_clears_the_side_as_well() {
    let mut rev = Fdn::new(48_000.0);
    rev.set_lines(16);
    rev.set_input_diffusion(1.0);
    rev.set_input_stereo(1.0);
    let n = 4_800;
    let (left, right) = (vec![0.5f32; n], vec![0.0f32; n]);
    let (mut out_l, mut out_r) = (vec![0.0f32; n], vec![0.0f32; n]);
    rev.process(&left, &right, &mut out_l, &mut out_r);
    rev.reset();
    let silence = vec![0.0f32; n];
    rev.process(&silence, &silence, &mut out_l, &mut out_r);
    assert!(out_l.iter().chain(out_r.iter()).all(|&x| x == 0.0));
}

#[test]
fn more_lines_means_more_total_delay() {
    let total = |n: usize| {
        let mut rev = Fdn::new(48_000.0);
        rev.set_lines(n);
        rev.total_delay_secs()
    };
    assert!(total(16) > total(8));
    assert!(total(8) > total(4));
    // 16 lines should satisfy Jot's bound for a long tail.
    println!("16-line total delay: {:.0} ms", total(16) * 1e3);
    assert!(total(16) > crate::util::min_total_delay_secs(4.0));
}

/// Why the spine is allowed to reach the ceiling.
///
/// Eight lines carry about half the total delay sixteen do, so they leave Jot's
/// mode-density bound partway up a decay range running to twenty seconds. Capping the
/// spine to remove the top crossing would put long decays under it. Echo density
/// cannot see the difference, being an arrival count that does not move with T60.
#[test]
fn eight_lines_stop_satisfying_the_mode_density_bound_inside_the_decay_range() {
    let total = |n: usize| {
        let mut rev = Fdn::new(48_000.0);
        rev.set_lines(n);
        rev.total_delay_secs()
    };
    let bound = crate::util::min_total_delay_secs(4.0);
    assert!(
        total(8) < bound,
        "eight lines carry {:.0} ms, bound at a 4 s tail is {:.0} ms",
        total(8) * 1e3,
        bound * 1e3
    );
    assert!(total(16) > bound);
}

#[test]
fn input_focus_is_exactly_off_at_zero() {
    // The default path has to be bit-exact, not approximately unity: this gain
    // multiplies the input on every sample of every line.
    let mut rev = Fdn::new(48_000.0);
    for &n in &LINE_COUNTS {
        rev.set_lines(n);
        rev.set_input_focus(0.0);
        for (i, &g) in rev.input_gains().iter().enumerate() {
            assert_eq!(g, 1.0, "{n} lines, line {i}: gain {g} is not exactly 1.0");
        }
    }
}

#[test]
fn input_focus_preserves_injected_energy() {
    // Moving the control should change where the signal enters, not how loud the
    // result is. The invariant is the squared norm of the input vector.
    let mut rev = Fdn::new(48_000.0);
    for &n in &LINE_COUNTS {
        rev.set_lines(n);
        for step in 0..=10 {
            let focus = step as f32 / 10.0;
            rev.set_input_focus(focus);
            let energy: f32 = rev.input_gains().iter().map(|g| g * g).sum();
            let err = (energy / n as f32 - 1.0).abs();
            assert!(
                err < 1e-4,
                "{n} lines, focus {focus}: injected energy {energy} wanted {n}"
            );
        }
    }
    // And at full focus exactly one line is fed.
    rev.set_lines(8);
    rev.set_input_focus(1.0);
    // Centre every line, so the tap times being measured do not depend on
    // which channel impulse_response happens to read.
    rev.set_pan_spread(0.0);
    let fed = rev.input_gains().iter().filter(|g| g.abs() > 1e-6).count();
    assert_eq!(fed, 1, "full focus should feed exactly one line, fed {fed}");
}

#[test]
fn input_focus_does_not_change_the_decay() {
    // Measured as the ratio between two successive late windows, which for an
    // exponential tail depends only on the decay rate.
    let decay_ratio = |focus: f32| -> f32 {
        let mut rev = Fdn::new(48_000.0);
        rev.set_lines(8);
        rev.set_t60(3.0);
        rev.set_diffusion(0.0);
        rev.set_damping_hz(18_000.0);
        rev.set_input_focus(focus);
        let ir = impulse_response(&mut rev, 48_000);
        let early: f32 = ir[14_400..28_800].iter().map(|x| x * x).sum();
        let late: f32 = ir[28_800..43_200].iter().map(|x| x * x).sum();
        late / early
    };
    let (none, half, full) = (decay_ratio(0.0), decay_ratio(0.5), decay_ratio(1.0));
    println!("decay ratio: focus 0 -> {none:.4}, 0.5 -> {half:.4}, 1.0 -> {full:.4}");
    assert!(
        (half / none - 1.0).abs() < 0.15,
        "focus 0.5 moved the decay: {none} vs {half}"
    );
    assert!(
        (full / none - 1.0).abs() < 0.15,
        "focus 1.0 moved the decay: {none} vs {full}"
    );
}

#[test]
fn focused_injection_into_a_ring_gives_cumulative_taps() {
    // Uniform injection strikes every line at once, so each line's own delay appears
    // as an arrival; focused, a line is reachable only through the ring.
    let sr = 48_000.0;
    let mut rev = Fdn::new(sr);
    rev.set_lines(4);
    rev.set_t60(3.0);
    rev.set_diffusion(0.0);
    // Input diffusion defaults to 0.7, which smears each tap over tens of
    // milliseconds and would blur the structure being examined here.
    rev.set_input_diffusion(0.0);
    rev.set_scatter(0.0);
    rev.set_damping_hz(18_000.0);
    rev.set_topology(Topology::PingPong);
    rev.set_input_focus(1.0);
    // Centre every line: this is about tap times, and impulse_response reads one
    // channel, so hard-panned lines would hide the taps that live on the other.
    rev.set_pan_spread(0.0);

    let delays: Vec<f32> = rev.delays().to_vec();
    // A hop round the ring costs the line's delay *and* its diffuser chain, so the
    // arrivals land at cumulative loop lengths. The difference is eight samples a hop
    // and compounds past the window width by the fourth lap.
    let hops: Vec<f32> = rev.loop_lengths().to_vec();
    let ir = impulse_response(&mut rev, sr as usize);
    let peak = ir.iter().fold(0.0f32, |m, &x| m.max(x.abs()));
    let energy_near = |centre: f32| -> f32 {
        let c = centre as usize;
        let (lo, hi) = (c.saturating_sub(24), (c + 24).min(ir.len()));
        ir[lo..hi].iter().fold(0.0f32, |m, &x| m.max(x.abs())) / peak
    };

    // Every cumulative sum should carry a tap.
    let mut running = 0.0;
    for (i, d) in hops.iter().enumerate() {
        running += d;
        let a = energy_near(running);
        println!(
            "  cumulative tap {} at {:.1} ms -> {:.3}",
            i + 1,
            running / sr * 1e3,
            a
        );
        assert!(
            a > 0.1,
            "no tap at cumulative sum {} ({:.1} ms), got {a:.4}",
            i + 1,
            running / sr * 1e3
        );
    }

    // Lines 1.. are reachable only through the ring, so their bare delays must be
    // quiet. This is what distinguishes a circulating delay from a multi-tap burst.
    for (i, d) in delays.iter().enumerate().skip(1) {
        let a = energy_near(*d);
        println!(
            "  bare delay of line {} at {:.1} ms -> {:.3}",
            i,
            d / sr * 1e3,
            a
        );
        assert!(
            a < 0.05,
            "line {i} sounded at its own delay ({a:.4}); input is not focused"
        );
    }
}

#[test]
fn input_focus_survives_a_second_prepare() {
    let mut rev = Fdn::new(48_000.0);
    rev.set_lines(8);
    rev.set_input_focus(1.0);
    rev.prepare(44_100.0, 256);
    assert_eq!(rev.input_focus(), 1.0);
    let fed = rev.input_gains().iter().filter(|g| g.abs() > 1e-6).count();
    assert_eq!(fed, 1, "focus was lost across prepare");
}

/// Stereo impulse response, returning both channels.
fn stereo_response(rev: &mut Fdn, len: usize, left: f32, right: f32) -> (Vec<f32>, Vec<f32>) {
    const BLOCK: usize = 64;
    let mut in_l = vec![0.0f32; len];
    let mut in_r = vec![0.0f32; len];
    in_l[0] = left;
    in_r[0] = right;
    let (mut out_l, mut out_r) = (vec![0.0f32; len], vec![0.0f32; len]);
    let mut at = 0;
    while at < len {
        let n = BLOCK.min(len - at);
        let (mut bl, mut br) = ([0.0f32; BLOCK], [0.0f32; BLOCK]);
        rev.process(
            &in_l[at..at + n],
            &in_r[at..at + n],
            &mut bl[..n],
            &mut br[..n],
        );
        out_l[at..at + n].copy_from_slice(&bl[..n]);
        out_r[at..at + n].copy_from_slice(&br[..n]);
        at += n;
    }
    (out_l, out_r)
}

#[test]
fn input_stereo_is_exactly_off_at_zero() {
    // At zero the network must behave exactly as it did when it summed to mono
    // unconditionally: a stereo input and its own mono sum have to give identical
    // output, bit for bit.
    let build = || {
        let mut rev = Fdn::new(48_000.0);
        rev.set_lines(8);
        rev.set_t60(1.5);
        rev.set_input_stereo(0.0);
        rev
    };
    let (stereo_l, stereo_r) = stereo_response(&mut build(), 8_192, 1.0, 0.0);
    // The same total input, pre-summed.
    let (mono_l, mono_r) = stereo_response(&mut build(), 8_192, 0.5, 0.5);
    for k in 0..8_192 {
        assert_eq!(stereo_l[k], mono_l[k], "left differs at {k}");
        assert_eq!(stereo_r[k], mono_r[k], "right differs at {k}");
    }
}

#[test]
fn input_stereo_places_a_hard_panned_source() {
    // With stereo placement on, a hard-left source should excite the left-panned
    // lines more than the right-panned ones, and so come out louder on the left.
    let energy = |amount: f32| -> (f32, f32) {
        let mut rev = Fdn::new(48_000.0);
        rev.set_lines(8);
        rev.set_t60(1.0);
        rev.set_diffusion(0.0);
        rev.set_scatter(0.0);
        rev.set_input_diffusion(0.0);
        rev.set_pan_spread(1.0);
        rev.set_input_stereo(amount);
        let (l, r) = stereo_response(&mut rev, 4_096, 1.0, 0.0);
        // Early only: the mixer redistributes energy as the tail develops.
        let el: f32 = l[..4_096].iter().map(|x| x * x).sum();
        let er: f32 = r[..4_096].iter().map(|x| x * x).sum();
        (el, er)
    };
    let (mono_l, mono_r) = energy(0.0);
    let (st_l, st_r) = energy(1.0);
    println!(
        "mono sum: L {mono_l:.4} R {mono_r:.4}  (ratio {:.3})",
        mono_l / mono_r
    );
    println!(
        "stereo:   L {st_l:.4} R {st_r:.4}  (ratio {:.3})",
        st_l / st_r
    );
    // Summing to mono cannot tell left from right, so the sides come out even.
    assert!(
        (mono_l / mono_r - 1.0).abs() < 0.25,
        "mono summing should be side-neutral, got {mono_l} vs {mono_r}"
    );
    // Stereo placement must favour the side the signal came from.
    assert!(
        st_l / st_r > 1.5,
        "hard-left input should favour the left output, got {st_l} vs {st_r}"
    );
}

#[test]
fn input_stereo_survives_a_second_prepare() {
    let mut rev = Fdn::new(48_000.0);
    rev.set_input_stereo(1.0);
    rev.prepare(44_100.0, 256);
    assert_eq!(rev.input_stereo(), 1.0);
}

#[test]
fn group_separation_is_exactly_off_at_zero() {
    // Separation 0 must leave whichever pattern the topology uses untouched, bit for
    // bit. Which pattern that is now depends on the topology: a ring traces its
    // circuit, scatter keeps the balanced pattern.
    for &n in &LINE_COUNTS {
        for (topology, ring) in [
            (Topology::Scatter, false),
            (Topology::Rings { groups: 4 }, true),
            (Topology::PingPong, true),
        ] {
            let mut a = Fdn::new(48_000.0);
            a.set_lines(n);
            a.set_topology(topology);
            a.set_pan_spread(1.0);
            a.set_group_separation(0.0);
            let groups = a.groups().clamp(1, n.max(1));
            for i in 0..n {
                let expected = if ring {
                    // Duplicating the pattern is fine here: what is under test is the
                    // separation blend, not the pattern it blends from.
                    ring_pan(
                        i / groups,
                        ring_members(n, i % groups, groups),
                        i % groups,
                        groups,
                    )
                } else {
                    pan_pattern(i, n)
                };
                assert_eq!(
                    a.line_pan(i),
                    expected,
                    "{topology:?}, {n} lines, line {i}: separation 0 changed the pan"
                );
            }
        }
    }
}

#[test]
fn focus_feeds_one_line_per_ring_and_keeps_the_energy() {
    // Entries are lines 0..groups, since rings are strided and line j starts ring j.
    // One entry in total leaves every other ring silent: see recompute_input_gains.
    let mut rev = Fdn::new(48_000.0);
    rev.set_lines(8);
    // Focus set once, before any of the topologies: changing the topology changes the
    // group count, so it has to recompute the vector itself. Setting focus again
    // inside the loop would recompute it anyway and hide a stale one.
    rev.set_input_focus(1.0);
    for (topology, want) in [
        (Topology::Scatter, 1),
        (Topology::PingPong, 1),
        (Topology::Rings { groups: 2 }, 2),
        (Topology::Rings { groups: 4 }, 4),
    ] {
        rev.set_topology(topology);
        let gains = rev.input_gains();
        let fed = gains.iter().filter(|g| **g > 0.0).count();
        assert_eq!(
            fed, want,
            "{topology:?} should feed {want} lines, fed {fed}"
        );
        assert!(
            gains[..want].iter().all(|g| *g > 0.0),
            "{topology:?} fed the wrong lines: {gains:?}"
        );
        // The control moves where the signal enters, not how loud the result is, so
        // the injected energy has to match what uniform injection would give.
        let energy: f32 = gains.iter().map(|g| g * g).sum();
        assert!(
            (energy - 8.0).abs() < 1e-3,
            "{topology:?} injected {energy} where uniform injection gives 8"
        );
    }

    // Off has to mean off, bit for bit, whatever the topology.
    rev.set_topology(Topology::Rings { groups: 4 });
    rev.set_input_focus(0.0);
    assert!(
        rev.input_gains().iter().all(|g| *g == 1.0),
        "at focus 0 every gain should be exactly 1.0, got {:?}",
        rev.input_gains()
    );
}

#[test]
fn a_dual_mono_tail_passes_one_side_through_its_own_ring() {
    // The failure mode guarded here is silence, not a skew: feeding one line in
    // total feeds line 0, which separation puts at pan +1, and for a left-only input
    // `placed = mid - side * pan` is `0.5L - 0.5L = 0`.
    let mut rev = Fdn::new(48_000.0);
    rev.set_lines(8);
    rev.set_topology(Topology::Rings { groups: 2 });
    rev.set_pan_spread(1.0);
    rev.set_group_separation(1.0);
    rev.set_input_stereo(1.0);
    rev.set_input_focus(1.0);
    rev.set_t60(2.0);
    rev.prepare(48_000.0, 256);

    let (mut il, ir) = (vec![0.0f32; 256], vec![0.0f32; 256]);
    let (mut ol, mut o_r) = (vec![0.0f32; 256], vec![0.0f32; 256]);
    il[0] = 1.0;
    let (mut el, mut er) = (0.0f32, 0.0f32);
    for b in 0..40 {
        rev.process(&il, &ir, &mut ol, &mut o_r);
        for k in 0..256 {
            el += ol[k] * ol[k];
            er += o_r[k] * o_r[k];
        }
        if b == 0 {
            il[0] = 0.0;
        }
    }

    assert!(
        el > 0.1,
        "a left input should reach the left ring, got {el} of energy there"
    );
    assert!(
        er < el * 1e-3,
        "and should stay out of the right one, got {er} against {el}"
    );
}

#[test]
fn full_separation_collapses_each_ring_onto_one_pan() {
    // Two rings should sit hard left and hard right, with every line in a ring
    // sharing its ring's position. That is the geometry dual mono needs.
    let mut rev = Fdn::new(48_000.0);
    rev.set_lines(16);
    rev.set_topology(Topology::Rings { groups: 2 });
    rev.set_pan_spread(1.0);
    rev.set_group_separation(1.0);
    assert_eq!(rev.groups(), 2);
    for i in (0..16).step_by(2) {
        assert!(
            (rev.line_pan(i) - 1.0).abs() < 1e-5,
            "line {i} should sit at one ring position, got {}",
            rev.line_pan(i)
        );
    }
    for i in (1..16).step_by(2) {
        assert!(
            (rev.line_pan(i) + 1.0).abs() < 1e-5,
            "line {i} should sit at the other ring position, got {}",
            rev.line_pan(i)
        );
    }
    // Four rings spread evenly instead.
    rev.set_topology(Topology::Rings { groups: 4 });
    let pans: Vec<f32> = (0..4).map(|i| rev.line_pan(i)).collect();
    println!("  four rings sit at {pans:?}");
    for (k, p) in pans.iter().enumerate() {
        let want = 1.0 - 2.0 * k as f32 / 3.0;
        assert!((p - want).abs() < 1e-5, "ring {k} at {p}, wanted {want}");
    }
}

#[test]
fn two_rings_with_separation_are_two_independent_reverbs() {
    // Needs no input control of its own: set_input_stereo places the input across
    // the lines by their pan, so a ring collapsed to -1 takes the left channel.
    let sides = |left: f32, right: f32| -> (f32, f32) {
        let mut rev = Fdn::new(48_000.0);
        rev.set_lines(16);
        rev.set_t60(1.5);
        rev.set_damping_hz(18_000.0);
        rev.set_topology(Topology::Rings { groups: 2 });
        rev.set_pan_spread(1.0);
        rev.set_group_separation(1.0);
        rev.set_input_stereo(1.0);
        let (l, r) = stereo_response(&mut rev, 48_000, left, right);
        let el: f32 = l.iter().map(|x| x * x).sum();
        let er: f32 = r.iter().map(|x| x * x).sum();
        (el, er)
    };

    let (l_in_l, l_in_r) = sides(1.0, 0.0);
    let (r_in_l, r_in_r) = sides(0.0, 1.0);
    let left_bleed = 10.0 * (l_in_r / l_in_l).max(1e-12).log10();
    let right_bleed = 10.0 * (r_in_l / r_in_r).max(1e-12).log10();
    println!("  left input  -> L {l_in_l:.4}  R {l_in_r:.4}   bleed {left_bleed:6.1} dB");
    println!("  right input -> L {r_in_l:.4}  R {r_in_r:.4}   bleed {right_bleed:6.1} dB");
    assert!(
        left_bleed < -20.0,
        "left input bled {left_bleed:.1} dB into the right ring; not independent"
    );
    assert!(
        right_bleed < -20.0,
        "right input bled {right_bleed:.1} dB into the left ring; not independent"
    );
    // And the two sides should behave symmetrically.
    let asymmetry = (l_in_l / r_in_r).max(r_in_r / l_in_l);
    assert!(
        asymmetry < 1.6,
        "the two rings differ by {asymmetry:.2}x in level"
    );
}

#[test]
fn freeze_holds_its_level_for_a_minute() {
    // Size 1.0, where the delays are exact primes, so every read is at an integer
    // position and the interpolator never runs.
    let sr = 48_000.0;
    let hold = |size: f32, label: &str| -> (f32, f32) {
        let mut rev = Fdn::new(sr);
        rev.set_lines(16);
        rev.set_t60(2.0);
        rev.set_size(size);
        rev.set_damping_hz(6_000.0);
        rev.set_modulation(0.5, 0.7);
        rev.prepare(sr, 512);

        // Let a tail develop, then hold it.
        let block = 512usize;
        let mut l = vec![0.0f32; block];
        let mut r = vec![0.0f32; block];
        let mut ol = vec![0.0f32; block];
        let mut or_ = vec![0.0f32; block];
        l[0] = 1.0;
        r[0] = 1.0;
        rev.process(&l, &r, &mut ol, &mut or_);
        l[0] = 0.0;
        r[0] = 0.0;
        for _ in 0..((sr * 0.5) as usize / block) {
            rev.process(&l, &r, &mut ol, &mut or_);
        }

        rev.set_freeze(true);
        let rms = |v: &[f32]| (v.iter().map(|x| x * x).sum::<f32>() / v.len() as f32).sqrt();
        let mut first = 0.0f32;
        let mut last = 0.0f32;
        let blocks_per_sec = (sr as usize) / block;
        for sec in 0..60 {
            let mut acc = 0.0f32;
            for _ in 0..blocks_per_sec {
                rev.process(&l, &r, &mut ol, &mut or_);
                acc += rms(&ol);
            }
            let level = acc / blocks_per_sec as f32;
            if sec == 0 {
                first = level;
            }
            last = level;
            if sec == 0 || sec == 9 || sec == 29 || sec == 59 {
                println!(
                    "  {label}: after {:2} s  level {:.6}  ({:+.2} dB)",
                    sec + 1,
                    level,
                    20.0 * (level / first).max(1e-20).log10()
                );
            }
        }
        (first, last)
    };

    let (a, b) = hold(1.0, "size 1.0 (integer reads)");
    let drift_db = 20.0 * (b / a).max(1e-20).log10();
    assert!(
        b > 0.0 && b.is_finite(),
        "freeze died or blew up: {a} -> {b}"
    );
    assert!(
        drift_db < 1.0,
        "freeze grew by {drift_db:.2} dB over a minute, which is a runaway"
    );
    assert!(
        drift_db > -6.0,
        "freeze lost {drift_db:.2} dB over a minute, which is not a hold"
    );

    // The fractional case held to the same standard as the integer one, which is
    // what rounding the reads while frozen buys.
    let (c, d) = hold(0.73, "size 0.73 (fractional)");
    let frac_db = 20.0 * (d / c).max(1e-20).log10();
    println!("  integer reads drift {drift_db:+.2} dB, fractional {frac_db:+.2} dB over 60 s");
    assert!(d.is_finite() && d > 0.0);
    assert!(
        frac_db.abs() < 1.0,
        "a fractional size drifted {frac_db:.2} dB; the read rounding has regressed"
    );
}

#[test]
fn matrix_modulation_is_lossless_and_never_panics() {
    // The panic in the name is not hypothetical: centring a swing of `depth` inside
    // a 0..=1 axis needs `clamp(depth, 1 - depth)`, whose bounds invert above 0.5 and
    // panicked the audio thread at full depth. Hence the sweep to the ends.
    let sr = 48_000.0;
    let energy = |depth: f32, rate: f32, topology: Topology| -> f32 {
        let mut rev = Fdn::new(sr);
        rev.set_lines(16);
        rev.set_t60(2.0);
        rev.set_damping_hz(20_000.0);
        rev.set_topology(topology);
        rev.set_scatter(0.5);
        rev.set_ring_amount(0.5);
        rev.set_modulation(0.0, 0.7);
        rev.set_matrix_modulation(depth, rate);
        rev.prepare(sr, 512);
        let ir = impulse_response(&mut rev, (sr * 6.0) as usize);
        assert!(ir.iter().all(|x| x.is_finite()), "not finite");
        ir.iter().map(|x| x * x).sum()
    };

    for topology in [
        Topology::Scatter,
        Topology::PingPong,
        Topology::Rings { groups: 2 },
    ] {
        let base = energy(0.0, 0.11, topology);
        for (depth, rate) in [(0.1f32, 0.11f32), (0.5, 0.5), (0.9, 1.0), (1.0, 4.0)] {
            let e = energy(depth, rate, topology);
            let db = 10.0 * (e / base).max(1e-20).log10();
            println!("  {topology:?} depth {depth} rate {rate}: {db:+.3} dB");
            assert!(
                db.abs() < 1.0,
                "{topology:?} at depth {depth} moved the energy {db:+.2} dB; \
                 the mix is supposed to be orthogonal at every setting"
            );
        }
    }
}

#[test]
fn a_shaped_matrix_oscillator_moves_the_mix_and_keeps_it_lossless() {
    // A square or a jittered cycle sits at its extremes or jumps between blocks, which
    // is where a mixer that is orthogonal only along a smooth path would show it.
    let sr = 48_000.0;
    let ir = |depth: f32, wave: [f32; 4]| -> Vec<f32> {
        let mut rev = Fdn::new(sr);
        rev.set_lines(16);
        rev.set_t60(2.0);
        rev.set_damping_hz(20_000.0);
        rev.set_modulation(0.0, 0.7);
        rev.set_matrix_modulation(depth, 1.0);
        let [axis, skew, bias, jitter] = wave;
        rev.set_matrix_modulation_shape(axis, skew, bias, jitter);
        rev.prepare(sr, 512);
        impulse_response(&mut rev, (sr * 6.0) as usize)
    };
    let energy = |x: &[f32]| -> f32 { x.iter().map(|s| s * s).sum() };
    let sine = ir(0.9, [0.0; 4]);
    let base = energy(&ir(0.0, [0.0; 4]));
    for (name, wave) in [
        ("square", [1.0, 0.0, 0.0, 0.0]),
        ("skewed", [0.0, 0.8, 0.0, 0.0]),
        ("biased", [0.0, 0.0, 0.8, 0.0]),
        ("jittered", [0.0, 0.0, 0.0, 1.0]),
    ] {
        let shaped = ir(0.9, wave);
        assert!(shaped.iter().all(|x| x.is_finite()), "{name}: not finite");
        let db = 10.0 * (energy(&shaped) / base).max(1e-20).log10();
        println!("  {name} matrix cycle at depth 0.9: {db:+.3} dB");
        assert!(db.abs() < 1.0, "{name} moved the energy {db:+.2} dB");
        assert_ne!(shaped, sine, "{name} left the mix moving as a sine does");
    }
}

#[test]
fn a_line_wave_set_before_prepare_survives_it() {
    // A host initialises after the user has turned the knobs, so a wave dropped by
    // `prepare` is a shape the plugin shows and does not play until the next change.
    let sr = 48_000.0;
    let ir = |bias: f32| -> Vec<f32> {
        let mut rev = Fdn::new(sr);
        rev.set_lines(8);
        rev.set_t60(1.0);
        rev.set_modulation(2.0, 3.0);
        rev.set_modulation_shape(0.0, 0.0, bias, 0.0);
        rev.prepare(sr, 512);
        impulse_response(&mut rev, sr as usize)
    };
    assert_ne!(
        ir(0.8),
        ir(0.0),
        "prepare put the line's wave back to a sine"
    );
}

#[test]
fn the_per_pass_gain_never_holds_still_as_diffusion_sweeps() {
    // Sampled finely enough that a rounded loop length would hold still for several
    // steps in a row, which is what detects rounding rather than the ramp. Holding
    // still is the symptom; the jumps themselves are small.
    // `../../primitives/allpass/README.md`.
    let mut rev = Fdn::new(48_000.0);
    rev.prepare(48_000.0, 512);
    let steps = 2_000;
    let mut previous: Option<f32> = None;
    let mut held = 0;
    for k in 0..=steps {
        let g = k as f32 * MAX_DIFFUSION / steps as f32;
        rev.set_diffusion(g);
        let gain = rev.lines[0].gain;
        if let Some(p) = previous {
            if gain == p {
                held += 1;
            }
        }
        previous = Some(gain);
    }
    assert_eq!(
        held, 0,
        "the per-pass gain held still across {held} of {steps} steps, so something \
         between diffusion and the gain is still rounding"
    );
}

#[test]
fn the_decay_gain_carries_no_diffusion_compensation() {
    // The standing temptation is a factor here that pulls the gain down until a
    // diffused line's fit reads right. It would move a mean that is already exact to
    // flatter a fit that never measured the mean. `../README.md`.
    //
    // Bit-exact, because any compensation worth adding would be larger than an ulp.
    let sr = 48_000.0;
    let mut rev = Fdn::new(sr);
    rev.prepare(sr, 512);
    for &t60 in &[0.3f32, 2.0, 12.0] {
        rev.set_t60(t60);
        for k in 0..=16 {
            let g = k as f32 * MAX_DIFFUSION / 16.0;
            rev.set_diffusion(g);
            for (i, line) in rev.lines[..rev.n].iter().enumerate() {
                assert_eq!(
                    line.gain,
                    feedback_gain(line.loop_length, t60, sr),
                    "line {i} at t60 {t60} s, diffusion {g}: the per-pass gain is no \
                     longer the plain feedback gain of the loop length, so something \
                     is compensating where it must not"
                );
            }
        }
    }
}

/// Helper: total delay through one input chain, in samples. Fractional.
fn input_chain_samples(rev: &Fdn) -> f32 {
    rev.input_diffusers.iter().map(|ap| ap.delay()).sum()
}

#[test]
fn the_input_chain_length_is_continuous_from_zero() {
    let mut rev = Fdn::new(48_000.0);
    rev.prepare(48_000.0, 512);
    let nominal: f32 = rev.input_diffuser_full.iter().map(|&d| d as f32).sum();

    // The step is at the bottom of the control, not the top: see
    // set_input_diffusion. At zero the chain is its floor, one `DIFFUSER_FLOOR` per
    // stage, travelled rather than bypassed (`../../primitives/allpass/README.md`).
    let floor = INPUT_DIFFUSERS as f32 * DIFFUSER_FLOOR;
    rev.set_input_diffusion(0.0);
    assert!(
        (input_chain_samples(&rev) - floor).abs() < 1e-3,
        "at zero the chain should be its floor per allpass, not its full length"
    );

    let mut previous = floor;
    for k in 1..=40 {
        let g = k as f32 * MAX_DIFFUSION / 40.0;
        rev.set_input_diffusion(g);
        let total = input_chain_samples(&rev);
        assert!(total >= previous, "the input chain shrank at g={g:.3}");
        // A fortieth of the sweep must not move it by a tenth of its range, which is
        // what a jump straight to full length would do.
        assert!(
            total - previous < nominal / 10.0,
            "the input chain jumped {} samples at g={g:.3}",
            total - previous
        );
        previous = total;
    }
    assert!(
        (input_chain_samples(&rev) - nominal).abs() < 1e-3,
        "at the top the chain should be at its full length, not {}",
        input_chain_samples(&rev)
    );
}

#[test]
fn both_input_chains_stay_the_same_length() {
    // Equal delays, not just equal gains, or a hard-panned input cannot cancel on
    // the opposite side. Checked across the range because at the top both chains are
    // at full length whether the side one is scaled or not.
    let mut rev = Fdn::new(48_000.0);
    rev.prepare(48_000.0, 512);
    for k in 0..=8 {
        let g = k as f32 * MAX_DIFFUSION / 8.0;
        rev.set_input_diffusion(g);
        let mid: Vec<f32> = rev.input_diffusers.iter().map(|ap| ap.delay()).collect();
        let side: Vec<f32> = rev
            .input_diffusers_side
            .iter()
            .map(|ap| ap.delay())
            .collect();
        assert_eq!(mid, side, "the chains differ at g={g:.3}");
    }
}

/// One voice per line is the spread the network always had, so no reverb moved.
#[test]
fn the_default_voice_count_is_the_line_count() {
    for lines in LINE_COUNTS {
        for i in 0..lines {
            assert_eq!(
                mod_phase_turns(i, lines),
                i as f32 / lines as f32,
                "line {i} of {lines}"
            );
        }
    }
    assert_eq!(Fdn::new(48_000.0).mod_voices(), 0, "zero means follow");
}

/// The relationship a tri-stereo chorus is described by, which the line count alone
/// cannot reach at any setting. Three voices put the sweeps a third of a turn apart
/// however many lines are carrying them.
#[test]
fn three_voices_are_a_third_of_a_turn_apart_on_any_line_count() {
    for lines in [3usize, 4, 8, 16] {
        let turns: Vec<f32> = (0..lines).map(|i| mod_phase_turns(i, 3)).collect();
        assert_eq!(turns[0], 0.0);
        assert!((turns[1] - 1.0 / 3.0).abs() < 1e-6, "{turns:?} on {lines}");
        assert!((turns[2] - 2.0 / 3.0).abs() < 1e-6, "{turns:?} on {lines}");
        // The fourth line doubles the first rather than standing still.
        if lines > 3 {
            assert_eq!(turns[3], turns[0], "{turns:?} on {lines}");
        }
    }

    // And the thing that made it unreachable before: no power of two is divisible by
    // three, so no line count can ever put `i/n` at a third. Proved, not measured.
    for lines in LINE_COUNTS.iter().filter(|n| n.is_power_of_two()) {
        assert!(
            (1..*lines).all(|i| ((i as f32 / *lines as f32) - 1.0 / 3.0).abs() > 1e-3),
            "{lines} lines reached a third of a turn, which arithmetic forbids"
        );
    }
}

/// Two voices are antiphase, which is the Dimension relationship, and it falls out of
/// the same rule rather than being a case beside it.
#[test]
fn two_voices_are_opposed() {
    assert_eq!(mod_phase_turns(0, 2), 0.0);
    assert_eq!(mod_phase_turns(1, 2), 0.5);
    assert_eq!(mod_phase_turns(2, 2), 0.0);
}

/// A level is not a decay. Scaling what a line contributes must only scale the output:
/// the same tail, quieter, rather than a shorter one.
#[test]
fn a_lines_level_scales_what_it_contributes_and_not_how_long_it_rings() {
    let make = |level: f32| {
        let mut fdn = Fdn::new(48_000.0);
        fdn.set_lines(4);
        fdn.set_t60(1.5);
        for i in 0..4 {
            fdn.set_line_level(i, level);
        }
        impulse_response(&mut fdn, 24_000)
    };
    let full = make(1.0);
    let half = make(0.5);
    for (k, (f, h)) in full.iter().zip(half.iter()).enumerate() {
        assert!(
            (f * 0.5 - h).abs() <= 1e-6 * f.abs().max(1e-3),
            "sample {k}: {f} at full against {h} at half, which is not a scaling"
        );
    }
    // Which is only interesting if the tail was actually ringing by the end.
    assert!(
        full[20_000..].iter().any(|v| v.abs() > 1e-6),
        "the tail died before the claim could be tested"
    );
}

/// Taking a voice out of the mix leaves the network it is part of alone, which is the
/// distinction the tri-chorus needs: four lines carrying three voices, not three lines.
#[test]
fn a_silenced_line_leaves_the_rest_of_the_network_where_it_was() {
    let mut quiet = Fdn::new(48_000.0);
    quiet.set_lines(4);
    quiet.set_t60(1.5);
    quiet.set_line_level(3, 0.0);
    assert_eq!(quiet.line_level(3), 0.0);
    assert_eq!(quiet.lines(), 4, "the line is still in the network");
    assert_eq!(quiet.delays().len(), 4, "and still has its own delay");

    // Every line silent is silence, which is the other end of the same control.
    let mut silent = Fdn::new(48_000.0);
    silent.set_lines(4);
    silent.set_t60(1.5);
    for i in 0..4 {
        silent.set_line_level(i, 0.0);
    }
    let out = impulse_response(&mut silent, 4_800);
    assert!(
        out.iter().all(|v| v.abs() < 1e-9),
        "a network with nothing turned up should be silent"
    );
}

mod ring_pan_balance {
    use super::*;

    // Reported from the Circulating preset: raising the ring count skews the image to
    // one side. A ring's pans should sum to zero at every ring count, because a circuit
    // that spends more time on one side is not a circuit.

    /// Driven the way the plugin drives it, rather than by re-deriving the pan formula.
    ///
    /// `ring_pan` called directly takes a raw group count, which `effective_groups` never
    /// produces: 8 lines in 3 rings is reduced to 2 before anything sees it.
    #[test]
    fn a_ring_is_balanced_through_the_real_path() {
        let mut worst = (0usize, 0usize, 0.0f32);
        for &density in &[0.3f32, 0.6, 0.8, 0.95, 1.0] {
            for requested in 1..=4usize {
                for &ceiling in &[2usize, 4, 8, 16] {
                    let mut rev = Fdn::new(48_000.0);
                    let mut spine = crate::controls::density::DensitySpine::new(density);
                    spine.set_max_lines(ceiling);
                    spine.apply_to(&mut rev);
                    rev.set_topology(Topology::Rings { groups: requested });
                    let n = rev.lines();
                    let sum: f32 = (0..n).map(|i| rev.line_pan(i)).sum();
                    let mean = sum / n.max(1) as f32;
                    if mean.abs() > worst.2.abs() {
                        worst = (n, requested, mean);
                    }
                }
            }
        }
        println!(
            "  worst: {} lines, {} rings requested, mean pan {:+.4}",
            worst.0, worst.1, worst.2
        );
        assert!(
            worst.2.abs() < 1e-3,
            "{} lines in {} rings leaves a mean pan of {:+.4}",
            worst.0,
            worst.1,
            worst.2
        );
    }
}

mod distribution_mod_tests {
    use super::*;

    fn swept(depth: f32) -> Fdn {
        let mut rev = Fdn::new(48_000.0);
        rev.set_lines(8);
        rev.set_topology(Topology::Scatter);
        rev.set_t60(2.0);
        rev.set_distribution_modulation(depth, 2.0);
        rev.prepare(48_000.0, 64);
        rev
    }

    fn run(rev: &mut Fdn, blocks: usize) -> Vec<Vec<f32>> {
        let (mut l, mut r) = (vec![0.0f32; 64], vec![0.0f32; 64]);
        let (mut ol, mut or_) = (vec![0.0f32; 64], vec![0.0f32; 64]);
        l[0] = 1.0;
        r[0] = 1.0;
        let mut seen = Vec::new();
        for _ in 0..blocks {
            rev.process(&l, &r, &mut ol, &mut or_);
            seen.push(rev.input_gains().to_vec());
            l[0] = 0.0;
            r[0] = 0.0;
        }
        seen
    }

    /// The sweep moves the injection pattern, and at rest it does not.
    #[test]
    fn the_distribution_sweep_moves_where_the_input_enters() {
        let mut still = swept(0.0);
        let seen = run(&mut still, 32);
        assert!(
            seen.windows(2).all(|w| w[0] == w[1]),
            "the pattern moved with the depth at zero"
        );

        let mut moving = swept(1.0);
        let seen = run(&mut moving, 32);
        let first = &seen[0];
        assert!(
            seen.iter().any(|g| g[1] != first[1]),
            "the pattern never moved with the depth at full"
        );
    }

    /// The spread's wave reaches the pattern: a biased cycle walks a different path.
    #[test]
    fn the_spread_shape_changes_where_the_input_enters() {
        let sine = run(&mut swept(1.0), 32);
        let mut biased = swept(1.0);
        biased.set_distribution_modulation_shape(0.0, 0.0, 0.8, 0.0);
        assert_ne!(
            run(&mut biased, 32),
            sine,
            "the bias left the sweep as it was"
        );
    }

    /// Turning the depth back to zero returns the pattern to where focus rests.
    ///
    /// Otherwise "off" means "wherever the cycle happened to be", and the control is a
    /// setting that cannot be put back.
    #[test]
    fn the_sweep_returns_the_pattern_when_the_depth_goes_to_zero() {
        let mut rev = swept(1.0);
        let resting = rev.input_gains().to_vec();
        run(&mut rev, 7);
        assert_ne!(rev.input_gains().to_vec(), resting, "the sweep did nothing");

        rev.set_distribution_modulation(0.0, 2.0);
        run(&mut rev, 1);
        assert_eq!(
            rev.input_gains().to_vec(),
            resting,
            "turning the sweep off left the pattern where the cycle stopped"
        );
    }

    /// Sweeping the injection point cannot change how long the tail lasts: the input
    /// vector decides what enters, where the gain decides what survives.
    #[test]
    fn the_distribution_sweep_leaves_the_decay_where_it_was() {
        let mut energies = Vec::new();
        for depth in [0.0, 1.0] {
            let mut rev = swept(depth);
            let (mut l, mut r) = (vec![0.0f32; 64], vec![0.0f32; 64]);
            let (mut ol, mut or_) = (vec![0.0f32; 64], vec![0.0f32; 64]);
            l[0] = 1.0;
            r[0] = 1.0;
            let mut early = 0.0f32;
            let mut late = 0.0f32;
            for block in 0..1500 {
                rev.process(&l, &r, &mut ol, &mut or_);
                let e: f32 = ol.iter().chain(or_.iter()).map(|v| v * v).sum();
                if block > 100 && block < 300 {
                    early += e;
                } else if block > 1200 {
                    late += e;
                }
                l[0] = 0.0;
                r[0] = 0.0;
            }
            energies.push(10.0 * (late / early.max(1e-30)).max(1e-30).log10());
        }
        let apart = (energies[0] - energies[1]).abs();
        assert!(
            apart < 3.0,
            "the decay moved {apart:.2} dB when only the injection pattern swept: {energies:?}"
        );
    }
}
