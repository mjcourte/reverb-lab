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

use realfft::RealFftPlanner;
use reverb_core::{presets, Engine, Levels, Settings};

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

/// The log-magnitude spectrum over [`BAND_HZ`], mean removed.
fn log_spectrum(ir: &[f32]) -> Vec<f32> {
    let mut planner = RealFftPlanner::<f32>::new();
    let fft = planner.plan_fft_forward(WINDOW);
    let mut input = ir.to_vec();
    input.resize(WINDOW, 0.0);
    let mut spectrum = fft.make_output_vec();
    fft.process(&mut input, &mut spectrum).expect("fft");

    let bin_hz = SR / WINDOW as f32;
    let lo = (BAND_HZ.0 / bin_hz) as usize;
    let hi = ((BAND_HZ.1 / bin_hz) as usize).min(spectrum.len() - 1);

    let mut db: Vec<f32> = spectrum[lo..hi]
        .iter()
        .map(|c| 20.0 * (c.norm() + 1e-12).log10())
        .collect();
    let mean = db.iter().sum::<f32>() / db.len() as f32;
    for v in &mut db {
        *v -= mean;
    }
    db
}
/// How strongly the spectrum combs, and at what delay, as (coherence 0..1, delay in ms).
///
/// A comb makes `log|H(f)|` periodic in `f` with period `1/τ`, so the question is how much
/// of the log spectrum is a sinusoid at that period. This projects it onto one, for each
/// candidate delay, and reports the best — a cepstrum evaluated where the answer could be
/// rather than everywhere. Normalised against a unit cosine, so a spectrum that is purely
/// one comb scores 1 whatever its depth, and coherence and depth stay separate figures.
///
/// **Two earlier versions of this were wrong, in the same direction.** Both autocorrelated
/// the spectrum and took the largest peak. Neighbouring bins of any spectrum correlate, so
/// the autocorrelation falls away monotonically from lag zero and its maximum is whatever
/// lag the search starts at; detrending it with a moving average moved the figure without
/// fixing it. Each version read the Flange preset — a 3 ms delay, whose comb is 333 Hz —
/// as a period of tens of milliseconds, which was the search floor and nothing else. A
/// sinusoidal projection has no such shoulder: a smooth trend is orthogonal to every
/// candidate, so it cannot win. `the_instrument_finds_a_comb_it_was_given` is the check
/// that the answer comes back as the delay that was put in.
fn comb(db: &[f32]) -> (f32, f32) {
    let energy: f32 = db.iter().map(|v| v * v).sum();
    if energy <= 0.0 {
        return (0.0, f32::NAN);
    }
    let bin_hz = SR / WINDOW as f32;
    // The frequency each bin of `db` stands at: it starts at the bottom of the band.
    let f0 = BAND_HZ.0;
    // A unit cosine over this many samples projects to `sqrt(N/2)`, so dividing by it puts
    // a pure comb at 1.0.
    let unit = (0.5 * db.len() as f32 * energy).sqrt();

    let (mut best, mut at) = (0.0f32, f32::NAN);
    // 0.2 to 40 ms, a flange at one end and a slapback at the other, swept finely enough
    // that the peak is not missed between steps.
    let mut tau_ms = 0.2f32;
    while tau_ms <= 40.0 {
        let tau = tau_ms / 1000.0;
        let (mut re, mut im) = (0.0f32, 0.0f32);
        for (k, v) in db.iter().enumerate() {
            let phase = std::f32::consts::TAU * (f0 + k as f32 * bin_hz) * tau;
            re += v * phase.cos();
            im += v * phase.sin();
        }
        let score = (re * re + im * im).sqrt() / unit;
        if score > best {
            best = score;
            at = tau_ms;
        }
        tau_ms *= 1.01;
    }
    (best, at)
}

fn read(settings: &Settings) -> Reading {
    let ir = impulse(settings);
    let db = log_spectrum(&ir);
    let (coherence, tau_ms) = comb(&db);

    let mut sorted = db.clone();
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

fn preset(name: &str) -> Settings {
    presets::all()
        .into_iter()
        .find(|p| p.name == name)
        .unwrap_or_else(|| panic!("the {name} preset"))
        .settings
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

#[cfg(test)]
mod tests {
    use super::*;

    /// The instrument finds a comb it was given, which is the only reason to believe it
    /// about one it was not.
    ///
    /// Two earlier versions of [`comb`] would have failed this, both reporting the search
    /// floor rather than the delay in the signal, which is why it exists.
    #[test]
    fn the_instrument_finds_a_comb_it_was_given() {
        for want_ms in [1.0f32, 3.0, 8.0, 20.0] {
            let delay = (want_ms / 1000.0 * SR).round() as usize;
            // The textbook comb: a signal plus one delayed copy of itself.
            let mut ir = vec![0.0f32; WINDOW];
            ir[0] = 1.0;
            ir[delay] = 0.9;

            let (coherence, got_ms) = comb(&log_spectrum(&ir));
            assert!(
                (got_ms - want_ms).abs() < want_ms * 0.05,
                "a {want_ms} ms comb was read as {got_ms} ms"
            );
            assert!(
                coherence > 0.5,
                "a textbook comb at {want_ms} ms scored only {coherence}"
            );
        }
    }

    /// Several delays at once are not a comb, which is the distinction the whole bin rests
    /// on: if this scored as highly as the single comb above, coherence would be measuring
    /// nothing and every figure in the table would be meaningless.
    #[test]
    fn several_delays_at_once_cohere_far_less_than_one() {
        let mut one = vec![0.0f32; WINDOW];
        one[0] = 1.0;
        one[(0.003 * SR) as usize] = 0.9;

        let mut many = vec![0.0f32; WINDOW];
        many[0] = 1.0;
        for ms in [2.6f32, 3.0, 3.7, 4.4, 5.3] {
            many[(ms / 1000.0 * SR) as usize] = 0.9 / 5.0;
        }

        let (single, _) = comb(&log_spectrum(&one));
        let (several, _) = comb(&log_spectrum(&many));
        assert!(
            single > several * 1.5,
            "one delay scored {single} and five scored {several}: the metric does not \
             separate a flange from a chorus"
        );
    }
}
