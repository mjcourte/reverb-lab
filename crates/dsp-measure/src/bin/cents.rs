//! Cents accuracy (M1-adjacent, the M3 item): does the detune deliver the number asked?
//!
//! A pitch is a period, and a settled tone has clean zero crossings, so this needs no
//! FFT: count upward crossings over a long window, take the span end to end rather than
//! averaging differences, and convert the ratio to cents. That is accurate to a few
//! thousandths of a cent over six seconds, which is far finer than the quantity being
//! measured.
//!
//! The reason it matters: at nine cents the detune *is* the effect. A pitch shifter that
//! is out by a cent is out by eleven per cent of what it was asked for.

use dsp_core::Micropitch;
use dsp_measure::SAMPLE_RATE as SR;

fn cents_of(out: &[f32], carrier: f32) -> f32 {
    let mut crossings = Vec::new();
    for k in 1..out.len() {
        if out[k - 1] <= 0.0 && out[k] > 0.0 {
            let frac = -out[k - 1] / (out[k] - out[k - 1]);
            crossings.push(k as f32 - 1.0 + frac);
        }
    }
    if crossings.len() < 8 {
        return f32::NAN;
    }
    let span = crossings[crossings.len() - 1] - crossings[0];
    let period = span / (crossings.len() - 1) as f32;
    1200.0 * ((SR / period) / carrier).log2()
}

fn run(cents: f32, carrier: f32, secs: f32) -> (f32, f32) {
    let mut m = Micropitch::new(SR);
    m.set_detune_cents(cents);
    m.set_mix(1.0);
    let block = 512usize;
    let total = (SR * secs) as usize;
    let mut phase = 0.0f32;
    let step = std::f32::consts::TAU * carrier / SR;
    let (mut l, mut r) = (vec![0.0f32; block], vec![0.0f32; block]);
    let (mut ol, mut or_) = (vec![0.0f32; block], vec![0.0f32; block]);
    let (mut left, mut right) = (Vec::new(), Vec::new());
    while left.len() < total {
        for k in 0..block {
            l[k] = phase.sin();
            r[k] = l[k];
            phase += step;
            if phase > std::f32::consts::TAU {
                phase -= std::f32::consts::TAU;
            }
        }
        m.process(&l, &r, &mut ol, &mut or_);
        left.extend_from_slice(&ol);
        right.extend_from_slice(&or_);
    }
    let from = SR as usize;
    (
        cents_of(&left[from..], carrier),
        cents_of(&right[from..], carrier),
    )
}

fn main() {
    println!("\n  Requested against measured, both sides, at 1 kHz over six seconds.");
    println!("    asked      left        right       worst error");
    for cents in [1.0f32, 3.0, 6.0, 9.0, 14.0, 20.0, 30.0, 50.0] {
        let (down, up) = run(cents, 1_000.0, 6.0);
        let err = (down + cents).abs().max((up - cents).abs());
        println!("    {cents:5.0}   {down:+8.3}   {up:+8.3}      {err:.3}");
    }

    println!("\n\n  The same nine cents across the band, since a cent is a ratio and the");
    println!("  method should not care where it is measured.");
    println!("    carrier     left       right");
    for hz in [110.0f32, 440.0, 1_000.0, 4_000.0, 10_000.0] {
        let (down, up) = run(9.0, hz, 6.0);
        println!("    {hz:7.0} Hz  {down:+8.3}  {up:+8.3}");
    }

    // Is the 110 Hz outlier about low frequency, or about where the two taps land?
    // They sit half a window apart — 1200 samples — and every carrier above happens to
    // put a near-integer number of periods in that gap (25 at 1 kHz, 100 at 4 kHz, 250
    // at 10 kHz, 11 at 440). 110 Hz puts 2.75 there. If the gap is what matters, a
    // *high* carrier with a half-integer gap must fail the same way; if it is really
    // about low frequency, it will not.
    println!("\n\n  Tap phase, not frequency: periods in the half-window gap.");
    println!("    carrier    gap(periods)    left       right      error");
    let half_window = 0.025 * SR;
    for n in [25.0f32, 25.5, 26.0, 26.5, 2.75, 3.0] {
        let hz = n * SR / half_window;
        let (down, up) = run(9.0, hz, 6.0);
        let err = (down + 9.0).abs().max((up - 9.0).abs());
        println!("    {hz:7.0} Hz   {n:6.2}       {down:+8.3}  {up:+8.3}    {err:.3}");
    }

    println!("\n\n  Splice interval, which is why this is affordable and pitch shifting is not.");
    println!("    detune    splices every");
    let mut m = Micropitch::new(SR);
    for cents in [3.0f32, 9.0, 20.0, 50.0] {
        m.set_detune_cents(cents);
        println!("    {cents:5.0}     {:8.2} s", m.splice_interval_secs());
    }
    let octave_ratio = 2.0f32;
    let window = 0.050 * SR;
    println!(
        "    1200      {:8.3} s   (an octave, for contrast)",
        window / ((octave_ratio - 1.0) * SR)
    );
    println!();
}
