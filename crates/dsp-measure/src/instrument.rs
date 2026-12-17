//! The parts that know which instrument is being measured.
//!
//! Everything in [`analysis`](crate::analysis) would serve a different reverb unchanged,
//! and everything here would not: it names presets, resolves `Settings` and builds the
//! engine the figures are taken through. A bin that measures a component reaches past this
//! module; a bin that measures the assembled instrument starts here.

use crate::analysis::stereo::width_db;
use crate::ir::capture_noise;
use dsp_core::instrument::presets;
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

/// How wide the instrument opens on `settings`, over `seconds` of noise.
pub fn width_of(settings: &Settings, seconds: f32) -> f32 {
    let (mut engine, routing) = engine_for(settings);
    let ir = capture_noise(&mut engine, &routing, SAMPLE_RATE, seconds, BLOCK);
    width_db(&ir, ir.len() / 5)
}

#[cfg(test)]
mod tests {
    use super::*;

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
}
