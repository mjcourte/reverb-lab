use nice_plug::prelude::*;

use super::*;
use crate::presets;
use crate::units::{delay_norm_from_ms, delay_time_ms, LineCount, MixTopology, MAX_MOD_DEPTH_MS};

/// The exact set of parameter IDs the host sees, pinned.
///
/// An ID is a permanent promise: a project stores it, so changing, dropping or
/// prefixing one silently loads a session with that control at its default. Plain
/// `#[nested]` inlines a group's fields without prefixing precisely so that this test
/// keeps passing (ADR-0053).
///
/// Deliberately the whole list rather than a count: a count cannot tell a rename from a
/// reorder, and it was a count alone that let `Surface::for_name` go wrong.
#[test]
fn the_host_sees_exactly_these_parameter_ids() {
    const PINNED: [&str; 68] = [
        "chanmode", "dchar", "dcross", "ddamp", "ddivl", "ddivr", "dfb", "dfblink", "dfbr",
        "dflav", "dinfocus", "dlevel", "dlink", "dmute", "doffl", "doffr", "dsend", "dsync",
        "dtimel", "dtimer", "duckamt", "duckrel", "duckthr", "gateatk", "gatehld", "gatepos",
        "gaterat", "gaterel", "gaterng", "gatethr", "infeedd", "infeedr", "inout", "ldecay",
        "ldensity", "ldstdep", "ldstrate", "lfreeze", "lgsep", "linfocus", "llevel", "llines",
        "lmoddep", "lmodbia", "lmodjit", "lmodshp", "lmodskw", "lmodrate", "lmtxdep", "lmtxrate",
        "lmute", "lpre", "lringamt", "lsize", "ltone", "ltopo", "lwidth", "mix", "moddepth",
        "modphase", "modrate", "modshape", "modskew", "outceil", "outgain", "posthp", "postlp",
        "swell",
    ];

    let params = LabParams::default();
    let mut got: Vec<String> = params
        .param_map()
        .into_iter()
        .map(|(id, _, _)| id)
        .collect();
    got.sort_unstable();
    let got: Vec<&str> = got.iter().map(String::as_str).collect();

    let mut want: Vec<&str> = PINNED.to_vec();
    want.sort_unstable();
    assert_eq!(got, want, "the parameter IDs the host is promised");
}

#[test]
fn every_preset_can_be_written_back_into_the_controls() {
    // A resolved preset cannot be inverted, so the annex in `presets::Surface` says
    // which range and which divisions it was written in. What that cannot fix is a
    // setting the controls have no way to express, such as a line count between the
    // menu's steps: either loads as a preset that is quietly not the preset.
    for p in presets::all() {
        let n = p.name;
        let s = &p.settings;
        assert_eq!(
            LineCount::from_count(s.lines).count(),
            s.lines,
            "{n}: {} lines is between the menu's steps",
            s.lines
        );
        let depth = s.mod_depth_ms / MAX_MOD_DEPTH_MS;
        assert!(
            (0.0..=1.0).contains(&depth),
            "{n}: {} ms of sweep is more than the {MAX_MOD_DEPTH_MS} ms ceiling",
            s.mod_depth_ms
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
            "delay_offset_l",
            &params.early.delay_offset_l,
            p.settings.delay_offset.0,
        );
        check(
            n,
            "delay_offset_r",
            &params.early.delay_offset_r,
            p.settings.delay_offset.1,
        );
        check(
            n,
            "delay_feedback",
            &params.early.delay_feedback,
            p.settings.feedback.0,
        );
        check(
            n,
            "delay_crossfeed",
            &params.early.delay_crossfeed,
            p.settings.crossfeed,
        );
        check(
            n,
            "delay_damping",
            &params.early.delay_damping,
            p.settings.delay_damping_hz,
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
        // Depth is a fraction of what the range allows, which is how it is stored and
        // what the write-back divides by.
        check(
            n,
            "mod_depth",
            &params.early.mod_depth,
            p.settings.mod_depth_ms / MAX_MOD_DEPTH_MS,
        );
        check(
            n,
            "mod_rate",
            &params.early.mod_rate,
            p.settings.mod_rate_hz,
        );
        check(
            n,
            "mod_stereo_phase",
            &params.early.mod_stereo_phase,
            p.settings.mod_stereo_phase_turns * 360.0,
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

        // Delay times are given in milliseconds and must fall inside the range the
        // preset selects, or the normalised value clamps at an end stop.
        for (label, ms) in [
            ("delay_ms_l", p.settings.delay_ms.0),
            ("delay_ms_r", p.settings.delay_ms.1),
        ] {
            let norm = delay_norm_from_ms(ms);
            assert!(
                (0.0..=1.0).contains(&norm),
                "{n}: {label} {ms} ms is outside {:.1}-{:.1} ms, norm {norm:.3}",
                delay_time_ms(0.0),
                delay_time_ms(1.0)
            );
        }
    }
}

#[test]
fn the_delay_presets_and_the_reverb_presets_are_actually_different() {
    // A preset list where everything sounds alike is worse than none, because it
    // suggests the space has been explored when it has not.
    // The core catalogue rather than this crate's surface, the delay sounds this
    // contrasts against being the Delay and Multitap plugins' own.
    let all = dsp_core::instrument::presets::all();
    let by = |name: &str| all.iter().find(|p| p.name == name).unwrap().clone();
    let slapback = by("Slapback");
    let cathedral = by("Cathedral");
    // The delay presets lean on the delay; the reverb presets silence it.
    assert!(
        slapback.settings.levels.delay_level > 0.5 && slapback.settings.levels.late_level < 0.01
    );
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
    // The figure a circulating delay makes is the Multitap plugin's `Circulating`
    // preset, where `circulating_walks_the_field_instead_of_decaying_in_place`
    // checks it.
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
        exposed, 68,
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
        let pct = |v: f32| v * 100.0;
        let ms: Vec<f32> = vec![
            s.delay_ms.0,
            s.delay_ms.1,
            s.predelay_ms,
            s.mod_depth_ms,
            s.gate.attack_ms,
            s.gate.hold_ms,
            s.gate.release_ms,
            s.duck.release_ms,
        ];
        let hz: Vec<f32> = vec![
            s.delay_damping_hz,
            s.post_hp_hz,
            s.post_lp_hz,
            s.mod_rate_hz,
            s.late_mod_rate,
            s.matrix_rate,
        ];
        let percent: Vec<f32> = vec![
            s.feedback.0,
            s.feedback.1,
            s.crossfeed,
            s.levels.mix,
            s.levels.delay_level,
            s.levels.late_level,
            s.density,
            s.tone,
            s.width,
            s.ring_amount,
            s.group_separation,
            s.character,
            s.micropitch_mix,
            s.tap_spread,
        ]
        .into_iter()
        .map(pct)
        .collect();
        let times: Vec<f32> = vec![s.size, s.tap_spacing, s.delay_ms.1 / s.delay_ms.0];

        for (value, unit) in figures(p.note) {
            let against: Vec<f32> = match unit.as_str() {
                "ms" => ms.clone(),
                "Hz" => hz.clone(),
                "kHz" => hz.iter().map(|v| v / 1000.0).collect(),
                "%" => percent.clone(),
                "x" => times.clone(),
                // A unit nobody quotes settings in. Seconds are the decay, which a
                // note is welcome to name, and cents are the micropitch.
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
