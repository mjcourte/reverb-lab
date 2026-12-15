//! What every preset actually does, measured through the path the plugin plays (R53).
//!
//! This is the bin two retracted notes needed and could not have: the chain used to be
//! assembled in the plugin crate, so nothing here could play a preset, and the figures
//! in those notes were assembled by hand from measurements of components. A preset is
//! now `dsp_core::Settings`, and `Settings::apply_to` is the same code the plugin's
//! `process` calls, so a figure below is a figure about the instrument.
//!
//! Decay is quoted per octave band, never broadband (ADR-0023). The three density
//! numbers are the usual windows; a dash means the response never crossed the threshold
//! inside the capture, which for a delay-leaning preset is the honest answer rather than
//! a missing measurement.

use dsp_core::instrument::presets;
use dsp_core::Engine;

const SR: f32 = 48_000.0;
/// Below this the fit is not a straight line and its T60 is not a decay time.
const MIN_R_SQUARED: f32 = 0.98;

const BANDS: [f32; 4] = [250.0, 500.0, 2000.0, 8000.0];

fn main() {
    println!(
        "Every preset, captured through the assembled engine at {} kHz.\n",
        SR / 1000.0
    );
    println!(
        "  {:<18} {:>5} {:>6} {:>6} {:>6} {:>6}  {:>7} {:>7} {:>7}  {:>6}",
        "preset", "asks", "250Hz", "500Hz", "2kHz", "8kHz", "30-100", "100-300", "300-800", "mix"
    );
    println!(
        "  {:-<18} {:-<5} {:-<6} {:-<6} {:-<6} {:-<6}  {:-<7} {:-<7} {:-<7}  {:-<6}",
        "", "", "", "", "", "", "", "", "", ""
    );

    for preset in presets::all() {
        let mut engine = Engine::new(SR, 256, 4.0, 0.5);
        // Captured wet. Mix is a balance control rather than part of what the instrument
        // does, and leaving the dry in costs the measurement twice: the dry impulse sets
        // the peak the echo-density analyser floors against, so every window of the tail
        // falls below it and reads as "no arrivals" — which is how a first run of this
        // reported no density at all for every reverb preset but one.
        let mut settings = preset.settings;
        settings.levels.mix = 1.0;
        let routing = settings.apply_to(&mut engine);

        // Long enough for the tail it asks for. A fit over a truncated decay is a fit
        // over a curve that has not finished bending, and the r-squared guard below then
        // throws the band away — which is how a 4 s capture lost Cloud's low bands
        // entirely while reporting its top one.
        let secs = (settings.decay_secs * 1.5).max(2.0);
        let n = (SR * secs) as usize;

        let mut input = vec![0.0f32; n];
        input[0] = 0.25;
        let silence = vec![0.0f32; n];
        let (mut left, mut right) = (vec![0.0f32; n], vec![0.0f32; n]);
        let mut at = 0;
        while at < n {
            let take = 256.min(n - at);
            engine.process(
                &routing,
                &input[at..at + take],
                &silence[at..at + take],
                &mut left[at..at + take],
                &mut right[at..at + take],
            );
            at += take;
        }

        let mut bands = String::new();
        for hz in BANDS {
            let filtered = reverb_measure::octave_band(&left, hz, SR);
            let edc = reverb_measure::schroeder_edc(&filtered);
            // A band with almost nothing in it still fits a line, and the line is almost
            // flat, so the extrapolation to -60 dB comes back as hundreds of seconds. A
            // first run of this reported 894.84 s at 8 kHz for a delay preset whose top
            // end is simply gone. The r-squared the fit already reports is the guard:
            // below it the decay is not a straight line and the number means nothing.
            let t60 = reverb_measure::decay(&edc, SR)
                .filter(|d| d.r_squared >= MIN_R_SQUARED)
                .map(|d| d.t60);
            bands.push_str(&match t60 {
                Some(t) if t.is_finite() && t > 0.0 => format!(" {t:6.2}"),
                _ => format!(" {:>6}", "-"),
            });
        }

        let profile = reverb_measure::echo_density(&left, SR, 25.0, 5.0);
        let window = |a: f32, b: f32| {
            reverb_measure::mean_density(&profile, a, b)
                .map(|v| format!("{v:7.3}"))
                .unwrap_or_else(|| format!("{:>7}", "-"))
        };
        let mix = reverb_measure::mixing_time_secs(&profile)
            .map(|m| format!("{:5.0}ms", m * 1e3))
            .unwrap_or_else(|| format!("{:>6}", "-"));

        println!(
            "  {:<18} {:5.2}{bands}  {} {} {}  {mix}",
            preset.name,
            settings.decay_secs,
            window(0.030, 0.100),
            window(0.100, 0.300),
            window(0.300, 0.800)
        );
    }

    println!(
        "\n  Decay per band, in seconds; density as mean normalised echo density over each\n  \
         window; mix as the mixing time. A dash is \"never crossed\", not \"not measured\"."
    );

    patterns();
}

/// Arrival by arrival, for the presets whose sound is a pattern rather than a wash.
///
/// A table of decay and density says nothing about these: a figure that comes round is
/// the same density as one that marches away. What it is, is where each arrival lands in
/// time and across the field.
fn patterns() {
    let mut any = false;
    for preset in presets::all() {
        // A pattern is a tap layout or two sides that disagree: both are heard as
        // where the arrivals land rather than as a density, and neither shows up in a
        // table of decay times.
        let two_sided = (preset.settings.delay_ms.0 - preset.settings.delay_ms.1).abs() > 1.0
            && preset.settings.levels.delay_level > 0.0;
        if preset.settings.taps <= 1 && !two_sided {
            continue;
        }
        if !any {
            println!(
                "\n\n  Tap patterns, arrival by arrival. Balance is +1 hard right, -1 hard left.\n"
            );
            any = true;
        }
        let mut engine = Engine::new(SR, 256, 4.0, 0.5);
        let mut settings = preset.settings;
        settings.levels.mix = 1.0;
        let routing = settings.apply_to(&mut engine);

        let secs = 2.2 * settings.delay_ms.0.max(settings.delay_ms.1) * 1e-3;
        let n = (SR * secs) as usize;
        let mut input = vec![0.0f32; n];
        input[0] = 0.25;
        let silence = vec![0.0f32; n];
        let (mut left, mut right) = (vec![0.0f32; n], vec![0.0f32; n]);
        let mut at = 0;
        while at < n {
            let take = 256.min(n - at);
            engine.process(
                &routing,
                &input[at..at + take],
                &silence[at..at + take],
                &mut left[at..at + take],
                &mut right[at..at + take],
            );
            at += take;
        }

        if settings.taps > 1 {
            println!(
                "  {} ({} taps, spacing {:+.3})",
                preset.name, settings.taps, settings.tap_spacing
            );
        } else {
            println!(
                "  {} ({:.0} ms left against {:.0} ms right, feedback {:.2} / {:.2})",
                preset.name,
                settings.delay_ms.0,
                settings.delay_ms.1,
                settings.feedback.0,
                settings.feedback.1
            );
        }
        let peak = left
            .iter()
            .zip(right.iter())
            .map(|(l, r)| l.abs() + r.abs())
            .fold(0.0f32, f32::max);
        let floor = 0.05 * peak;
        let guard = (2e-3 * SR) as usize;
        let mut last = 0usize;
        let mut first_db: Option<f32> = None;
        for k in 1..n - 1 {
            let mag = left[k].abs() + right[k].abs();
            if mag < floor {
                continue;
            }
            let rising = mag >= left[k - 1].abs() + right[k - 1].abs();
            let falling = mag > left[k + 1].abs() + right[k + 1].abs();
            if !(rising && falling) || (last > 0 && k - last <= guard) {
                continue;
            }
            // Energy over the window rather than the peak sample. A peak compares a hard
            // pan against a centre one as if equal power were a level change, and reads
            // whatever the interpolator left at one instant; the energy in the window is
            // the arrival.
            let lo = k.saturating_sub(guard);
            let hi = (k + guard).min(n - 1);
            let (mut sum_l, mut sum_r) = (0.0f32, 0.0f32);
            for i in lo..=hi {
                sum_l += left[i] * left[i];
                sum_r += right[i] * right[i];
            }
            let balance = if sum_l + sum_r > 0.0 {
                (sum_r - sum_l) / (sum_r + sum_l)
            } else {
                0.0
            };
            let db = 10.0 * (sum_l + sum_r).max(1e-30).log10();
            let rel = db - *first_db.get_or_insert(db);
            println!(
                "    {:8.1} ms   balance {:+.2}   {:+6.2} dB",
                k as f32 * 1e3 / SR,
                balance,
                rel
            );
            last = k;
        }
    }
}
