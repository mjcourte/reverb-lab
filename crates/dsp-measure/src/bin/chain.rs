//! The whole instrument, not its parts (ADR-0053).
//!
//! Until the chain lived in `dsp-core` this bin could not exist: this crate depends on
//! the core alone, the assembly was in the plugin, and so every figure about the
//! instrument had to be assembled by hand from measurements of its components. Two notes
//! once quoted mixing times that reproduce under no method available, which is what that
//! gap costs.
//!
//! What it measures is the routing positions the engine's header names, because those are
//! the claims most likely to rot: a chain that collapses cleanly is a property of five
//! controls interacting, and nothing below the engine can see it.

use dsp_core::{DensitySpine, Engine, Levels, PitchSetting, Routing, TremoloSetting};
use dsp_measure::instrument::{BLOCK, MAX_DELAY_SECS, MAX_PREDELAY_SECS};
use dsp_measure::SAMPLE_RATE as SR;

/// One capture of the assembled chain, from an impulse.
fn capture(levels: Levels, routing: &Routing, secs: f32) -> (Vec<f32>, Vec<f32>) {
    let mut engine = Engine::new(SR, BLOCK, MAX_DELAY_SECS, MAX_PREDELAY_SECS);
    engine.delays_mut()[0].set_times_ms(250.0, 375.0);
    engine.delays_mut()[0].snap_times();
    engine.delays_mut()[0].set_feedback(0.45);
    engine.delays_mut()[0].set_crossfeed(0.3);
    engine.late_mut().set_t60(2.0);
    engine.late_mut().set_damping_hz(6000.0);
    DensitySpine::new(0.7).apply_to(engine.late_mut());
    engine.set_levels(levels);

    let n = (SR * secs) as usize;
    let mut input = vec![0.0f32; n];
    input[0] = 0.5;
    let silence = vec![0.0f32; n];
    let (mut left, mut right) = (vec![0.0f32; n], vec![0.0f32; n]);
    let mut at = 0;
    while at < n {
        let take = BLOCK.min(n - at);
        engine.process(
            routing,
            &input[at..at + take],
            &silence[at..at + take],
            &mut left[at..at + take],
            &mut right[at..at + take],
        );
        at += take;
    }
    (left, right)
}

fn report(label: &str, levels: Levels, routing: &Routing) {
    let (left, _right) = capture(levels, routing, 3.0);
    let edc = dsp_measure::schroeder_edc(&left);
    let decay = dsp_measure::decay(&edc, SR);
    let profile = dsp_measure::echo_density(&left, SR, 25.0, 5.0);
    let mean = |a: f32, b: f32| dsp_measure::mean_density(&profile, a, b).unwrap_or(0.0);
    let first = left
        .iter()
        .position(|x| x.abs() > 1e-4)
        .map(|k| k as f32 * 1e3 / SR)
        .unwrap_or(f32::NAN);
    println!(
        "  {label:38} first {first:6.1} ms   NED {:5.3} / {:5.3}   T60 {}",
        mean(0.030, 0.100),
        mean(0.300, 0.800),
        decay
            .map(|d| format!("{:4.2} s", d.t60))
            .unwrap_or_else(|| "   -".into())
    );
}

/// Every cell of the feed matrix at one, with the dry out so only the matrix is heard.
fn every_cell_up() -> Levels {
    Levels {
        input_to_delay: 1.0,
        input_to_reverb: 1.0,
        send: 1.0,
        early_a: 1.0,
        early_b: 1.0,
        delay_level: 1.0,
        late_level: 1.0,
        input_to_out: 1.0,
        input_to_pitch: 1.0,
        pitch_to_delay: 1.0,
        pitch_to_reverb: 1.0,
        pitch_to_trem: 1.0,
        pitch_level: 1.0,
        input_to_trem: 1.0,
        delay_to_trem: 1.0,
        late_to_trem: 1.0,
        trem_level: 1.0,
        mix: 1.0,
        output_gain: 1.0,
    }
}

/// The worst the matrix can do: how loud it gets, and whether it dies away.
///
/// Noise for four seconds and then silence, at a level the limiter never sees, because a
/// limiter would make a runaway read as a steady tone. The gain is RMS over the last
/// second of the noise. The three levels after it are the tail against that same second,
/// and a loop nobody bounded would show as one that does not fall.
fn worst_case(label: &str, levels: Levels, feedback: f32, inserts_as_wires: bool) {
    let mut engine = Engine::new(SR, BLOCK, MAX_DELAY_SECS, MAX_PREDELAY_SECS);
    for delay in engine.delays_mut() {
        delay.set_times_ms(250.0, 375.0);
        delay.snap_times();
        delay.set_feedback(feedback);
    }
    engine.late_mut().set_t60(2.0);
    DensitySpine::new(0.7).apply_to(engine.late_mut());
    if inserts_as_wires {
        PitchSetting {
            cents: [0.0; 2],
            ..PitchSetting::default()
        }
        .apply_to(engine.pitch_mut());
        TremoloSetting {
            depth: 0.0,
            ..TremoloSetting::default()
        }
        .apply_to(engine.tremolo_mut());
    } else {
        PitchSetting::default().apply_to(engine.pitch_mut());
        TremoloSetting::default().apply_to(engine.tremolo_mut());
    }
    engine.set_levels(levels);

    let secs = |s: f32| (SR * s) as usize;
    let n = secs(12.0);
    let stop = secs(4.0);
    let mut input = vec![0.0f32; n];
    let mut state = 0x2545_f491u32;
    for x in &mut input[..stop] {
        state ^= state << 13;
        state ^= state >> 17;
        state ^= state << 5;
        *x = 1e-3 * (state as f32 / u32::MAX as f32 * 2.0 - 1.0);
    }
    let routing = Routing::default();
    let (mut left, mut right) = (vec![0.0f32; n], vec![0.0f32; n]);
    for at in (0..n).step_by(BLOCK) {
        let to = (at + BLOCK).min(n);
        engine.process(
            &routing,
            &input[at..to],
            &input[at..to],
            &mut left[at..to],
            &mut right[at..to],
        );
    }
    let rms = |v: &[f32], from: f32| {
        let w = &v[secs(from)..secs(from + 1.0)];
        (w.iter().map(|x| x * x).sum::<f32>() / w.len() as f32).sqrt()
    };
    let db = |a: f32, b: f32| 20.0 * (a.max(1e-12) / b).log10();
    let sounding = rms(&left, 3.0);
    println!(
        "  {label:46} gain {:5.1} dB   tail {:6.1} {:6.1} {:6.1} dB",
        db(sounding, rms(&input, 3.0)),
        db(rms(&left, 4.0), sounding),
        db(rms(&left, 7.0), sounding),
        db(rms(&left, 11.0), sounding),
    );
}

fn main() {
    println!("The assembled chain, 250/375 ms delay at 0.45 feedback into a 2 s network.\n");
    let routing = Routing {
        predelay_ms: 20.0,
        ..Routing::default()
    };

    report(
        "parallel: both feeds, no send",
        Levels {
            send: 0.0,
            ..Levels::default()
        },
        &routing,
    );
    report(
        "series: the network hears repeats only",
        Levels {
            input_to_reverb: 0.0,
            send: 1.0,
            ..Levels::default()
        },
        &routing,
    );
    report(
        "delay alone: late level at zero",
        Levels {
            late_level: 0.0,
            send: 0.0,
            ..Levels::default()
        },
        &routing,
    );
    report(
        "reverb alone: in to delay at zero",
        Levels {
            input_to_delay: 0.0,
            send: 0.0,
            ..Levels::default()
        },
        &routing,
    );
    report(
        "rhythmic predelay: delay muted, send up",
        Levels {
            input_to_reverb: 0.0,
            send: 1.0,
            delay_level: 0.0,
            ..Levels::default()
        },
        &routing,
    );

    println!(
        "\n  The first column is why this bin exists: in series nothing reaches the network\n\
           until the first repeat does, and no measurement of a component can say that."
    );

    println!("\nThe feed matrix at its worst: noise for 4 s, then 0-1, 3-4 and 7-8 s after it.\n");
    let open = every_cell_up();
    let halves = Levels {
        send: 1.0,
        early_b: 1.0,
        ..Levels::default()
    };
    worst_case("delays and network, all feeds up", halves, 0.45, true);
    worst_case("every cell up, inserts as wires", open, 0.45, true);
    worst_case(
        "every cell up, inserts at their defaults",
        open,
        0.45,
        false,
    );
    worst_case(
        "delays and network, feedback at its cap",
        halves,
        10.0,
        true,
    );
    worst_case("every cell up, feedback at its cap", open, 10.0, true);
}
