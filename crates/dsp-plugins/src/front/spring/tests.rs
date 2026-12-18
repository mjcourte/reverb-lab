use nice_plug::params::InternalParamMut;

use nice_plug::prelude::*;

use super::params::*;
use super::*;
use crate::presets::Recorder;
use dsp_core::SPRING_SIZE_RANGE;

/// The front end carries the tank's parameters and none of the engine's.
#[test]
fn the_spring_front_end_owns_only_what_it_uses() {
    let params = SpringParams::default();
    let ids: Vec<String> = params
        .param_map()
        .into_iter()
        .map(|(id, _, _)| id)
        .collect();

    let mut expected = vec!["sprsize", "sprdrv", "spremph", "sprmix", "outgain"];
    expected.sort_unstable();
    let mut got: Vec<&str> = ids.iter().map(String::as_str).collect();
    got.sort_unstable();
    assert_eq!(got, expected, "the spring front end's parameters");
}

/// The size control reaches the whole of what the tank offers.
///
/// A range narrower than the component's would make sizes unreachable from the panel,
/// and a wider one would be silently clamped, so the knob would stop doing anything
/// before it stopped turning.
#[test]
fn the_size_knob_covers_exactly_the_tanks_own_range() {
    let p = SpringParams::default();
    assert_eq!(p.size.preview_plain(0.0), SPRING_SIZE_RANGE.0);
    assert_eq!(p.size.preview_plain(1.0), SPRING_SIZE_RANGE.1);
}

/// Nothing here is a decay control.
///
/// A spring rings for as long as a spring rings. The temptation to add a Decay knob is
/// why this is a test and not a comment: it would be a control over something the
/// structure already decides, and the tank would stop being a tank.
#[test]
fn the_panel_offers_no_control_over_the_decay() {
    let params = SpringParams::default();
    for (id, _, _) in params.param_map() {
        let id = id.to_ascii_lowercase();
        for forbidden in ["decay", "t60", "time", "feedback"] {
            assert!(
                !id.contains(forbidden),
                "{id} looks like a decay control, which a tank does not have"
            );
        }
    }
}

/// Every preset has a name and a note of its own.
#[test]
fn every_preset_has_a_name_and_a_note_of_its_own() {
    for (i, preset) in PRESETS.iter().enumerate() {
        assert!(!preset.name.is_empty(), "preset {i} has no name");
        assert!(!preset.note.is_empty(), "{} has no note", preset.name);
        for other in &PRESETS[i + 1..] {
            assert_ne!(preset.name, other.name, "two presets named {}", preset.name);
            assert_ne!(preset.note, other.note, "{} shares its note", preset.name);
        }
    }
}

/// A preset's note says what it is for, not what it measures.
#[test]
fn no_preset_note_quotes_a_measured_figure() {
    for preset in PRESETS {
        let note = preset.note.to_ascii_lowercase();
        for bad in [" hz", "khz", " db", " ms", " oct", "%", " cents"] {
            assert!(
                !note.contains(bad),
                "{} quotes {bad:?} in its note",
                preset.name
            );
        }
    }
}

/// A preset written out reads back as itself.
#[test]
fn a_preset_written_out_reads_back_as_itself() {
    for preset in PRESETS {
        let p = SpringParams::default();
        unsafe {
            p.size._internal_set_plain_value(preset.size);
            p.drive._internal_set_plain_value(preset.drive);
            p.emphasis._internal_set_plain_value(preset.emphasis);
            p.mix._internal_set_plain_value(preset.mix);
        }
        assert!(
            preset.still_applies(&p),
            "{} does not read back as itself",
            preset.name
        );
    }
}

/// Every preset sits inside the controls' own ranges.
#[test]
fn every_preset_sits_inside_the_controls_own_ranges() {
    let p = SpringParams::default();
    let within = |param: &FloatParam, v: f32, what: &str, name: &str| {
        let (lo, hi) = (param.preview_plain(0.0), param.preview_plain(1.0));
        assert!(
            v >= lo.min(hi) && v <= lo.max(hi),
            "{name} asks for {v} {what}, outside {lo}..{hi}"
        );
    };
    for preset in PRESETS {
        within(&p.size, preset.size, "of size", preset.name);
        within(&p.drive, preset.drive, "of drive", preset.name);
        within(&p.emphasis, preset.emphasis, "of emphasis", preset.name);
        within(&p.mix, preset.mix, "of mix", preset.name);
    }
}

/// Applying a preset leaves the output level alone.
#[test]
fn applying_a_preset_leaves_the_output_level_alone() {
    let p = SpringParams::default();
    let before = p.output_gain.value();
    unsafe {
        p.size._internal_set_plain_value(PRESETS[2].size);
    }
    assert_eq!(p.output_gain.value(), before);
}

/// The plugin opens on a tank that is audible but not the whole sound.
///
/// A spring in an amplifier is an effect added to a part. Opening fully wet would be a
/// different instrument, and opening dry would look broken.
#[test]
fn the_plugin_opens_on_a_tank_you_can_hear_and_play_through() {
    let p = SpringParams::default();
    let mix = p.mix.default_plain_value();
    assert!(
        (0.1..0.5).contains(&mix),
        "the default mix is {mix}, which is not a send-level tank"
    );
}

/// Every control is either a preset's business or declared not to be.
///
/// Walks `param_map` rather than a list written here, so a control added later is a
/// failing test until someone says which it is (ADR-0018). Out Gain is the only exemption:
/// it is where the player set their level and no preset here is about loudness.
///
/// This calls the real `apply` through [`Recorder`], which is what makes it a check on the
/// code and not on a copy of the code's list kept beside it. It also replaces what
/// `applying_a_preset_leaves_the_output_level_alone` can say, since that one reaches no
/// parameter at all.
#[test]
fn every_control_is_either_a_presets_business_or_declared_exempt() {
    const EXEMPT: [&str; 1] = ["Out Gain"];

    let p = SpringParams::default();
    let recorder = Recorder::default();
    PRESETS[0].apply(&p, &ParamSetter::new(&recorder));

    for (_, ptr, _) in p.param_map() {
        // Safe: the parameter set outlives this call.
        let name = unsafe { ptr.name() };
        assert!(
            recorder.wrote(name) || EXEMPT.contains(&name),
            "{name} is neither written by a preset nor declared exempt"
        );
    }
}

/// On a send the levels are the send's: a preset neither writes Mix nor loses its name for
/// leaving it where the send put it.
#[test]
fn in_send_a_preset_leaves_mix_and_gain_alone() {
    let p = SpringParams::default();
    let send = crate::params::SendTargets {
        mix: Some(&p.mix),
        gain: &p.output_gain,
        dry: None,
    };
    for preset in PRESETS.iter() {
        let written =
            crate::presets::sent_and_written(&p.output_mode, &send, |s| preset.apply(&p, s));
        assert!(
            written.is_empty(),
            "{} wrote {written:?} on a send",
            preset.name
        );
        assert!(
            preset.still_applies(&p),
            "{} lost its name on a send",
            preset.name
        );
    }
}
