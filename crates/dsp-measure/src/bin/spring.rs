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

/// Is the tail building a peak at the transition, and how sharp?
///
/// Play-testing heard accumulating high frequencies around 4.8 kHz, in this build and the
/// one before it, as harshness. 4.8 kHz is the transition — where every spring's group
/// delay peaks — so the question is whether modal energy is piling up there.
fn the_tail_builds_a_peak_at_the_transition() {
    use realfft::RealFftPlanner;

    println!("\n\n  Late-tail spectrum of the tank, dB against its own 1-8 kHz average.");
    println!("      2k    2.8k    3.4k     4k   4.4k   4.8k   5.6k    6.5k     8k");

    let mut t = SpringTank::new(SR);
    t.set_size(1.0);
    t.set_mix(1.0);
    t.set_drive(0.0);
    t.set_emphasis(0.0);

    // A burst, then the tail on its own: the late field is what rings, and the input
    // should not be in the picture.
    let n = (SR * 4.0) as usize;
    let mut h = Vec::with_capacity(n);
    for k in 0..n {
        let x = if k < 256 {
            (k as f32 * 0.17).sin() * (1.0 - k as f32 / 256.0)
        } else {
            0.0
        };
        let (l, _) = t.process(x, x);
        h.push(l);
    }

    // From half a second in, so only the established field is measured.
    let from = (SR * 0.5) as usize;
    let len = 1 << 16;
    let mut buf: Vec<f32> = h[from..from + len].to_vec();
    // Hann, so a sharp mode does not smear across neighbours and read as flat.
    for (k, v) in buf.iter_mut().enumerate() {
        let w = 0.5 - 0.5 * (std::f32::consts::TAU * k as f32 / len as f32).cos();
        *v *= w;
    }

    let mut planner = RealFftPlanner::<f32>::new();
    let fft = planner.plan_fft_forward(len);
    let mut spec = fft.make_output_vec();
    fft.process(&mut buf, &mut spec).unwrap();

    let mag = |hz: f32| {
        // Average a narrow band, so one bin landing between modes does not decide it.
        let centre = (hz / SR * len as f32) as usize;
        let half = (60.0 / SR * len as f32) as usize;
        let lo = centre.saturating_sub(half);
        let hi = (centre + half).min(spec.len() - 1);
        let s: f32 = spec[lo..=hi].iter().map(|c| c.norm_sqr()).sum();
        (s / (hi - lo + 1) as f32).sqrt()
    };

    let probes = [
        2_000.0f32, 2_800.0, 3_400.0, 4_000.0, 4_400.0, 4_800.0, 5_600.0, 6_500.0, 8_000.0,
    ];
    let levels: Vec<f32> = probes.iter().map(|&f| mag(f)).collect();
    let mean = levels.iter().sum::<f32>() / levels.len() as f32;

    print!("     ");
    for v in &levels {
        print!("{:>7.1}", 20.0 * (v / mean).max(1e-9).log10());
    }
    println!();

    let (peak_i, _) = levels
        .iter()
        .enumerate()
        .max_by(|a, b| a.1.partial_cmp(b.1).unwrap())
        .unwrap();
    println!("\n  Loudest of these: {:.0} Hz.", probes[peak_i]);
    println!("\n  Every spring carries the same profile, so all three have their group");
    println!("  delay maximum at the same frequency — and so do both channels. Where");
    println!("  group delay peaks the loop's modes crowd together, so six loops are");
    println!("  crowding modes at one frequency rather than three pairs at three.");
}

/// Why the transition survives longest: it goes round fewer times.
///
/// A loop's decay is per *traversal*, and dispersion makes the traversal time depend on
/// frequency. At the transition the group delay is largest, so energy there completes
/// fewer round trips a second than energy either side of it — and so loses less loop gain
/// in the same wall-clock second. The peak in the tail is not a resonance: it is the band
/// that is going round slowest.
fn the_transition_decays_slowest_because_it_goes_round_least() {
    println!("\n\n  Per-band decay in the tank, and the round trips that explain it.");
    println!("      band     loop(ms)  trips/s   decay(dB/s)   per trip(dB)");

    let probes = [2_000.0f32, 3_000.0, 4_000.0, 4_400.0, 4_800.0];
    let spring_ms = 37.0;

    for hz in probes {
        // Loop time at this frequency: the spring, plus what the cascade adds there.
        let cascade = arrival_ms(100, Profile::TANK, hz);
        let loop_ms = spring_ms + cascade;
        let trips = 1_000.0 / loop_ms;

        let mut s = Spring::new(60.0, 100, Profile::TANK, SR);
        s.set_delay_ms(spring_ms, SR);
        s.set_feedback(0.8);

        let n = (SR * 3.0) as usize;
        let mut h = Vec::with_capacity(n);
        h.push(s.process(1.0));
        for _ in 1..n {
            h.push(s.process(0.0));
        }

        // Envelope at this frequency, then the slope of its log over a stretch of tail.
        let step = std::f32::consts::TAU * hz / SR;
        let b = (-std::f32::consts::TAU * 40.0 / SR).exp();
        let mut lp = (0.0f32, 0.0f32);
        let mut env = Vec::with_capacity(n);
        for (k, &v) in h.iter().enumerate() {
            let t = k as f32 * step;
            lp.0 = (1.0 - b) * (v * t.cos()) + b * lp.0;
            lp.1 = (1.0 - b) * (v * t.sin()) + b * lp.1;
            env.push((lp.0 * lp.0 + lp.1 * lp.1).sqrt());
        }

        let at = |secs: f32| {
            let i = (secs * SR) as usize;
            20.0 * env[i.min(env.len() - 1)].max(1e-12).log10()
        };
        let decay = (at(0.4) - at(1.4)) / 1.0;

        println!(
            "      {hz:<8.0} {loop_ms:>8.1} {trips:>8.1} {decay:>13.1} {:>14.2}",
            decay / trips
        );
    }

    println!("\n  Decay per *trip* is about the same everywhere, which is the loop gain");
    println!("  and the filter doing what they should. Decay per *second* is not, because");
    println!("  the transition takes 96 ms to go round where 2 kHz takes 41 — so it rings");
    println!("  about 2.3 times as long in wall-clock terms. That is the peak in");
    println!("  the tail, and it is a consequence of putting a peaked group delay in a");
    println!("  feedback loop rather than anything resonating.");
}

/// The trade the loop filter's corner makes: drip against the ringing at fC.
///
/// Both complaints are the same knob seen from two sides. Put the corner on the
/// transition and the chirp band dies before the drip is over; put it far above and the
/// transition rings on alone after everything around it has gone. This is the table that
/// picks a place to stand.
fn where_the_corner_goes_trades_drip_against_ring() {
    use realfft::RealFftPlanner;

    println!("\n\n  Corner above fC, against drip and against the ring it leaves.");
    println!("      corner      drips    4.8k vs neighbours (dB)");

    let peak = Dispersion::new(1, Profile::TANK, SR).peak_hz();

    for mult in [1.0f32, 1.15, 1.35, 1.6, 2.0] {
        let corner = peak * mult;

        // Drip count, as before: echoes whose chirp band is still within 30 dB.
        let mut s = Spring::new(60.0, 100, Profile::TANK, SR);
        s.set_delay_ms(37.0, SR);
        s.set_feedback(0.8);
        s.set_damping(corner, SR);
        let n = (SR * 2.0) as usize;
        let mut h = Vec::with_capacity(n);
        h.push(s.process(1.0));
        for _ in 1..n {
            h.push(s.process(0.0));
        }
        let env_at = |h: &[f32], hz: f32| {
            let step = std::f32::consts::TAU * hz / SR;
            let b = (-std::f32::consts::TAU * 80.0 / SR).exp();
            let mut lp = (0.0f32, 0.0f32);
            let mut env = Vec::with_capacity(h.len());
            for (k, &v) in h.iter().enumerate() {
                let t = k as f32 * step;
                lp.0 = (1.0 - b) * (v * t.cos()) + b * lp.0;
                lp.1 = (1.0 - b) * (v * t.sin()) + b * lp.1;
                env.push((lp.0 * lp.0 + lp.1 * lp.1).sqrt());
            }
            env
        };
        let env = env_at(&h, 4_200.0);
        let first = env.iter().cloned().fold(0.0f32, f32::max).max(1e-9);
        let mut drips = 0;
        for echo in 1..40 {
            let at = ((echo as f32 * 37.0) * 1e-3 * SR) as usize;
            if env.get(at).copied().unwrap_or(0.0) / first > 10f32.powf(-30.0 / 20.0) {
                drips = echo;
            }
        }

        // The ring: how far 4.8 kHz stands above 4.0 and 5.6 in the late tail.
        let mut t = SpringTank::new(SR);
        t.set_size(1.0);
        t.set_mix(1.0);
        t.set_drive(0.0);
        t.set_emphasis(0.0);
        t.set_damping_corner(corner);
        let n = (SR * 4.0) as usize;
        let mut th = Vec::with_capacity(n);
        for k in 0..n {
            let x = if k < 256 {
                (k as f32 * 0.17).sin() * (1.0 - k as f32 / 256.0)
            } else {
                0.0
            };
            th.push(t.process(x, x).0);
        }
        let from = (SR * 0.5) as usize;
        let len = 1 << 16;
        let mut buf: Vec<f32> = th[from..from + len].to_vec();
        for (k, v) in buf.iter_mut().enumerate() {
            let w = 0.5 - 0.5 * (std::f32::consts::TAU * k as f32 / len as f32).cos();
            *v *= w;
        }
        let mut planner = RealFftPlanner::<f32>::new();
        let fft = planner.plan_fft_forward(len);
        let mut spec = fft.make_output_vec();
        fft.process(&mut buf, &mut spec).unwrap();
        let mag = |hz: f32| {
            let centre = (hz / SR * len as f32) as usize;
            let half = (60.0 / SR * len as f32) as usize;
            let lo = centre.saturating_sub(half);
            let hi = (centre + half).min(spec.len() - 1);
            let s: f32 = spec[lo..=hi].iter().map(|c| c.norm_sqr()).sum();
            (s / (hi - lo + 1) as f32).sqrt()
        };
        let ring = 20.0
            * (mag(4_800.0) / (0.5 * (mag(4_000.0) + mag(5_600.0))).max(1e-12))
                .max(1e-9)
                .log10();

        println!("      x{mult:<10.2} {drips:>5} {ring:>18.1}");
    }

    println!("\n  The ring does not move. It is within half a decibel at every corner from");
    println!("  the transition to an octave above it, while the drip nearly doubles — so");
    println!("  this is not a trade at all, and the table was written expecting one. The");
    println!("  corner buys drip and has no say in the ringing, which is why play-testing");
    println!("  heard the harshness before and after the corner moved.");
    println!("\n  That follows from the mechanism: the ring is the transition taking longer");
    println!("  to go round, and a lowpass changes how much is lost per trip, not how");
    println!("  many trips happen. The remedy has to touch the group delay itself.");
}

/// What does govern the ring: how sharply the group delay peaks.
///
/// Decay per second is decay per trip times trips per second, and the loop filter only
/// reaches the first. The second is set by the group delay, and how *concentrated* that
/// is at the transition is the coefficient's job. A broad peak means the bands either
/// side of the transition go round at similar rates and decay together; a sharp one means
/// the transition is left ringing by itself.
fn the_coefficient_governs_the_ring() {
    println!("\n\n  Decay in dB/s by band, against the cascade coefficient.");
    println!("      coeff     2kHz   4kHz  4.8kHz   spread   chirp(ms)");

    for coeff in [0.4f32, 0.55, 0.72, 0.85] {
        let p = Profile {
            peak_hz: Profile::TANK.peak_hz,
            coefficient: coeff,
        };

        let decay_at = |hz: f32| {
            let mut s = Spring::new(60.0, 100, p, SR);
            s.set_delay_ms(37.0, SR);
            s.set_feedback(0.8);
            let n = (SR * 3.0) as usize;
            let mut h = Vec::with_capacity(n);
            h.push(s.process(1.0));
            for _ in 1..n {
                h.push(s.process(0.0));
            }
            let step = std::f32::consts::TAU * hz / SR;
            let b = (-std::f32::consts::TAU * 40.0 / SR).exp();
            let mut lp = (0.0f32, 0.0f32);
            let mut env = Vec::with_capacity(n);
            for (k, &v) in h.iter().enumerate() {
                let t = k as f32 * step;
                lp.0 = (1.0 - b) * (v * t.cos()) + b * lp.0;
                lp.1 = (1.0 - b) * (v * t.sin()) + b * lp.1;
                env.push((lp.0 * lp.0 + lp.1 * lp.1).sqrt());
            }
            let at = |secs: f32| {
                let i = (secs * SR) as usize;
                20.0 * env[i.min(env.len() - 1)].max(1e-12).log10()
            };
            at(0.4) - at(1.4)
        };

        let (a, b2, c) = (decay_at(2_000.0), decay_at(4_000.0), decay_at(4_800.0));
        let spread = a.max(b2).max(c) - a.min(b2).min(c);

        let probes = [300.0f32, 1_000.0, 2_000.0, 3_000.0, 4_200.0];
        let arr: Vec<f32> = probes.iter().map(|&f| arrival_ms(100, p, f)).collect();
        let chirp = arr.iter().cloned().fold(0.0f32, f32::max)
            - arr.iter().cloned().fold(f32::INFINITY, f32::min);

        println!("      {coeff:<9.2}{a:>7.0}{b2:>7.0}{c:>8.0}{spread:>9.0}{chirp:>12.1}");
    }

    println!("\n  A lower coefficient narrows the gap between how fast the bands decay,");
    println!("  because it spreads the group delay instead of piling it on the");
    println!("  transition. It costs chirp length, which is drip. That is the real");
    println!("  trade, and it is between the ring and the drip rather than between");
    println!("  either of them and the loop filter.");
}

/// Buying the drip back with feedback, now that the bands decay together.
///
/// Flattening the group delay cost drips, because a shorter chirp needs fewer traversals
/// to fade. Feedback buys traversals back — and it was unsafe to spend before, because
/// with the bands decaying at different rates more feedback meant a longer *ring* at the
/// transition rather than a longer drip. With the rates matched it lengthens everything
/// together, which is what a bigger tank does.
fn feedback_buys_the_drip_back() {
    println!("\n\n  Feedback against drip and against how evenly the bands decay.");
    println!("      feedback   drips   decay spread (dB/s)");

    for fb in [0.78f32, 0.82, 0.86, 0.90] {
        let p = Profile::TANK;

        let mut s = Spring::new(60.0, 100, p, SR);
        s.set_delay_ms(37.0, SR);
        s.set_feedback(fb);
        let n = (SR * 3.0) as usize;
        let mut h = Vec::with_capacity(n);
        h.push(s.process(1.0));
        for _ in 1..n {
            h.push(s.process(0.0));
        }

        let env_at = |h: &[f32], hz: f32| {
            let step = std::f32::consts::TAU * hz / SR;
            let b = (-std::f32::consts::TAU * 60.0 / SR).exp();
            let mut lp = (0.0f32, 0.0f32);
            let mut env = Vec::with_capacity(h.len());
            for (k, &v) in h.iter().enumerate() {
                let t = k as f32 * step;
                lp.0 = (1.0 - b) * (v * t.cos()) + b * lp.0;
                lp.1 = (1.0 - b) * (v * t.sin()) + b * lp.1;
                env.push((lp.0 * lp.0 + lp.1 * lp.1).sqrt());
            }
            env
        };

        let env = env_at(&h, 4_200.0);
        let first = env.iter().cloned().fold(0.0f32, f32::max).max(1e-9);
        let mut drips = 0;
        for echo in 1..40 {
            let at = ((echo as f32 * 37.0) * 1e-3 * SR) as usize;
            if env.get(at).copied().unwrap_or(0.0) / first > 10f32.powf(-30.0 / 20.0) {
                drips = echo;
            }
        }

        let decay = |hz: f32| {
            let e = env_at(&h, hz);
            let at = |secs: f32| {
                let i = (secs * SR) as usize;
                20.0 * e[i.min(e.len() - 1)].max(1e-12).log10()
            };
            at(0.4) - at(1.4)
        };
        let (a, b2, c) = (decay(2_000.0), decay(4_000.0), decay(4_800.0));
        let spread = a.max(b2).max(c) - a.min(b2).min(c);

        println!("      {fb:<10.2} {drips:>5} {spread:>20.0}");
    }

    println!("\n  The spread does not stay put: more traversals magnify whatever per-trip");
    println!("  difference is left, so feedback buys drip and pays for it in evenness.");
    println!("  This table was written expecting otherwise, and does not show it.");
    println!("\n  It is still a good trade from where this started. The build that was");
    println!("  called harsh ran a sharp cascade at 0.80 and measured 21 drips against a");
    println!("  spread of 36. A flat cascade at 0.86 measures 20 drips against 16: the");
    println!("  same drip for less than half the imbalance.");
}

fn main() {
    println!("Does a long allpass cascade disperse? (S1, issue #11)");
    the_chirp_climbs_to_the_transition_and_falls_past_it();
    the_drip_is_as_long_as_the_cascade_is();
    the_loop_filter_eats_the_band_that_chirps();
    the_drip_is_counted_in_echoes();
    more_sections_stop_buying_drip_once_the_chirp_fills_the_gap();
    the_tail_builds_a_peak_at_the_transition();
    the_transition_decays_slowest_because_it_goes_round_least();
    where_the_corner_goes_trades_drip_against_ring();
    the_coefficient_governs_the_ring();
    feedback_buys_the_drip_back();
    the_tail_chirps();
    the_tank_inherits_the_cascades_shape();
    two_tanks_cost_about_twice_one();
}
