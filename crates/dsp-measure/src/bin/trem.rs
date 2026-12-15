//! The tremolo: what the gain law does, and where the two positions sit.
//!
//! The second table is the one worth having. A tremolo in front of a delay sends a pulsing
//! signal into it, and the repeat returns a delay time later still pulsing — so where that
//! lands against the tremolo's own cycle decides whether it deepens the pulse or fills its
//! troughs. A tremolo on the send cannot do either, because the dry under it is steady.
//! Which of the two pulses deeper is therefore a fact about the delay time, not about the
//! positions, and the ordering reverses inside one sweep.
//!
//! This bin exists because the first test written for the positions asserted the wrong
//! ordering and failed: the engine's default 50 ms delay against an 8 Hz tremolo is 0.4 of
//! a period, which sits next to the null.

use dsp_core::{DensitySpine, Engine, Levels, Routing, Tremolo};
use dsp_measure::SAMPLE_RATE as SR;
use std::f32::consts::TAU;

const BLOCK: usize = 128;

/// Peak-to-trough swing of a signal's envelope, as a fraction of its peak, over the
/// second half so the delay and the network have filled.
fn pulse_depth(v: &[f32]) -> f32 {
    let w = (SR * 0.002) as usize;
    let env: Vec<f32> = v
        .chunks(w)
        .map(|c| c.iter().fold(0.0f32, |m, x| m.max(x.abs())))
        .collect();
    let s = &env[env.len() / 2..];
    let hi = s.iter().fold(0.0f32, |m, &x| m.max(x));
    let lo = s.iter().fold(f32::MAX, |m, &x| m.min(x));
    if hi <= 0.0 {
        0.0
    } else {
        (hi - lo) / hi
    }
}

fn tone(len: usize) -> Vec<f32> {
    (0..len)
        .map(|k| 0.2 * (k as f32 * 400.0 * TAU / SR).sin())
        .collect()
}

/// The component alone, with no chain around it.
fn bare(depth: f32, rate: f32, phase_turns: f32) -> (f32, f32, f32) {
    let mut trem = Tremolo::new(SR);
    trem.set_depth(depth);
    trem.set_rate(rate);
    trem.set_stereo_phase(phase_turns);

    let len = (SR * 1.0) as usize;
    let (mut l, mut r) = (vec![1.0f32; len], vec![1.0f32; len]);
    for k in (0..len).step_by(BLOCK) {
        let n = BLOCK.min(len - k);
        let (a, b) = (&mut l[k..k + n], &mut r[k..k + n]);
        trem.process_in_place(a, b);
    }
    let lo = l.iter().fold(f32::MAX, |m, &x| m.min(x));
    let hi = l.iter().fold(f32::MIN, |m, &x| m.max(x));
    // Worst departure from a constant sum, which is what opposition means.
    let worst = l
        .iter()
        .zip(&r)
        .map(|(a, b)| (a + b - 1.0).abs())
        .fold(0.0f32, f32::max);
    (lo, hi, worst)
}

fn chain_depth(trem_level: f32, delay_ms: f32, rate: f32, late_level: f32) -> f32 {
    let mut e = Engine::new(SR, BLOCK, 1.0, 0.3);
    e.delay_mut().set_times_ms(delay_ms, delay_ms);
    e.delay_mut().snap_times();
    e.delay_mut().set_feedback(0.5);
    e.delay_mut().set_crossfeed(0.0);
    e.late_mut().set_t60(1.0);
    DensitySpine::new(0.5).apply_to(e.late_mut());
    e.set_levels(Levels {
        input_to_trem: 1.0,
        input_to_delay: 0.0,
        input_to_reverb: 0.0,
        trem_to_delay: 1.0,
        trem_to_reverb: 1.0,
        trem_level,
        delay_level: 1.0,
        mix: 0.5,
        late_level,
        ..Levels::default()
    });
    e.tremolo_mut().set_rate(rate);
    e.tremolo_mut().set_depth(1.0);
    let routing = Routing::default();

    let input = tone((SR * 1.0) as usize);
    let mut out = Vec::with_capacity(input.len());
    let (mut ol, mut or) = (vec![0.0f32; BLOCK], vec![0.0f32; BLOCK]);
    for chunk in input.chunks(BLOCK) {
        let n = chunk.len();
        e.process(&routing, chunk, chunk, &mut ol[..n], &mut or[..n]);
        out.extend_from_slice(&ol[..n]);
    }
    pulse_depth(&out)
}

fn main() {
    println!("The gain law, on a unit signal (one second, 128-sample blocks)\n");
    println!("  depth   rate     floor    peak");
    for &(d, r) in &[
        (0.0f32, 4.0f32),
        (0.25, 4.0),
        (0.5, 4.0),
        (0.75, 4.0),
        (1.0, 4.0),
        (1.0, 0.5),
        (1.0, 20.0),
    ] {
        let (lo, hi, _) = bare(d, r, 0.0);
        println!("  {d:5.2}   {r:5.2}   {lo:6.4}  {hi:6.4}");
    }

    println!("\nStereo phase: worst departure of (L + R) from a constant\n");
    println!("  turns   departure");
    for &p in &[0.0f32, 0.125, 0.25, 0.375, 0.5] {
        let (_, _, worst) = bare(1.0, 4.0, p);
        println!("  {p:5.3}   {worst:9.5}");
    }

    let rate = 8.0f32;
    let period_ms = 1_000.0 / rate;
    println!(
        "\nThe tremolo feeding the delay, at {rate} Hz (one period = {period_ms:.1} ms),\n\
         mix 0.5, depth 1.0. Envelope depth of the output: 0 is steady, 1 reaches silence.\n\
         `direct` is Trem Level — whether the tremolo's own output is in the mix beside\n\
         the repeats it caused.\n"
    );
    for &late in &[0.0f32, 1.0] {
        let what = if late == 0.0 {
            "delay only"
        } else {
            "delay and network"
        };
        println!("  {what}:");
        println!("    delay      periods   direct 0   direct 1");
        for mult in [0.25f32, 0.5, 0.75, 1.0, 1.25, 1.5, 2.0] {
            let d = period_ms * mult;
            let sent = chain_depth(0.0, d, rate, late);
            let both = chain_depth(1.0, d, rate, late);
            let null = if mult.fract() == 0.5 { "  <- null" } else { "" };
            println!("    {d:7.2} ms  {mult:5.2}      {sent:.3}      {both:.3}{null}");
        }
        println!();
    }
}
