//! What carries the Micropitch preset, and what a front end of its own would need (R90)
//!
//! ADR-0053 gives Micropitch a front end and leaves the preset of that name unplaced,
//! because it spans three of the proposed products: `delay_ms` at 12 and 18 ms is the
//! stereo delay, `micropitch_mix` at 1.0 is the component, and a `mix` of 0.45 blends the
//! pair against the dry. Two questions follow, and neither is a matter of taste.
//!
//! **Can the component stand alone inside `Engine`?** No, and this is structural rather
//! than measured. `Engine::process` hands the detuner the summed wet bus —
//! `trem + delay + late` — and the dry is the one path the inserts never touch. So inside
//! the chain the component can be fed by the tremolo, the delay or the network, and by
//! nothing else: there is no In→detune route. The last row below is that claim as a figure
//! rather than an assertion.
//!
//! That is a fact about `Engine` and not about `dsp-core`. [`dsp_core::Micropitch`]
//! is a component like any other and takes a sample pair directly, which is how `--bin
//! cents` drives it. ADR-0053 settles the consequence: a Micropitch front end is its own
//! short chain over core primitives rather than a view of `Engine`, so it needs no carrier
//! and the question below stops being an obstruction and becomes a fact about which preset
//! belongs where.
//!
//! **Is the 12/18 ms offset what makes it sound like Micropitch?** That is measurable, and
//! the answer is no: a carrier of 1 ms, symmetric and contributing no offset of its own,
//! reproduces the preset's width to a tenth of a dB.
//!
//! **Width, as the `mono` bin defines it**: the energy in `L - R` against the energy in
//! `L + R`, in dB. Near -60 dB the two channels are the same signal; near 0 dB they share
//! almost nothing. One mono noise burst goes to both channels, so any width in the output
//! was made by the effect rather than passed through.
//!
//! **Noise, and not an impulse, and this is why the bin exists rather than a line in
//! another one.** Nine cents is a frequency ratio of 1.0052, and an impulse scaled by a
//! ratio is still an impulse: a detuner does nothing to one that a correlation measure can
//! see. Detune is a disagreement that accumulates with time, so measuring it needs a signal
//! that lasts. Every other width figure in this crate is taken from an impulse response,
//! which is right for a delay and silent about a detune.
//!
//! A spectral-swing column was tried here and removed. It read within half a dB across
//! every row including the floor, because the control still had a 1 ms carrier making a
//! comb of its own: it was measuring notch *depth* where the difference between a 12 ms
//! delay and a 1 ms one is notch *spacing*. A statistic that cannot separate the floor from
//! the effect is not evidence, and quoting it would have been worse than quoting nothing.

use dsp_core::Settings;
use reverb_measure::{preset, width_of, without_a_carrier};

const SR: f32 = 48_000.0;
/// Two seconds. The detune has to be given time to disagree — see the module note — and at
/// nine cents the sides walk a full cycle apart in well under this.
const SECONDS: f32 = 2.0;

fn width(settings: &Settings) -> f32 {
    width_of(settings, SR, SECONDS)
}

fn main() {
    println!("What carries the Micropitch preset? (R90, ADR-0053)\n");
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
