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
//! That is a fact about `Engine` and not about `reverb-core`. [`reverb_core::Micropitch`]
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

use reverb_core::{presets, Settings};

const SR: f32 = 48_000.0;
/// Two seconds. The detune has to be given time to disagree — see the module note — and at
/// nine cents the sides walk a full cycle apart in well under this.
const SECONDS: f32 = 2.0;

/// xorshift64*, so the noise is the same burst on every run and between rows.
struct Rng(u64);

impl Rng {
    fn next_f32(&mut self) -> f32 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        let v = x.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 40;
        v as f32 / (1u32 << 24) as f32 * 2.0 - 1.0
    }
}

/// Width in dB over a given span: the energy in the difference against that in the sum.
fn width_over(settings: &Settings, seconds: f32) -> f32 {
    let mut engine = reverb_core::Engine::new(SR, 256, 4.0, 0.5);
    let routing = settings.apply_to(&mut engine);

    let n = (SR * seconds) as usize;
    let mut rng = Rng(0x9E37_79B9_7F4A_7C15);
    let fed: Vec<f32> = (0..n).map(|_| rng.next_f32() * 0.25).collect();

    let (mut left, mut right) = (vec![0.0f32; n], vec![0.0f32; n]);
    let mut at = 0;
    while at < n {
        let take = 256.min(n - at);
        engine.process(
            &routing,
            &fed[at..at + take],
            &fed[at..at + take],
            &mut left[at..at + take],
            &mut right[at..at + take],
        );
        at += take;
    }

    // The first fifth is the delay's glide and the detune's first window, neither of which
    // is the steady state being asked about.
    let skip = n / 5;
    let energy = |f: fn(f32, f32) -> f32| -> f32 {
        left[skip..]
            .iter()
            .zip(&right[skip..])
            .map(|(l, r)| f(*l, *r) * f(*l, *r))
            .sum()
    };
    10.0 * ((energy(|l, r| l - r) + 1e-20) / (energy(|l, r| l + r) + 1e-20)).log10()
}

fn width(settings: &Settings) -> f32 {
    width_over(settings, SECONDS)
}

fn micropitch_preset() -> Settings {
    presets::all()
        .into_iter()
        .find(|p| p.name == "Micropitch")
        .expect("the Micropitch preset")
        .settings
}

/// The preset with nothing feeding the wet bus, which is what a component-only front end
/// would be.
fn without_a_carrier(preset: &Settings) -> Settings {
    let mut s = *preset;
    s.levels.input_to_delay = 0.0;
    s.levels.input_to_trem = 0.0;
    s.levels.delay_level = 0.0;
    s.levels.late_level = 0.0;
    s
}

fn main() {
    println!("What carries the Micropitch preset? (R90, ADR-0053)\n");
    println!("  {:<48} {:>9}", "setting", "width dB");
    println!("  {:-<48} {:-<9}", "", "");

    let preset = micropitch_preset();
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

#[cfg(test)]
mod tests {
    use super::*;

    /// The detuner cannot be heard with nothing in front of it, which is the whole reason a
    /// Micropitch front end cannot be the component on its own.
    ///
    /// It sits on the summed wet bus — `trem + delay + late` — and the dry bypasses every
    /// insert, so silencing the three sources silences it however high its own mix is set.
    #[test]
    fn the_detuner_cannot_be_heard_without_something_feeding_it() {
        let preset = micropitch_preset();
        assert_eq!(
            preset.micropitch_mix, 1.0,
            "the preset should run it wide open"
        );

        let carried = width_over(&preset, 0.8);
        let alone = width_over(&without_a_carrier(&preset), 0.8);
        assert!(
            alone < -100.0,
            "with nothing feeding the wet bus the output should be the mono dry, but the \
             sides measured {alone} dB"
        );
        assert!(
            carried > alone + 50.0,
            "a carrier should be the difference between an effect and none, but carried \
             measured {carried} dB against {alone} dB alone"
        );
    }

    /// The 12 and 18 ms offset is a flavour, not the effect: a level carrier reaches the
    /// same width. This is what lets the preset be re-cut for a front end that does not own
    /// the stereo delay's controls.
    #[test]
    fn a_level_carrier_reaches_the_same_width_as_the_offset_one() {
        let preset = micropitch_preset();
        let mut level = preset;
        level.delay_ms = (1.0, 1.0);

        let (shipped, flat) = (width_over(&preset, 0.8), width_over(&level, 0.8));
        assert!(
            (shipped - flat).abs() < 1.5,
            "the offset carrier measured {shipped} dB and the level one {flat} dB: the \
             offset is doing more than flavouring"
        );
    }
}
