//! What carries the Micropitch preset, and what a front end of its own would need.
//!
//! ADR-0053 gives Micropitch a front end and leaves the preset of that name unplaced,
//! because it spans three of the proposed products: `delay_ms` at 12 and 18 ms is the
//! stereo delay, `micropitch_mix` at 1.0 is the component, and a `mix` of 0.45 blends the
//! pair against the dry. Two questions follow, and neither is a matter of taste.
//!
//! Can the component stand alone inside `Engine`? No, and structurally rather than
//! measurably: `Engine::process` hands the detuner the summed wet bus, `trem + delay +
//! late`, and the dry is the one path the inserts never touch, so there is no route from
//! the input to the detuner. The last row below is that claim as a figure.
//!
//! That is a fact about `Engine`, not about `dsp-core`: [`dsp_core::Micropitch`] takes a
//! sample pair directly, which is how `--bin cents` drives it, and ADR-0053 makes a
//! Micropitch front end its own short chain over core primitives rather than a view of
//! `Engine`. So the question is which preset belongs where, not an obstruction.
//!
//! Is the 12/18 ms offset what makes it sound like Micropitch? No: a carrier of 1 ms,
//! symmetric and contributing no offset of its own, reproduces the preset's width to a
//! tenth of a dB.
//!
//! Width is as the `mono` bin defines it, the energy in `L - R` against the energy in
//! `L + R` in dB. One mono noise burst goes to both channels, so any width in the output
//! was made by the effect.
//!
//! Noise and not an impulse, which is why this is its own bin. Nine cents is a frequency
//! ratio of 1.0052, and an impulse scaled by a ratio is still an impulse, so a correlation
//! measure sees nothing. Detune is a disagreement that accumulates with time. Every other
//! width figure in this crate comes from an impulse response, which is right for a delay
//! and silent about a detune.
//!
//! A spectral-swing column is not quoted because it cannot separate the floor from the
//! effect: it reads notch depth where the difference between a 12 ms carrier and a 1 ms one
//! is notch spacing, and so read within half a dB across every row.

use dsp_core::Settings;
use dsp_measure::{preset, width_of, without_a_carrier};

/// Two seconds, the detune needing time to disagree: at nine cents the sides walk a full
/// cycle apart in well under this.
const SECONDS: f32 = 2.0;

fn width(settings: &Settings) -> f32 {
    width_of(settings, SECONDS)
}

fn main() {
    println!("What carries the Micropitch preset? (ADR-0053)\n");
    println!("  {:<48} {:>9}", "setting", "width dB");
    println!("  {:-<48} {:-<9}", "", "");

    let preset = preset("Micropitch");
    let row = |name: &str, s: &Settings| println!("  {:<48} {:>9.1}", name, width(s));

    row("Micropitch preset, as it ships", &preset);

    let mut no_detune = preset;
    no_detune.micropitch_mix = 0.0;
    row("the same, detune off (the delays alone)", &no_detune);

    // A carrier that contributes no offset of its own, so what is left is the component.
    let mut level = preset;
    level.delay_ms = (1.0, 1.0);
    row("the same, carrier level at 1 ms (detune alone)", &level);

    let mut neither = level;
    neither.micropitch_mix = 0.0;
    row("the same, neither (the floor)", &neither);

    println!();
    // The structural claim as a figure: the detuner is on the summed wet bus, so with
    // nothing feeding that bus it has nothing to detune, whatever its own mix says.
    row(
        "the component alone, nothing feeding the wet bus",
        &without_a_carrier(&preset),
    );
}
