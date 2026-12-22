use nice_plug::params::InternalParamMut;

use nice_plug::prelude::*;

use super::chain::Chain;
use super::*;
use crate::units::{Medium, MEDIA};

const SR: f32 = 48_000.0;

/// Loud on purpose: every stage is normalised to pass a quiet signal unchanged, so how far
/// two modes measure apart is a fact about the level reaching them as much as the amount.
fn tone(len: usize) -> Vec<f32> {
    (0..len)
        .map(|k| 0.8 * (k as f32 * 220.0 * std::f32::consts::TAU / SR).sin())
        .collect()
}

fn run(medium: Medium, amount: f32, dry: &[f32]) -> Vec<f32> {
    let mut chain = Chain::new(SR);
    chain.prepare(SR);
    chain.set(medium, amount);
    dry.iter().map(|&x| chain.process(x, x).0).collect()
}

#[test]
fn the_character_front_end_owns_only_what_it_uses() {
    let params = CharacterParams::default();
    let mut got: Vec<String> = params
        .param_map()
        .into_iter()
        .map(|(id, _, _)| id)
        .collect();
    got.sort_unstable();
    let mut expected = vec!["chmode", "chamt", "chmix", "outgain"];
    expected.sort_unstable();
    assert_eq!(got, expected, "the character front end's parameters");
}

/// Off is off to the last bit, on every mode at zero and on Clean at any amount.
#[test]
fn the_clean_end_of_every_mode_is_a_wire() {
    let dry = tone(4_800);
    for medium in MEDIA {
        assert_eq!(
            run(medium, 0.0, &dry),
            dry,
            "{medium:?} at zero is not a wire"
        );
    }
    assert_eq!(
        run(Medium::Clean, 1.0, &dry),
        dry,
        "Clean at full is not a wire"
    );
}

/// With no delay line the bucket brigade loses its clock filter and its wobble, so this is
/// what says the five are still five machines here (`dsp-core/src/controls/character`).
#[test]
fn every_mode_measures_apart_from_the_others_without_a_line() {
    let dry = tone((SR * 0.25) as usize);
    let outputs: Vec<(Medium, Vec<f32>)> = MEDIA
        .iter()
        .filter(|&&m| m != Medium::Clean)
        .map(|&m| (m, run(m, 1.0, &dry)))
        .collect();
    for (i, (a, x)) in outputs.iter().enumerate() {
        assert!(
            x.iter().zip(&dry).any(|(p, q)| (p - q).abs() > 1e-2),
            "{a:?} at full does nothing"
        );
        for (b, y) in &outputs[i + 1..] {
            let worst = x
                .iter()
                .zip(y)
                .map(|(p, q)| (p - q).abs())
                .fold(0.0, f32::max);
            assert!(
                worst > 1e-2,
                "{a:?} and {b:?} are the same machine: worst {worst}"
            );
        }
    }
}

#[test]
fn every_preset_is_its_own_and_reads_back_as_itself() {
    for (i, preset) in PRESETS.iter().enumerate() {
        for other in &PRESETS[i + 1..] {
            assert_ne!(preset.name, other.name, "two presets named {}", preset.name);
            assert_ne!(preset.note, other.note, "{} shares its note", preset.name);
        }
        let p = CharacterParams::default();
        unsafe {
            p.medium._internal_set_plain_value(preset.medium);
            p.character._internal_set_plain_value(preset.character);
            p.mix._internal_set_plain_value(preset.mix);
        }
        assert!(
            preset.still_applies(&p),
            "{} does not read back",
            preset.name
        );
    }
}
