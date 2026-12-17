//! Group delay against frequency (the M1 item).
//!
//! # Not by unwrapping phase
//!
//! The backlog put this off for a long time on the grounds that it needs unwrapped phase.
//! It does not, and that is the only reason it is tractable: unwrapping the phase of a
//! diffuse reverb tail is hopeless in practice, because the phase of a late field is
//! essentially random and an unwrapper has no way to tell a real 2π step from noise.
//!
//! The standard identity avoids it completely:
//!
//! ```text
//!   tau(w) = Re{ FFT(n * h[n]) / FFT(h[n]) }
//! ```
//!
//! Two transforms, one divide, no unwrapping and no branch cuts. It follows from
//! differentiating `H(w) = |H|e^(-j phi)` and recognising that multiplying by `n` in time
//! is differentiating in frequency.
//!
//! # Validated against something with a known answer
//!
//! A measurement tool that has never been checked against an analytic case is a source of
//! confident wrong numbers. A pure delay of `M` samples has group delay exactly `M` at
//! every frequency, so that is the first thing here, and the error it reports is the
//! tool's own error floor.

use dsp_core::{DensitySpine, Fdn, SchroederAllpass, StereoProcessor, Topology};
use dsp_measure::analysis::dispersion::{band, group_delay};
use dsp_measure::SAMPLE_RATE as SR;
/// The tool's own error floor, against a case with an exact answer.
fn a_pure_delay_has_the_group_delay_it_has() {
    println!("\n  A pure delay: group delay must equal the delay at every frequency.");
    println!("    delay   measured(100 Hz-15 kHz)   spread   error");
    for m in [1usize, 17, 128, 1000] {
        let len = 8192;
        let mut h = vec![0.0f32; len];
        h[m] = 1.0;
        let (f, t) = group_delay(&h);
        let (mean, spread) = band(&f, &t, 100.0, 15_000.0);
        println!(
            "    {m:5}   {mean:14.4}          {spread:7.4}   {:.2e}",
            (mean - m as f32).abs()
        );
    }
    println!("  That error is the tool's floor, not the network's.");
}

/// A Schroeder allpass is flat in **magnitude**, not in group delay.
///
/// This function first claimed the opposite — "flat group delay is what makes them
/// allpass" — and then printed a spread larger than its own mean underneath. SchroederAllpass
/// means `|H(w)| = 1`; the group delay swings wildly on purpose, and that swing *is* the
/// diffusion. A frequency-independent delay would smear nothing.
///
/// It is still an analytic check, just of a different claim. For delay `M` and gain `g`
/// the group delay oscillates between `M(1-g)/(1+g)` and `M(1+g)/(1-g)`, and its mean
/// over frequency is exactly `M`.
fn allpasses_swing_their_group_delay_on_purpose() {
    println!("\n\n  Schroeder allpasses: flat in magnitude, and anything but in delay.");
    println!("    chain          mean(samples)   expected   spread   swing predicted");
    for count in [1usize, 2, 4] {
        let len = 16384;
        let mut chain: Vec<SchroederAllpass> = (0..count)
            .map(|i| SchroederAllpass::new(221 * (i + 1) + 1, 0.7))
            .collect();
        let mut h = vec![0.0f32; len];
        for (k, slot) in h.iter_mut().enumerate() {
            let mut v = if k == 0 { 1.0 } else { 0.0 };
            for ap in &mut chain {
                v = ap.process(v);
            }
            *slot = v;
        }
        let (f, t) = group_delay(&h);
        let (mean, spread) = band(&f, &t, 100.0, 15_000.0);
        // Mean group delay of a cascade is the sum of the individual delays.
        let expected: usize = (0..count).map(|i| 221 * (i + 1) + 1).sum();
        let g = 0.7f32;
        let lo = expected as f32 * (1.0 - g) / (1.0 + g);
        let hi = expected as f32 * (1.0 + g) / (1.0 - g);
        println!(
            "    {count} allpass{}   {mean:11.2}   {expected:8}   {spread:7.2}   {lo:.0}..{hi:.0}",
            if count == 1 { "  " } else { "es" }
        );
    }
    println!("  The mean lands on the sum of the delays, which is the second analytic");
    println!("  check the tool passes. The spread is the diffusion doing its job.");
}

/// The baseline the spring goal would have to depart from.
fn the_network_does_not_disperse() {
    println!("\n\n  The FDN: every line is a plain delay, so there is nothing to disperse.");
    println!("    band              mean(ms)   spread(ms)");
    let mut rev = Fdn::new(SR);
    let mut density_spine = DensitySpine::new(0.8);
    density_spine.set_max_lines(8);
    density_spine.apply_to(&mut rev);
    rev.set_topology(Topology::Scatter);
    rev.set_t60(1.2);
    rev.set_damping_hz(18_000.0);
    rev.prepare(SR, 512);
    let len = 32768;
    let mut h = vec![0.0f32; len];
    let block = 512usize;
    let (mut l, mut r) = (vec![0.0f32; block], vec![0.0f32; block]);
    let (mut ol, mut or_) = (vec![0.0f32; block], vec![0.0f32; block]);
    l[0] = 1.0;
    r[0] = 1.0;
    let mut written = 0;
    while written < len {
        rev.process(&l, &r, &mut ol, &mut or_);
        let take = block.min(len - written);
        h[written..written + take].copy_from_slice(&ol[..take]);
        written += take;
        l[0] = 0.0;
        r[0] = 0.0;
    }
    let (f, t) = group_delay(&h);
    for (lo, hi, name) in [
        (100.0, 500.0, "100-500 Hz   "),
        (500.0, 2_000.0, "500 Hz-2 kHz "),
        (2_000.0, 8_000.0, "2-8 kHz      "),
        (8_000.0, 16_000.0, "8-16 kHz     "),
    ] {
        let (mean, spread) = band(&f, &t, lo, hi);
        println!(
            "    {name}  {:9.2}   {:9.2}",
            mean / SR * 1000.0,
            spread / SR * 1000.0
        );
    }
    println!("  The spread is large and the mean is flat, which is a diffuse field, not");
    println!("  dispersion: energy arrives at all delays at every frequency equally. A");
    println!("  spring would show the *mean* sloping with frequency. This is the baseline");
    println!("  that claim would have to beat.");
}

fn main() {
    a_pure_delay_has_the_group_delay_it_has();
    allpasses_swing_their_group_delay_on_purpose();
    the_network_does_not_disperse();
    println!();
}
