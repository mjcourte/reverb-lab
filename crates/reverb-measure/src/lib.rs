//! Offline measurement for reverb algorithms.
//!
//! The point of this crate is that "it sounds about right" is not a decay time. Capture
//! the impulse response, integrate it, and check the T60 you measure against the T60 you
//! asked for, per octave band. A reverb whose measured decay does not track its own
//! parameter has a bug, however nice it sounds.

pub mod analysis;
pub mod ir;

pub use analysis::{
    comb, decay, decay_from_edc, density_at, echo_density, log_spectrum, mean_density,
    mixing_time_secs, octave_band, schroeder_edc, width_db, Decay, EchoDensity, LogSpectrum,
    OCTAVE_CENTERS,
};
pub use ir::{capture_ir, capture_noise, write_wav, Ir};

use dsp_core::instrument::presets;
use dsp_core::{Engine, Settings};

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

/// How wide the instrument opens on `settings`, over `seconds` of noise.
///
/// The engine is built at the same four-second ceiling and half-rate modulation the bins
/// use, so two settings are compared over one instrument rather than two.
pub fn width_of(settings: &Settings, sample_rate: f32, seconds: f32) -> f32 {
    let mut engine = Engine::new(sample_rate, 256, 4.0, 0.5);
    let routing = settings.apply_to(&mut engine);
    let ir = capture_noise(&mut engine, &routing, sample_rate, seconds, 256);
    width_db(&ir, ir.len() / 5)
}

/// One-pole low-pass, standing in for the plugin's post filter.
///
/// A region carries an *effective* brightness and the loop can only hold the part of it
/// above [`DAMPING_WARM_HZ`](dsp_core::controls::tone::DAMPING_WARM_HZ), so measuring a dark
/// landmark means applying the rest here. Without it the dark landmarks measure as
/// though they were bright, which is how they came to be unreachable in the first place.
/// See ADR-0024.
pub fn post_lowpass(signal: &[f32], sr: f32, hz: f32) -> Vec<f32> {
    let a = (-2.0 * std::f32::consts::PI * hz / sr).exp();
    let mut y = 0.0f32;
    signal
        .iter()
        .map(|&x| {
            y = x * (1.0 - a) + y * a;
            y
        })
        .collect()
}

/// Share of tail energy above 1 kHz: how bright a tail is, between 0 and 1.
///
/// Not a spectral centroid, though it was called one while it lived in the `throb` bin.
/// It is one subtraction and two sums, which is enough to say whether two tails are
/// equally dark, and that is all it is ever asked.
///
/// The regions check needs it because brightness became an axis of the space (ADR-0024).
/// Echo density and mixing time are both blind to a post filter, so without this two
/// landmarks that differ only in brightness read as one region with two names.
///
/// **It is not monotonic in the filter cutoff, and must not be read as a cutoff.** A
/// tail's spectrum comes from the network as much as from the filters, so this sees
/// both: measured across the landmarks, Slapback at 8 kHz reads 0.619 against Plex at
/// 6 kHz reading 0.689, because a bare delay and a diffuse cloud do not fill the
/// spectrum alike. It compares two tails of similar structure, which is the only job
/// the regions check gives it — the pairs it has to separate on brightness are already
/// alike in density and timing, and any pair that is not gets separated by those.
pub fn hf_share(signal: &[f32], sr: f32) -> f32 {
    let total: f32 = signal.iter().map(|x| x * x).sum();
    if total <= 0.0 {
        return 0.0;
    }
    let high: f32 = signal
        .iter()
        .zip(post_lowpass(signal, sr, 1_000.0))
        .map(|(x, low)| (x - low) * (x - low))
        .sum();
    high / total
}

#[cfg(test)]
mod tests {
    use super::*;

    const SR: f32 = 48_000.0;
    /// Long enough for nine cents to walk the sides a full cycle apart, and short enough
    /// that two of these are not the slowest thing in the suite.
    const SECONDS: f32 = 0.8;

    /// The detuner cannot be heard with nothing in front of it, which is the whole reason a
    /// Micropitch front end cannot be the component on its own.
    ///
    /// It sits on the summed wet bus — `trem + delay + late` — and the dry bypasses every
    /// insert, so silencing the three sources silences it however high its own mix is set.
    #[test]
    fn the_detuner_cannot_be_heard_without_something_feeding_it() {
        let preset = preset("Micropitch");
        assert_eq!(
            preset.micropitch_mix, 1.0,
            "the preset should run it wide open"
        );

        let carried = width_of(&preset, SR, SECONDS);
        let alone = width_of(&without_a_carrier(&preset), SR, SECONDS);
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
            width_of(&shipped_settings, SR, SECONDS),
            width_of(&level, SR, SECONDS),
        );
        assert!(
            (shipped - flat).abs() < 1.5,
            "the offset carrier measured {shipped} dB and the level one {flat} dB: the \
             offset is doing more than flavouring"
        );
    }
}
