//! What the gate's controls actually do, in milliseconds and decibels (the R18 item).
//!
//! The unit tests assert that each control works. This prints the numbers behind them,
//! because two of them do not mean what the knob says and that is worth having written
//! down rather than rediscovered:
//!
//! * A time control is a one-pole **time constant**, so the 10-90 % figure a hardware
//!   data sheet would quote is about 2.2 times larger.
//! * Hold is measured from the moment the detector falls past the close level, not from
//!   the moment the signal stops, so the observed figure includes the detector's own
//!   fall.

use dsp_core::dynamics::gate::{Gate, HYSTERESIS_DB};
use dsp_core::util::{db_to_lin, lin_to_db};
use dsp_measure::SAMPLE_RATE as SR;

fn gate(ratio: f32) -> Gate {
    let mut g = Gate::new(SR);
    g.set_ratio(ratio);
    g.set_threshold_db(-20.0);
    g.set_range_db(60.0);
    g.set_attack_ms(1.0);
    g.set_hold_ms(0.0);
    g.set_release_ms(100.0);
    g
}

/// Feed a constant peak level for `secs`, returning the gain at the end.
fn hold_level(g: &mut Gate, level: f32, secs: f32) -> f32 {
    let n = (secs * SR) as usize;
    for k in 0..n {
        let s = if k % 2 == 0 { level } else { -level };
        g.process_sample(s, s, s, s);
    }
    g.gain()
}

/// The 10-90 % time of the gain as it opens, in milliseconds.
fn open_time_ms(attack_ms: f32) -> f32 {
    let mut g = gate(20.0);
    g.set_attack_ms(attack_ms);
    hold_level(&mut g, 0.0, 0.5);
    let mut at_10 = None;
    for k in 0..(SR as usize) {
        let s = if k % 2 == 0 { 0.5 } else { -0.5 };
        g.process_sample(s, s, s, s);
        let v = g.gain();
        if at_10.is_none() && v >= 0.1 {
            at_10 = Some(k);
        }
        if v >= 0.9 {
            return (k - at_10.unwrap()) as f32 * 1e3 / SR;
        }
    }
    f32::NAN
}

/// How long the gate stays open after the signal stops, in milliseconds.
fn held_ms(hold_ms: f32) -> f32 {
    let mut g = gate(20.0);
    g.set_hold_ms(hold_ms);
    hold_level(&mut g, 0.5, 0.05);
    for k in 0..(SR as usize * 2) {
        g.process_sample(0.0, 0.0, 0.0, 0.0);
        if !g.is_open() {
            return k as f32 * 1e3 / SR;
        }
    }
    f32::NAN
}

/// Sweep the level up until the gate opens, then down until it closes, and report both.
fn hysteresis_window() -> (f32, f32) {
    let mut g = gate(20.0);
    g.set_hold_ms(0.0);
    hold_level(&mut g, 0.0, 0.5);

    let mut opened_at = f32::NAN;
    let mut db = -60.0f32;
    while db <= 0.0 {
        hold_level(&mut g, db_to_lin(db), 0.02);
        if g.is_open() {
            opened_at = db;
            break;
        }
        db += 0.1;
    }

    let mut closed_at = f32::NAN;
    while db >= -60.0 {
        hold_level(&mut g, db_to_lin(db), 0.02);
        if !g.is_open() {
            closed_at = db;
            break;
        }
        db -= 0.1;
    }
    (opened_at, closed_at)
}

fn main() {
    println!("gate: what the controls do at {} kHz\n", SR / 1000.0);

    println!("  attack knob    10-90 % open    ratio to the knob");
    println!("  -----------    ------------    -----------------");
    for atk in [0.1f32, 0.5, 1.0, 5.0, 20.0, 50.0] {
        let t = open_time_ms(atk);
        println!("  {atk:>8.2} ms    {t:>9.2} ms    {:>13.2}x", t / atk);
    }

    // The overshoot is the detector's own fall from the signal level to the close
    // level, so it is the same at every hold setting rather than proportional to it.
    println!("\n  hold knob      stays open      detector fall");
    println!("  ---------      ----------      -------------");
    for hold in [0.0f32, 5.0, 25.0, 100.0, 250.0] {
        let t = held_ms(hold);
        println!("  {hold:>7.1} ms    {t:>8.1} ms    {:>6.1} ms", t - hold);
    }

    let (opened, closed) = hysteresis_window();
    println!("\n  threshold is -20.0 dB, hysteresis is {HYSTERESIS_DB:.1} dB");
    println!("  opens rising at   {opened:>6.1} dB");
    println!("  closes falling at {closed:>6.1} dB");
    println!("  measured window   {:>6.1} dB", opened - closed);

    println!("\n  range knob     gain when closed");
    println!("  ----------     ----------------");
    for range in [6.0f32, 12.0, 24.0, 40.0, 60.0, 80.0] {
        let mut g = gate(20.0);
        g.set_range_db(range);
        hold_level(&mut g, 0.5, 0.05);
        let gain = hold_level(&mut g, 0.0, 2.0);
        println!("  {:>7.1} dB    {:>13.1} dB", -range, lin_to_db(gain));
    }

    println!("\n  ratio      gain at -30 dB in");
    println!("  -----      -----------------");
    for ratio in [1.0f32, 2.0, 4.0, 8.0, 20.0] {
        let mut g = gate(ratio);
        hold_level(&mut g, 0.5, 0.05);
        let gain = hold_level(&mut g, db_to_lin(-30.0), 2.0);
        println!("  {ratio:>5.1}      {:>14.1} dB", lin_to_db(gain));
    }
}
