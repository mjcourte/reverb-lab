//! The front end's tests, in their own file so the module stays readable.

use nice_plug::params::InternalParamMut;
use nice_plug::prelude::*;

use super::params::*;
use super::presets::*;
use crate::presets::Recorder;
use crate::units::InputMode;
use dsp_core::StereoDelay;

/// The front end carries two lines and neither a network nor a tap grid.
///
/// Listed rather than counted, because a count cannot tell a control that moved from one
/// swapped for another, and this front end has now lost controls twice for different
/// reasons, which is exactly the case a count would wave through.
#[test]
fn the_dual_delay_owns_only_what_it_uses() {
    let ids: Vec<String> = DelayParams::default()
        .param_map()
        .into_iter()
        .map(|(id, _, _)| id)
        .collect();

    for owed in [
        "input", "dtimel", "dtimer", "dsync", "ddivl", "ddivr", "doffl", "doffr", "dfb", "dfbr",
        "dfblink", "dcross", "ddamp", "dchar", "dflav", "moddepth", "modrate", "modphase",
        "modaxis", "modskew", "modbias", "modjit", "duckamt", "posthp", "postlp", "mix", "outgain",
    ] {
        assert!(
            ids.contains(&owed.to_string()),
            "{owed} is not on the panel"
        );
    }

    // The network and its company, which `../README.md` sent away.
    for gone in [
        "ldensity", "lsize", "ldecay", "ltone", "llevel", "llines", "ltopo", "lpre", "lfreeze",
        "tremrate", "gatethr", "mpcents", "chanmode",
    ] {
        assert!(!ids.contains(&gone.to_string()), "{gone} is still here");
    }

    // The tap grid, which `../README.md` sent to a plugin of its own. `range` went with the
    // Range picker, which one logarithmic time knob replaced.
    for gone in [
        "range", "dtaps", "dtapspr", "t1sp", "t1lvl", "t1pan", "t1snd", "t2sp", "t3sp", "t4snd",
        "modshape",
    ] {
        assert!(!ids.contains(&gone.to_string()), "{gone} is still here");
    }
}

/// The time control reads in milliseconds at both ends and in the middle.
///
/// The Range picker's whole job was mapping a fraction onto a band; one knob does it now, so
/// the taper is the only thing standing between a preset's figure and the delay. A taper
/// that quietly stopped covering the short end would leave flange times unreachable with no
/// other symptom.
#[test]
fn one_knob_still_reaches_a_flange_and_two_seconds() {
    let p = DelayParams::default();
    assert!((p.time_l.preview_plain(0.0) - MIN_TIME_MS).abs() < 1e-3);
    assert!((p.time_l.preview_plain(1.0) - MAX_TIME_MS).abs() < 1e-1);

    // The midpoint is where a delay control spends its life, so it is worth pinning: a
    // taper that put it at a second would make everything short unusable.
    let middle = p.time_l.preview_plain(0.5);
    assert!(
        (20.0..80.0).contains(&middle),
        "the knob's midpoint is {middle} ms"
    );

    // And the short end has real travel rather than a corner of the sweep.
    let third = p.time_l.preview_plain(1.0 / 3.0);
    assert!(
        (1.0..10.0).contains(&third),
        "a third of the way round is {third} ms"
    );
}

/// The two sides decay together when the feedback is linked, not identically.
///
/// The arithmetic the Link Feedback switch is for. Checked by walking both trains forward in
/// time rather than by restating the formula: a test that reimplements the thing it checks
/// passes for the wrong reason.
#[test]
fn linked_feedback_makes_the_two_sides_decay_at_one_rate() {
    let (t_l, t_r) = (250.0, 625.0);
    let g_l = 0.6;
    let g_r = linked_feedback(g_l, t_l, t_r, 1.5);

    // The longer line gets the lower gain, which is the counter-intuitive half.
    assert!(g_r < g_l, "the long line kept {g_r}, the short one {g_l}");

    // Four seconds in, both trains have fallen to the same place.
    for ms in [1_000.0f32, 2_000.0, 4_000.0] {
        let left = g_l.powf(ms / t_l);
        let right = g_r.powf(ms / t_r);
        assert!(
            (left - right).abs() < 1e-4,
            "at {ms} ms the sides are at {left} and {right}"
        );
    }
}

/// A runaway is not matched by a second runaway.
#[test]
fn linked_feedback_leaves_a_train_that_is_not_decaying_alone() {
    for g in [1.0f32, 1.2, 1.5] {
        assert_eq!(linked_feedback(g, 100.0, 800.0, 1.5), g);
    }
    // And zero stays zero rather than becoming one, which is what `0f32.powf` would give.
    assert_eq!(linked_feedback(0.0, 100.0, 800.0, 1.5), 0.0);
}

/// The sweep ceiling follows the shorter line, and cannot carry it through zero.
///
/// The question a single Depth knob over two times raises, and the reason the old per-Range
/// table was wrong: two lines inside one range can be an order of magnitude apart, and it is
/// the short one that runs out of room.
#[test]
fn the_sweep_ceiling_follows_the_shorter_line() {
    // Whichever side is shorter, and the answer does not depend on the order.
    assert_eq!(sweep_ceiling_ms(4.0, 900.0), sweep_ceiling_ms(900.0, 4.0));
    assert!(sweep_ceiling_ms(4.0, 900.0) < sweep_ceiling_ms(40.0, 900.0));

    // At most half the resting time, so the deepest swing still leaves the read pointer at
    // half the time rather than near zero, the excursion stays bounded by the depth
    // whatever the bias does with it, so this is the floor and not a hope.
    for ms in [0.1f32, 1.0, 10.0, 100.0, 2_000.0] {
        let ceiling = sweep_ceiling_ms(ms, ms);
        assert!(ceiling <= ms * 0.5, "{ms} ms allows a sweep of {ceiling}");
        assert!(
            ms - ceiling >= ms * 0.5,
            "{ms} ms could be swung to {}",
            ms - ceiling
        );
    }

    // And capped, so a two-second delay is not offered half a second of swing.
    assert_eq!(sweep_ceiling_ms(2_000.0, 2_000.0), MAX_SWEEP_MS);
}

/// The line is long enough for the longest read the panel can ask for.
///
/// The output tap sits at the time plus the offset, and the offset reaches a whole time,
/// so the longest read is twice the longest time, plus the sweep. The delay clamps a read it
/// cannot serve rather than failing, so getting this wrong is silent: the offset would stop
/// moving at the end of the line and nothing would say so.
#[test]
fn the_line_is_long_enough_for_the_longest_read_the_panel_allows() {
    let longest_ms = MAX_TIME_MS * 2.0 + MAX_SWEEP_MS;
    assert!(
        MAX_DELAY_SECS * 1000.0 > longest_ms,
        "the line holds {} ms and the panel can ask for {longest_ms}",
        MAX_DELAY_SECS * 1000.0
    );
}

/// The picture draws the mapping the delay plays.
///
/// Two statements of one fact: `SWEEP_MAPPING` is what the picture is drawn with, and the
/// delay's own mapping is what is heard. They agree today because neither is set and the
/// default is Linear, the moment the device is allowed to choose one, this is what notices
/// that only half of it was wired.
#[test]
fn the_picture_draws_the_mapping_the_delay_plays() {
    let p = DelayParams::default();
    let mut delay = StereoDelay::new(48_000.0, MAX_DELAY_SECS);
    delay_setting(&p).apply_to(&mut delay);
    assert_eq!(delay.mod_mapping(), SWEEP_MAPPING);
}

/// Every preset asks for values its own controls can take.
///
/// A figure outside a parameter's range is not an error: the host clamps it, quietly, and
/// the preset then sounds like something nobody wrote.
#[test]
fn every_preset_sets_values_its_own_controls_can_reach() {
    let p = DelayParams::default();
    let within = |what: &str, preset: &str, param: &FloatParam, v: f32| {
        let (lo, hi) = (param.preview_plain(0.0), param.preview_plain(1.0));
        let (lo, hi) = if lo <= hi { (lo, hi) } else { (hi, lo) };
        assert!(
            v >= lo && v <= hi,
            "{preset}'s {what} is {v}, outside {lo}..={hi}"
        );
    };

    for preset in PRESETS {
        let n = preset.name;
        within("Time L", n, &p.time_l, preset.time_l_ms);
        within("Time R", n, &p.time_r, preset.time_r_ms);
        within("Offset L", n, &p.offset_l, preset.offset_l);
        within("Offset R", n, &p.offset_r, preset.offset_r);
        within("Feedback", n, &p.feedback, preset.feedback);
        within("Fb R", n, &p.feedback_r, preset.feedback_r);
        within("Cross L", n, &p.cross_l, preset.cross_l);
        within("Cross R", n, &p.cross_r, preset.cross_r);
        within("Damping", n, &p.damping, preset.damping_hz);
        within("Character", n, &p.character, preset.character);
        within("Mod Depth", n, &p.mod_depth, preset.mod_depth);
        within("Mod Rate", n, &p.mod_rate, preset.mod_rate_hz);
        within(
            "Mod Stereo",
            n,
            &p.mod_stereo_phase,
            preset.mod_stereo_degrees,
        );
        within("Mod Shape", n, &p.mod_shape, preset.mod_shape);
        within("Mod Skew", n, &p.mod_skew, preset.mod_skew);
        within("Mod Bias", n, &p.mod_bias, preset.mod_bias);
        within("Mod Jitter", n, &p.mod_jitter, preset.mod_jitter);
        within("Duck", n, &p.duck_amount, preset.duck_db);
        within("Post HP", n, &p.post_highpass, preset.post_hp_hz);
        within("Post LP", n, &p.post_lowpass, preset.post_lp_hz);
        within("Mix", n, &p.mix, preset.mix);
    }
}

/// A preset written out reads back as itself, and as no other preset.
#[test]
fn a_preset_written_out_reads_back_as_itself() {
    for (i, preset) in PRESETS.iter().enumerate() {
        let p = DelayParams::default();
        let recorder = Recorder::default();
        preset.apply(&p, &ParamSetter::new(&recorder));

        assert!(
            preset.still_applies(&p),
            "{} does not read back as itself",
            preset.name
        );
        for (j, other) in PRESETS.iter().enumerate() {
            if i != j {
                assert!(
                    !other.still_applies(&p),
                    "{} reads back as {}",
                    preset.name,
                    other.name
                );
            }
        }
    }
}

/// Every control is either a preset's business or declared not to be.
///
/// Walks `param_map` rather than a list written here, so a control added later is a failing
/// test until someone says which it is (ADR-0018). Out Gain is the track's level and not the
/// patch's; the three shared atomics are the host's tempo and the two resolved times the
/// offset readouts need, none of which is a control at all.
#[test]
fn every_control_is_either_a_presets_business_or_declared_exempt() {
    const EXEMPT: [&str; 1] = ["Out Gain"];

    let p = DelayParams::default();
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

/// Every preset has a name and a note of its own, and no note quotes a figure.
#[test]
fn every_preset_has_a_name_and_a_note_of_its_own() {
    for (i, preset) in PRESETS.iter().enumerate() {
        assert!(!preset.name.is_empty(), "a preset has no name");
        assert!(!preset.note.is_empty(), "{} has no note", preset.name);
        for (j, other) in PRESETS.iter().enumerate() {
            if i != j {
                assert_ne!(preset.name, other.name, "two presets share a name");
                assert_ne!(preset.note, other.note, "two presets share a note");
            }
        }
        assert!(
            !preset.note.contains(" dB") && !preset.note.contains(" Hz"),
            "{}'s note quotes a measured figure",
            preset.name
        );
    }
}

/// A synced preset states both divisions, and an unsynced one states its times.
///
/// For a delay the time *source* is part of the patch, which is the opposite of the rule the
/// sweep front ends follow: there a preset turns Sync off because it states a rate in
/// hertz, here `Dotted 8th` is named for being locked to the host.
#[test]
fn a_preset_decides_its_own_time_source() {
    let synced = PRESETS.iter().filter(|p| p.sync).count();
    assert!(synced > 0, "no preset locks to the host");
    assert!(synced < PRESETS.len(), "every preset locks to the host");

    for preset in PRESETS {
        let p = DelayParams::default();
        // Start from the opposite of what the preset wants, so writing it is visible.
        unsafe { p.sync._internal_set_plain_value(!preset.sync) };

        let recorder = Recorder::default();
        preset.apply(&p, &ParamSetter::new(&recorder));

        assert!(
            recorder.wrote("Delay Sync"),
            "{} leaves the time source wherever it found it",
            preset.name
        );
        assert_eq!(p.sync.value(), preset.sync, "{} loads wrong", preset.name);
    }
}

/// Nothing overrules the cross-feed. Independence is a patch, not a mode.
///
/// A mode that forced the cross-feed pair to zero would be a second place to set a control
/// the panel already carries, and a mode that silently moves a knob is the fault
/// `../DEAD-ENDS.md` is about. The two presets that want zero say so in their own figures.
#[test]
fn the_input_mode_leaves_the_crossfeed_alone() {
    let p = DelayParams::default();
    unsafe { p.cross_l._internal_set_plain_value(1.0) };
    unsafe { p.cross_r._internal_set_plain_value(0.4) };
    unsafe { p.cf_link._internal_set_plain_value(false) };

    for mode in [InputMode::Mono, InputMode::Stereo] {
        unsafe { p.input._internal_set_plain_value(mode) };
        assert_eq!(
            delay_setting(&p).crossfeed,
            (1.0, 0.4),
            "{mode:?} moved a knob it does not own"
        );
    }

    // Both ask for the figures rather than for a mode.
    for name in ["Dual Mono Delay", "Dual Digital"] {
        let preset = super::presets::PRESETS
            .iter()
            .find(|p| p.name == name)
            .expect("the preset is in the list");
        assert_eq!(
            (preset.cross_l, preset.cross_r),
            (0.0, 0.0),
            "{name} says the sides never mix"
        );
    }
}

/// The shape axis names its landmarks and marks the places between them.
#[test]
fn the_shape_axis_names_its_landmarks() {
    assert_eq!(shape_name(-1.0), "Triangle");
    assert_eq!(shape_name(0.0), "Sine");
    assert_eq!(shape_name(1.0), "Square");
    // Between two landmarks it says which it is near and that it is not there.
    assert!(shape_name(0.4).starts_with("Sine "));
    assert!(shape_name(-0.8).starts_with("Triangle "));
}

/// Every preset here actually uses two lines.
///
/// The trap this exists for, found twice by ear before it was found by a test. The plugin
/// feeds **both** lines the same signal unless the source is genuinely stereo, so two lines
/// at the same time, the same feedback and the same cross-feed hold the same samples for
/// ever: the output is dead centre and nothing the cross-feed does can part them. `Ping
/// Pong` shipped like that and measured L == R on every arrival, a centred mono delay
/// wearing a stereo name.
///
/// A preset is dual if any of its four pairs differ, and that is the whole list of ways two
/// lines can be told apart: the times, the offsets, the feedbacks, or the cross-feeds. One
/// that differs in none is a one-line sound, and a one-line sound belongs on the Multitap,
/// which holds one time by construction (`../README.md`).
#[test]
fn every_preset_actually_uses_both_lines() {
    for preset in PRESETS {
        let times = preset.time_l_ms != preset.time_r_ms;
        let divs = preset.div_l != preset.div_r;
        let offsets = preset.offset_l != preset.offset_r;
        let feedbacks = preset.feedback != preset.feedback_r && !preset.fb_link;
        let crosses = preset.cross_l != preset.cross_r && !preset.cf_link;

        // A linked feedback is a difference the link computes rather than stores, so it
        // counts only when the times it is computed from already differ.
        let linked = preset.fb_link && if preset.sync { divs } else { times };

        assert!(
            (if preset.sync { divs } else { times }) || offsets || feedbacks || crosses || linked,
            "{} sets both lines identically, so it is a mono delay on a dual panel",
            preset.name
        );
    }
}

/// Every preset measures different on the two sides, which the parameter check above
/// cannot actually tell.
///
/// `every_preset_actually_uses_both_lines` compares the four pairs and calls a preset dual
/// if any differ. `One Way Cross` differed in its cross-feeds, 0 and 1, and was still
/// mono, because the two lines' *writes* coincide:
///
/// ```text
///   L = in + f_L (1 - c_l) + f_R c_l
///   R = in + f_R (1 - c_r) + f_L c_r
/// ```
///
/// The coefficient vectors are equal when `c_l + c_r == 1`, so with equal times and equal
/// feedback the lines hold the same samples for ever whatever else is set. 0 and 1 is the
/// extreme case of that, not an escape from it. Parameters cannot see this; samples can,
/// so this renders.
#[test]
fn every_preset_measures_different_on_the_two_sides() {
    const SR: f32 = 48_000.0;

    for preset in PRESETS {
        let p = DelayParams::default();
        let recorder = Recorder::default();
        preset.apply(&p, &ParamSetter::new(&recorder));

        let mut delay = StereoDelay::new(SR, MAX_DELAY_SECS);
        delay_setting(&p).apply_to(&mut delay);

        // Mono in, which is what the plugin feeds both lines unless the source is stereo.
        let n = (SR * 3.0) as usize;
        let mut input = vec![0.0f32; n];
        input[0] = 1.0;
        let (mut l, mut r) = (vec![0.0f32; n], vec![0.0f32; n]);
        delay.process(&input, &input, &mut l, &mut r);

        let apart = l
            .iter()
            .zip(&r)
            .map(|(a, b)| (a - b).abs())
            .fold(0.0f32, f32::max);
        assert!(
            apart > 1e-3,
            "{} measures L == R from a mono source: a centred delay on a dual panel",
            preset.name
        );
    }
}

/// On a send the levels are the send's: a preset neither writes Mix nor loses its name for
/// leaving it where the send put it.
#[test]
fn in_send_a_preset_leaves_mix_and_gain_alone() {
    let p = DelayParams::default();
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
