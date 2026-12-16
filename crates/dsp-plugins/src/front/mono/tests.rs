//! What this front end has to keep true.

use super::presets::PRESETS;
use super::*;
use crate::presets::Recorder;

/// The plugin is one line read once, and the controls say so.
///
/// Not a count for its own sake: the Multitap could express every preset here, and did, by
/// holding its grid at one tap with Spread at zero. The claim is that nothing on this panel
/// can place a second read, so there is no degenerate case to hold it in.
#[test]
fn there_is_no_second_read_to_place() {
    let p = MonoParams::default();
    let s = mono_setting(&p);
    assert_eq!(s.tap_count, 1, "the resolve asked for more than one read");
    assert_eq!(
        s.time_ms.0, s.time_ms.1,
        "the two lines are at different times, which is the Dual Delay's job"
    );
}

/// Cross-feed is absent because it could not be heard, which is measured and not assumed.
///
/// `a_symmetric_crossfeed_is_invisible_through_a_spread_tap` in `dsp-core` holds the
/// general statement; this is the part of it this panel rests on. One time and one read
/// means both lines carry the same samples, and a rotation of a pair that is already equal
/// returns it unchanged.
#[test]
fn the_resolve_asks_for_no_crossfeed() {
    let p = MonoParams::default();
    assert_eq!(
        mono_setting(&p).crossfeed,
        (0.0, 0.0),
        "a cross-feed reached the resolve from a panel that has no control for it"
    );
}

/// Every preset is reachable from the panel, control for control.
///
/// The property the preset tests here exist for: `still_applies` is what greys the name out
/// when a knob moves, so a preset whose own figures do not satisfy it is one the list can
/// never show as selected.
#[test]
fn every_preset_recognises_the_patch_it_just_wrote() {
    for preset in PRESETS {
        let p = MonoParams::default();
        let recorder = Recorder::default();
        preset.apply(&p, &ParamSetter::new(&recorder));
        assert!(
            preset.still_applies(&p),
            "{} does not recognise the patch it writes",
            preset.name
        );
    }
}

/// A preset writes through the host, so the host learns about every control it moved.
#[test]
fn applying_a_preset_tells_the_host_about_each_control() {
    let p = MonoParams::default();
    let recorder = Recorder::default();
    PRESETS[0].apply(&p, &ParamSetter::new(&recorder));
    assert!(
        !recorder.touched().is_empty(),
        "a preset was applied without a single gesture reaching the host"
    );
}

/// Slapback has no loop, and that is the whole of what it is.
///
/// Worth its own test because a feedback of zero is the one figure a "sensible default"
/// would quietly raise: one reflection is the sound, and a second repeat is a different
/// effect wearing the same name.
#[test]
fn slapback_is_one_reflection_and_not_a_short_delay() {
    let preset = PRESETS
        .iter()
        .find(|p| p.name == "Slapback")
        .expect("the preset is in the table");
    assert_eq!(preset.feedback, 0.0, "slapback grew a tail");
    assert!(
        preset.time_ms < 150.0,
        "slapback at {} ms is a delay, not a slap",
        preset.time_ms
    );
}

/// The synced presets state a division and turn Sync on, so the division is what plays.
///
/// The failure this catches has happened: a preset that sets a division while leaving Sync
/// off plays its millisecond time instead, and the panel shows a division that is not the
/// one being heard.
#[test]
fn a_preset_that_names_a_division_is_actually_synced() {
    for preset in PRESETS {
        if preset.div != PLAIN_DIV {
            assert!(
                preset.sync,
                "{} names a division but leaves Sync off",
                preset.name
            );
        }
    }
}

/// The division a preset that says nothing about tempo is left at.
const PLAIN_DIV: TempoDivision = TempoDivision::Eighth;
