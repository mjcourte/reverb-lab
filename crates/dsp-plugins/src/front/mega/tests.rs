//! What this front end has to keep true.

use super::presets::PRESETS;
use super::*;
use crate::front::multitap::tap_engine_setting;
use crate::presets::Recorder;

/// The two engines are independent, which is the whole claim of the plugin.
///
/// ADR-0063 closed the other route: one engine holding two times smears, because a tap
/// reads per channel while its image is one point. Two engines each holding one time cannot
/// hit that, and this is the property that says so — set them to different times and each
/// resolves to its own, with both of *its* lines together.
#[test]
fn each_engine_holds_its_own_time_with_both_its_lines_together() {
    use nice_plug::params::InternalParamMut;

    let p = MegaParams::default();
    unsafe { p.a.time._internal_set_plain_value(250.0) };
    unsafe { p.b.time._internal_set_plain_value(700.0) };

    let channels = p.input.value().to_core();
    let a = tap_engine_setting(&p.a, &p.medium, &p.sweep, 120.0, channels);
    let b = tap_engine_setting(&p.b, &p.medium, &p.sweep, 120.0, channels);

    assert!((a.time_ms.0 - 250.0).abs() < 1e-3);
    assert!((b.time_ms.0 - 700.0).abs() < 1e-3);
    // Each engine's own pair is together: that is what keeps each grid unambiguous.
    assert_eq!(a.time_ms.0, a.time_ms.1, "engine A's lines came apart");
    assert_eq!(b.time_ms.0, b.time_ms.1, "engine B's lines came apart");
}

/// Both engines get their own grid, and one does not write through to the other.
#[test]
fn the_two_grids_are_separate() {
    use nice_plug::params::InternalParamMut;

    let p = MegaParams::default();
    let (a_spacing, ..) = p.a.taps()[1];
    let (b_spacing, ..) = p.b.taps()[1];
    unsafe { a_spacing._internal_set_plain_value(0.25) };
    unsafe { b_spacing._internal_set_plain_value(2.0) };

    let channels = p.input.value().to_core();
    let a = tap_engine_setting(&p.a, &p.medium, &p.sweep, 120.0, channels);
    let b = tap_engine_setting(&p.b, &p.medium, &p.sweep, 120.0, channels);
    assert!((a.taps[1].spacing - 0.25).abs() < 1e-6);
    assert!((b.taps[1].spacing - 2.0).abs() < 1e-6);
}

/// Every preset here needs both engines.
///
/// The reason this plugin exists is a figure at one time against a figure at another. A
/// preset whose second engine is silent, or whose two engines are set alike, is a Multitap
/// patch on a panel twice the size — it belongs on the Multitap, where its grid is
/// unambiguous for the same reason and the panel is half as tall.
#[test]
fn every_preset_needs_both_engines() {
    for preset in PRESETS {
        assert!(
            preset.level_a > 0.0 && preset.level_b > 0.0,
            "{} silences an engine, so it is a Multitap patch",
            preset.name
        );

        let (a, b) = (&preset.a, &preset.b);
        let times_differ = if a.sync && b.sync {
            a.div != b.div
        } else {
            a.sync != b.sync || (a.time_ms - b.time_ms).abs() > 1e-3
        };
        assert!(
            times_differ,
            "{} sets both engines to one time, so one engine would say it",
            preset.name
        );
    }
}

/// Every preset is reachable from the panel, control for control.
#[test]
fn every_preset_recognises_the_patch_it_just_wrote() {
    for preset in PRESETS {
        let p = MegaParams::default();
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
    let p = MegaParams::default();
    let recorder = Recorder::default();
    PRESETS[0].apply(&p, &ParamSetter::new(&recorder));
    assert!(
        !recorder.touched().is_empty(),
        "a preset was applied without a single gesture reaching the host"
    );
}

/// The two engines' parameters have distinct ids, which the id prefix is doing.
///
/// Worth stating because it is the one thing that could silently go wrong with nesting the
/// same group twice: a collision would make the host write both engines from one control,
/// and the panel would look right while the sound did not.
#[test]
fn the_two_engines_do_not_share_a_parameter_id() {
    let p = MegaParams::default();
    let ids: Vec<String> = p.param_map().into_iter().map(|(id, _, _)| id).collect();
    let mut seen = std::collections::HashSet::new();
    for id in &ids {
        assert!(seen.insert(id), "two parameters share the id {id}");
    }
    assert!(
        ids.iter().any(|i| i.starts_with('a')) && ids.iter().any(|i| i.starts_with('b')),
        "the engine prefixes did not reach the ids"
    );
}

/// One medium and one sweep, reaching both engines.
///
/// ADR-0066 split the engines over tap *times*, and only over those: a grid needs its own
/// time or every tap arrives twice from one point in the image. What the repeats are made
/// of was never part of that, and two engines through one tape machine is an ordinary
/// patch. This is the property that says the sharing is real rather than two controls
/// that happen to start equal.
#[test]
fn one_medium_and_one_sweep_reach_both_engines() {
    use nice_plug::params::InternalParamMut;

    let p = MegaParams::default();
    unsafe {
        p.medium.character._internal_set_plain_value(0.7);
        p.sweep.mod_depth._internal_set_plain_value(0.6);
        p.sweep.mod_rate._internal_set_plain_value(2.5);
    }
    // The two engines differ in everything the split is actually about.
    unsafe {
        // Both under MAX_SWEEP_MS x 2, so the ceiling does not flatten the difference.
        p.a.time._internal_set_plain_value(40.0);
        p.b.time._internal_set_plain_value(100.0);
    }

    let channels = p.input.value().to_core();
    let a = tap_engine_setting(&p.a, &p.medium, &p.sweep, 120.0, channels);
    let b = tap_engine_setting(&p.b, &p.medium, &p.sweep, 120.0, channels);

    assert_ne!(
        a.time_ms, b.time_ms,
        "the engines should still hold two times"
    );
    assert_eq!(a.character, b.character);
    assert_eq!(a.flavour, b.flavour);
    assert_eq!(a.mod_rate_hz, b.mod_rate_hz);
    // Depth is in milliseconds of the engine's own base time, so one Depth knob gives two
    // figures — which is the point: a sweep is a fraction of the line it sits on.
    assert!(a.mod_depth_ms > 0.0 && b.mod_depth_ms > a.mod_depth_ms);

    // One of each in the parameter list, not two.
    let ids: Vec<String> = p.param_map().into_iter().map(|(id, _, _)| id).collect();
    for shared in ["mchar", "mflav", "moddepth", "modrate", "modaxis"] {
        assert_eq!(
            ids.iter().filter(|id| id.as_str() == shared).count(),
            1,
            "{shared} should be shared"
        );
    }
    // Damping and Diffusion stayed per engine, which is where `Near and Far` lives.
    for split in ["a_mdamp", "b_mdamp", "a_mdiff", "b_mdiff"] {
        assert!(
            ids.iter().any(|id| id == split),
            "{split} should be per engine"
        );
    }
}

/// `Near and Far` is still near against far, now that the medium is shared.
///
/// It used to buy the distinction twice: two characters and two dampings. One of those
/// is gone, so this checks the one that remains actually carries it — a bright figure in
/// front of a dark one is a damping cutoff, not a device.
#[test]
fn near_and_far_keeps_its_distance_through_one_medium() {
    let preset = PRESETS
        .iter()
        .find(|p| p.name == "Near and Far")
        .expect("the preset is in the list");

    assert!(
        preset.a.damping_hz > preset.b.damping_hz * 3.0,
        "near {} Hz is not clearly in front of far {} Hz",
        preset.a.damping_hz,
        preset.b.damping_hz
    );
}
