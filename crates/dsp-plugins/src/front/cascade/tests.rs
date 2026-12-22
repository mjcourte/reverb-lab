//! What the Cascade must do, asked from outside it.

use nice_plug::prelude::*;

use super::params::*;
use super::*;
use crate::headless::Rig;
use crate::params::MAX_FEEDBACK;
use crate::presets::Recorder;

const RATE: f32 = 48_000.0;
const BLOCK: usize = 512;

/// Three for the space, three for the resonances, and the send's two levels.
///
/// The detector's dials and the bells' width are deliberately not here (`params.rs` says
/// why), so one arriving later answers for itself in this list first.
#[test]
fn the_cascade_front_end_owns_a_space_its_resonances_and_two_levels() {
    let params = CascadeParams::default();
    let mut got: Vec<String> = params
        .param_map()
        .into_iter()
        .map(|(id, _, _)| id)
        .collect();
    got.sort_unstable();
    let mut expected = vec![
        "csdecay", "cssize", "csdamp", "cslen", "csfb", "csint", "csmix", "outgain",
    ];
    expected.sort_unstable();
    assert_eq!(got, expected, "the cascade front end's parameters");
}

/// `seconds` of a 440 Hz tone, then `tail` seconds of silence, through the Cascade with
/// `set` applied, left side only, as (input, output).
fn played(seconds: f32, tail: f32, set: &[(&str, f32)]) -> (Vec<f32>, Vec<f32>) {
    let mut rig = Rig::<BitShopCascade>::new(RATE, BLOCK);
    for (id, plain) in set {
        rig.set(id, *plain);
    }
    let (on, total) = (
        (seconds * RATE) as usize,
        ((seconds + tail) * RATE) as usize,
    );
    let (mut input, mut output) = (Vec::new(), Vec::new());
    for start in (0..total).step_by(BLOCK) {
        let x: [f32; BLOCK] = std::array::from_fn(|k| {
            let n = start + k;
            if n < on {
                0.3 * (std::f32::consts::TAU * 440.0 * n as f32 / RATE).sin()
            } else {
                0.0
            }
        });
        input.extend_from_slice(&x);
        output.extend_from_slice(rig.process(&x, &x).0);
    }
    (input, output)
}

fn level_db(x: &[f32]) -> f32 {
    10.0 * (x.iter().map(|v| v * v).sum::<f32>() / x.len() as f32)
        .max(1e-30)
        .log10()
}

/// With Mix at nothing, what leaves is what arrived, to the sample.
#[test]
fn at_no_mix_it_is_a_wire() {
    let (input, output) = played(0.5, 0.5, &[("csmix", 0.0)]);
    assert_eq!(input, output);
}

/// A held note's tail is still ringing well after the same space with nothing lengthened
/// has let it go.
///
/// At a 3 s decay the plain tail falls 20 dB a second; at three times it falls under 7, so
/// a second and a half after the note stops the two should be well over 10 dB apart. Wet
/// only, so the difference is the network's.
#[test]
fn a_lengthened_tail_outlasts_the_plain_one() {
    let late = |length: f32| {
        let (_, out) = played(1.0, 2.0, &[("csmix", 1.0), ("cslen", length)]);
        let from = (2.4 * RATE) as usize;
        level_db(&out[from..from + (0.2 * RATE) as usize])
    };
    let (plain, long) = (late(1.0), late(3.0));
    assert!(
        long - plain > 10.0,
        "1.5 s after the note, lengthened {long:.1} dB against plain {plain:.1} dB"
    );
}

/// The level of `hz` in `x`, by a single-bin correlation over the whole slice.
fn level_at(x: &[f32], hz: f32) -> f32 {
    let (mut re, mut im) = (0.0f64, 0.0f64);
    for (k, &v) in x.iter().enumerate() {
        let w = std::f64::consts::TAU * f64::from(hz) * k as f64 / f64::from(RATE);
        re += f64::from(v) * w.cos();
        im += f64::from(v) * w.sin();
    }
    (2.0 * re.hypot(im) / x.len() as f64) as f32
}

/// Fed back an octave up, a note's tail grows the octave the plain tail does not have.
///
/// A lone 440 Hz sine has nothing at 880 for the network to ring, so what is there half a
/// second to a second and a half after the note is the voices'.
#[test]
fn voice_feedback_grows_the_octave_above_what_the_tail_holds() {
    let octave = |feedback: f32| {
        let (_, out) = played(1.0, 1.5, &[("csmix", 1.0), ("csfb", feedback)]);
        let from = (1.5 * RATE) as usize;
        level_at(&out[from..from + RATE as usize], 880.0)
    };
    let (plain, fed) = (octave(0.0), octave(0.5));
    assert!(
        fed > 10.0 * plain && fed > 1e-3,
        "the octave at {fed} fed back, against {plain} plain"
    );
}

/// At its most, on the longest and most lengthened tail, feedback adds level and does not
/// run away.
///
/// The network gives a held sine back 20 dB louder at its peaks at this decay (`--bin
/// feedback`), so voices fed back at 90 % of what they hear would climb by that every
/// generation. The lineage holds each generation to 90 % of the one before. On this lone
/// sine the loudest second comes out about 10 dB over the plain tail, and with every
/// partial voiced as an original about 24 dB over and still climbing.
#[test]
fn voice_feedback_at_its_most_stays_within_reach_of_the_plain_tail() {
    let loudest = |feedback: f32| {
        let (_, out) = played(
            1.0,
            9.0,
            &[
                ("csmix", 1.0),
                ("csdecay", 20.0),
                ("cslen", 8.0),
                ("csfb", feedback),
            ],
        );
        out[RATE as usize..]
            .chunks(RATE as usize)
            .map(level_db)
            .fold(f32::NEG_INFINITY, f32::max)
    };
    let (plain, fed) = (loudest(0.0), loudest(MAX_FEEDBACK));
    assert!(
        fed - plain < 15.0,
        "fed back at its most, {fed:.1} dB against {plain:.1} dB plain"
    );
}

/// Every preset sits inside the ranges the panel offers.
#[test]
fn every_preset_sits_inside_the_controls_own_ranges() {
    let p = CascadeParams::default();
    let inside = |param: &FloatParam, v: f32| {
        v >= param.preview_plain(0.0) - 1e-3 && v <= param.preview_plain(1.0) + 1e-3
    };
    for preset in PRESETS {
        for (param, v) in [
            (&p.decay, preset.decay),
            (&p.size, preset.size),
            (&p.damping, preset.damping),
            (&p.length, preset.length),
            (&p.feedback, preset.feedback),
            (&p.mix, preset.mix),
        ] {
            assert!(inside(param, v), "{}: {} at {v}", preset.name, param.name());
        }
    }
}

/// One preset is a plain space, so the effect can be heard against its absence.
#[test]
fn one_preset_lengthens_nothing() {
    assert!(PRESETS.iter().any(|x| x.length == 1.0));
}

/// A preset written out reads back as itself, so the picker stops claiming one that has
/// been edited away.
#[test]
fn a_preset_written_out_reads_back_as_itself() {
    for (i, preset) in PRESETS.iter().enumerate() {
        let p = CascadeParams::default();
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
/// exception across the suite: it is where the player set their level.
#[test]
fn every_control_is_either_a_presets_business_or_declared_exempt() {
    const EXEMPT: [&str; 1] = ["Out Gain"];

    let p = CascadeParams::default();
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

/// On a send the levels are the send's: a preset neither writes Mix nor loses its name for
/// leaving it where the send put it.
#[test]
fn in_send_a_preset_leaves_mix_and_gain_alone() {
    let p = CascadeParams::default();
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
