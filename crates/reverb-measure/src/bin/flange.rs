//! Does the continuum reach a flange, the way R73 showed it reaches a chorus?
//!
//! ADR-0053 makes the Modulation front end FDN-backed, on R73's evidence that the network's
//! chorus beats the stereo delay's. That leaves the Flange preset, which is the stereo delay,
//! and the record says nobody has measured whether the network reaches a flange before it is
//! re-cut or dropped. This is that measurement.
//!
//! **A flange is a comb, and a chorus is not.** Both mix delayed copies against the dry, and
//! that is where the resemblance stops. One delay summed with the dry gives
//! `H(f) = 1 + g·e^(-j2πfτ)`: notches wherever the delayed copy arrives a half cycle late, at
//! `(2k+1)/2τ`, evenly spaced by `1/τ`, and deep in proportion to `g`. Several delays at
//! different lengths give several combs that do not share their notches, and the sum is
//! ripple rather than structure. So the question "is this a flange" is "is there one coherent
//! comb", and that is measurable without deciding by ear.
//!
//! Three figures, none of them asserted:
//!
//! * **Comb coherence.** The log-magnitude spectrum of a comb is periodic in frequency, so
//!   its autocorrelation peaks at the period. Quoted as that peak, 0 to 1, after the mean is
//!   removed — 1 is a spectrum that repeats exactly, and broadband ripple sits near 0.
//! * **Implied delay.** The period the peak sits at, read back as `τ = 1/Δf` in milliseconds.
//!   A flanger's comb should imply the delay it was set to; if it implies something else, the
//!   structure being found is not the one that was asked for.
//! * **Notch depth.** How far the spectrum actually swings, as the 95th percentile over the
//!   5th in dB. A coherent comb with no depth is inaudible, and depth without coherence is
//!   just a coloured reverb.
//!
//! **The dry is kept.** Everywhere else in this crate the mix is forced wet so the dry does
//! not set the peak that the metrics floor against — but a flange *is* the interference
//! between dry and delayed, and forcing the mix would measure the one thing that cannot
//! produce it. Each setting is read at the mix it ships with.
//!
//! The reference is the Flange preset: 3 ms, feedback 0.5, mix 0.5, the network silent. It is
//! what the project already calls a flange, so it is the figure the network has to reach.

use dsp_core::{Engine, Levels, Settings};
use reverb_measure::analysis::{comb, log_spectrum};
use reverb_measure::preset;

const SR: f32 = 48_000.0;
/// 341 ms at 48 kHz: one bin is 2.9 Hz, so even a 10 ms delay's 100 Hz comb spacing is
/// thirty-odd bins wide and the autocorrelation has something to find.
const WINDOW: usize = 1 << 14;
/// The band the comb is read over. Below this the window cannot resolve a period; above it
/// the engine's damping has taken the energy away and the spectrum is noise on noise.
const BAND_HZ: (f32, f32) = (100.0, 10_000.0);

struct Reading {
    first_ms: f32,
    coherence: f32,
    tau_ms: f32,
    depth_db: f32,
}

/// The impulse response of the whole output, dry included.
fn impulse(settings: &Settings) -> Vec<f32> {
    let mut engine = Engine::new(SR, 256, 4.0, 0.5);
    let mut s = *settings;
    // Modulation off. A sweeping comb smears its own notches across the window and the
    // autocorrelation reads the smear, not the comb — the depth it reports is the sweep's
    // and not the structure's. What is asked here is whether the comb exists to be swept.
    s.mod_depth_ms = 0.0;
    s.late_mod_depth = 0.0;
    let routing = s.apply_to(&mut engine);

    // The delay glides to its time over 50 ms from wherever the engine was built, so an
    // impulse fed immediately is read by a pointer still travelling. The chorus bin found
    // this the hard way and reported a preset as one arrival at 0.0 ms.
    let warm = (SR * 0.3) as usize;
    let n = warm + WINDOW;
    let mut fed = vec![0.0f32; n];
    fed[warm] = 1.0;
    // A mono source at the centre: both channels get it, so nothing here depends on a
    // stereo layout the settings may or may not ask for.
    let (mut left, mut right) = (vec![0.0f32; n], vec![0.0f32; n]);
    let mut at = 0;
    while at < n {
        let take = 256.min(n - at);
        engine.process(
            &routing,
            &fed[at..at + take],
            &fed[at..at + take],
            &mut left[at..at + take],
            &mut right[at..at + take],
        );
        at += take;
    }
    left.drain(..warm);
    left.truncate(WINDOW);
    left
}

/// Where the first arrival lands, in ms, which is the shortest delay the setting reaches.
fn first_arrival_ms(ir: &[f32]) -> f32 {
    let peak = ir.iter().skip(1).fold(0.0f32, |m, v| m.max(v.abs()));
    if peak <= 0.0 {
        return f32::NAN;
    }
    // Skipping sample 0, which is the dry impulse itself and not an arrival.
    ir.iter()
        .enumerate()
        .skip(1)
        .find(|(_, v)| v.abs() > peak * 0.2)
        .map(|(i, _)| i as f32 * 1000.0 / SR)
        .unwrap_or(f32::NAN)
}

fn read(settings: &Settings) -> Reading {
    let ir = impulse(settings);
    let db = log_spectrum(&ir, SR, WINDOW, BAND_HZ);
    let (coherence, tau_ms) = comb(&db);

    let mut sorted = db.db.clone();
    sorted.sort_by(|a, b| a.partial_cmp(b).expect("no NaN in the spectrum"));
    let pct = |p: f32| sorted[((sorted.len() - 1) as f32 * p) as usize];

    Reading {
        first_ms: first_arrival_ms(&ir),
        coherence,
        tau_ms,
        depth_db: pct(0.95) - pct(0.05),
    }
}

/// The network alone against the dry, at a mix that can make a comb if anything can.
fn network(size: f32, density: f32, t60: f32) -> Settings {
    Settings {
        size,
        density,
        decay_secs: t60,
        lines: 16,
        predelay_ms: 0.0,
        levels: Levels {
            input_to_delay: 0.0,
            input_to_reverb: 1.0,
            send: 0.0,
            delay_level: 0.0,
            late_level: 1.0,
            // Half and half, which is where a comb's notches are deepest.
            mix: 0.5,
            output_gain: 1.0,
            ..Default::default()
        },
        ..Settings::base()
    }
}

fn row(name: &str, r: &Reading) {
    println!(
        "  {:<40} {:>7.2} {:>10.3} {:>9.2} {:>9.1}",
        name, r.first_ms, r.coherence, r.tau_ms, r.depth_db
    );
}

fn main() {
    println!("Does the continuum reach a flange? (R73, ADR-0053)\n");
    println!(
        "  {:<40} {:>7} {:>10} {:>9} {:>9}",
        "setting", "first", "coherence", "tau ms", "depth dB"
    );
    println!("  {:-<40} {:-<7} {:-<10} {:-<9} {:-<9}", "", "", "", "", "");

    row("Flange preset (the stereo delay)", &read(&preset("Flange")));
    row("Chorus preset (the stereo delay)", &read(&preset("Chorus")));
    row(
        "Symphonic preset (the network)",
        &read(&preset("Symphonic")),
    );

    println!();
    // Density 0 is one line, which is the only setting that can give one comb. Up from
    // there the lines multiply and their combs should stop agreeing.
    for density in [0.0f32, 0.05, 0.15, 0.35] {
        let s = network(0.25, density, 0.15);
        row(
            &format!("network: size 0.25, density {density:.2}"),
            &read(&s),
        );
    }

    println!();
    // The shortest the network goes. If a flange needs a few milliseconds and the floor is
    // ten, that is the answer and no amount of density will move it.
    for size in [0.25f32, 0.5, 1.0] {
        let s = network(size, 0.0, 0.15);
        row(&format!("network: one line, size {size:.2}"), &read(&s));
    }

    println!();
    // Below the clamp. `Fdn::set_size` holds size at 0.25 whatever is asked for, so these
    // two rows have to come out identical to the one above — and that identity is the
    // whole answer: there is no setting that makes the network shorter.
    for size in [0.10f32, 0.01] {
        let s = network(size, 0.0, 0.15);
        row(
            &format!("network: one line, size {size:.2} (clamped)"),
            &read(&s),
        );
    }

    println!();
    // A real flanger's comb is sharpened by feeding the delay back into itself. The
    // network's equivalent is a longer decay, so this is the nearest thing it has.
    for t60 in [0.05f32, 0.3, 1.0] {
        let s = network(0.25, 0.0, t60);
        row(&format!("network: one line, decay {t60} s"), &read(&s));
    }
}
