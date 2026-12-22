//! What the Voicing must do, asked from outside it.

use nice_plug::prelude::*;

use super::params::*;
use super::*;
use crate::headless::Rig;
use crate::params::REACH;
use crate::presets::Recorder;
use crate::units::InputMode;

const RATE: f32 = 48_000.0;
const BLOCK: usize = 512;

/// Four intervals of three controls each, what the voices hear, the rooms they are heard
/// through, and the send's two levels.
///
/// The detector's own dials are deliberately not here (`params.rs` says why), so one
/// arriving later has to answer for itself in this list before it reaches the panel.
#[test]
fn the_voicing_front_end_owns_four_intervals_a_shape_an_input_its_rooms_and_two_levels() {
    let params = VoicingParams::default();
    let mut got: Vec<String> = params
        .param_map()
        .into_iter()
        .map(|(id, _, _)| id)
        .collect();
    got.sort_unstable();
    let mut expected: Vec<String> = (1..=4)
        .flat_map(|n| {
            [
                format!("vc{n}_st"),
                format!("vc{n}_lvl"),
                format!("vc{n}_pan"),
            ]
        })
        .chain(["input", "vcshape", "vcdecay", "vcdamp", "vcmix", "outgain"].map(String::from))
        .collect();
    expected.sort_unstable();
    assert_eq!(got, expected, "the voicing front end's parameters");
}

/// An interval steps in whole semitones, and prints a number it can read back.
#[test]
fn an_interval_is_whole_semitones_either_way() {
    let p = VoicingParams::default();
    for row in p.intervals() {
        assert_eq!(row.semitones.preview_plain(0.0), -REACH);
        assert_eq!(row.semitones.preview_plain(1.0), REACH);
        let near_a_fifth = row.semitones.preview_normalized(7.3);
        assert_eq!(row.semitones.preview_plain(near_a_fifth), 7.0);
    }
}

/// `seconds` of `hz` at a level of 0.3, through the Voicing with `set` applied, left side
/// only, as (input, output).
fn played(hz: f32, seconds: f32, set: &[(&str, f32)]) -> (Vec<f32>, Vec<f32>) {
    let mut rig = Rig::<BitShopVoicing>::new(RATE, BLOCK);
    for (id, plain) in set {
        rig.set(id, *plain);
    }
    let total = (seconds * RATE) as usize;
    let (mut input, mut output) = (Vec::new(), Vec::new());
    for start in (0..total).step_by(BLOCK) {
        let x: [f32; BLOCK] = std::array::from_fn(|k| {
            let t = (start + k) as f32 / RATE;
            0.3 * (std::f32::consts::TAU * hz * t).sin()
        });
        input.extend_from_slice(&x);
        output.extend_from_slice(rig.process(&x, &x).0);
    }
    (input, output)
}

/// The level of `hz` in `x`, by a single-bin correlation over the whole slice.
fn level_at(x: &[f32], hz: f32) -> f32 {
    let (mut re, mut im) = (0.0f64, 0.0f64);
    for (k, &v) in x.iter().enumerate() {
        let w = std::f64::consts::TAU * hz as f64 * k as f64 / RATE as f64;
        re += v as f64 * w.cos();
        im += v as f64 * w.sin();
    }
    (2.0 * (re * re + im * im).sqrt() / x.len() as f64) as f32
}

/// With Mix at nothing, what leaves is what arrived, to the sample.
///
/// Anything else would be the analysis or the rooms leaking into the path they are kept
/// beside.
#[test]
fn at_no_mix_it_is_a_wire() {
    let (input, output) = played(440.0, 1.0, &[("vcmix", 0.0)]);
    assert_eq!(input, output);
}

/// With every interval at zero, what leaves is the input at its share of the mix, to the
/// sample: the rooms hear nothing, so they add nothing.
#[test]
fn with_every_interval_off_only_the_dry_is_heard() {
    let mut set: Vec<(String, f32)> = (1..=4).map(|n| (format!("vc{n}_lvl"), 0.0)).collect();
    set.push(("vcmix".to_string(), 0.25));
    let set: Vec<(&str, f32)> = set.iter().map(|(id, v)| (id.as_str(), *v)).collect();
    let (input, output) = played(440.0, 1.0, &set);
    // The mix is smoothed, so it is judged once it has arrived.
    let settled = input.len() / 2;
    for (x, y) in input[settled..].iter().zip(&output[settled..]) {
        assert_eq!(*y, x * 0.75);
    }
}

/// An octave up, alone, puts its energy an octave up and leaves the note it came from.
///
/// Measured over the second half, once the detector has committed to the tone. Mix is at
/// full, so the input is gone and anything at the fundamental is the voices playing the
/// wrong pitch. Judged against the input, 0.3, rather than the octave: the rooms ring a
/// held note at a level that depends on its pitch, and their modulation leaves a trace of
/// everything 65 dB down.
#[test]
fn an_octave_up_sounds_an_octave_up() {
    let (_, output) = played(
        440.0,
        1.0,
        &[("vcmix", 1.0), ("vc1_st", 12.0), ("vc1_lvl", 1.0)],
    );
    let settled = &output[output.len() / 2..];
    let octave = level_at(settled, 880.0);
    let note = level_at(settled, 440.0);
    assert!(octave > 0.01, "the octave sounds at {octave}");
    assert!(
        note < 1e-3,
        "the note itself is left at {note} against {octave}"
    );
}

/// The voices are heard through the rooms and never dry, so after the note stops and the
/// voices have let go, the octave rings on for as long as the rooms' decay says.
///
/// The voices let go a detector's hold after the note, well under a second. Two seconds
/// on, a dry voice would be gone at either decay; through a ten-second room the octave is
/// still there, and through a third of a second it is not.
#[test]
fn the_voices_are_heard_only_through_the_rooms() {
    let after = |decay: f32| {
        let mut rig = Rig::<BitShopVoicing>::new(RATE, BLOCK);
        for (id, plain) in [
            ("vcmix", 1.0),
            ("vc1_st", 12.0),
            ("vc1_lvl", 1.0),
            ("vcdecay", decay),
        ] {
            rig.set(id, plain);
        }
        let (on, total) = (RATE as usize, 4 * RATE as usize);
        let mut out = Vec::new();
        for start in (0..total).step_by(BLOCK) {
            let x: [f32; BLOCK] = std::array::from_fn(|k| {
                let n = start + k;
                if n < on {
                    0.3 * (std::f32::consts::TAU * 440.0 * n as f32 / RATE).sin()
                } else {
                    0.0
                }
            });
            out.extend_from_slice(rig.process(&x, &x).0);
        }
        let from = 3 * RATE as usize;
        level_at(&out[from..from + RATE as usize / 2], 880.0)
    };
    let (short, long) = (after(0.3), after(10.0));
    assert!(
        long > 1e-3 && long > 100.0 * short,
        "two seconds after the note, the octave at {long} through a long room and {short} \
         through a short one"
    );
}

/// The octave of a note played on the left alone, through `set`, as (left, right) levels
/// over the second half, all wet so only the voices are measured.
fn octave_of_a_note_on_the_left(set: &[(&str, f32)]) -> (f32, f32) {
    let mut rig = Rig::<BitShopVoicing>::new(RATE, BLOCK);
    for (id, plain) in [("vcmix", 1.0), ("vc1_st", 12.0), ("vc1_lvl", 1.0)]
        .iter()
        .chain(set)
    {
        rig.set(id, *plain);
    }
    let silence = [0.0; BLOCK];
    let (mut left, mut right) = (Vec::new(), Vec::new());
    for start in (0..RATE as usize).step_by(BLOCK) {
        let x: [f32; BLOCK] = std::array::from_fn(|k| {
            let t = (start + k) as f32 / RATE;
            0.3 * (std::f32::consts::TAU * 440.0 * t).sin()
        });
        let (l, r) = rig.process(&x, &silence);
        left.extend_from_slice(l);
        right.extend_from_slice(r);
    }
    let half = left.len() / 2;
    (
        level_at(&left[half..], 880.0),
        level_at(&right[half..], 880.0),
    )
}

/// On Mono the voices hear the sum, so a note on the left is voiced in the centre and
/// heard in both rooms, and a pan puts it in one room alone; on Stereo the voice follows
/// its note to the left.
///
/// The two rooms ring a held note differently, so a centred voice leans by a few dB one
/// way or the other with its pitch, and here by 8. A voice placed on one side is in that
/// room and not the other, which is what one room for both could not do.
#[test]
fn the_input_decides_whether_a_voice_follows_its_note_across_the_image() {
    let stereo = InputMode::Stereo as usize as f32;
    let (l, r) = octave_of_a_note_on_the_left(&[]);
    assert!(
        l > 0.25 * r && r > 0.25 * l,
        "Mono voiced it at {l} and {r}"
    );
    let (l, r) = octave_of_a_note_on_the_left(&[("vc1_pan", 1.0)]);
    assert!(l < 1e-3 * r, "Mono panned right voiced it at {l} and {r}");
    let (l, r) = octave_of_a_note_on_the_left(&[("vc1_pan", -1.0)]);
    assert!(r < 1e-3 * l, "Mono panned left voiced it at {l} and {r}");
    let (l, r) = octave_of_a_note_on_the_left(&[("input", stereo)]);
    assert!(r < 0.2 * l, "Stereo voiced it at {l} and {r}");
}

/// Mix trades the input against the rooms: halfway, each is heard at half of what it is
/// alone.
#[test]
fn mix_trades_the_input_against_the_voices() {
    let at = |mix: f32| {
        let (_, out) = played(
            440.0,
            1.0,
            &[("vcmix", mix), ("vc1_st", 12.0), ("vc1_lvl", 1.0)],
        );
        let half = out.len() / 2;
        (level_at(&out[half..], 440.0), level_at(&out[half..], 880.0))
    };
    let ((dry, _), (_, wet), (dry_half, wet_half)) = (at(0.0), at(1.0), at(0.5));
    assert!(
        (dry_half / dry - 0.5).abs() < 0.02,
        "the note at {dry_half} halfway against {dry} dry"
    );
    assert!(
        (wet_half / wet - 0.5).abs() < 0.02,
        "the octave at {wet_half} halfway against {wet} wet"
    );
}

/// On a send the levels are the send's: a preset neither writes Mix nor loses its name for
/// leaving it where the send put it.
#[test]
fn in_send_a_preset_leaves_mix_and_gain_alone() {
    let p = VoicingParams::default();
    let send = crate::params::SendTargets {
        mix: Some(&p.mix),
        gain: &p.output_gain,
        dry: None,
    };
    for preset in PRESETS {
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

/// Every preset sits inside the ranges the panel offers.
///
/// A figure outside a dial's range is silently clamped, so the preset would recall as
/// something nobody chose and `still_applies` would never come back true for it.
#[test]
fn every_preset_sits_inside_the_controls_own_ranges() {
    let p = VoicingParams::default();
    let inside = |param: &FloatParam, v: f32| {
        v >= param.preview_plain(0.0) - 1e-3 && v <= param.preview_plain(1.0) + 1e-3
    };
    for preset in PRESETS {
        for (row, &(semitones, level, pan)) in p.intervals().into_iter().zip(&preset.intervals) {
            assert!(
                inside(&row.semitones, semitones)
                    && inside(&row.level, level)
                    && inside(&row.pan, pan),
                "{}: {semitones} st at {level}, pan {pan}",
                preset.name
            );
            assert_eq!(semitones.fract(), 0.0, "{}: {semitones} st", preset.name);
        }
        for (param, v) in [
            (&p.decay, preset.decay),
            (&p.damping, preset.damping),
            (&p.mix, preset.mix),
        ] {
            assert!(inside(param, v), "{}: {} at {v}", preset.name, param.name());
        }
        assert!(
            preset.intervals.iter().any(|&(_, level, _)| level > 0.0),
            "{}: every interval is off, so it is a wire",
            preset.name
        );
    }
}

/// A preset written out reads back as itself, so the picker stops claiming one that has
/// been edited away.
#[test]
fn a_preset_written_out_reads_back_as_itself() {
    for (i, preset) in PRESETS.iter().enumerate() {
        let p = VoicingParams::default();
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

/// Every control is written by a preset or declared exempt. Out Gain is the standing
/// exception across the suite: it is where the player set their level. Input says whether
/// the source is stereo, which the player knows and a preset cannot.
#[test]
fn every_control_is_either_a_presets_business_or_declared_exempt() {
    const EXEMPT: [&str; 2] = ["Out Gain", "Input"];

    let p = VoicingParams::default();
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
