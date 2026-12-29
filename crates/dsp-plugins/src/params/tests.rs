use nice_plug::prelude::*;

use super::*;
use crate::presets;
use crate::units::{LineCount, MixTopology};

/// The exact set of parameter IDs the host sees, pinned.
///
/// An ID is a permanent promise: a project stores it, so changing, dropping or
/// prefixing one silently loads a session with that control at its default. Plain
/// `#[nested]` inlines a group's fields without prefixing precisely so that this test
/// keeps passing (ADR-0053).
///
/// Deliberately the whole list rather than a count: a count cannot tell a rename from a
/// reorder, and a count alone once let a preset's controls go wrong unnoticed.
#[test]
fn the_host_sees_exactly_these_parameter_ids() {
    const PINNED: [&str; 113] = [
        "chanmode",
        "dinfocus",
        "dlevel",
        "dlvla",
        "dlvlb",
        "dlytrm",
        "dmute",
        "dsend",
        "duckamt",
        "duckrel",
        "duckthr",
        "e_mchar",
        "e_mflav",
        "e_modaxis",
        "e_modbias",
        "e_moddepth",
        "e_modjit",
        "e_modrate",
        "e_modskew",
        "gateatk",
        "gatehld",
        "gaterat",
        "gaterel",
        "gaterng",
        "gatethr",
        "infeedd",
        "infeedr",
        "inout",
        "inpitch",
        "intrem",
        "ldecay",
        "ldensity",
        "ldstdep",
        "ldstbia",
        "ldstjit",
        "ldstrate",
        "ldstshp",
        "ldstskw",
        "lfreeze",
        "lgsep",
        "lhighdec",
        "linfocus",
        "llevel",
        "llines",
        "llowdec",
        "lmodbia",
        "lmoddep",
        "lmodjit",
        "lmodrate",
        "lmodshp",
        "lmodskw",
        "lmtxdep",
        "lmtxbia",
        "lmtxjit",
        "lmtxrate",
        "lmtxshp",
        "lmtxskw",
        "lmute",
        "lnfb",
        "lnint",
        "lnlen",
        "lpre",
        "lringamt",
        "lsize",
        "ltone",
        "ltopo",
        "lv1_lvl",
        "lv1_st",
        "lv2_lvl",
        "lv2_st",
        "lv3_lvl",
        "lv3_st",
        "lv4_lvl",
        "lv4_st",
        "lvshape",
        "lwidth",
        "mix",
        "outceil",
        "outgain",
        "p_cents1",
        "p_cents2",
        "p_dly1",
        "p_dly2",
        "p_lev1",
        "p_lev2",
        "p_mbias",
        "p_mdep",
        "p_mjit",
        "p_mrate",
        "p_mshape",
        "p_mskew",
        "p_pan1",
        "p_pan2",
        "pitdly",
        "pitlvl",
        "pitrev",
        "pittrm",
        "posthp",
        "postlp",
        "revtrm",
        "swell",
        "t_bands",
        "t_bias",
        "t_depth",
        "t_jitter",
        "t_phase",
        "t_rate",
        "t_shapeax",
        "t_skew",
        "t_trdiv",
        "t_trsync",
        "t_xover",
        "trmlvl",
    ];
    // Each engine's line and grid, under its prefix: written as a pattern because it is
    // one, and still every id, so a rename inside `TapEngine` fails here as any other does.
    const LINE: [&str; 8] = [
        "mdamp", "mdiff", "mdiv", "mfb", "moff", "mspread", "msync", "mtime",
    ];
    const PER_TAP: [&str; 7] = ["dep", "lvl", "pan", "ph", "snd", "sp", "x"];

    let params = LabParams::default();
    let mut got: Vec<String> = params
        .param_map()
        .into_iter()
        .map(|(id, _, _)| id)
        .collect();
    got.sort_unstable();
    let got: Vec<&str> = got.iter().map(String::as_str).collect();

    let mut want: Vec<String> = PINNED.iter().map(|s| s.to_string()).collect();
    for engine in ["a", "b"] {
        want.extend(LINE.iter().map(|id| format!("{engine}_{id}")));
        for tap in 1..=4 {
            want.extend(PER_TAP.iter().map(|id| format!("{engine}_t{tap}{id}")));
        }
    }
    want.sort_unstable();
    let want: Vec<&str> = want.iter().map(String::as_str).collect();
    assert_eq!(got, want, "the parameter IDs the host is promised");
}

#[test]
fn every_preset_can_be_written_back_into_the_controls() {
    // A setting the controls have no way to express, such as a line count between the
    // menu's steps, loads as a preset that is quietly not the preset. The early stage
    // is checked whole by `every_lab_preset_survives_the_trip_through_the_panel`.
    for p in presets::all() {
        let n = p.name;
        let s = &p.settings;
        assert_eq!(
            LineCount::from_count(s.lines).count(),
            s.lines,
            "{n}: {} lines is between the menu's steps",
            s.lines
        );
        assert_eq!(
            MixTopology::from_core(s.topology).to_core(),
            s.topology,
            "{n}: the topology menu cannot express {:?}",
            s.topology
        );
    }
}

#[test]
fn preset_names_are_unique_and_described() {
    let all = presets::all();
    assert!(all.len() >= 10, "only {} presets", all.len());
    let mut names: Vec<&str> = all.iter().map(|p| p.name).collect();
    for p in &all {
        assert!(!p.name.is_empty(), "a preset has no name");
        assert!(!p.note.is_empty(), "{} has no description", p.name);
    }
    names.sort_unstable();
    let before = names.len();
    names.dedup();
    assert_eq!(before, names.len(), "duplicate preset name");
}

#[test]
fn every_preset_value_is_inside_its_parameter_range() {
    // A preset value outside its parameter's range does not fail loudly, it clamps,
    // and the preset then sounds like something nobody chose. Round-tripping each
    // value through the parameter's own normalisation catches that: the trip is
    // lossless for a legal value and lossy for one that had to be clamped.
    let params = LabParams::default();
    let check = |name: &str, label: &str, param: &FloatParam, value: f32| {
        let back = param.preview_plain(param.preview_normalized(value));
        let tolerance = (value.abs() * 1e-3).max(1e-4);
        assert!(
            (back - value).abs() <= tolerance,
            "{name}: {label} {value} is out of range (clamped to {back})"
        );
    };
    for p in presets::all() {
        let n = p.name;
        check(n, "mix", &params.output.mix, p.settings.levels.mix);
        check(
            n,
            "post_highpass",
            &params.output.post_highpass,
            p.settings.post_hp_hz,
        );
        check(
            n,
            "post_lowpass",
            &params.output.post_lowpass,
            p.settings.post_lp_hz,
        );
        check(
            n,
            "delay_level",
            &params.early_mix.delay_level,
            p.settings.levels.delay_level,
        );
        check(
            n,
            "delay_send",
            &params.early_mix.delay_send,
            p.settings.levels.send,
        );
        check(
            n,
            "input_to_delay",
            &params.routing.input_to_delay,
            p.settings.levels.input_to_delay,
        );
        check(
            n,
            "input_to_reverb",
            &params.routing.input_to_reverb,
            p.settings.levels.input_to_reverb,
        );
        check(
            n,
            "late_predelay",
            &params.tail.late_predelay,
            p.settings.predelay_ms,
        );
        check(
            n,
            "late_density",
            &params.continuum.late_density,
            p.settings.density,
        );
        check(
            n,
            "late_input_focus",
            &params.network_shape.late_input_focus,
            p.settings.late_input_focus,
        );
        check(
            n,
            "late_decay",
            &params.continuum.late_decay,
            p.settings.decay_secs,
        );
        check(n, "late_size", &params.continuum.late_size, p.settings.size);
        check(
            n,
            "late_level",
            &params.late_mix.late_level,
            p.settings.levels.late_level,
        );
    }
}

#[test]
fn the_two_ends_of_the_reverb_list_are_actually_different() {
    // A preset list where everything sounds alike is worse than none, because it
    // suggests the space has been explored when it has not. The delay sounds this once
    // contrasted against are the Delay and Multitap plugins' own, written in their
    // controls, and `front/README.md` is where each went.
    let all = dsp_core::instrument::presets::all();
    let by = |name: &str| all.iter().find(|p| p.name == name).unwrap().clone();
    let cathedral = by("Cathedral");
    // A reverb preset silences the delay, which is what lets the Reverb panel carry no
    // delay controls at all. `no_reverb_preset_reaches_for_the_delay` holds it of every one.
    assert!(
        cathedral.settings.levels.late_level > 0.5 && cathedral.settings.levels.delay_level < 0.01
    );
    // And the two ends of the reverb landmarks differ on every axis that defines one.
    let ambience = by("Ambience");
    assert!(cathedral.settings.size > ambience.settings.size * 2.0);
    // Effective brightness, not in-loop damping alone: the tone macro keeps loop
    // damping in the safe band, so the post low-pass is what makes a preset dark, and
    // whichever filter is lower sets the top.
    let brightness = |p: &dsp_core::instrument::presets::Preset| p.settings.post_lp_hz;
    assert!(
        brightness(&cathedral) < brightness(&ambience) * 0.5,
        "Cathedral should be much darker overall: {} against {}",
        brightness(&cathedral),
        brightness(&ambience)
    );
    assert!(cathedral.settings.decay_secs > ambience.settings.decay_secs * 5.0);
}

#[test]
fn every_parameter_reaches_the_host() {
    // A field with no `#[id]` is silently skipped by derive(Params): it still
    // compiles, `value()` still returns the default, and the editor still shows it,
    // but the host never sees it and it is never saved. That happened to Ring
    // Separation and only a count caught it. Bump this number deliberately when
    // adding a parameter; a surprise drop of one means a missing `#[id]`.
    let params = LabParams::new();
    let exposed = params.param_map().len();
    assert_eq!(
        exposed, 185,
        "{exposed} parameters reach the host; if that is one fewer than expected, \
         look for a field whose #[id] went missing"
    );
}

#[test]
fn a_mute_silences_its_own_half_and_nothing_else() {
    //  early mute  late mute     early  late
    let cases = [
        (false, false, true, true),
        (true, false, false, true),
        (false, true, true, false),
        (true, true, false, false),
    ];
    for (em, lm, early, late) in cases {
        assert_eq!(audible_halves(em, lm), (early, late), "mutes {em}/{lm}");
    }
}

#[test]
fn a_fresh_instance_has_both_halves_audible() {
    // The failure this exists for is a default of `true` on a mute, which would ship
    // a plugin that is silent on load and looks broken rather than muted.
    let params = LabParams::default();
    assert_eq!(
        audible_halves(
            params.early.delay_mute.value(),
            params.monitor.late_mute.value()
        ),
        (true, true)
    );
}

/// The gate has to ramp, not switch. A `BoolParam` carries no smoother, so the obvious
/// implementation multiplies the level by 0 or 1 and clicks on a sounding tail, which
/// is exactly when a mute gets pressed. This asserts the ramp exists and lasts about as
/// long as the levels' own.
#[test]
fn a_mute_ramps_rather_than_steps() {
    let sr = 48_000.0;
    let gate: Smoother<f32> = Smoother::new(SmoothingStyle::Linear(GAIN_SMOOTH_MS));
    gate.reset(1.0);
    gate.set_target(sr, 0.0);
    assert!(
        gate.next() < 1.0 && gate.next() > 0.0,
        "the gate reached its target within two samples, so it is a step"
    );
    let expected = (GAIN_SMOOTH_MS * 1e-3 * sr) as usize;
    let mut steps = 2;
    while gate.next() > 0.0 && steps < expected * 4 {
        steps += 1;
    }
    assert!(
        steps >= expected / 2 && steps <= expected * 2,
        "the ramp took {steps} samples, not the {expected} that {GAIN_SMOOTH_MS} ms asks for"
    );
}

/// No preset note quotes a measured figure, because nothing checks one.
///
/// A figure in a note is user-visible, has no test behind it and ages silently.
/// Relative claims are fine, and so are settings: "nine cents", "8-bit" and "1/8D" are
/// each checkable against the preset beside them, and none puts a unit after a digit.
/// A bare "x" is forbidden because a ratio is a measurement, and checking for
/// "x slower" alone let "2.5x denser" through. `../DEAD-ENDS.md` has the two notes that
/// forced this.
#[test]
fn a_preset_note_quotes_only_figures_the_preset_is_set_to() {
    // A note may say what the preset is set to, and may not say anything else: a
    // preset is a config, so a setting beside it is checkable and a measurement is
    // not.
    //
    // Only figures carrying a unit are checked, because a bare number in prose is
    // usually a count rather than a claim: "three arrivals" is not a measurement.
    for p in presets::all() {
        let s = &p.settings;
        let [a, b] = &s.early;
        let pct = |v: f32| v * 100.0;
        let ms: Vec<f32> = vec![
            a.time_ms.0,
            b.time_ms.0,
            s.predelay_ms,
            a.mod_depth_ms,
            b.mod_depth_ms,
            s.gate.attack_ms,
            s.gate.hold_ms,
            s.gate.release_ms,
            s.duck.release_ms,
        ];
        let hz: Vec<f32> = vec![
            a.damping_hz,
            b.damping_hz,
            s.post_hp_hz,
            s.post_lp_hz,
            a.mod_rate_hz,
            s.late_mod_rate,
            s.matrix_rate,
        ];
        let percent: Vec<f32> = vec![
            a.feedback.0,
            b.feedback.0,
            s.levels.mix,
            s.levels.delay_level,
            s.levels.late_level,
            s.density,
            s.tone,
            s.low_decay,
            s.high_decay,
            s.width,
            s.ring_amount,
            s.group_separation,
            a.character,
            s.levels.early_a,
            s.levels.early_b,
        ]
        .into_iter()
        .map(pct)
        .collect();
        // Size, the second engine against the first, and where each tap sits as a multiple of
        // its own engine's time.
        let mut times: Vec<f32> = vec![s.size, b.time_ms.0 / a.time_ms.0];
        for d in [a, b] {
            times.extend(d.taps.iter().map(|t| 1.0 + t.spacing));
        }

        for (value, unit) in figures(p.note) {
            let against: Vec<f32> = match unit.as_str() {
                "ms" => ms.clone(),
                "Hz" => hz.clone(),
                "kHz" => hz.iter().map(|v| v / 1000.0).collect(),
                "%" => percent.clone(),
                "x" => times.clone(),
                // A unit nobody quotes settings in. Seconds are the decay, which a
                // note is welcome to name.
                _ => continue,
            };
            // Half a unit, so a note may round what it quotes and may not round it
            // into a different figure: 797.5 ms can be written 798, and 399 cannot.
            let near = |want: f32| (want - value).abs() <= 0.5f32.max(0.002 * value.abs());
            assert!(
                against.iter().copied().any(near),
                "{}'s note quotes {value} {unit}, which the preset is not set to: {:?}",
                p.name,
                p.note
            );
        }
    }
}

/// Every `<number> <unit>` in a sentence, as the pair.
fn figures(note: &str) -> Vec<(f32, String)> {
    let chars: Vec<char> = note.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        if !chars[i].is_ascii_digit() {
            i += 1;
            continue;
        }
        let start = i;
        while i < chars.len() && (chars[i].is_ascii_digit() || chars[i] == '.') {
            i += 1;
        }
        let value: String = chars[start..i].iter().collect();
        let rest: String = chars[i..].iter().collect();
        let unit = rest.trim_start();
        for name in ["kHz", "ms", "Hz", "%", "x", "s"] {
            if unit.starts_with(name) {
                if let Ok(parsed) = value.trim_end_matches('.').parse::<f32>() {
                    out.push((parsed, name.to_string()));
                }
                break;
            }
        }
    }
    out
}
