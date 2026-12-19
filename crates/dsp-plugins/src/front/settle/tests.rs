//! What the Settle must do, asked from outside it.

use dsp_core::{Analysis, DEPTH_MAX_DB, SPEED_RANGE};
use nice_plug::prelude::*;

use super::params::*;
use super::*;
use crate::presets::Recorder;

/// The front end carries four controls and a level, and nothing of the engine's.
///
/// The whole claim of the plugin is that a suppressor needs this many dials, so a
/// parameter added later has to answer for itself here before it reaches a panel.
#[test]
fn the_settle_front_end_owns_only_the_four_dials_and_a_level() {
    let params = SettleParams::default();
    let mut got: Vec<String> = params
        .param_map()
        .into_iter()
        .map(|(id, _, _)| id)
        .collect();
    got.sort_unstable();
    let mut expected = vec!["reslow", "reshigh", "resamt", "resspd", "outgain"];
    expected.sort_unstable();
    assert_eq!(got, expected, "the settle front end's parameters");
}

/// Neither bound can be set where there is no bell to act on.
///
/// The suppressor builds its grid across the detector's analysis span, so a dial reaching
/// past that end would stop doing anything before it stopped turning, and one stopping
/// short would leave part of the span unreachable from the panel.
#[test]
fn the_band_dials_cover_exactly_the_span_that_is_analysed() {
    let p = SettleParams::default();
    let span = Analysis::default().span_hz;
    for dial in [&p.low, &p.high] {
        assert_eq!(dial.preview_plain(0.0), span.0);
        assert_eq!(dial.preview_plain(1.0), span.1);
    }
}

/// The band opens across the whole span, and Amount opens inside the useful half.
///
/// A suppressor that had to be told where to look before it did anything would be an
/// equaliser, and one that did nothing until Amount was raised would read as broken. The
/// top of Amount is deliberately past useful, so the default must not be near it.
#[test]
fn it_opens_broadband_and_part_way_up() {
    let p = SettleParams::default();
    let span = Analysis::default().span_hz;
    assert_eq!((p.low.value(), p.high.value()), span);
    let amount = p.amount.value();
    assert!(
        (0.1..=0.5).contains(&amount),
        "it opens at an amount of {amount}"
    );
    assert_eq!(p.speed.value(), 0.0, "Speed opens off centre");
}

/// Speed is a factor either way and says so, and its ends are the component's own.
#[test]
fn the_speed_trim_reads_as_the_factor_it_multiplies_by() {
    let p = SettleParams::default();
    assert_eq!(p.speed.preview_plain(0.5), 0.0);
    // Slower at the bottom of the dial and quicker at the top, by the component's range.
    let slowest = SPEED_RANGE.powf(-p.speed.preview_plain(0.0));
    let fastest = SPEED_RANGE.powf(-p.speed.preview_plain(1.0));
    assert!(
        (slowest - SPEED_RANGE).abs() < 1e-5,
        "slowest is {slowest}x"
    );
    assert!(
        (fastest - 1.0 / SPEED_RANGE).abs() < 1e-5,
        "fastest is {fastest}x"
    );
}

/// Every preset sits inside the ranges the panel offers.
///
/// A figure outside a dial's range is silently clamped, so the preset would recall as
/// something nobody chose and `still_applies` would never come back true for it.
#[test]
fn every_preset_sits_inside_the_controls_own_ranges() {
    let p = SettleParams::default();
    for preset in PRESETS {
        let inside = |param: &FloatParam, v: f32| {
            v >= param.preview_plain(0.0) - 1e-3 && v <= param.preview_plain(1.0) + 1e-3
        };
        assert!(
            inside(&p.low, preset.low) && inside(&p.high, preset.high),
            "{}: a band of {} to {} Hz",
            preset.name,
            preset.low,
            preset.high
        );
        assert!(
            inside(&p.amount, preset.amount) && inside(&p.speed, preset.speed),
            "{}: amount {} speed {}",
            preset.name,
            preset.amount,
            preset.speed
        );
        assert!(
            preset.low < preset.high,
            "{}: the bounds are crossed, so it acts nowhere",
            preset.name
        );
    }
}

/// A preset written out reads back as itself, so the picker stops claiming one that has
/// been edited away.
#[test]
fn a_preset_written_out_reads_back_as_itself() {
    for (i, preset) in PRESETS.iter().enumerate() {
        let p = SettleParams::default();
        let recorder = Recorder::default();
        preset.apply(&p, &ParamSetter::new(&recorder));
        for (j, other) in PRESETS.iter().enumerate() {
            assert_eq!(
                other.still_applies(&p),
                i == j,
                "{} was read back as {}",
                preset.name,
                other.name
            );
        }
    }
}

/// Every control is written by a preset or declared exempt.
///
/// Out Gain is the standing exception across the suite: it is where the player set their
/// level and no preset here is about loudness.
#[test]
fn every_control_is_either_a_presets_business_or_declared_exempt() {
    const EXEMPT: [&str; 1] = ["Out Gain"];

    let p = SettleParams::default();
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

/// Every preset has a name and a note of its own.
#[test]
fn every_preset_has_a_name_and_a_note_of_its_own() {
    for preset in PRESETS {
        assert!(!preset.name.is_empty() && !preset.note.is_empty());
    }
    for (i, a) in PRESETS.iter().enumerate() {
        for b in &PRESETS[i + 1..] {
            assert_ne!(a.name, b.name, "two presets named {}", a.name);
            assert_ne!(a.note, b.note, "two presets with one note");
        }
    }
}

/// The presets reach both ends of the dial, including the end nobody should use.
///
/// A list that stopped at the useful settings would hide the thing the measurements say
/// about this control: that it is deliberately longer than it is useful, and that the far
/// end is there to be heard once.
#[test]
fn the_presets_reach_both_ends_of_the_amount_dial() {
    let deepest = PRESETS.iter().map(|x| x.amount).fold(0.0f32, f32::max);
    let shallowest = PRESETS.iter().map(|x| x.amount).fold(1.0f32, f32::min);
    assert_eq!(deepest, 1.0, "no preset reaches the top of Amount");
    assert!(shallowest <= 0.4, "the gentlest preset is {shallowest}");
    // And the deepest one really is the full depth the component offers.
    let p = SettleParams::default();
    assert_eq!(p.amount.preview_plain(1.0) * DEPTH_MAX_DB, DEPTH_MAX_DB);
}
