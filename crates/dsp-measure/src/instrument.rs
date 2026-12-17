//! The parts that know which instrument is being measured.
//!
//! Everything in [`analysis`](crate::analysis) would serve a different reverb unchanged,
//! and everything here would not: it names presets, resolves `Settings` and builds the
//! engine the figures are taken through. A bin that measures a component reaches past this
//! module; a bin that measures the assembled instrument starts here.

use crate::analysis::stereo::width_db;
use crate::ir::{capture_noise, noise_burst};
use dsp_core::instrument::presets;
use dsp_core::primitives::loudness::Loudness;
use dsp_core::{Engine, Routing, Settings};

/// The sample rate every figure in this crate is taken at.
///
/// Measurements are compared against each other constantly and against the plugin almost
/// never, so what matters is that they share one rate rather than which rate it is. A bin
/// asking a question about sample rate is the one place to depart from this.
pub const SAMPLE_RATE: f32 = 48_000.0;

/// How long a delay line the engine is given room for, in seconds.
pub const MAX_DELAY_SECS: f32 = 4.0;

/// How much predelay the engine is given room for, in seconds.
pub const MAX_PREDELAY_SECS: f32 = 0.5;

/// Block size a capture is driven at unless the question is about block size.
///
/// A host picks its own and the engine must not care, so a measurement that let this vary
/// would be comparing two things at once. The bins asking about block-rate behaviour set
/// their own and say why in their headers: `zipper` at 64, `trem` at 128.
pub const BLOCK: usize = 256;

/// The named preset's settings. Panics if no preset carries that name.
///
/// A bin naming a preset is naming one the core ships, so a miss is a typo or a rename and
/// not a condition to handle.
pub fn preset(name: &str) -> Settings {
    presets::all()
        .into_iter()
        .find(|p| p.name == name)
        .unwrap_or_else(|| panic!("the {name} preset"))
        .settings
}

/// The settings with nothing feeding the wet bus, which is what a component-only front end
/// would be.
pub fn without_a_carrier(settings: &Settings) -> Settings {
    let mut s = *settings;
    s.levels.input_to_delay = 0.0;
    s.levels.input_to_trem = 0.0;
    s.levels.delay_level = 0.0;
    s.levels.late_level = 0.0;
    s
}

/// An engine resolved from `settings`, with the routing those settings imply.
///
/// The two ceilings are the figures every bin used when each built its own, and they are
/// here so that two bins compare one instrument rather than two. They are allocation
/// limits and not settings: nothing a preset asks for comes near four seconds of delay.
/// A bin whose question is about a ceiling builds its own engine instead.
pub fn engine_for(settings: &Settings) -> (Engine, Routing) {
    let mut engine = Engine::new(SAMPLE_RATE, BLOCK, MAX_DELAY_SECS, MAX_PREDELAY_SECS);
    let routing = settings.apply_to(&mut engine);
    (engine, routing)
}

/// The window a balance reading is taken over, in seconds.
///
/// The window the panel's own meters use, so a preset checked here is checked against the
/// figure a player reads (`dsp-plugins/src/meters.rs`). A difference of two windows
/// settles faster than either side, since a window still filling on the input is one still
/// filling on the output and most of that error divides out; what does not divide out is a
/// tail, which is why the drive below is as long as the decay asks for.
pub const BALANCE_WINDOW_SECS: f32 = 0.4;

/// How long a balance reading is driven for, in seconds.
///
/// Steady noise fills a tank over about the time the tank takes to empty, so a reading
/// taken before then is a reading of a patch that has not finished arriving. The floor is
/// for the delay-leaning presets, whose own tail is a feedback coefficient rather than a
/// decay time.
fn balance_secs(settings: &Settings) -> f32 {
    (settings.decay_secs * 2.0).max(4.0)
}

/// What a patch does to the level arriving, in A-weighted decibels.
///
/// The mixed output against the dry input, both read the same way: zero is a patch that
/// gives back what it was given, and a preset is written to sit near it (`README.md`).
///
/// **Both halves sound throughout.** The preset's own mix stands rather than being forced
/// wet, because the question is gain staging and a tail measured alone answers a different
/// one: a wash at mix 1.0 reads quiet against the same wash blended under a dry that is
/// still there.
pub fn balance_db(settings: &Settings) -> f32 {
    let secs = balance_secs(settings);
    let (mut engine, routing) = engine_for(settings);
    let out = capture_noise(&mut engine, &routing, SAMPLE_RATE, secs, BLOCK);
    let fed = noise_burst(SAMPLE_RATE, secs);

    let mut arriving = Loudness::new(BALANCE_WINDOW_SECS, SAMPLE_RATE);
    let mut leaving = Loudness::new(BALANCE_WINDOW_SECS, SAMPLE_RATE);
    for (k, &x) in fed.iter().enumerate() {
        arriving.observe(x, x);
        leaving.observe(out.left[k], out.right[k]);
    }
    leaving.level_db() - arriving.level_db()
}

/// How wide the instrument opens on `settings`, over `seconds` of noise.
pub fn width_of(settings: &Settings, seconds: f32) -> f32 {
    let (mut engine, routing) = engine_for(settings);
    let ir = capture_noise(&mut engine, &routing, SAMPLE_RATE, seconds, BLOCK);
    width_db(&ir, ir.len() / 5)
}

#[cfg(test)]
mod tests {
    use super::*;
    use dsp_core::dynamics::follower::BYPASS_AMOUNT_DB;

    /// Long enough for nine cents to walk the sides a full cycle apart, and short enough
    /// that two of these are not the slowest thing in the suite.
    const SECONDS: f32 = 0.8;

    /// The detuner cannot be heard with nothing in front of it, which is the whole reason a
    /// Micropitch front end cannot be the component on its own.
    ///
    /// It sits on the summed wet bus, `trem + delay + late`, and the dry bypasses every
    /// insert, so silencing the three sources silences it however high its own mix is set.
    #[test]
    fn the_detuner_cannot_be_heard_without_something_feeding_it() {
        let preset = preset("Micropitch");
        assert_eq!(
            preset.micropitch_mix, 1.0,
            "the preset should run it wide open"
        );

        let carried = width_of(&preset, SECONDS);
        let alone = width_of(&without_a_carrier(&preset), SECONDS);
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
        let shipped_settings = preset("Micropitch");
        let mut level = shipped_settings;
        level.delay_ms = (1.0, 1.0);

        let (shipped, flat) = (
            width_of(&shipped_settings, SECONDS),
            width_of(&level, SECONDS),
        );
        assert!(
            (shipped - flat).abs() < 1.5,
            "the offset carrier measured {shipped} dB and the level one {flat} dB: the \
             offset is doing more than flavouring"
        );
    }

    /// How far a preset's balance may sit from unity, in decibels.
    ///
    /// Wider than the figures land, because the make-up each preset carries is stated to a
    /// tenth of a decibel and a rounded figure cannot land exactly. Narrow enough that a
    /// change to the mix law or to a wet return shows up here rather than in a session.
    const BALANCE_TOLERANCE_DB: f32 = 0.3;

    /// Every preset gives back the level it was given.
    ///
    /// The rule the table is written to, and the one thing about a preset that a player
    /// hears before anything else: a list whose entries jump in loudness is a list nobody
    /// can audition. The make-up lives in each preset's own output gain and the figures
    /// come from `--bin presets`, so this is what says they are still the right figures
    /// (`dsp-core/src/instrument/README.md`).
    ///
    /// A ducker is read with the detector out of the way, because a wash held down by the
    /// source is the patch working rather than a patch mis-staged, and compensating for it
    /// would make the swell arrive louder than the source that opened the gap.
    #[test]
    fn every_preset_gives_back_about_the_level_it_was_given() {
        for shipped in presets::all() {
            let mut settings = shipped.settings;
            settings.duck.amount_db = BYPASS_AMOUNT_DB;
            settings.duck.swell = 0.0;

            let balance = balance_db(&settings);
            assert!(
                balance.abs() <= BALANCE_TOLERANCE_DB,
                "{} returns {balance:+.2} dB against the level arriving, outside the \
                 {BALANCE_TOLERANCE_DB} dB the list is held to",
                shipped.name
            );
        }
    }
}
