//! Is a true single-line slapback reachable, and which controls break it?
//!
//! `MonoToMono` sums the input and collapses the output at the very end, deliberately, so
//! the wet path can develop a field before it is folded down. The consequence reported
//! is that two delay sides running at different times are still two delays when they are
//! summed: mono out is not one line, it is two lines added up.
//!
//! So "mono" is a claim about the output, and "one line" is a claim about the structure,
//! and this measures both separately:
//!
//! * **arrivals**. How many echoes land, from the summed signal. One line means one.
//! * **sides**. How far apart the two channels are before the collapse, as the energy in
//!   their difference against the energy in their sum, in dB. Below about -60 dB they are
//!   the same signal; a figure near 0 dB means the two channels share almost nothing.
//!
//! The second is measured with the collapse turned off, because collapsing hides exactly
//! what is being asked about.

use dsp_core::controls::delay::DelaySetting;
use dsp_core::{Channels, Settings};
use dsp_measure::engine_for;
use dsp_measure::reference;
use dsp_measure::SAMPLE_RATE as SR;

fn capture(settings: &Settings) -> (Vec<f32>, Vec<f32>) {
    let mut wet = *settings;
    wet.levels.mix = 1.0;
    let (mut engine, routing) = engine_for(&wet);

    // Silence first: the delay glides to its time over 50 ms from wherever the engine was
    // built, and an impulse during the glide is read by a moving tap.
    let warm = (SR * 0.3) as usize;
    let n = warm + (SR * 1.2) as usize;
    let mut input = vec![0.0f32; n];
    input[warm] = 0.5;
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
    left.drain(..warm);
    right.drain(..warm);
    (left, right)
}

/// Arrival times in milliseconds, from the summed signal.
fn arrivals(left: &[f32], right: &[f32]) -> Vec<f32> {
    let end = (0.9 * SR) as usize;
    let mid: Vec<f32> = (0..end).map(|k| left[k].abs() + right[k].abs()).collect();
    let peak = mid.iter().fold(0.0f32, |m, s| m.max(*s));
    let guard = (2e-3 * SR) as usize;
    let mut out = Vec::new();
    let mut last = 0usize;
    for k in 1..end - 1 {
        if mid[k] < 0.1 * peak || mid[k] < mid[k - 1] || mid[k] <= mid[k + 1] {
            continue;
        }
        if !out.is_empty() && k - last <= guard {
            continue;
        }
        out.push(k as f32 * 1e3 / SR);
        last = k;
    }
    out
}

/// How far apart the two channels are, in dB: difference energy against sum energy.
fn sides(settings: &Settings) -> f32 {
    // Measured before the collapse, because the collapse is what hides it.
    let mut open = *settings;
    open.channels = match settings.channels {
        Channels::MonoToMono => Channels::MonoToStereo,
        other => other,
    };
    let (left, right) = capture(&open);
    let diff: f32 = left
        .iter()
        .zip(&right)
        .map(|(l, r)| (l - r) * (l - r))
        .sum();
    let sum: f32 = left
        .iter()
        .zip(&right)
        .map(|(l, r)| (l + r) * (l + r))
        .sum();
    if sum <= 0.0 {
        return f32::NAN;
    }
    10.0 * (diff / sum).max(1e-12).log10()
}

/// The same settings with one change made to the delay the slapback plays, delay A.
fn delay_a(mut settings: Settings, change: impl FnOnce(&mut DelaySetting)) -> Settings {
    change(&mut settings.early[0]);
    settings
}

fn row(name: &str, settings: &Settings) {
    let (left, right) = capture(settings);
    let times = arrivals(&left, &right);
    let shown: Vec<String> = times.iter().take(4).map(|t| format!("{t:.1}")).collect();
    println!(
        "  {:<42} {:>3}  {:>7.1}  {}",
        name,
        times.len(),
        sides(settings),
        shown.join(", ")
    );
}

fn main() {
    println!("Is a single-line slapback reachable, and what breaks it?\n");
    println!(
        "  {:<42} {:>3}  {:>7}  arrivals (ms)",
        "setting", "n", "sides"
    );
    println!("  {:-<42} {:-<3}  {:-<7}  {:-<20}", "", "", "", "");

    let slapback = reference::slapback();

    row("Slapback, as shipped", &slapback);
    row(
        "Slapback, mono -> mono",
        &Settings {
            channels: Channels::MonoToMono,
            ..slapback
        },
    );

    // Each control that can put the two sides out of step, one at a time, with the mode
    // still saying mono. These are the ones a panel would have to grey out.
    let mono = Settings {
        channels: Channels::MonoToMono,
        ..slapback
    };
    row(
        "the same, Time R unlinked (115 -> 140 ms)",
        &delay_a(mono, |a| {
            a.time_ms = (115.0, 140.0);
        }),
    );
    row(
        "the same, Offset R at 20 % of the time",
        &delay_a(mono, |a| {
            a.offset = (0.0, 0.2);
        }),
    );
    row(
        "the same, feedback unlinked (0.0 / 0.4)",
        &delay_a(mono, |a| {
            a.feedback = (0.0, 0.4);
        }),
    );
    row(
        "the same, cross-feed at 0.5",
        &delay_a(mono, |a| {
            a.crossfeed = (0.5, 0.5);
        }),
    );
    row(
        "the same, sweep 1 ms with the sides a quarter apart",
        &delay_a(mono, |a| {
            a.mod_depth_ms = 1.0;
            a.mod_rate_hz = 0.5;
        }),
    );
    row(
        "the same, sweep 1 ms with the sides together",
        &delay_a(mono, |a| {
            a.mod_depth_ms = 1.0;
            a.mod_rate_hz = 0.5;
            a.mod_stereo_phase_turns = 0.0;
        }),
    );
    // Where the shipped preset's own channel difference comes from. It is small, but a
    // single line would have none at all, so it is worth knowing which block made it.
    row(
        "the same, character off",
        &delay_a(mono, |a| {
            a.character = 0.0;
        }),
    );
    row(
        "the same, character off and no damping",
        &delay_a(mono, |a| {
            a.character = 0.0;
            a.damping_hz = 20_000.0;
        }),
    );
    row(
        "the same, the network up as well",
        &Settings {
            levels: dsp_core::Levels {
                late_level: 0.5,
                ..mono.levels
            },
            ..mono
        },
    );

    println!(
        "\n  n is how many arrivals land in the first 900 ms of the summed signal. Sides is the\n  \
         energy in the difference between the channels against the energy in their sum, in dB,\n  \
         measured with the collapse turned off: below -60 dB the two sides are the same\n  \
         signal, and one line is what that means."
    );
}
