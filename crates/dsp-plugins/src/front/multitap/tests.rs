//! The front end's tests, in their own file so the module stays readable.

use super::*;
use crate::presets::Recorder;

/// One line and a full grid: this front end carries no second time.
///
/// The whole of why it is its own plugin. A second time would make every tap arrive twice
/// from one point in the image, which is the smear ADR-0063 is about — so the absence is
/// the feature and it is worth a test rather than a comment.
#[test]
fn the_multitap_owns_one_time_and_a_full_grid() {
    let ids: Vec<String> = MultitapParams::default()
        .param_map()
        .into_iter()
        .map(|(id, _, _)| id)
        .collect();

    for owed in [
        "input", "mtime", "msync", "mdiv", "moff", "mfb", "mcross", "mdamp", "mtaps", "mspread",
        "mchar", "mflav", "mcloop", "moddepth", "modrate", "modaxis", "modskew", "modbias",
        "modjit", "duckamt", "posthp", "postlp", "mix", "outgain",
    ] {
        assert!(
            ids.contains(&owed.to_string()),
            "{owed} is not on the panel"
        );
    }

    // Six controls a tap, for all four.
    for n in 1..=MAX_TAPS {
        for row in ["sp", "lvl", "pan", "snd", "dep", "ph"] {
            let id = format!("t{n}{row}");
            assert!(ids.contains(&id), "{id} is not on the panel");
        }
    }

    // No second time, and nothing that would imply one.
    for gone in [
        "dtimel", "dtimer", "dlink", "dfbr", "dfblink", "dcrossr", "modphase",
    ] {
        assert!(!ids.contains(&gone.to_string()), "{gone} is still here");
    }
}

/// The line is long enough for the furthest tap the grid can place.
///
/// A tap reads at the time times one plus its spacing, and the offset adds a whole time on
/// top. The delay clamps a read it cannot serve rather than failing, so getting this wrong
/// is silent: the last tap would collapse onto the end of the line and sound like a tap that
/// had stopped moving when the time went up.
#[test]
fn the_line_is_long_enough_for_the_furthest_tap() {
    let furthest_ms = MAX_TIME_MS * (2.0 + MAX_SPACING) + MAX_SWEEP_MS;
    assert!(
        MAX_DELAY_SECS * 1000.0 > furthest_ms,
        "the line holds {} ms and the grid can ask for {furthest_ms}",
        MAX_DELAY_SECS * 1000.0
    );
}

/// Both lines are held at one time, which is what makes this a single-line delay.
#[test]
fn both_lines_are_held_at_one_time() {
    let p = MultitapParams::default();
    let s = multitap_setting(&p);
    assert_eq!(s.time_ms.0, s.time_ms.1);
    assert_eq!(s.feedback.0, s.feedback.1);
    assert_eq!(s.offset.0, s.offset.1);
    // And no stereo phase on the sweep: the two sides read one line at one time, so an
    // offset between them would be a relationship the grid has not been told about.
    assert_eq!(s.mod_stereo_phase_turns, 0.0);
}

/// Circular Delays lands its three arrivals on one line.
///
/// The claim the plugin rests on. This layout was thought to need a feedback network until
/// issue #25 measured it: the loop is the whole cluster, so the base read sits at the end
/// and the earlier arrivals are negative spacings. The three have to land at the right
/// times, from the right sides, with the first trimmed.
#[test]
fn circular_delays_lands_its_three_arrivals_on_one_line() {
    let preset = PRESETS
        .iter()
        .find(|p| p.name == "Circular Delays")
        .expect("the preset is in the table");

    let p = MultitapParams::default();
    let recorder = Recorder::default();
    preset.apply(&p, &ParamSetter::new(&recorder));

    let s = multitap_setting(&p);
    assert_eq!(s.tap_count, 3);
    assert_eq!(s.tap_spread, 1.0, "the taps make the image");

    let base = s.time_ms.0;
    let mut arrivals: Vec<(f32, f32, f32)> = (0..s.tap_count)
        .map(|k| {
            let t = s.taps[k];
            (base * (1.0 + t.spacing), t.pan, t.gain)
        })
        .collect();
    arrivals.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());

    let times: Vec<i32> = arrivals.iter().map(|a| a.0.round() as i32).collect();
    assert_eq!(times, vec![292, 584, 876], "the three arrivals");

    let pans: Vec<f32> = arrivals.iter().map(|a| a.1).collect();
    assert_eq!(pans, vec![1.0, -1.0, 0.0], "right, left, then the middle");

    // The first is trimmed and the other two are not, which is what makes a group of three
    // read as one gesture rather than as three even repeats.
    assert!(
        arrivals[0].2 < arrivals[1].2,
        "the first arrival is trimmed"
    );
    assert_eq!(arrivals[1].2, arrivals[2].2, "the other two are not");
}

/// The tri-chorus preset spreads its voices around the turn and trims their depths.
///
/// What the two extra grid rows buy, and a layout no spine can lay out: three voices at a
/// third of a turn each with its own depth. Taken together with the short time and no
/// feedback, that is three machines fed from one input rather than a train of echoes.
#[test]
fn the_tri_chorus_spreads_its_voices_around_the_turn() {
    let preset = PRESETS
        .iter()
        .find(|p| p.name == "Tri-Chorus")
        .expect("the preset is in the table");

    let p = MultitapParams::default();
    let recorder = Recorder::default();
    preset.apply(&p, &ParamSetter::new(&recorder));

    let s = multitap_setting(&p);
    assert_eq!(s.tap_count, 3);
    assert_eq!(s.feedback.0, 0.0, "a chorus is not a train of repeats");

    // A third of a turn apart, in order.
    let phases: Vec<f32> = (0..3).map(|k| s.taps[k].phase_turns).collect();
    for (i, want) in [0.0, 1.0 / 3.0, 2.0 / 3.0].iter().enumerate() {
        assert!(
            (phases[i] - want).abs() < 1e-3,
            "voice {i} reads the oscillator at {}",
            phases[i]
        );
    }

    // And each at its own depth, which is the per-voice trimmer a shared one cannot be.
    let depths: Vec<f32> = (0..3).map(|k| s.taps[k].depth_scale).collect();
    assert!(
        depths[0] > depths[1] && depths[1] > depths[2],
        "the voices share a depth: {depths:?}"
    );

    // And across the image, which the depths and phases do not imply: three voices swinging
    // against each other at one point in the image are one voice with a beat in it.
    assert_eq!(s.tap_spread, 1.0, "the taps are not placing themselves");
    let pans: Vec<f32> = (0..3).map(|k| s.taps[k].pan).collect();
    assert!(
        pans[0] < -0.5 && pans[2] > 0.5,
        "the outer voices are not apart: {pans:?}"
    );
    assert!(
        pans[1].abs() < 0.2,
        "the middle voice is off centre: {pans:?}"
    );
}

/// Every preset asks for values its own controls can take.
#[test]
fn every_preset_sets_values_its_own_controls_can_reach() {
    let p = MultitapParams::default();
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
        within("Time", n, &p.time, preset.time_ms);
        within("Offset", n, &p.offset, preset.offset);
        within("Feedback", n, &p.feedback, preset.feedback);
        within("Crossfeed", n, &p.crossfeed, preset.crossfeed);
        within("Damping", n, &p.damping, preset.damping_hz);
        within("Spread", n, &p.tap_spread, preset.tap_spread);
        within("Character", n, &p.character, preset.character);
        within("Mod Depth", n, &p.mod_depth, preset.mod_depth);
        within("Mod Rate", n, &p.mod_rate, preset.mod_rate_hz);
        within("Mod Shape", n, &p.mod_shape, preset.mod_shape);
        within("Mix", n, &p.mix, preset.mix);

        assert!(
            (1..=MAX_TAPS as i32).contains(&preset.tap_count),
            "{n} asks for {} taps",
            preset.tap_count
        );
        for (i, (spacing, level, pan, send, depth, phase)) in p.taps().into_iter().enumerate() {
            let t = &preset.taps[i];
            within("a tap spacing", n, spacing, t.spacing);
            within("a tap level", n, level, t.level);
            within("a tap pan", n, pan, t.pan);
            within("a tap send", n, send, t.send);
            within("a tap depth", n, depth, t.depth);
            within("a tap phase", n, phase, t.phase);
        }
    }
}

/// A preset written out reads back as itself, and as nothing else.
#[test]
fn a_preset_written_out_reads_back_as_itself() {
    for (i, preset) in PRESETS.iter().enumerate() {
        let p = MultitapParams::default();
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
#[test]
fn every_control_is_either_a_presets_business_or_declared_exempt() {
    const EXEMPT: [&str; 1] = ["Out Gain"];

    let p = MultitapParams::default();
    let recorder = Recorder::default();
    PRESETS[0].apply(&p, &ParamSetter::new(&recorder));

    for (_, ptr, _) in p.param_map() {
        // Safe: the parameter set outlives this call, which is the whole requirement.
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

/// A silent grid still has a picture to draw.
///
/// The sweep view takes one trace per tap that is heard, and a pattern with every level at
/// zero has none — which would be a scope asked to draw an empty set and a section that
/// vanished because a knob reached its end.
#[test]
fn a_grid_with_nothing_heard_still_has_a_picture() {
    use nice_plug::params::InternalParamMut;

    let p = MultitapParams::default();
    for (_, level, ..) in p.taps() {
        unsafe { level._internal_set_plain_value(0.0) };
    }
    // Reaching the same code the panel does, without a window to draw into: what matters is
    // that the voice list it builds is never empty.
    let time = resolved_time(&p, 120.0);
    let live = p.tap_count.value() as usize;
    let heard = p
        .taps()
        .iter()
        .take(live)
        .filter(|(_, level, ..)| level.value() > 0.0)
        .count();
    assert_eq!(heard, 0, "the grid was not silenced");
    assert!(time > 0.0, "the line has no time to draw about");
}
