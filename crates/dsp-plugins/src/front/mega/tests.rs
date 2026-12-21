//! What this front end has to keep true.

use super::presets::PRESETS;
use super::BitShopMega;
use nice_plug::prelude::*;

use super::params::*;
use crate::params::taps::tap_engine_setting;
use crate::presets::Recorder;

/// The two engines are independent, which is the whole claim of the plugin.
///
/// `../README.md` closed the other route: one engine holding two times smears, because a tap
/// reads per channel while its image is one point. Two engines each holding one time cannot
/// hit that, and this is the property that says so: set them to different times and each
/// resolves to its own, with both of *its* lines together.
#[test]
fn each_engine_holds_its_own_time_with_both_its_lines_together() {
    use nice_plug::params::InternalParamMut;

    let p = MegaParams::default();
    unsafe { p.a.time._internal_set_plain_value(250.0) };
    unsafe { p.b.time._internal_set_plain_value(700.0) };

    let a = tap_engine_setting(&p.a, &p.medium, &p.sweep, Some(&p.a_cross), 120.0);
    let b = tap_engine_setting(&p.b, &p.medium, &p.sweep, Some(&p.b_cross), 120.0);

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

    let a = tap_engine_setting(&p.a, &p.medium, &p.sweep, Some(&p.a_cross), 120.0);
    let b = tap_engine_setting(&p.b, &p.medium, &p.sweep, Some(&p.b_cross), 120.0);
    assert!((a.taps[1].spacing - 0.25).abs() < 1e-6);
    assert!((b.taps[1].spacing - 2.0).abs() < 1e-6);
}

/// Every preset here needs both engines.
///
/// The reason this plugin exists is a figure at one time against a figure at another. A
/// preset whose second engine is silent, or whose two engines are set alike, is a Multitap
/// patch on a panel twice the size. It belongs on the Multitap, where its grid is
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
    for preset in &menu() {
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
/// The engines are split over tap *times*, and only over those: a grid needs its own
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

    let a = tap_engine_setting(&p.a, &p.medium, &p.sweep, Some(&p.a_cross), 120.0);
    let b = tap_engine_setting(&p.b, &p.medium, &p.sweep, Some(&p.b_cross), 120.0);

    assert_ne!(
        a.time_ms, b.time_ms,
        "the engines should still hold two times"
    );
    assert_eq!(a.character, b.character);
    assert_eq!(a.flavour, b.flavour);
    assert_eq!(a.mod_rate_hz, b.mod_rate_hz);
    // Depth is in milliseconds of the engine's own base time, so one Depth knob gives two
    // figures, which is the point: a sweep is a fraction of the line it sits on.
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

/// `Near and Far` is near against far, though the two engines share a medium.
///
/// The distinction is bought once, by the per-engine damping, so this checks that it
/// carries: a bright figure in front of a dark one is a damping cutoff, not a device.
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

/// A tap's two sends are one budget, so routing cannot change what the loop spends.
///
/// The property the whole structure rests on, and the reason this is a pair of knobs
/// rather than a second gain: raising Send B takes from Send A, so the pair of engines is
/// a two-line matrix whose column sums are still Feedback and no setting of the eight
/// knobs can run away (`dsp-core/src/primitives/multitap/README.md`). `--bin taproute` is the
/// sweep; this is the arithmetic
/// the sweep rests on.
#[test]
fn a_taps_two_sends_are_one_budget() {
    use nice_plug::params::InternalParamMut;

    let p = MegaParams::default();
    let taps = p.a.taps();
    unsafe {
        taps[1].1._internal_set_plain_value(1.0);
        taps[1].3._internal_set_plain_value(0.6);
        p.a_cross.t2._internal_set_plain_value(0.0);
    }
    let before = tap_engine_setting(&p.a, &p.medium, &p.sweep, Some(&p.a_cross), 120.0);
    let spent = |s: &dsp_core::controls::delay::DelaySetting| -> f32 {
        s.taps.iter().map(|t| t.send.abs() + t.cross.abs()).sum()
    };

    // Move half of it across. The budget is what it was; only its destination moved.
    unsafe {
        taps[1].3._internal_set_plain_value(0.3);
        p.a_cross.t2._internal_set_plain_value(0.3);
    }
    let after = tap_engine_setting(&p.a, &p.medium, &p.sweep, Some(&p.a_cross), 120.0);

    assert!(
        (spent(&before) - spent(&after)).abs() < 1e-6,
        "routing changed the budget: {} then {}",
        spent(&before),
        spent(&after)
    );
    assert!(after.taps[1].cross > 0.0, "nothing is crossing");

    // Tap k's cross comes from cross knob k, not from whichever one was read first.
    unsafe {
        for (i, send) in p.a_cross.sends().into_iter().enumerate() {
            send._internal_set_plain_value(0.1 * (i + 1) as f32);
        }
    }
    let spread = tap_engine_setting(&p.a, &p.medium, &p.sweep, Some(&p.a_cross), 120.0);
    for (i, t) in spread.taps.iter().enumerate() {
        assert!(
            (t.cross - 0.1 * (i + 1) as f32).abs() < 1e-6,
            "tap {i} took cross {} rather than its own",
            t.cross
        );
    }
    assert!(
        after.taps[1].send < before.taps[1].send,
        "the near send did not give any up"
    );
}

/// The Multitap gets no cross sends, because it has one engine to send to.
#[test]
fn one_engine_means_no_cross_sends() {
    let s = crate::front::multitap::multitap_setting(
        &crate::front::multitap::MultitapParams::default(),
    );
    assert!(s.taps.iter().all(|t| t.cross == 0.0));

    let ids: Vec<String> = crate::front::multitap::MultitapParams::default()
        .param_map()
        .into_iter()
        .map(|(id, _, _)| id)
        .collect();
    for owed in ["t1x", "t2x", "t3x", "t4x"] {
        assert!(
            !ids.iter().any(|id| id == owed),
            "{owed} has nowhere to point"
        );
    }
    // And the Mega has two sets, one per engine.
    let mega: Vec<String> = MegaParams::default()
        .param_map()
        .into_iter()
        .map(|(id, _, _)| id)
        .collect();
    for owed in ["a_t1x", "b_t1x", "a_t4x", "b_t4x"] {
        assert!(mega.iter().any(|id| id == owed), "the Mega owes {owed}");
    }
}

/// Every control this plugin has is something a preset can set.
///
/// The guard the other front ends carry and this one did not, which is how four cross
/// sends could have shipped with no preset reaching them. Out Gain is the standing
/// exemption everywhere: a preset is a sound, and one that set the output level would
/// undo a level set for the track.
#[test]
fn every_control_is_either_a_presets_business_or_declared_exempt() {
    const EXEMPT: [&str; 1] = ["Out Gain"];

    let p = MegaParams::default();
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

/// A feature with no preset showing it is a control nobody finds.
#[test]
fn at_least_one_preset_trades_taps_between_the_engines() {
    assert!(
        PRESETS.iter().any(|p| {
            p.a.taps.iter().any(|t| t.cross > 0.0) && p.b.taps.iter().any(|t| t.cross > 0.0)
        }),
        "no preset sends a tap to the other engine"
    );

    // And the write reaches the parameters, not only the table: a preset that states a
    // cross and writes zero would pass the check above and sound like no cross at all.
    let preset = PRESETS
        .iter()
        .find(|p| p.name == "Trading Fours")
        .expect("the preset is in the list");
    let p = MegaParams::default();
    let recorder = Recorder::default();
    preset.apply(&p, &ParamSetter::new(&recorder));
    let s = tap_engine_setting(&p.a, &p.medium, &p.sweep, Some(&p.a_cross), 120.0);
    assert!(
        s.taps.iter().any(|t| t.cross > 0.0),
        "the preset states a cross that the write never delivers"
    );
}

/// On a send the levels are the send's: a preset neither writes Mix nor loses its name for
/// leaving it where the send put it.
#[test]
fn in_send_a_preset_leaves_mix_and_gain_alone() {
    let p = MegaParams::default();
    let send = crate::params::SendTargets {
        mix: Some(&p.mix),
        gain: &p.output_gain,
        dry: None,
    };
    for preset in menu().iter() {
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
/// The menu's entry for a preset from another home, found by its name and its heading.
fn offered_from(heading: &str, name: &str) -> super::presets::Preset {
    super::presets::OFFERED
        .iter()
        .find(|o| o.heading == Some(heading) && o.preset.name == name)
        .unwrap_or_else(|| panic!("{name} is not on the menu under {heading}"))
        .preset
}

/// The Mega offers its own presets, then the Multitap's, then the Mono Delay's, each in its
/// home's order and under its home's name, and no name twice.
#[test]
fn the_mega_offers_its_own_presets_then_the_multitaps_then_the_monos() {
    use crate::front::{mono, multitap};
    let want: Vec<(&str, Option<&str>)> = PRESETS
        .iter()
        .map(|p| (p.name, None))
        .chain(
            multitap::PRESETS
                .iter()
                .map(|p| (p.name, Some("From the Multitap"))),
        )
        .chain(
            mono::PRESETS
                .iter()
                .map(|p| (p.name, Some("From the Mono Delay"))),
        )
        .collect();
    let offered = &*super::presets::OFFERED;
    let got: Vec<(&str, Option<&str>)> =
        offered.iter().map(|o| (o.preset.name, o.heading)).collect();
    assert_eq!(
        got, want,
        "each home's presets, in its order, under its name"
    );
    for (i, a) in offered.iter().enumerate() {
        assert!(
            !offered[..i].iter().any(|b| b.preset.name == a.preset.name),
            "{} is twice on the Mega's menu",
            a.preset.name
        );
    }
}

/// Every Multitap preset plays in the Mega exactly as it plays in the Multitap.
///
/// The Multitap is one tap engine and the Mega two of the same group, so this is the
/// Multitap's patch on engine A with B out of circuit (ADR-0077).
#[test]
fn every_multitap_preset_plays_the_same_in_the_mega() {
    use crate::front::multitap::{BitShopMultitap, PRESETS as MULTITAP};
    use crate::presets::{loaded, plays_the_same};
    let wrong: Vec<String> = MULTITAP
        .iter()
        .filter_map(|preset| {
            let there = offered_from("From the Multitap", preset.name);
            let home = loaded(|h: &mut BitShopMultitap, s| preset.apply(&h.params, s));
            let mega = loaded(|m: &mut BitShopMega, s| there.apply(&m.params, s));
            plays_the_same(preset.name, home, mega)
        })
        .collect();
    assert!(wrong.is_empty(), "\n{}", wrong.join("\n"));
}

/// Every Mono Delay preset plays in the Mega exactly as it plays in the Mono Delay.
///
/// One line read once is a tap engine at its base read alone, on engine A, with B out of
/// circuit (ADR-0077). It holds because the two Time controls are one range,
/// `params::taps::time_range`, so a time written to either comes back as the same float.
#[test]
fn every_mono_preset_plays_the_same_in_the_mega() {
    use crate::front::mono::{BitShopMono, PRESETS as MONO};
    use crate::presets::{loaded, plays_the_same};
    let wrong: Vec<String> = MONO
        .iter()
        .filter_map(|preset| {
            let there = offered_from("From the Mono Delay", preset.name);
            let home = loaded(|h: &mut BitShopMono, s| preset.apply(&h.params, s));
            let mega = loaded(|m: &mut BitShopMega, s| there.apply(&m.params, s));
            plays_the_same(preset.name, home, mega)
        })
        .collect();
    assert!(wrong.is_empty(), "\n{}", wrong.join("\n"));
}

/// Every preset on the menu, this plugin's own and those it offers from elsewhere.
fn menu() -> Vec<super::presets::Preset> {
    super::presets::OFFERED.iter().map(|o| o.preset).collect()
}
