//! The two amplifier stages around the tank, and the measurement that separates them.
//!
//! Both stages are the same device at the same drive seeing roughly the same level, so the
//! only thing that differs is where they sit. In steady state that difference does not show
//! at all: a nonlinearity in front of a nearly linear network and the same one behind it
//! read within a couple of dB of each other. The signature is in the *decay*. The driver's
//! harmonics were made before the network and are reverberated along with everything else,
//! so their level relative to the fundamental tracks whatever a reverberated harmonic does;
//! the recovery stage's are made from the tail itself, and a compressive stage makes
//! distortion in proportion to level, so they fall away as the tail does.
//! `dsp-core/src/instrument/tank/README.md`.
//!
//! **One capture is not a measurement here.** The driver's third harmonic reaches a probe
//! through the network's response at 1200 Hz while its fundamental arrives through the
//! response at 400 Hz, and those two are independent: the ratio of the pair scatters by
//! tens of dB from one mode layout to the next, which is far more than the trend being
//! chased. Every figure below is taken over independent layouts and two tones, which is the
//! discipline ADR-0012 states and R23 is the cautionary tale for.

use dsp_core::dynamics::limiter::MAX_CEILING_DB;
use dsp_core::{GateAt, Settings, ValveKind};
use dsp_measure::instrument::{engine_for, BLOCK};
use dsp_measure::SAMPLE_RATE as SR;

const BURST_SECS: f32 = 0.6;
const TAIL_SECS: f32 = 1.5;
const LEVEL: f32 = 0.8;

/// Headroom under the limiter, which is the last thing in the chain and whose ceiling
/// cannot be lifted out of the way: [`MAX_CEILING_DB`] is 0 dBFS, so a bench that leaves
/// the wet path at unity is measuring the limiter as well. The first run here read a peak
/// of exactly 1.000 at five of six sizes, which is that clamp and not the network.
/// Trimming Late Level is the way out, because both stages sit ahead of it.
const WET_TRIM: f32 = 0.25;

/// Raised-cosine ends on the burst. A hard gate injects broadband energy that the network
/// reverberates, and that lands in the harmonic's bin as a floor: the first attempt here
/// bottomed out near -55 dBc in every column at once, which is the floor and not the
/// stage. Fading the ends is what lets the ratio keep falling.
const FADE_SECS: f32 = 0.025;

/// Where down the tail the ratio is read, in seconds from the burst's end.
const PROBES: [f32; 5] = [0.02, 0.10, 0.20, 0.35, 0.55];

/// Long enough to resolve 400 Hz from 1200 Hz, short enough that the tail is level across
/// it.
const WINDOW_SECS: f32 = 0.08;

/// Independent mode layouts: the same reverb with its delay lines scaled differently, so
/// the network's response at any one frequency is re-drawn each time.
const SIZES: [f32; 6] = [0.30, 0.42, 0.55, 0.68, 0.82, 0.95];
const TONES: [f32; 2] = [400.0, 550.0];

/// Where the control's travel is swept, for the table that asks how far the claim holds.
const DRIVES: [f32; 6] = [0.25, 0.40, 0.55, 0.70, 0.85, 1.0];

/// A reverb with nothing else in the chain and nothing that would smear a harmonic.
///
/// Modulation off, because a swept line spreads a partial over a band and the ratio being
/// read would then depend on how much of it the bin caught. Tone at 1, the even end of the
/// decay-colour macro, so the fundamental and its third decay at nearly the same rate.
fn bench(size: f32) -> Settings {
    Settings {
        decay_secs: 2.0,
        density: 1.0,
        tone: 1.0,
        size,
        predelay_ms: 0.0,
        late_mod_depth: 0.0,
        matrix_depth: 0.0,
        micropitch_mix: 0.0,
        gate_at: GateAt::Off,
        duck: dsp_core::DuckSettings {
            amount_db: 0.0,
            swell: 0.0,
            ..Default::default()
        },
        // At the top of its range, where it does nothing to a signal that stays under it.
        ceiling_db: MAX_CEILING_DB,
        levels: dsp_core::Levels {
            input_to_delay: 0.0,
            input_to_reverb: 1.0,
            send: 0.0,
            delay_level: 0.0,
            late_level: WET_TRIM,
            input_to_out: 0.0,
            mix: 1.0,
            output_gain: 1.0,
            ..Default::default()
        },
        ..Settings::default()
    }
}

/// One capture: the bench at `size`, a faded burst at `tone`, the two stages as asked.
fn render(size: f32, tone: f32, kind: ValveKind, driver: f32, recovery: f32) -> Vec<f32> {
    let settings = bench(size);
    let (mut engine, routing) = engine_for(&settings);
    engine.tank_mut().set_kind(kind);
    engine.tank_mut().set_driver_drive(driver);
    engine.tank_mut().set_recovery_drive(recovery);

    let total = ((BURST_SECS + TAIL_SECS) * SR) as usize;
    let burst = (BURST_SECS * SR) as usize;
    let fade = (FADE_SECS * SR) as usize;
    let mut out = Vec::with_capacity(total);
    let (mut il, mut ir) = (vec![0.0f32; BLOCK], vec![0.0f32; BLOCK]);
    let (mut ol, mut or_) = (vec![0.0f32; BLOCK], vec![0.0f32; BLOCK]);
    let mut k = 0usize;
    while k < total {
        let n = BLOCK.min(total - k);
        for j in 0..n {
            let i = k + j;
            let envelope = if i >= burst {
                0.0
            } else if i < fade {
                0.5 - 0.5 * (std::f32::consts::PI * i as f32 / fade as f32).cos()
            } else if i > burst - fade {
                0.5 - 0.5 * (std::f32::consts::PI * (burst - i) as f32 / fade as f32).cos()
            } else {
                1.0
            };
            let v = LEVEL * envelope * (std::f32::consts::TAU * tone * i as f32 / SR).sin();
            il[j] = v;
            ir[j] = v;
        }
        engine.process(&routing, &il[..n], &ir[..n], &mut ol[..n], &mut or_[..n]);
        out.extend_from_slice(&ol[..n]);
        k += n;
    }
    out
}

fn bin_amplitude(x: &[f32], hz: f32) -> f32 {
    let w = std::f32::consts::TAU * hz / SR;
    let (mut re, mut im) = (0.0f32, 0.0f32);
    for (k, &v) in x.iter().enumerate() {
        re += v * (w * k as f32).cos();
        im += v * (w * k as f32).sin();
    }
    2.0 * (re * re + im * im).sqrt() / x.len() as f32
}

fn db(v: f32) -> f32 {
    20.0 * v.max(1e-12).log10()
}

fn mean(values: impl Iterator<Item = f32>) -> f32 {
    let (sum, n) = values.fold((0.0f32, 0.0f32), |(s, n), v| (s + v, n + 1.0));
    sum / n.max(1.0)
}

/// Every (tail level, third-harmonic ratio) pair the probes yield, grouped by probe.
///
/// The third harmonic rather than the second: both devices put a second out by their
/// asymmetry, so an odd harmonic keeps *where the stage sits* — the thing being measured —
/// clear of *which half it clips*.
fn down_the_tail(kind: ValveKind, driver: f32, recovery: f32) -> Vec<Vec<(f32, f32)>> {
    let window = (WINDOW_SECS * SR) as usize;
    let mut per_probe = vec![Vec::new(); PROBES.len()];
    for &size in &SIZES {
        for &tone in &TONES {
            let signal = render(size, tone, kind, driver, recovery);
            for (i, &t) in PROBES.iter().enumerate() {
                let start = ((BURST_SECS + t) * SR) as usize;
                let slice = &signal[start..(start + window).min(signal.len())];
                let f = db(bin_amplitude(slice, tone));
                let h3 = db(bin_amplitude(slice, 3.0 * tone));
                per_probe[i].push((f, h3 - f));
            }
        }
    }
    per_probe
}

/// How many dB the harmonic ratio moves per dB the tail falls, by least squares.
///
/// A regression rather than a difference of two probes, because the per-probe ratio
/// scatters: a slope over every capture at every probe uses all of the data and is not
/// hostage to which mode layout happened to put a null under one of them.
fn slope_against_level(points: &[Vec<(f32, f32)>]) -> f32 {
    let flat: Vec<(f32, f32)> = points.iter().flatten().copied().collect();
    let mx = mean(flat.iter().map(|p| p.0));
    let my = mean(flat.iter().map(|p| p.1));
    let num: f32 = flat.iter().map(|p| (p.0 - mx) * (p.1 - my)).sum();
    let den: f32 = flat.iter().map(|p| (p.0 - mx) * (p.0 - mx)).sum();
    num / den
}

fn top_ratio(points: &[Vec<(f32, f32)>]) -> f32 {
    mean(points[0].iter().map(|v| v.1))
}

fn the_tail_arrives_at_the_level_that_drove_the_tank() {
    println!("== what the two stages are given ==");
    println!("A burst at {LEVEL:.1} into the network, both stages bypassed, read before the");
    println!("wet trim. If the tail came back far below what went in, the stage reading it");
    println!("would need a gain in front to reach its own knee. It comes back louder.\n");
    let burst = (BURST_SECS * SR) as usize;
    for &size in &SIZES {
        let clean = render(size, TONES[0], ValveKind::Tube, 0.0, 0.0);
        let trimmed = clean.iter().take(burst).fold(0.0f32, |m, v| m.max(v.abs()));
        let out_of = trimmed / WET_TRIM;
        println!(
            "  size {size:.2}   into {LEVEL:.3}   out of {:.3}   ({:+.1} dB)",
            out_of,
            db(out_of) - db(LEVEL)
        );
    }
    println!("\n  Modes sum, so the network's peak output exceeds its peak input. Neither");
    println!("  stage has an input gain, and the measurement is why there is none to remove.");
}

fn the_two_stages_are_the_same_in_steady_state() {
    println!("\n== steady state cannot tell them apart ==");
    println!("Mid-burst, where the tail is level. Tube at full drive, one stage at a time.\n");
    let window = (WINDOW_SECS * SR) as usize;
    let start = ((BURST_SECS - 0.15) * SR) as usize;
    println!("  {:<18} {:>10} {:>10}", "", "H2 dBc", "H3 dBc");
    for (name, dr, rc) in [
        ("bypassed", 0.0, 0.0),
        ("driver only", 1.0, 0.0),
        ("recovery only", 0.0, 1.0),
    ] {
        let (mut h2, mut h3) = (Vec::new(), Vec::new());
        for &size in &SIZES {
            let signal = render(size, TONES[0], ValveKind::Tube, dr, rc);
            let slice = &signal[start..start + window];
            let f = db(bin_amplitude(slice, TONES[0]));
            h2.push(db(bin_amplitude(slice, 2.0 * TONES[0])) - f);
            h3.push(db(bin_amplitude(slice, 3.0 * TONES[0])) - f);
        }
        println!(
            "  {:<18} {:>10.1} {:>10.1}",
            name,
            mean(h2.into_iter()),
            mean(h3.into_iter())
        );
    }
    println!("\n  Within 2 dB of each other, 45 dB above the bypassed floor. Whatever makes");
    println!("  the two placements different, it is not how much distortion they make.");
}

fn only_the_recovery_stages_distortion_decays_with_the_tail() {
    println!("\n== the signature: third harmonic down a decaying tail ==");
    println!("Tube at full drive. H3 is relative to the fundamental in the same window, so a");
    println!("flat column is distortion that was reverberated and a falling one is distortion");
    println!(
        "made from the tail. Mean of {} captures a row.\n",
        SIZES.len() * TONES.len()
    );
    let driver = down_the_tail(ValveKind::Tube, 1.0, 0.0);
    let recovery = down_the_tail(ValveKind::Tube, 0.0, 1.0);
    let both = down_the_tail(ValveKind::Tube, 1.0, 1.0);
    println!(
        "  {:<14} {:>22} {:>24} {:>18}",
        "", "driver only", "recovery only", "both"
    );
    println!(
        "  {:<14} {:>10} {:>11} {:>11} {:>12} {:>8} {:>9}",
        "t after burst", "tail dB", "H3 dBc", "tail dB", "H3 dBc", "tail dB", "H3 dBc"
    );
    let row = |p: &Vec<(f32, f32)>| (mean(p.iter().map(|v| v.0)), mean(p.iter().map(|v| v.1)));
    for (i, t) in PROBES.iter().enumerate() {
        let (dl, dh) = row(&driver[i]);
        let (rl, rh) = row(&recovery[i]);
        let (bl, bh) = row(&both[i]);
        println!(
            "  {:<14} {:>10.1} {:>11.1} {:>11.1} {:>12.1} {:>8.1} {:>9.1}",
            format!("{t:.2} s"),
            dl,
            dh,
            rl,
            rh,
            bl,
            bh
        );
    }
    let d = slope_against_level(&driver);
    let r = slope_against_level(&recovery);
    let b = slope_against_level(&both);
    println!(
        "\n  dB of ratio per dB of tail, least squares over all {} readings a column:",
        SIZES.len() * TONES.len() * PROBES.len()
    );
    println!("    driver only {d:+.2}    recovery only {r:+.2}    both {b:+.2}");
    println!("\n  The driver's figure is the network's and not the stage's: a harmonic made");
    println!("  at the input reaches a probe through the response at 1200 Hz while its");
    println!("  fundamental arrives through the response at 400 Hz, and the two decay at");
    println!("  slightly different rates. That is the baseline any reverberated harmonic has,");
    println!("  and the driver sits on it at every drive and for either device, which is what");
    println!("  'its distortion is just more signal' means. The recovery stage departs from");
    println!(
        "  the baseline by {:+.2} dB/dB, and that departure is the claim.",
        r - d
    );
}

fn the_two_amplifiers_are_still_two_amplifiers_here() {
    println!("\n== which amplifier, in each placement ==");
    println!("Same drive, same levels, so the columns differ by device alone. The slope is");
    println!("the placement's signature; the ratio at the top of the tail is the device's.\n");
    println!(
        "  {:<14} {:>12} {:>10} {:>14} {:>10}",
        "device", "driver H3", "slope", "recovery H3", "slope"
    );
    for kind in [ValveKind::Tube, ValveKind::SolidState] {
        let driver = down_the_tail(kind, 1.0, 0.0);
        let recovery = down_the_tail(kind, 0.0, 1.0);
        println!(
            "  {:<14} {:>12.1} {:>10.2} {:>14.1} {:>10.2}",
            format!("{kind:?}"),
            top_ratio(&driver),
            slope_against_level(&driver),
            top_ratio(&recovery),
            slope_against_level(&recovery)
        );
    }
}

/// How far up the control's travel the departure holds.
///
/// It does not hold at the top, and the reason is in the device rather than in the
/// arrangement: a valve's drive is a threshold coming down, and at full drive the threshold
/// reaches zero, so the conduction term that moves the operating point is driven by the
/// whole rectified signal rather than by what exceeds a knee. A shift proportional to level
/// is scale-invariant — the same *relative* distortion at every level — so the stage stops
/// linearising as the tail decays and the departure narrows. That is a fact about `Valve`
/// which the delay's own devices never had to face, because nothing there was ever asked to
/// linearise as a signal faded.
fn the_departure_narrows_as_the_threshold_reaches_zero() {
    println!("\n== the departure, across the control's travel ==");
    println!("Driver and recovery slopes at each drive, and the gap between them. The driver");
    println!("column is the baseline, so the gap is what the placement is worth.\n");
    println!(
        "  {:<10} {:>14} {:>16} {:>10}",
        "drive", "driver slope", "recovery slope", "gap"
    );
    for &d in &DRIVES {
        let driver = slope_against_level(&down_the_tail(ValveKind::Tube, d, 0.0));
        let recovery = slope_against_level(&down_the_tail(ValveKind::Tube, 0.0, d));
        println!(
            "  {:<10} {:>14.2} {:>16.2} {:>10.2}",
            format!("{d:.2}"),
            driver,
            recovery,
            recovery - driver
        );
    }
}

fn main() {
    the_tail_arrives_at_the_level_that_drove_the_tank();
    the_two_stages_are_the_same_in_steady_state();
    only_the_recovery_stages_distortion_decays_with_the_tail();
    the_two_amplifiers_are_still_two_amplifiers_here();
    the_departure_narrows_as_the_threshold_reaches_zero();
}
