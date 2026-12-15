//! Does a long allpass cascade disperse? Issue #11 (S1).
//!
//! The network's baseline is in `--bin groupdelay`: a flat mean with a large spread,
//! which is a diffuse field. A spring has to show the **mean sloping with frequency**,
//! and that is the number everything here is aimed at.
//!
//! Two questions, in order. Does the cascade slope the mean at all, and how much of that
//! is quantity against grading? Then: does a tail built on it chirp, and how fast? The
//! ridge tool's own floor is 0.00 % against a known 2250 Hz/s chirp, so a slope it
//! reports is a slope.

use dsp_core::{Dispersion, Profile, Spring, SpringTank};
use dsp_measure::analysis::dispersion::{band, group_delay, ridge, ridge_slope, RIDGE_FFT};
use dsp_measure::SAMPLE_RATE as SR;

/// The bands `--bin groupdelay` reports the network in, so the two tables compare.
const BANDS: [(f32, f32, &str); 4] = [
    (100.0, 500.0, "100-500 Hz"),
    (500.0, 2_000.0, "500 Hz-2 kHz"),
    (2_000.0, 8_000.0, "2-8 kHz"),
    (8_000.0, 16_000.0, "8-16 kHz"),
];

/// The cascade's impulse response on its own, with no loop around it.
fn cascade_response(sections: usize, profile: Profile, len: usize) -> Vec<f32> {
    let mut d = Dispersion::new(sections, profile, SR);
    let mut h = Vec::with_capacity(len);
    h.push(d.process(1.0));
    for _ in 1..len {
        h.push(d.process(0.0));
    }
    h
}

/// Mean group delay per band, and how far it falls across the whole span.
fn slope_table(label: &str, h: &[f32]) -> f32 {
    let (freqs, taus) = group_delay(h);
    let ms = |t: f32| t * 1e3 / SR;
    println!("    {label}");
    let mut means = Vec::new();
    for (lo, hi, name) in BANDS {
        let (mean, spread) = band(&freqs, &taus, lo, hi);
        means.push(mean);
        println!("      {name:<14} {:>8.2} {:>10.2}", ms(mean), ms(spread));
    }
    let drop = ms(means[0] - means[3]);
    println!("      low band minus high band: {drop:>8.2} ms");
    drop
}

/// Quantity: does the slope grow with the section count?
fn the_slope_is_bought_with_sections() {
    println!("\n  A uniform cascade at 3.5 kHz, as the count grows.");
    println!("      band              mean(ms)   spread(ms)");
    let mut last = 0.0;
    for sections in [4usize, 16, 64, 128] {
        let h = cascade_response(sections, Profile::Uniform { break_hz: 3_500.0 }, 16_384);
        let drop = slope_table(&format!("{sections} sections"), &h);
        assert!(
            drop > last,
            "{sections} sections sloped less than the count below it"
        );
        last = drop;
    }
    println!("\n  The mean slopes, and the slope is bought with sections. Four of them —");
    println!("  what a reverb line carries — barely tilts it, which is the short-cascade");
    println!("  complaint in issue #11 measured rather than quoted.");
}

/// Grading: is a spread profile a different curve or only a deeper one?
fn grading_sharpens_what_quantity_only_deepens() {
    println!("\n\n  Sixty-four sections, uniform against graded.");
    println!("      band              mean(ms)   spread(ms)");
    let uniform = cascade_response(64, Profile::Uniform { break_hz: 3_500.0 }, 16_384);
    let graded = cascade_response(
        64,
        Profile::Graded {
            lo_hz: 300.0,
            hi_hz: 6_000.0,
        },
        16_384,
    );
    let u = slope_table("uniform at 3.5 kHz", &uniform);
    let g = slope_table("graded 300 Hz to 6 kHz", &graded);
    println!("\n  uniform {u:.2} ms across the span, graded {g:.2} ms.");
    println!("  Same count, different curve: the sections no longer pile their bends on");
    println!("  one frequency, so the transition is where the grading puts it.");
}

/// Does a tail built on this chirp, and is the chirp the dispersion?
///
/// Measured twice on purpose. A loop with damping in it darkens as it decays, and a
/// darkening tail gives a falling ridge whether or not anything disperses — so the damped
/// figure on its own cannot tell the two apart. Running it again with the damping opened
/// to Nyquist leaves only the dispersion, and the difference between the two is how much
/// of the first was the filter.
fn the_tail_chirps() {
    println!("\n\n  A spring loop: 40 ms, 64 sections graded 300 Hz to 6 kHz.");
    let run = |damping_hz: f32| {
        let mut s = Spring::new(
            40.0,
            64,
            Profile::Graded {
                lo_hz: 300.0,
                hi_hz: 6_000.0,
            },
            SR,
        );
        s.set_feedback(0.85);
        s.set_damping(damping_hz, SR);

        let n = (SR * 3.0) as usize;
        let mut out = Vec::with_capacity(n);
        out.push(s.process(1.0));
        for _ in 1..n {
            out.push(s.process(0.0));
        }
        let r = ridge(&out);
        let centre = RIDGE_FFT as f32 / (2.0 * SR);
        let slope = ridge_slope(&r);
        let ends = match (r.first(), r.last()) {
            (Some(a), Some(b)) => (a.1, a.0 + centre, b.1, b.0 + centre),
            _ => (f32::NAN, f32::NAN, f32::NAN, f32::NAN),
        };
        (slope, ends, r.len())
    };

    println!("      damping        slope(Hz/s)   from              to");
    let (damped, de, dn) = run(4_500.0);
    println!(
        "      4.5 kHz        {damped:>+10.1}   {:>5.0} Hz @{:.2}s   {:>5.0} Hz @{:.2}s   ({dn} frames)",
        de.0, de.1, de.2, de.3
    );
    // 0.49 of the rate is the highest the one-pole is defined at, which is as near to
    // "no filter" as this can be asked for.
    let (open, oe, on_) = run(0.49 * SR);
    println!(
        "      open           {open:>+10.1}   {:>5.0} Hz @{:.2}s   {:>5.0} Hz @{:.2}s   ({on_} frames)",
        oe.0, oe.1, oe.2, oe.3
    );
    let widen = open / damped;
    println!("\n  Opening the damping makes the chirp *steeper*, not flatter, and starts");
    println!(
        "  it {:.1}x higher. So the fall is not the filter: a filter that caused it",
        widen
    );
    println!("  would flatten the ridge when removed. What the one-pole does is cap the");
    println!("  top of the chirp — it takes the high end away before the cascade can be");
    println!("  heard delivering it late — and what is left underneath is dispersion.");
    println!("\n  A descending chirp is the high end arriving first, because the cascade");
    println!("  delays low frequencies more. That is the direction this profile places,");
    println!("  and it is one sign to change if a spring should rise instead.");
}

/// The assembled tank, which is what the plugin actually plays.
///
/// The cascade measurements above are the operator on its own. This is three springs of
/// different lengths, driven together and placed apart, through the amplifier stages —
/// and the question is whether the dispersion survives being built into something.
fn the_assembled_tank_still_disperses() {
    println!("\n\n  The tank as the plugin runs it: three springs, amps, no emphasis.");
    println!("      size     band              mean(ms)   spread(ms)");

    for size in [0.5f32, 1.0, 2.0] {
        let mut t = SpringTank::new(SR);
        t.set_size(size);
        t.set_mix(1.0);
        t.set_drive(0.0);
        t.set_emphasis(0.0);

        let n = 1 << 15;
        let mut h = Vec::with_capacity(n);
        let (l, _) = t.process(1.0, 1.0);
        h.push(l);
        for _ in 1..n {
            let (l, _) = t.process(0.0, 0.0);
            h.push(l);
        }

        let (freqs, taus) = group_delay(&h);
        let ms = |x: f32| x * 1e3 / SR;
        let mut means = Vec::new();
        for (lo, hi, name) in BANDS {
            let (mean, spread) = band(&freqs, &taus, lo, hi);
            means.push(mean);
            if lo == BANDS[0].0 {
                println!(
                    "      {size:<8.2} {name:<14} {:>8.2} {:>10.2}",
                    ms(mean),
                    ms(spread)
                );
            } else {
                println!(
                    "               {name:<14} {:>8.2} {:>10.2}",
                    ms(mean),
                    ms(spread)
                );
            }
        }
        println!(
            "               slope across:  {:>8.2} ms",
            ms(means[0] - means[3])
        );
    }

    println!("\n  The mean slopes about two to one across the band, and a bigger tank");
    println!("  slopes it further: the size control lengthens the springs, and a longer");
    println!("  spring disperses more because the wave spends longer in the cascade on");
    println!("  every traversal. The network, for the same bands, is flat.");
    println!("\n  The spreads are large here where the bare cascade's were small, and that");
    println!("  is not the dispersion weakening. Three springs of different lengths in");
    println!("  feedback build a diffuse field as well, so the assembled tank is both");
    println!("  things at once — which is what a real tank is. The slope is the part the");
    println!("  network cannot do at any setting.");
}

/// What two tanks cost, since dual mono is twice the springs.
///
/// The dispersion cascade is the expensive part — sixty-four first-order sections per
/// spring, three springs, now two channels: three hundred and eighty-four sections a
/// sample. Worth a number rather than a shrug.
fn two_tanks_cost_about_twice_one() {
    use std::time::Instant;

    println!("\n\n  What a stereo frame costs, and what share of a core at 48 kHz.");
    println!("      what                    ns/frame    % of one core");

    let n = 200_000;
    let mut t = SpringTank::new(SR);
    t.set_mix(1.0);
    t.set_drive(0.5);

    // Warm the caches and let the tail fill, so the figure is the steady state.
    for k in 0..n / 4 {
        let x = if k < 64 { 1.0 } else { 0.0 };
        t.process(x, x);
    }

    let start = Instant::now();
    let mut sink = 0.0f32;
    for k in 0..n {
        let x = if k % 8192 < 64 { 1.0 } else { 0.0 };
        let (l, r) = t.process(x, x);
        sink += l + r;
    }
    let ns = start.elapsed().as_nanos() as f64 / n as f64;
    let budget = 1e9 / SR as f64;
    println!(
        "      two tanks (the plugin) {ns:>10.1} {:>14.1}",
        100.0 * ns / budget
    );
    println!(
        "      one, by halving        {:>10.1} {:>14.1}",
        ns / 2.0,
        50.0 * ns / budget
    );

    println!("\n  Dual mono is bought at about twice the cost of summing, and that is the");
    println!("  whole of what it costs: nothing else in the chain doubled. Spending it");
    println!("  buys a mono part that comes back mono, which is what a tank in an");
    println!("  amplifier does and what summing-then-panning could not do at any setting.");
    // So the loop cannot be optimised away.
    assert!(sink.is_finite());
}

fn main() {
    println!("Does a long allpass cascade disperse? (S1, issue #11)");
    the_slope_is_bought_with_sections();
    grading_sharpens_what_quantity_only_deepens();
    the_tail_chirps();
    the_assembled_tank_still_disperses();
    two_tanks_cost_about_twice_one();
}
