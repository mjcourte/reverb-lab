use nice_plug::params::InternalParamMut;

use nice_plug::prelude::*;

use super::params::*;
use super::*;
use crate::editor::detune_trace;
use crate::presets::Recorder;
use dsp_core::{Micropitch, PitchSetting};

/// The front end carries the detuner's parameters and none of the engine's.
///
/// A front end that is a chain rather than a view owns exactly what it draws, so the list
/// is short and this is where a stray one would show up.
#[test]
fn the_micropitch_front_end_owns_only_what_it_uses() {
    let params = MicropitchParams::default();
    let ids: Vec<String> = params
        .param_map()
        .into_iter()
        .map(|(id, _, _)| id)
        .collect();

    let mut expected = vec![
        "pan1", "pan2", "cents1", "cents2", "dly1", "dly2", "lev1", "lev2", "mix", "outgain",
        "mdep", "mrate", "mshape", "mskew", "mbias", "mjit",
    ];
    expected.sort_unstable();
    let mut got: Vec<&str> = ids.iter().map(String::as_str).collect();
    got.sort_unstable();
    assert_eq!(got, expected, "the micropitch front end's parameters");
}

/// The detune starts where `dsp-core/src/effects/README.md` puts it, opposite on each side.
#[test]
fn the_detune_defaults_to_the_nine_cents_the_record_is_written_around() {
    let p = MicropitchParams::default();
    assert_eq!(p.voices.cents_1.default_plain_value(), -9.0);
    assert_eq!(p.voices.cents_2.default_plain_value(), 9.0);
    assert_eq!(p.voices.delay_1.default_plain_value(), 0.0);
    assert_eq!(p.voices.delay_2.default_plain_value(), 0.0);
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
///
/// Measured figures belong to `dsp-measure` and regenerate; a note that quoted one would
/// be a second copy that does not.
#[test]
fn no_preset_note_quotes_a_measured_figure() {
    for preset in PRESETS {
        let note = preset.note.to_ascii_lowercase();
        for bad in [" hz", "khz", " db", " ms", " oct", "%", " cents", "\u{a2}"] {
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
        let p = MicropitchParams::default();
        unsafe {
            p.voices.cents_1._internal_set_plain_value(preset.cents[0]);
            p.voices.cents_2._internal_set_plain_value(preset.cents[1]);
            p.voices
                .delay_1
                ._internal_set_plain_value(preset.delay_ms[0]);
            p.voices
                .delay_2
                ._internal_set_plain_value(preset.delay_ms[1]);
            p.voices.level_1._internal_set_plain_value(preset.level[0]);
            p.voices.level_2._internal_set_plain_value(preset.level[1]);
            p.voices.pan_1._internal_set_plain_value(preset.pan[0]);
            p.voices.pan_2._internal_set_plain_value(preset.pan[1]);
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
///
/// A preset asking for more than a control offers would be silently clamped, and the
/// name it carries would then describe a setting the plugin cannot reach.
#[test]
fn every_preset_sits_inside_the_controls_own_ranges() {
    let p = MicropitchParams::default();
    let within = |param: &FloatParam, v: f32, what: &str, name: &str| {
        let (lo, hi) = (param.preview_plain(0.0), param.preview_plain(1.0));
        assert!(
            v >= lo.min(hi) && v <= lo.max(hi),
            "{name} asks for {v} {what}, outside {lo}..{hi}"
        );
    };
    for preset in PRESETS {
        within(&p.voices.cents_1, preset.cents[0], "on V1", preset.name);
        within(&p.voices.cents_2, preset.cents[1], "on V2", preset.name);
        within(
            &p.voices.delay_1,
            preset.delay_ms[0],
            "of V1 delay",
            preset.name,
        );
        within(
            &p.voices.delay_2,
            preset.delay_ms[1],
            "of V2 delay",
            preset.name,
        );
        within(
            &p.voices.level_1,
            preset.level[0],
            "of V1 level",
            preset.name,
        );
        within(
            &p.voices.level_2,
            preset.level[1],
            "of V2 level",
            preset.name,
        );
        within(&p.voices.pan_1, preset.pan[0], "of V1 pan", preset.name);
        within(&p.voices.pan_2, preset.pan[1], "of V2 pan", preset.name);
        within(&p.mix, preset.mix, "of mix", preset.name);
    }
}

/// The Wide Guitar setting is reachable, and it is the one that needed per-side everything.
///
/// It is the reason the component stopped pairing a lowering left with a raising right:
/// this leans the sharp side left and gives the two sides *different* offsets, one of them
/// none at all, which a fixed pairing cannot express.
///
/// Both offsets are short, and that is the correction this carries. It shipped at 275 and
/// 475 ms, which is two echoes rather than one wide player: past roughly 30 ms the ear
/// stops fusing a voice with the dry and starts counting it, and the patch this is named
/// for is a doubler.
#[test]
fn the_evh_setting_is_one_the_controls_can_reach() {
    let guitar = PRESETS
        .iter()
        .find(|p| p.name == "Wide Guitar")
        .expect("the Wide Guitar preset");
    assert_eq!(guitar.cents, [8.0, -8.0], "sharp left, flat right");
    assert_eq!(
        guitar.delay_ms,
        [0.0, 20.0],
        "one side on the dry, the other just behind"
    );
    assert!(
        guitar.delay_ms.iter().all(|d| *d < 30.0),
        "an offset past fusion makes this an echo patch rather than a doubler"
    );

    // And it arrives at the component intact rather than being clamped on the way.
    let mut m = Micropitch::new(48_000.0);
    configure(&mut m, &guitar.setting());
    assert_eq!(m.side_cents(0), 8.0);
    assert_eq!(m.side_cents(1), -8.0);
    assert!((m.delay_ms(0) - 0.0).abs() < 0.05, "{}", m.delay_ms(0));
    assert!((m.delay_ms(1) - 20.0).abs() < 0.05, "{}", m.delay_ms(1));
}

/// What a preset writes and what the audio reads are the same four numbers.
#[test]
fn the_panel_and_the_audio_are_handed_the_same_setting() {
    let p = MicropitchParams::default();
    let s = voice_setting(&p);
    assert_eq!(
        s.voices.cents,
        [p.voices.cents_1.value(), p.voices.cents_2.value()]
    );
    assert_eq!(
        s.voices.delay_ms,
        [p.voices.delay_1.value(), p.voices.delay_2.value()]
    );
    assert_eq!(
        s.voices.level,
        [p.voices.level_1.value(), p.voices.level_2.value()]
    );
    assert_eq!(
        s.voices.pan,
        [p.voices.pan_1.value(), p.voices.pan_2.value()]
    );
    assert_eq!(s.mix, p.mix.value());
}

/// Every voice brings a detune and a distance, and the count is the component's.
///
/// `VOICES` is what the panel lays out rows against and what a preset's tables are long
/// enough for, so a count that drifted from the component's own would be a voice with
/// controls and no signal path, or the reverse.
#[test]
fn every_voice_has_a_detune_and_a_distance() {
    let p = MicropitchParams::default();
    let s = voice_setting(&p);
    assert_eq!(s.voices.cents.len(), VOICES);
    assert_eq!(s.voices.delay_ms.len(), VOICES);
    for preset in PRESETS {
        assert_eq!(preset.cents.len(), VOICES, "{}", preset.name);
        assert_eq!(preset.delay_ms.len(), VOICES, "{}", preset.name);
        assert_eq!(preset.level.len(), VOICES, "{}", preset.name);
        assert_eq!(preset.pan.len(), VOICES, "{}", preset.name);
    }

    // And each one reaches the component at its own index rather than the first.
    let mut m = Micropitch::new(48_000.0);
    configure(
        &mut m,
        &VoiceSetting {
            voices: PitchSetting {
                cents: [4.0, -11.0],
                delay_ms: [20.0, 300.0],
                level: [1.0, 0.25],
                pan: [-0.5, 0.25],
                mod_depth: 0.0,
                mod_rate_hz: 0.3,
                mod_shape: 0.0,
                mod_skew: 0.0,
                mod_bias: 0.0,
                mod_jitter: 0.0,
            },
            mix: 1.0,
        },
    );
    assert_eq!(m.side_cents(0), 4.0);
    assert_eq!(m.side_cents(1), -11.0);
    assert!((m.delay_ms(0) - 20.0).abs() < 0.05);
    assert!((m.delay_ms(1) - 300.0).abs() < 0.05);
    assert_eq!(m.level(0), 1.0);
    assert_eq!(m.level(1), 0.25);
    assert_eq!(m.pan(0), -0.5);
    assert_eq!(m.pan(1), 0.25);
}

/// Every control is either a preset's business or declared not to be.
///
/// Walks `param_map` rather than a list written here, so a control added later is a
/// failing test until someone says which it is (ADR-0018). Out Gain is the only exemption:
/// it is where the player set their level and no preset here is about loudness.
///
/// This calls the real `apply` through [`Recorder`], so what it checks is the list the
/// code keeps rather than a copy of that list written beside it. The failure it guards is
/// a preset writing a control the panel does not draw, a setting nobody could get back to
/// by hand, with nothing to say it had moved.
#[test]
fn every_control_is_either_a_presets_business_or_declared_exempt() {
    // Shape, Skew, Bias and Jitter are the wobble's waveform rather than its size, which is the part a
    // preset has an opinion about: Depth and Rate are written.
    const EXEMPT: [&str; 5] = [
        "Out Gain",
        "Detune Shape",
        "Detune Skew",
        "Detune Bias",
        "Detune Jitter",
    ];

    let p = MicropitchParams::default();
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

/// The drift reaches the audio, and the picture is drawn from the same numbers.
///
/// Two claims that have to hold together. A depth that moved the picture and not the
/// component would be a widget drawing its own idea of the wobble, which is the failure
/// `detune_trace` is written against; a depth that moved the component and not the picture
/// would be a control with no readout. So this checks the trace's own travel against the
/// cents the preset asks for, and then that `configure` carries the same depth down.
#[test]
fn the_drift_reaches_both_the_audio_and_the_picture() {
    let guitar = PRESETS
        .iter()
        .find(|p| p.name == "Wide Guitar")
        .expect("the Wide Guitar preset");
    assert!(
        guitar.drift_cents > 0.0,
        "Wide Guitar is the patch that wants a drift"
    );

    let s = guitar.setting();
    let trace = detune_trace(&s.voices);
    for (voice, row) in trace.voices.iter().enumerate() {
        let lo = row.iter().fold(f32::MAX, |m, v| m.min(*v));
        let hi = row.iter().fold(f32::MIN, |m, v| m.max(*v));
        let (want_lo, want_hi) = (
            s.voices.cents[voice] - guitar.drift_cents,
            s.voices.cents[voice] + guitar.drift_cents,
        );
        assert!(
            (lo - want_lo).abs() < 0.05 && (hi - want_hi).abs() < 0.05,
            "voice {voice} is drawn travelling {lo}..{hi}, not {want_lo}..{want_hi}"
        );
    }

    // The picture shows the two in opposition, which is the part of the design a trace
    // drawn from one phase would quietly lose: both curves widening together draw a
    // pair that is one voice twice. Compared as magnitudes, so "wide" is the same
    // direction for a side leaning up and a side leaning down.
    let wide: Vec<Vec<f32>> = trace
        .voices
        .iter()
        .map(|r| r.iter().map(|c| c.abs()).collect())
        .collect();
    let mean = |v: &[f32]| v.iter().sum::<f32>() / v.len() as f32;
    let (m0, m1) = (mean(&wide[0]), mean(&wide[1]));
    let cov: f32 = wide[0]
        .iter()
        .zip(&wide[1])
        .map(|(a, b)| (a - m0) * (b - m1))
        .sum();
    assert!(
        cov < 0.0,
        "the picture draws the two sides widening together: {cov}"
    );

    // And the same depth arrives at the component rather than stopping at the picture.
    let mut m = Micropitch::new(48_000.0);
    configure(&mut m, &s);
    assert_eq!(m.detune_mod(), (guitar.drift_cents, guitar.drift_hz));
}

/// On a send the levels are the send's: a preset neither writes Mix nor loses its name for
/// leaving it where the send put it.
#[test]
fn in_send_a_preset_leaves_mix_and_gain_alone() {
    let p = MicropitchParams::default();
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
