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

use dsp_core::{DensitySpine, Engine, Levels, Routing};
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
}
