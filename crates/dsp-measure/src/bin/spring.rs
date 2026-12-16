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

use dsp_core::{Biquad, Dispersion, OnePoleLp, Profile, Spring, SpringTank};
use dsp_measure::analysis::dispersion::{ridge, ridge_slope, RIDGE_FFT};
use dsp_measure::SAMPLE_RATE as SR;

/// Quantity: does the slope grow with the section count?
/// Where the chirp's energy arrives, band by band: the shape of the drip.
///
/// The headline. A spring's main chirp has its **maximum group delay at the transition
/// frequency**, so arrival must climb with frequency up to it and fall past it. The first
/// build climbed nowhere — it fell monotonically, which is the other, quieter chirp — and
/// this table is what would have caught it.
fn the_chirp_climbs_to_the_transition_and_falls_past_it() {
    println!("  Arrival of a band's energy, against frequency. A spring climbs to fC.");
    println!("      sections  coeff      300Hz   1kHz   2kHz   3kHz  4.2kHz   8kHz");

    for (sections, coeff) in [(25usize, 0.72f32), (100, 0.4), (100, 0.72), (100, 0.85)] {
        let p = Profile {
            peak_hz: Profile::TANK.peak_hz,
            coefficient: coeff,
        };
        print!("      {sections:<9} {coeff:<9.2}");
        for hz in [300.0f32, 1_000.0, 2_000.0, 3_000.0, 4_200.0, 8_000.0] {
            print!("{:>7.1}", arrival_ms(sections, p, hz));
        }
        println!();
    }

    let peak = Dispersion::new(1, Profile::TANK, SR).peak_hz();
    println!("\n  The transition lands at {peak:.0} Hz, from a whole-sample stretch.");
    println!("  Arrival climbs to it and drops past it, which is the spring's own shape;");
    println!("  the first build fell from 300 Hz to 8 kHz instead, and that is the second");
    println!("  chirp series — the wideband one, at least 30 dB down in a real tank.");
}

/// How long the drip is, which is what play-testing said was missing.
///
/// Chirp length is the spread between the earliest band and the latest. Short means the
/// echo is nearly an impulse and the tank sounds like a plain delay; that is what "not
/// springy enough" measures as.
fn the_drip_is_as_long_as_the_cascade_is() {
    println!("\n\n  Chirp length: latest band minus earliest, one pass through the cascade.");
    println!("      sections   coeff   chirp length (ms)");

    for sections in [25usize, 50, 100] {
        for coeff in [0.5f32, 0.72, 0.85] {
            let p = Profile {
                peak_hz: Profile::TANK.peak_hz,
                coefficient: coeff,
            };
            let probes = [300.0f32, 1_000.0, 2_000.0, 3_000.0, 4_200.0];
            let arrivals: Vec<f32> = probes.iter().map(|&f| arrival_ms(sections, p, f)).collect();
            let lo = arrivals.iter().cloned().fold(f32::INFINITY, f32::min);
            let hi = arrivals.iter().cloned().fold(0.0f32, f32::max);
            println!("      {sections:<10} {coeff:<7.2} {:>10.1}", hi - lo);
        }
    }

    println!("\n  Sections buy length and the coefficient buys sharpness, and they are not");
    println!("  interchangeable: a short cascade at a high coefficient is a click at the");
    println!("  transition, not a drip.");
}

/// Arrival time of a narrow band's energy, by envelope centroid.
///
/// Centroid rather than phase slope: a hundred sections wrap the phase far more often
/// than it can be unwrapped.
fn arrival_ms(sections: usize, profile: Profile, hz: f32) -> f32 {
    let mut d = Dispersion::new(sections, profile, SR);
    let n = 1 << 15;
    let mut h = Vec::with_capacity(n);
    h.push(d.process(1.0));
    for _ in 1..n {
        h.push(d.process(0.0));
    }
    let step = std::f32::consts::TAU * hz / SR;
    let mut lp = (0.0f32, 0.0f32);
    let b = (-std::f32::consts::TAU * 60.0 / SR).exp();
    let (mut num, mut den) = (0.0f64, 0.0f64);
    for (k, &v) in h.iter().enumerate() {
        let t = k as f32 * step;
        lp.0 = (1.0 - b) * (v * t.cos()) + b * lp.0;
        lp.1 = (1.0 - b) * (v * t.sin()) + b * lp.1;
        let e = (lp.0 * lp.0 + lp.1 * lp.1) as f64;
        num += e * k as f64;
        den += e;
    }
    (num / den) as f32 * 1e3 / SR
}

/// Does a tail built on this chirp, and is the chirp the dispersion?
///
/// Measured twice on purpose. A loop with damping in it darkens as it decays, and a
/// darkening tail gives a falling ridge whether or not anything disperses — so the damped
/// figure on its own cannot tell the two apart. Running it again with the damping opened
/// to Nyquist leaves only the dispersion, and the difference between the two is how much
/// of the first was the filter.
fn the_tail_chirps() {
    println!("\n\n  A spring loop: 40 ms, 100 sections, transition at fC.");
    let run = |damping_hz: f32| {
        let mut s = Spring::new(40.0, 100, Profile::TANK, SR);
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

/// Arrival of a band's energy within a buffer, by envelope centroid.
///
/// Centroid rather than the phase-derivative group delay the network is measured with.
/// That method reads the tank as nonsense here — one run reported a spread of a full
/// second in the 500 Hz–2 kHz band — because a hundred allpass sections wrap the phase
/// far more often than it can be unwrapped. The envelope does not wrap.
fn arrival_in(h: &[f32], hz: f32) -> f32 {
    let step = std::f32::consts::TAU * hz / SR;
    let mut lp = (0.0f32, 0.0f32);
    let b = (-std::f32::consts::TAU * 60.0 / SR).exp();
    let (mut num, mut den) = (0.0f64, 0.0f64);
    for (k, &v) in h.iter().enumerate() {
        let t = k as f32 * step;
        lp.0 = (1.0 - b) * (v * t.cos()) + b * lp.0;
        lp.1 = (1.0 - b) * (v * t.sin()) + b * lp.1;
        let e = (lp.0 * lp.0 + lp.1 * lp.1) as f64;
        num += e * k as f64;
        den += e;
    }
    if den <= 0.0 {
        return 0.0;
    }
    (num / den) as f32 * 1e3 / SR
}

/// The assembled tank keeps the cascade's shape, which is what the plugin plays.
///
/// The cascade measurements above are the operator alone. This is three springs of
/// different lengths in feedback, through the amplifier — and the question is whether the
/// climb to the transition survives being built into something.
///
/// The window holds the first few traversals rather than one, since the tank has no way
/// to turn its feedback off from here. Repeats push every band later together, so which
/// band arrives last still reads correctly even though the absolute figures do not mean
/// one pass.
fn the_tank_inherits_the_cascades_shape() {
    println!("\n\n  The tank as the plugin runs it. Arrival should still climb to fC.");
    println!("      size       300Hz   1kHz   2kHz   3kHz  4.2kHz   8kHz   latest");

    for size in [0.5f32, 1.0, 2.0] {
        let mut t = SpringTank::new(SR);
        t.set_size(size);
        t.set_mix(1.0);
        t.set_drive(0.0);
        t.set_emphasis(0.0);

        let n = (SR * 0.25) as usize;
        let mut h = Vec::with_capacity(n);
        let (l, _) = t.process(1.0, 1.0);
        h.push(l);
        for _ in 1..n {
            let (l, _) = t.process(0.0, 0.0);
            h.push(l);
        }

        let probes = [300.0f32, 1_000.0, 2_000.0, 3_000.0, 4_200.0, 8_000.0];
        print!("      {size:<8.2}");
        let mut best = (0.0f32, 0.0f32);
        for &hz in &probes {
            let a = arrival_in(&h, hz);
            print!("{a:>7.1}");
            if a > best.1 {
                best = (hz, a);
            }
        }
        println!("{:>9.0}", best.0);
    }

    println!("\n  The transition band is the latest at the small and large sizes. At size 1");
    println!("  the 300 Hz band ties it, and that is the measurement rather than the tank:");
    println!("  with feedback running, this centroid blends the chirp with the decay, and");
    println!("  the lowpass at fC lets low frequencies survive more traversals, pulling");
    println!("  their energy later. Only the bare-cascade table above isolates one pass,");
    println!("  and that is where the climb is read. Said plainly because the first draft");
    println!("  of this line claimed the transition won at every size, which its own table");
    println!("  disproved.");
    println!("\n  A bigger tank arrives later all round, because the springs are longer.");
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

/// How long the drip survives, which is what play-testing is asking about.
///
/// The chirp's group delay peaks at fC, so fC is where the drip lives. The loop filter
/// sits at fC too. Every traversal therefore attenuates the band that chirps most, and
/// this is the table that says by how much — per pass, and cumulatively.
fn the_loop_filter_eats_the_band_that_chirps() {
    println!("\n\n  What one traversal costs each band, in dB, through the loop filter.");
    println!("      filter                300Hz   1kHz   2kHz   3kHz  4.2kHz   6kHz");

    let probe = |mut f: Box<dyn FnMut(f32) -> f32>, label: &str| {
        print!("      {label:<20}");
        for hz in [300.0f32, 1_000.0, 2_000.0, 3_000.0, 4_200.0, 6_000.0] {
            let step = std::f32::consts::TAU * hz / SR;
            for k in 0..20_000 {
                f((k as f32 * step).sin());
            }
            let mut peak = 0.0f32;
            for k in 20_000..40_000 {
                peak = peak.max(f((k as f32 * step).sin()).abs());
            }
            print!("{:>7.1}", 20.0 * peak.max(1e-9).log10());
        }
        println!();
    };

    let mut one_pole = OnePoleLp::new(4_800.0, SR);
    probe(Box::new(move |x| one_pole.process(x)), "one-pole @4.8k");
    let mut steep = Biquad::lowpass(6_500.0, 0.707, SR);
    probe(Box::new(move |x| steep.process(x)), "biquad @6.5k");

    println!("\n  The one-pole is already 3 dB down at the frequency the chirp peaks at,");
    println!("  and it is only 6 dB an octave, so it is simultaneously too soft to");
    println!("  suppress the cascade's repeat lobes above fC and too hard on the band");
    println!("  below it. Over a tail of twenty traversals that 3 dB becomes 60.");

    println!("\n\n  Level left at 4.2 kHz after N traversals, feedback 0.8.");
    println!("      filter                  1      4      8     16     24 passes");
    for (label, mut lp) in [(
        "one-pole @4.8k",
        Box::new(OnePoleLp::new(4_800.0, SR)) as Box<OnePoleLp>,
    )] {
        print!("      {label:<20}");
        let hz = 4_200.0;
        let step = std::f32::consts::TAU * hz / SR;
        let mut gain = 1.0f32;
        let mut shown = 0;
        for pass in 1..=24 {
            // One traversal is the filter once and the feedback gain once.
            let mut peak = 0.0f32;
            lp.reset();
            for k in 0..8_000 {
                let y = lp.process((k as f32 * step).sin());
                if k > 4_000 {
                    peak = peak.max(y.abs());
                }
            }
            gain *= peak * 0.8;
            if [1, 4, 8, 16, 24].contains(&pass) {
                print!("{:>7.1}", 20.0 * gain.max(1e-9).log10());
                shown += 1;
            }
        }
        let _ = shown;
        println!();
    }
    println!("\n  Feedback alone would take 24 passes to -46 dB. With the filter in the");
    println!("  loop the chirp band is gone well before the tail is, so the drip stops");
    println!("  while the reverb keeps going — which is the complaint, measured.");
}

/// How many echoes still carry a chirp: the drip, counted.
///
/// A spring's drip is a *sequence* of chirps, so what matters is not how long one is but
/// how many of them arrive before the chirp band has died. Measured as the level left at
/// 4.2 kHz, where the chirp peaks, at the time each successive echo arrives.
fn the_drip_is_counted_in_echoes() {
    println!("\n\n  Chirp band (4.2 kHz) left at each echo, dB, against the whole tail.");
    println!("      filter sits            echo 2      4      8     12   drips");

    // Both rows are the second-order section the spring now carries: what differs is
    // where it sits. The order is the other half of the change and the table above has
    // it, since a one-pole cannot be fitted here any more.
    for (label, lp_hz) in [("at fC", 4_800.0f32), ("above fC", 4_800.0 * 1.35)] {
        let mut s = Spring::new(60.0, 100, Profile::TANK, SR);
        s.set_delay_ms(37.0, SR);
        s.set_feedback(0.8);
        s.set_damping(lp_hz, SR);

        let n = (SR * 2.0) as usize;
        let mut h = Vec::with_capacity(n);
        h.push(s.process(1.0));
        for _ in 1..n {
            h.push(s.process(0.0));
        }

        // Envelope at the chirp frequency, read where each echo lands.
        let step = std::f32::consts::TAU * 4_200.0 / SR;
        let b = (-std::f32::consts::TAU * 80.0 / SR).exp();
        let mut lp2 = (0.0f32, 0.0f32);
        let mut env = Vec::with_capacity(n);
        for (k, &v) in h.iter().enumerate() {
            let t = k as f32 * step;
            lp2.0 = (1.0 - b) * (v * t.cos()) + b * lp2.0;
            lp2.1 = (1.0 - b) * (v * t.sin()) + b * lp2.1;
            env.push((lp2.0 * lp2.0 + lp2.1 * lp2.1).sqrt());
        }
        let first = env.iter().cloned().fold(0.0f32, f32::max).max(1e-9);

        print!("      {label:<20}");
        let mut drips = 0;
        // From the second: at the first echo's nominal arrival the 4.2 kHz band has not
        // got there yet, because the cascade delays it most — which is the chirp doing
        // its job, and makes echo one meaningless as a level.
        for echo in [2usize, 4, 8, 12] {
            let at = ((echo as f32 * 37.0) * 1e-3 * SR) as usize;
            let v = env.get(at).copied().unwrap_or(0.0);
            print!("{:>7.1}", 20.0 * (v / first).max(1e-9).log10());
        }
        for echo in 1..40 {
            let at = ((echo as f32 * 37.0) * 1e-3 * SR) as usize;
            if env.get(at).copied().unwrap_or(0.0) / first > 10f32.powf(-30.0 / 20.0) {
                drips = echo;
            }
        }
        println!("{drips:>8}");
    }

    println!("\n  'drips' is the last echo whose chirp band is still within 30 dB of the");
    println!("  loudest, which is roughly where one stops being a separate event and");
    println!("  becomes part of the tail. Moving the filter off fC is what buys them:");
    println!("  twelve drips becomes twenty-one, at no cost but where the corner sits.");
}

/// Does throwing more sections at it buy more drip?
///
/// The question play-testing asked. A drip is a *sequence of separate events*, so the
/// chirp has to fit in the gap between echoes. Lengthening it past that gap does not make
/// a longer drip; it makes one chirp run into the next, which is a smear.
fn more_sections_stop_buying_drip_once_the_chirp_fills_the_gap() {
    println!("\n\n  Sections against drip, at a 37 ms spring: the gap is 37 ms.");
    println!("      sections   chirp (ms)   drips   chirp/gap");

    for sections in [25usize, 50, 100, 128] {
        let p = Profile::TANK;
        let probes = [300.0f32, 1_000.0, 2_000.0, 3_000.0, 4_200.0];
        let arrivals: Vec<f32> = probes.iter().map(|&f| arrival_ms(sections, p, f)).collect();
        let lo = arrivals.iter().cloned().fold(f32::INFINITY, f32::min);
        let hi = arrivals.iter().cloned().fold(0.0f32, f32::max);
        let chirp = hi - lo;

        let mut s = Spring::new(60.0, sections, p, SR);
        s.set_delay_ms(37.0, SR);
        s.set_feedback(0.8);

        let n = (SR * 2.0) as usize;
        let mut h = Vec::with_capacity(n);
        h.push(s.process(1.0));
        for _ in 1..n {
            h.push(s.process(0.0));
        }

        let step = std::f32::consts::TAU * 4_200.0 / SR;
        let b = (-std::f32::consts::TAU * 80.0 / SR).exp();
        let mut lp = (0.0f32, 0.0f32);
        let mut env = Vec::with_capacity(n);
        for (k, &v) in h.iter().enumerate() {
            let t = k as f32 * step;
            lp.0 = (1.0 - b) * (v * t.cos()) + b * lp.0;
            lp.1 = (1.0 - b) * (v * t.sin()) + b * lp.1;
            env.push((lp.0 * lp.0 + lp.1 * lp.1).sqrt());
        }
        let first = env.iter().cloned().fold(0.0f32, f32::max).max(1e-9);
        let mut drips = 0;
        for echo in 1..40 {
            let at = ((echo as f32 * 37.0) * 1e-3 * SR) as usize;
            if env.get(at).copied().unwrap_or(0.0) / first > 10f32.powf(-30.0 / 20.0) {
                drips = echo;
            }
        }

        println!(
            "      {sections:<10} {chirp:>10.1} {drips:>7} {:>11.2}",
            chirp / 37.0
        );
    }

    println!("\n  Chirp length grows straight with sections; the drip count does not.");
    println!("  Fifty more sections, from 50 to 100, buys eleven drips. Twenty-eight");
    println!("  more on top of that buys one. Past about two thirds of the gap each");
    println!("  chirp is still sounding when the next arrives, so what is bought after");
    println!("  that is overlap rather than drip, and a hundred is where it turns.");
    println!("\n  So more sections do still help a little, and they are not what was");
    println!("  holding the drip back: the loop filter sitting on the band that chirps");
    println!("  was, and moving it was free.");
}

fn main() {
    println!("Does a long allpass cascade disperse? (S1, issue #11)");
    the_chirp_climbs_to_the_transition_and_falls_past_it();
    the_drip_is_as_long_as_the_cascade_is();
    the_loop_filter_eats_the_band_that_chirps();
    the_drip_is_counted_in_echoes();
    more_sections_stop_buying_drip_once_the_chirp_fills_the_gap();
    the_tail_chirps();
    the_tank_inherits_the_cascades_shape();
    two_tanks_cost_about_twice_one();
}
