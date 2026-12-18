//! The front end's tests, in their own file so the module stays readable.
//!
//! Still `#[cfg(test)] mod tests` inside the module they test, which is the convention,
//! a separate file is not a separate `tests/` directory.

use crate::editor::SCOPE_POINTS;
use crate::presets::Recorder;
use crate::units::{Medium, MEDIA};
use dsp_core::controls::character::Flavour;
use dsp_core::primitives::delay::ModMapping;
use nice_plug::params::InternalParamMut;

use super::sweep::SCOPE_MIN_HALF;
use nice_plug::prelude::*;

use super::params::*;
use super::*;
use dsp_core::primitives::multitap::MAX_TAPS;
use dsp_core::StereoDelay;

/// A plain one-voice sweep, so each test below changes exactly the one thing it is
/// about.
fn setting() -> SweepSetting {
    SweepSetting {
        centre_ms: 14.0,
        rate_hz: 0.8,
        shape: 0.0,
        skew: 0.0,
        bias: 0.0,
        jitter: 0.0,
        mapping: ModMapping::Linear,
        spine: Medium::Clean.spine(0.0),
        voices: [
            (1.0, 0.0, 0.11, 0.0),
            (0.0, 0.0, 0.0, 0.0),
            (0.0, 0.0, 0.0, 0.0),
            (0.0, 0.0, 0.0, 0.0),
        ],
    }
}

/// How far a drawn voice reaches either side of the resting time.
fn excursion(trace: &SweepTrace, voice: usize) -> (f32, f32) {
    let row = &trace.voices[voice];
    let up = row.iter().fold(f32::MIN, |a, &b| a.max(b)) - trace.centre_ms;
    let down = trace.centre_ms - row.iter().fold(f32::MAX, |a, &b| a.min(b));
    (up, down)
}

/// The front end carries the sweep's parameters and none of the cascade's: the phaser
/// took those with it, ids and all. The crossfade is gone too, a Mix knob beside a
/// dry level would be two answers to one question.
#[test]
fn the_modulation_front_end_owns_only_what_it_uses() {
    let params = ModulationParams::default();
    let ids: Vec<String> = Params::param_map(&params)
        .into_iter()
        .map(|(id, _, _)| id)
        .collect();

    let mut expected = vec![
        "swtime", "swrate", "swsync", "swdiv", "swfb", "swflav", "swchar", "swmorph", "swskew",
        "swbias", "swjit", "swhp", "swlp", "drylvl", "drypan", "v1lvl", "v1pan", "v1dep", "v1pha",
        "v2lvl", "v2pan", "v2dep", "v2pha", "v3lvl", "v3pan", "v3dep", "v3pha", "v4lvl", "v4pan",
        "v4dep", "v4pha", "outgain",
    ];
    expected.sort_unstable();
    let mut got: Vec<&str> = ids.iter().map(String::as_str).collect();
    got.sort_unstable();
    assert_eq!(got, expected, "the modulation front end's parameters");

    for id in [
        "phnotch", "phcentre", "phdepth", "swmix", "swsprd", "swvoice",
    ] {
        assert!(!got.contains(&id), "{id} is still here");
    }
}

/// No voice can ask the read pointer for a position it does not have, which is the
/// whole reason depth is a share and not a figure in milliseconds.
#[test]
fn the_deepest_voice_still_leaves_the_delay_a_delay() {
    let p = ModulationParams::default();
    for (_, _, depth, _) in p.voices() {
        let deepest = depth.preview_plain(1.0);
        assert!(deepest <= MAX_DEPTH_SHARE, "depth reaches {deepest}");
        assert!(
            deepest < 1.0,
            "a sweep as deep as its centre reaches zero, and {deepest} does"
        );
    }
}

/// What goes round the loop sweeps at the deepest voice's depth, so no voice reaches
/// somewhere the feedback never went, and each voice's share is taken against that,
/// so every one of them still lands where its own knob says.
#[test]
fn the_loop_sweeps_at_the_deepest_voice_and_the_rest_are_shares_of_it() {
    let mut s = setting();
    s.voices = [
        (1.0, -1.0, 0.1, 0.0),
        (1.0, 1.0, 0.4, 0.5),
        (1.0, 0.0, 0.2, 0.25),
        (0.0, 0.0, 0.0, 0.0),
    ];
    let base = s.base_depth_ms();
    assert!(
        (base - 14.0 * 0.4).abs() < 1e-5,
        "the loop follows {base} and not the deepest voice"
    );

    let (taps, used) = s.taps();
    assert_eq!(used, 3, "a trailing silent voice is still being read");
    for (i, want) in [0.25f32, 1.0, 0.5].iter().enumerate() {
        let got = taps[i].depth_scale;
        assert!(
            (got - want).abs() < 1e-5,
            "voice {i} is {got}, wanted {want}"
        );
    }
    for (i, (_, _, depth, _)) in s.voices.iter().enumerate() {
        let reached = base * taps[i].depth_scale;
        assert!(
            (reached - s.centre_ms * depth).abs() < 1e-4,
            "voice {i} reaches {reached} where its own knob asks {}",
            s.centre_ms * depth
        );
    }
}

/// A delay nobody is sweeping is a delay that does not move, rather than a division by
/// a depth of zero.
#[test]
fn every_voice_still_is_a_delay_that_does_not_move() {
    let mut s = setting();
    for v in s.voices.iter_mut() {
        v.2 = 0.0;
    }
    assert_eq!(s.base_depth_ms(), 0.0);
    let (taps, _) = s.taps();
    for tap in taps {
        assert!(tap.depth_scale.is_finite(), "a still voice divided by zero");
    }
    let trace = sweep_trace(&s);
    assert!(trace.voices[0].iter().all(|&v| v == s.centre_ms));
    assert!(trace.high_ms > trace.low_ms, "the window closed on itself");
}

/// A voice at no level is a voice that is off, and off means out of the picture too:
/// the scope draws what is heard. Silent voices before a live one keep their place,
/// or voice three would be heard with voice two's phase.
#[test]
fn a_voice_at_no_level_is_off_and_is_not_drawn() {
    let mut s = setting();
    s.voices[1] = (0.0, 1.0, 0.4, 0.5);
    assert_eq!(sweep_trace(&s).voices.len(), 1, "a silent voice was drawn");

    s.voices[1].0 = 0.5;
    assert_eq!(
        sweep_trace(&s).voices.len(),
        2,
        "a live voice was not drawn"
    );

    let mut gapped = setting();
    gapped.voices[0] = (0.0, 0.0, 0.1, 0.0);
    gapped.voices[2] = (1.0, 0.0, 0.1, 0.5);
    let (taps, used) = gapped.taps();
    assert_eq!(used, 3);
    assert_eq!(taps[2].phase_turns, 0.5, "voice three moved down the array");
}

/// The panel greys a silent voice's Depth, so the depth must do nothing: the loop
/// follows the deepest voice that is heard, and a deeper silent one does not move it.
#[test]
fn a_silent_voice_does_not_sweep_the_loop() {
    let mut s = setting();
    let heard = s.base_depth_ms();
    s.voices[1] = (0.0, 0.0, 0.4, 0.5);
    assert_eq!(
        s.base_depth_ms(),
        heard,
        "a silent voice's depth moved the loop"
    );
    s.voices[1].0 = 0.5;
    assert!(s.base_depth_ms() > heard, "a heard voice's depth did not");
}

/// The trace covers one whole cycle, so the curve closes rather than ending wherever
/// the point count happened to land.
#[test]
fn the_trace_closes_where_it_started() {
    for shape in [-1.0, 0.0, 1.0] {
        let trace = sweep_trace(&SweepSetting { shape, ..setting() });
        let row = &trace.voices[0];
        assert_eq!(row.len(), SCOPE_POINTS + 1, "shape {shape}");
        assert!(
            (row[0] - row[SCOPE_POINTS]).abs() < 1e-4,
            "shape {shape} ends at {} having started at {}",
            row[SCOPE_POINTS],
            row[0]
        );
    }
}

/// Depth is visible as height, and the window has two regimes rather than one.
///
/// Under the floor the box holds still and the curve grows inside it, which is the
/// whole point of having a floor: an auto-ranged box would draw every depth the same
/// size. Past the floor the box follows, because a curve that grew past its frame
/// would read as clipping.
#[test]
fn a_deeper_sweep_draws_a_taller_curve_and_only_then_a_taller_window() {
    let trace = |depth: f32| {
        let mut s = setting();
        s.voices[0].2 = depth;
        sweep_trace(&s)
    };
    let (shallow, deeper) = (trace(SCOPE_MIN_HALF * 0.2), trace(SCOPE_MIN_HALF * 0.6));
    assert!(
        excursion(&deeper, 0).0 > excursion(&shallow, 0).0 * 2.0,
        "the curve did not grow"
    );
    assert_eq!(
        (shallow.low_ms, shallow.high_ms),
        (deeper.low_ms, deeper.high_ms),
        "the window moved while both sweeps still fit inside it"
    );

    let past = trace(SCOPE_MIN_HALF * 1.6);
    assert!(past.high_ms > deeper.high_ms, "the window did not follow");
    assert!(
        excursion(&past, 0).0 <= past.high_ms - past.centre_ms + 1e-4,
        "the curve left the box"
    );
}

/// The asymmetry a bucket brigade has is the thing the BBD flavour is for, and the
/// picture is where it can be seen: the clock sweep reaches further out than in, and
/// the linear one reaches equally both ways.
#[test]
fn the_clock_mapping_leans_the_curve_the_way_a_bucket_brigade_does() {
    let (up, down) = excursion(&sweep_trace(&setting()), 0);
    assert!(
        (up - down).abs() < 1e-3,
        "linear leans: {up} out, {down} in"
    );

    let mut s = setting();
    s.mapping = ModMapping::Clock;
    s.voices[0].2 = 0.35;
    let clock = sweep_trace(&s);
    let (up, down) = excursion(&clock, 0);
    assert!(up > down * 1.2, "clock should lean: {up} out, {down} in");
    assert!(
        clock.high_ms - clock.centre_ms >= clock.centre_ms - clock.low_ms,
        "the window recentred and hid the lean"
    );
}

/// Clean is the absence of a medium, so it has to measure as one: whatever flavour
/// stands in behind it must contribute nothing, and it must sweep in delay space
/// rather than in a bucket brigade's clock space.
#[test]
fn clean_is_no_medium_at_all() {
    assert!(Medium::Clean.to_core().is_none());
    assert_eq!(Medium::Clean.mapping(), ModMapping::Linear);
    assert_eq!(Medium::Bbd.mapping(), ModMapping::Clock);

    let s = sweep_setting(&ModulationParams::default());
    assert_eq!(s.spine.amount(), 0.0, "Clean brought a medium with it");
    assert_eq!(s.spine.settings().mod_depth_ms, 0.0, "Clean added wow");

    // And it stays clean however far Character is wound, or the knob would be doing
    // something on a setting that says there is nothing for it to do.
    assert_eq!(Medium::Clean.spine(1.0).amount(), 0.0);
}

/// The shape axis reaches the picture, and reaches it as a shape rather than as a
/// scale: a square spends most of the cycle at one end or the other, a triangle spends
/// none of it there, and the sine is in between. Counting where the curve sits is what
/// separates the three; their heights are the same.
#[test]
fn the_shape_axis_changes_where_the_curve_spends_its_time() {
    let at_the_ends = |shape: f32| {
        let trace = sweep_trace(&SweepSetting { shape, ..setting() });
        let (up, _) = excursion(&trace, 0);
        trace.voices[0]
            .iter()
            .filter(|&&v| (v - trace.centre_ms).abs() > up * 0.9)
            .count()
    };
    let (triangle, sine, square) = (at_the_ends(-1.0), at_the_ends(0.0), at_the_ends(1.0));
    assert!(
        triangle < sine && sine < square,
        "triangle {triangle}, sine {sine}, square {square}"
    );
}

/// Jitter is drawn, and drawn inside the excursion rather than on top of it: it is a
/// blend into the sweep and the picture has to say so, or the Jitter knob reads as
/// something that makes the sweep deeper.
#[test]
fn jitter_wanders_inside_the_curve_it_replaces() {
    let plain = sweep_trace(&setting());
    let jittered = sweep_trace(&SweepSetting {
        jitter: 0.5,
        ..setting()
    });

    let (up, down) = excursion(&jittered, 0);
    let (plain_up, _) = excursion(&plain, 0);
    assert!(
        up <= plain_up + 1e-4 && down <= plain_up + 1e-4,
        "jitter reached past the sweep: {up} out, {down} in, against {plain_up}"
    );
    assert!(
        jittered.voices[0]
            .iter()
            .zip(plain.voices[0].iter())
            .any(|(a, b)| (a - b).abs() > 1e-4),
        "jitter changed nothing"
    );
}

/// Every preset asks for values its own controls can actually take.
///
/// A figure outside a parameter's range is not an error: the host clamps it, quietly,
/// and the preset then sounds like something nobody wrote. The ranges are the only
/// place that knows, so this asks them rather than repeating the numbers.
#[test]
fn every_preset_sets_values_its_own_controls_can_reach() {
    let p = ModulationParams::default();
    let within = |what: &str, preset: &str, param: &FloatParam, v: f32| {
        let (lo, hi) = (param.preview_plain(0.0), param.preview_plain(1.0));
        assert!(
            v >= lo && v <= hi,
            "{preset}'s {what} is {v}, outside {lo}..={hi}"
        );
    };
    for preset in PRESETS {
        let n = preset.name;
        within("Delay Time", n, &p.sweep_time, preset.time_ms);
        within("Rate", n, &p.sweep_rate, preset.rate_hz);
        within("Feedback", n, &p.sweep_feedback, preset.feedback);
        within("Character", n, &p.character, preset.character);
        within("Shape", n, &p.sweep_shape, preset.shape);
        within("Skew", n, &p.sweep_skew, preset.skew);
        within("Bias", n, &p.sweep_bias, preset.bias);
        within("Jitter", n, &p.sweep_jitter, preset.jitter);
        within("Wet HPF", n, &p.wet_hp, preset.hp_hz);
        within("Wet LPF", n, &p.wet_lp, preset.lp_hz);
        within("Dry", n, &p.dry_level, preset.dry_level);
        within("Bal", n, &p.dry_pan, preset.dry_pan);
        for ((level, pan, depth, phase), v) in p.voices().into_iter().zip(preset.voices.iter()) {
            within("a level", n, level, v.level);
            within("a pan", n, pan, v.pan);
            within("a depth", n, depth, v.depth);
            within("a phase", n, phase, v.phase);
        }
    }
}

/// Every preset is audible. One with nothing turned up is a name that loads silence,
/// which no amount of reading the table would reveal.
#[test]
fn every_preset_makes_a_sound() {
    for preset in PRESETS {
        let heard: f32 = preset.voices.iter().map(|v| v.level).sum::<f32>() + preset.dry_level;
        assert!(heard > 0.0, "{} loads silence", preset.name);
        assert!(
            preset.voices.iter().any(|v| v.level > 0.0),
            "{} is the dry on its own",
            preset.name
        );
    }
}

/// No two presets are the same sound.
///
/// The same rule `--regions` holds the landmarks to: a name is only worth having if
/// what it names measures differently from its neighbours. Read off the trace rather
/// than off the fields, so two presets differing only in something inaudible would
/// still fail, which is the point.
#[test]
fn no_two_presets_draw_the_same_sweep() {
    let traces: Vec<(&str, SweepTrace)> = PRESETS
        .iter()
        .map(|preset| (preset.name, sweep_trace(&preset.sweep())))
        .collect();

    for (i, (a_name, a)) in traces.iter().enumerate() {
        for (b_name, b) in traces.iter().skip(i + 1) {
            let same_window = (a.high_ms - b.high_ms).abs() < 1e-3
                && (a.low_ms - b.low_ms).abs() < 1e-3
                && (a.cycle_ms - b.cycle_ms).abs() < 1e-3;
            let same_voices = a.voices.len() == b.voices.len()
                && a.voices
                    .iter()
                    .zip(b.voices.iter())
                    .all(|(x, y)| x.iter().zip(y.iter()).all(|(p, q)| (p - q).abs() < 1e-4));
            assert!(
                !(same_window && same_voices),
                "{a_name} and {b_name} are the same sweep"
            );
        }
    }
}

/// Names are what the list is navigated by, so two the same is a list with a hole in
/// it: the second is unreachable.
#[test]
fn every_preset_has_a_name_and_a_note_of_its_own() {
    let mut names: Vec<&str> = PRESETS.iter().map(|p| p.name).collect();
    let count = names.len();
    names.sort_unstable();
    names.dedup();
    assert_eq!(names.len(), count, "two presets share a name");
    for preset in PRESETS {
        assert!(!preset.note.is_empty(), "{} has no note", preset.name);
    }
}

/// Put a preset's own declared values straight into the parameters.
///
/// `Preset::apply` goes through a `ParamSetter`, which needs a host. This writes the same
/// values directly, which is what lets a test ask whether they read back.
///
/// # Safety
///
/// `_internal_set_plain_value` is unsafe because a host has to be told that a parameter
/// moved. There is no host here and nothing is listening, so there is nothing to tell.
fn write_preset(p: &ModulationParams, preset: &Preset) {
    unsafe {
        p.flavour._internal_set_plain_value(preset.flavour);
        p.sweep_time._internal_set_plain_value(preset.time_ms);
        p.sweep_rate._internal_set_plain_value(preset.rate_hz);
        p.sweep_feedback._internal_set_plain_value(preset.feedback);
        p.character._internal_set_plain_value(preset.character);
        p.sweep_shape._internal_set_plain_value(preset.shape);
        p.sweep_skew._internal_set_plain_value(preset.skew);
        p.sweep_bias._internal_set_plain_value(preset.bias);
        p.sweep_jitter._internal_set_plain_value(preset.jitter);
        p.wet_hp._internal_set_plain_value(preset.hp_hz);
        p.wet_lp._internal_set_plain_value(preset.lp_hz);
        p.dry_level._internal_set_plain_value(preset.dry_level);
        p.dry_pan._internal_set_plain_value(preset.dry_pan);
        for ((level, pan, depth, phase), want) in p.voices().iter().zip(preset.voices.iter()) {
            level._internal_set_plain_value(want.level);
            pan._internal_set_plain_value(want.pan);
            depth._internal_set_plain_value(want.depth);
            phase._internal_set_plain_value(want.phase);
        }
    }
}

/// Every preset reads back as itself, through whatever its parameters' ranges do.
///
/// The check the picker's name rests on is a comparison against the preset's own figures,
/// so a range whose round trip through normalisation loses more than the tolerance allows
/// would show a preset that clears its own name the instant it is loaded. This is the test
/// that no range does.
#[test]
fn every_preset_reads_back_as_itself() {
    for preset in PRESETS {
        let p = ModulationParams::default();
        write_preset(&p, preset);
        assert!(
            preset.still_applies(&p),
            "{} does not read back as itself",
            preset.name
        );
    }
}

/// Moving any one control the preset set takes its name out of the picker.
///
/// One at a time, and every one of them: a control left out of the comparison is a control
/// that can be moved while the picker still claims the preset is loaded.
#[test]
fn moving_any_control_a_preset_set_clears_its_name() {
    /// One control, and a way to move it somewhere its own range certainly reaches.
    type Nudge = (&'static str, fn(&ModulationParams));

    let nudges: [Nudge; 13] = [
        ("flavour", |p| unsafe {
            let other = match p.flavour.value() {
                Medium::Tape => Medium::Clean,
                _ => Medium::Tape,
            };
            p.flavour._internal_set_plain_value(other);
        }),
        ("time", |p| unsafe {
            p.sweep_time._internal_set_normalized_value(0.77);
        }),
        ("rate", |p| unsafe {
            p.sweep_rate._internal_set_normalized_value(0.77);
        }),
        ("feedback", |p| unsafe {
            p.sweep_feedback._internal_set_normalized_value(0.77);
        }),
        ("character", |p| unsafe {
            p.character._internal_set_normalized_value(0.77);
        }),
        ("shape", |p| unsafe {
            p.sweep_shape._internal_set_normalized_value(0.77);
        }),
        ("skew", |p| unsafe {
            p.sweep_skew._internal_set_normalized_value(0.77);
        }),
        ("bias", |p| unsafe {
            p.sweep_bias._internal_set_normalized_value(0.77);
        }),
        ("jitter", |p| unsafe {
            p.sweep_jitter._internal_set_normalized_value(0.77);
        }),
        ("wet hp", |p| unsafe {
            p.wet_hp._internal_set_normalized_value(0.77);
        }),
        ("wet lp", |p| unsafe {
            p.wet_lp._internal_set_normalized_value(0.77);
        }),
        ("dry level", |p| unsafe {
            p.dry_level._internal_set_normalized_value(0.77);
        }),
        ("dry pan", |p| unsafe {
            p.dry_pan._internal_set_normalized_value(0.77);
        }),
    ];

    for preset in PRESETS {
        for (what, nudge) in &nudges {
            let p = ModulationParams::default();
            write_preset(&p, preset);
            nudge(&p);
            assert!(
                !preset.still_applies(&p),
                "{}: moving {what} left the preset's name in the picker",
                preset.name
            );
        }
        // And the voices, which are four controls apiece and the bulk of a preset.
        for voice in 0..MAX_TAPS {
            for control in 0..4 {
                let p = ModulationParams::default();
                write_preset(&p, preset);
                let (level, pan, depth, phase) = p.voices()[voice];
                unsafe {
                    match control {
                        0 => level._internal_set_normalized_value(0.77),
                        1 => pan._internal_set_normalized_value(0.77),
                        2 => depth._internal_set_normalized_value(0.77),
                        _ => phase._internal_set_normalized_value(0.77),
                    };
                }
                assert!(
                    !preset.still_applies(&p),
                    "{}: moving voice {} control {control} left its name in the picker",
                    preset.name,
                    voice + 1
                );
            }
        }
    }
}

/// Run a sweep as `process` would configure it, and return the left wet output.
///
/// The configuration comes from `configure`, the same function the audio path calls, so
/// this measures the engine the plugin builds rather than one that resembles it. The
/// medium's output filter is not here: it lives in the plugin's own state, and the claim
/// below is about the character blocks.
fn wet(flavour: Medium, character: f32, feedback: f32) -> Vec<f32> {
    let sr = 48_000.0;
    let mut s = setting();
    s.spine = flavour.spine(character);
    s.mapping = flavour.mapping();

    let mut d = StereoDelay::new(sr, 1.0);
    configure(&mut d, &s, feedback);

    let total = (sr * 0.1) as usize;
    let mut seed = 0x9e3779b9u32;
    let mut input = vec![0.0f32; total];
    for v in input.iter_mut() {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        *v = ((seed >> 8) as f32 / 8388608.0 - 1.0) * 0.5;
    }
    let mut out = Vec::with_capacity(total);
    let (mut ol, mut or_) = (vec![0.0f32; 256], vec![0.0f32; 256]);
    for chunk in input.chunks(256) {
        let n = chunk.len();
        d.process(chunk, chunk, &mut ol[..n], &mut or_[..n]);
        out.extend_from_slice(&ol[..n]);
    }
    out
}

fn furthest_apart(a: &[f32], b: &[f32]) -> f32 {
    a.iter()
        .zip(b)
        .map(|(x, y)| (x - y).abs())
        .fold(0.0, f32::max)
}

/// A medium changes what a voice sounds like, at no feedback at all.
///
/// This is the claim the placement decision in `configure` exists for. It failed before
/// that decision: the blocks were in the feedback path, a chorus has no feedback, and so
/// Flavour and Character were inaudible on every preset but the two flanges. Each flavour
/// is checked on its own, because one of them being audible would otherwise hide the rest.
#[test]
fn every_medium_is_audible_with_the_feedback_at_zero() {
    let clean = wet(Medium::Clean, 0.0, 0.0);
    for flavour in [Medium::Bbd, Medium::Dig, Medium::Tape] {
        let coloured = wet(flavour, 1.0, 0.0);
        assert!(
            furthest_apart(&clean, &coloured) > 0.01,
            "{flavour:?} at full character sounds exactly like Clean"
        );
    }
}

/// Turning Character up changes the sound, and Clean is the one flavour it cannot.
///
/// Clean is no medium at all, so its Character knob has nothing to drive, which is why
/// the panel greys it out. The two ends of the knob have to agree, or the grey-out would
/// be hiding a control that still did something.
#[test]
fn character_moves_a_medium_and_does_nothing_at_all_on_clean() {
    let quiet = wet(Medium::Clean, 0.0, 0.0);
    let loud = wet(Medium::Clean, 1.0, 0.0);
    assert_eq!(
        furthest_apart(&quiet, &loud),
        0.0,
        "Character moved something on Clean, which has no medium to move"
    );

    for flavour in [Medium::Bbd, Medium::Dig, Medium::Tape] {
        let low = wet(flavour, 0.1, 0.0);
        let high = wet(flavour, 1.0, 0.0);
        assert!(
            furthest_apart(&low, &high) > 0.01,
            "{flavour:?} sounds the same at either end of Character"
        );
    }
}

/// Every flavour the panel offers reaches a core flavour, and Clean reaches none.
///
/// The check that was missing. The core grew Tube and SolidState and this panel went on
/// offering four, which nothing here noticed: the tremolo had this test and the sweep did
/// not, so the two sets drifted apart in the one direction no one looks.
#[test]
fn the_panel_offers_every_flavour_the_core_has_and_one_that_is_not_one() {
    let reached: Vec<Flavour> = MEDIA.iter().filter_map(|f| f.to_core()).collect();
    for flavour in Flavour::ALL {
        assert!(
            reached.contains(&flavour),
            "{flavour:?} is not on the panel"
        );
    }
    assert_eq!(reached.len(), Flavour::ALL.len(), "a flavour twice over");
    assert_eq!(MEDIA.len(), Medium::variants().len(), "MEDIA is incomplete");
    assert_eq!(Medium::Clean.to_core(), None);
}

/// Only the bucket brigade modulates a clock.
///
/// The two amplifiers are stages, not media: neither has a clock to push around, so the
/// sweep lands on the delay time the way it does with no medium at all.
#[test]
fn the_amplifier_flavours_sweep_the_way_a_clean_path_does() {
    for flavour in [Medium::Tube, Medium::Solid] {
        assert_eq!(
            flavour.mapping(),
            Medium::Clean.mapping(),
            "{flavour:?} modulates something a stage does not have"
        );
    }
    assert_ne!(Medium::Bbd.mapping(), Medium::Clean.mapping());
}

/// A preset states its rate in hertz, so loading one takes the Rate knob back from Sync.
///
/// Left on, the division decides the rate and the preset's own figure reaches nothing,
/// while `knob_switched` draws the division in that cell, so the control holding the
/// figure is not even on the panel to disagree with. A chorus and a flange are told apart
/// by their speed, so this is not a detail of presentation.
///
/// This calls the real `apply` through [`Recorder`] rather than re-declaring its writes,
/// which is the point: the gap this closes was in the list `apply` keeps, and a test that
/// kept its own copy of that list would have passed throughout.
#[test]
fn every_preset_takes_the_rate_knob_back_from_sync() {
    for preset in PRESETS {
        let p = ModulationParams::default();
        unsafe { p.sync._internal_set_plain_value(true) };

        let recorder = Recorder::default();
        preset.apply(&p, &ParamSetter::new(&recorder));

        assert!(
            recorder.wrote("Sweep Sync"),
            "{} leaves Sync wherever it found it",
            preset.name
        );
        assert!(!p.sync.value(), "{} loads synced", preset.name);
        assert!(
            preset.still_applies(&p),
            "{} does not read back as itself",
            preset.name
        );

        // And the name goes the moment the division takes the rate back.
        unsafe { p.sync._internal_set_plain_value(true) };
        assert!(
            !preset.still_applies(&p),
            "{} still claims a synced patch",
            preset.name
        );
    }
}

/// Every control is either a preset's business or declared not to be.
///
/// Walks `param_map` rather than a list written here, so a control added later is a
/// failing test until someone says which it is (ADR-0018). Out Gain is the track's level
/// and not the patch's; Sweep Div is read only by a synced patch, which the test above
/// establishes no preset here loads.
#[test]
fn every_control_is_either_a_presets_business_or_declared_exempt() {
    const EXEMPT: [&str; 2] = ["Out Gain", "Sweep Div"];

    let p = ModulationParams::default();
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

/// Character is greyed on Clean, so a preset choosing Clean may not leave it turned up.
///
/// The panel disables the knob there because the medium it drives is not in the path, and
/// `character_moves_a_medium_and_does_nothing_at_all_on_clean` is the measurement. A preset
/// landing on Clean with Character up would be asking for a control nobody can see or move.
///
/// Only that direction. The tremolo's version of this also requires a chosen medium to be
/// turned up, which cannot hold here: a flavour carries a `mapping` as well as a `spine`,
/// so Chorus takes Dig for how it scales the sweep and wants none of its grit. On the
/// tremolo a medium is the amplifier and nothing else, which is why the converse is fair
/// there and not here.
#[test]
fn a_preset_on_clean_leaves_character_alone() {
    for preset in PRESETS {
        if preset.flavour == Medium::Clean {
            assert_eq!(preset.character, 0.0, "{} drives nothing", preset.name);
        }
    }
}

/// A hard-panned voice arrives at twice the level a hard-panned dry does, from a mono
/// source, and `Split Ensemble` is the preset where that is audible as a balance.
///
/// A voice is one read of one line summed from **both** input channels and then placed by
/// hand, `set_tap_spread(1.0)`, which is what lets a mono source hear a panned voice at
/// all. The dry is panned by the same law but carries one channel. So a voice and a dry
/// sent to opposite corners at the same level are 6 dB apart, and the voice is the loud
/// one. Every other preset spreads its voices against a centred dry, where the doubling
/// reads as width rather than as a level; this one is the case that shows it.
///
/// Measured with the medium clean, because the character stage is what the plugin's own
/// output filters are there to tame and this is a statement about the summing, not about
/// a bucket brigade.
#[test]
fn a_hard_panned_voice_arrives_at_twice_a_hard_panned_dry() {
    const SR: f32 = 48_000.0;
    const BLOCK: usize = 512;

    let p = ModulationParams::default();
    let recorder = Recorder::default();
    PRESETS
        .iter()
        .find(|p| p.name == "Split Ensemble")
        .expect("the preset is in the list")
        .apply(&p, &ParamSetter::new(&recorder));

    unsafe {
        // Clean medium, and still, so the figure is the summing and nothing else.
        p.character._internal_set_plain_value(0.0);
        p.v1_depth._internal_set_plain_value(0.0);
        p.v1_level._internal_set_plain_value(1.0);
    }

    let mut sweep = dsp_core::StereoDelay::new(SR, 0.5);
    super::params::configure(&mut sweep, &super::sweep_setting(&p), 0.0);

    let n = (SR * 0.5) as usize;
    let mut sig = vec![0.0f32; n];
    for (i, s) in sig.iter_mut().enumerate() {
        *s = (i as f32 * 220.0 * std::f32::consts::TAU / SR).sin();
    }
    let (mut wl, mut wr) = (vec![0.0f32; n], vec![0.0f32; n]);
    for (i, o) in sig
        .chunks(BLOCK)
        .zip(wl.chunks_mut(BLOCK).zip(wr.chunks_mut(BLOCK)))
    {
        sweep.process(i, i, o.0, o.1);
    }

    // Past the 6.5 ms read, so the line is full and the figure is steady state.
    let settled = (SR * 0.1) as usize;
    let peak = |v: &[f32]| v[settled..].iter().fold(0.0f32, |m, x| m.max(x.abs()));
    let ratio = peak(&wl) / peak(&sig);

    assert!(
        (ratio - 2.0).abs() < 0.05,
        "a hard-panned voice arrives at {ratio:.3}x a mono source, not the 2x the pan law \
         and the double sum give it — if this moved, Split Ensemble's half level is stale"
    );
    assert!(peak(&wr) < 1e-3, "a voice at hard left reaches the right");
}

/// No preset can run away, and none has a gain its own controls cannot explain.
///
/// This exists because a bench harness said the BBD character stage grew without bound on
/// broadband input, 76x, then 99x, then 170x as the harness was corrected, and the
/// figure was wrong every time. The chain was being rebuilt by hand outside `configure`,
/// and the first version handed the whole two-second buffer to `process` as one block,
/// which ramps a clock-space sweep linearly across a full second. Nothing in the component
/// did it.
///
/// So the guard runs the **real** `configure`, over every preset, at three levels three
/// decades apart and three block sizes. Growth between the halves is the runaway check and
/// is the tight one. The peak bound is loose on purpose: `Jet Flange` legitimately reaches
/// six times its input, which is a resonant flanger doing what a resonant flanger does, and
/// it holds that gain rather than building on it, the figures scale with the input to
/// three figures across two decades.
#[test]
fn no_preset_runs_away_or_finds_a_gain_its_controls_cannot_explain() {
    const SR: f32 = 48_000.0;
    let rms = |v: &[f32]| (v.iter().map(|x| x * x).sum::<f32>() / v.len() as f32).sqrt();

    for preset in PRESETS {
        for level in [1.0f32, 0.125, 0.01] {
            for block in [512usize, 64, 4096] {
                let p = ModulationParams::default();
                let recorder = Recorder::default();
                preset.apply(&p, &ParamSetter::new(&recorder));
                let mut d = dsp_core::StereoDelay::new(SR, 0.5);
                super::params::configure(
                    &mut d,
                    &super::sweep_setting(&p),
                    p.sweep_feedback.value(),
                );

                let n = (SR * 2.0) as usize;
                let mut seed = 0x9E37_79B9u32;
                let mut sig = vec![0.0f32; n];
                for v in sig.iter_mut() {
                    seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                    *v = ((seed >> 8) as f32 / 8_388_608.0 - 1.0) * level;
                }
                let (mut l, mut r) = (vec![0.0f32; n], vec![0.0f32; n]);
                for (i, o) in sig
                    .chunks(block)
                    .zip(l.chunks_mut(block).zip(r.chunks_mut(block)))
                {
                    d.process(i, i, o.0, o.1);
                }

                let peak = l.iter().fold(0.0f32, |m, x| m.max(x.abs()));
                let growth = rms(&l[n / 2..]) / rms(&l[..n / 2]).max(1e-30);
                let what = format!("{} at level {level} in blocks of {block}", preset.name);
                assert!(
                    growth < 1.1,
                    "{what} is still building after two seconds: {growth:.3}x between halves"
                );
                assert!(
                    peak < level * 12.0,
                    "{what} reaches {peak:.3} from an input of {level}"
                );
            }
        }
    }
}

/// On a send the levels are the send's: a preset neither writes Dry nor loses its name for
/// leaving it where the send put it.
#[test]
fn in_send_a_preset_leaves_dry_and_gain_alone() {
    let p = ModulationParams::default();
    let send = crate::params::SendTargets {
        mix: None,
        gain: &p.output_gain,
        dry: Some(&p.dry_level),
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
