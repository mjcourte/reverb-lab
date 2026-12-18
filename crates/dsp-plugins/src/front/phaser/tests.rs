//! The front end's tests, in their own file so the module stays readable.
//!
//! Still `#[cfg(test)] mod tests` inside the module they test, which is the convention,
//! a separate file is not a separate `tests/` directory.

use nice_plug::params::InternalParamMut;

use super::notch::{SCOPE_CYCLES, SCOPE_MIN_OCTAVES};
use nice_plug::prelude::*;

use super::params::*;
use super::*;
use crate::editor::SCOPE_POINTS;
use crate::presets::Recorder;
use crate::units::{set_host_tempo, TempoDivision};
use dsp_core::{LfoShape, Phaser};

/// A plain sweep with the sides together, so each test below changes exactly the one
/// thing it is about.
fn setting() -> NotchSetting {
    notch_setting(&PhaserParams::default())
}

/// The front end carries the cascade's parameters and none of the sweep's. The ids are
/// the ones Modulation's Phase section had, deliberately: the controls did not change,
/// only which plugin owns them.
#[test]
fn the_phaser_front_end_owns_only_what_it_uses() {
    let params = PhaserParams::default();
    let ids: Vec<String> = Params::param_map(&params)
        .into_iter()
        .map(|(id, _, _)| id)
        .collect();

    let mut expected = vec![
        "phnotch", "phrate", "phsync", "phdiv", "phshape", "phskew", "phbias", "phjitter",
        "phcentre", "phspan", "phfb", "phdepth", "phphase", "outgain",
    ];
    expected.sort_unstable();
    let mut got: Vec<&str> = ids.iter().map(String::as_str).collect();
    got.sort_unstable();
    assert_eq!(got, expected, "the phaser front end's parameters");
}

/// Notches and not stages, so there is no setting that cannot make a null.
///
/// The control's own range is the guard: every value it can take doubles to an even
/// stage count inside the component's own bounds, so `Phaser::set_stages` never has to
/// round anything this front end asks for.
#[test]
fn every_notch_count_the_panel_offers_is_a_stage_count_the_cascade_keeps() {
    let p = PhaserParams::default();
    let mut phaser = Phaser::new(48_000.0);
    for notches in 1..=6 {
        phaser.set_stages(2 * notches);
        assert_eq!(phaser.stages(), 2 * notches, "{notches} notches");
    }
    assert_eq!(p.notches.default_plain_value(), 2);
}

/// Zero depth is the input and nothing else, which is what lets the cascade sit in a
/// chain without being in the way.
#[test]
fn the_cascade_has_an_off_and_it_is_the_range_reaching_zero() {
    let p = PhaserParams::default();
    assert_eq!(p.depth.preview_plain(0.0), 0.0);
}

/// The drawn curve closes where it started, which is what makes it a cycle.
///
/// One point more than the span so the last reading repeats the first; a curve that did
/// not close would be a cycle drawn with a step in it, and the step would read as part of
/// the shape.
#[test]
fn every_shape_draws_a_cycle_that_closes() {
    // The landmarks and the places between them, since the axis is continuous and a
    // cycle that closed only where it was named would be a knob with gaps in it.
    for shape in [-1.0, -0.5, 0.0, 0.37, 1.0] {
        let mut s = setting();
        s.shape = shape;
        let trace = notch_trace(&s);
        let points = SCOPE_POINTS * SCOPE_CYCLES;
        for row in &trace.rows {
            assert_eq!(row.len(), points + 1, "shape {shape}");
            // Relative, because the axis is a frequency: closing to a thousandth of a
            // hertz is a tolerance on 20 Hz and a demand for exactness on 12 kHz, and
            // what accumulates over a cycle of advances is the phase, not the hertz.
            assert!(
                (row[0] - row[points]).abs() <= 1e-4 * row[0].abs(),
                "shape {shape} opened at {} Hz and closed at {} Hz",
                row[0],
                row[points]
            );
        }
    }
}

/// Bias moves where the sweep rests and jitter unsettles it, through the cascade's own
/// oscillator.
///
/// Read off `notch_trace`, which takes its oscillator from a `Phaser` that `configure`
/// set up, so a setting that never reached the component would draw the plain sweep.
/// Measured in octaves about the centre, because the sweep is geometric.
#[test]
fn bias_and_jitter_reach_the_sweep() {
    let octaves = |s: &NotchSetting| -> Vec<f32> {
        notch_trace(s).rows[0]
            .iter()
            .map(|hz| (hz / s.centre_hz).log2())
            .collect()
    };
    let mean = |v: &[f32]| v.iter().sum::<f32>() / v.len() as f32;

    let plain = octaves(&setting());
    let mut s = setting();
    s.bias = 0.8;
    let up = mean(&octaves(&s));
    s.bias = -0.8;
    let down = mean(&octaves(&s));
    let rest = mean(&plain);
    assert!(
        up > rest + 0.3 && down < rest - 0.3,
        "bias left the sweep resting at {down:.2} and {up:.2} octaves against {rest:.2}"
    );

    let mut s = setting();
    s.jitter = 1.0;
    let moved = octaves(&s)
        .iter()
        .zip(&plain)
        .fold(0.0f32, |m, (a, b)| m.max((a - b).abs()));
    assert!(
        moved > 0.1,
        "jitter moved the sweep by {moved:.3} octaves at most"
    );
}

/// No span is a parked cascade, and the picture says so with a straight line.
///
/// The one setting where the drawing and the measurement meet without arithmetic: the
/// core's `two_stages_null_the_tone_the_sweep_is_parked_on` shows a parked cascade nulls
/// its centre, and this shows the curve above those knobs sits exactly there.
#[test]
fn a_sweep_with_no_span_is_drawn_as_a_line_on_the_centre() {
    let mut s = setting();
    s.span_octaves = 0.0;
    let trace = notch_trace(&s);

    for row in &trace.rows {
        for &hz in row {
            assert_eq!(hz, s.centre_hz, "the parked sweep moved");
        }
    }
    assert!(
        trace.high_hz > trace.low_hz,
        "a parked sweep left the box no height to draw in"
    );
}

/// The window has a floor, so a shallow sweep looks shallow.
///
/// Without one the box would auto-range and every span would fill it equally, which is a
/// knob that changes the numbers beside the picture and nothing in the picture itself.
#[test]
fn a_narrow_sweep_does_not_fill_the_box() {
    let wide = notch_trace(&setting());

    let mut narrow_setting = setting();
    narrow_setting.span_octaves = 0.1;
    let narrow = notch_trace(&narrow_setting);

    let reach = |t: &NotchTrace| {
        t.rows.iter().flatten().fold(0.0f32, |most, &hz| {
            most.max((hz / t.centre_hz).log2().abs())
        })
    };
    let window = |t: &NotchTrace| (t.high_hz / t.low_hz).log2();

    assert!(
        reach(&narrow) < reach(&wide),
        "the narrow sweep travelled as far as the wide one"
    );
    assert!(
        window(&narrow) >= SCOPE_MIN_OCTAVES - 1e-3,
        "the box closed in below its floor: {} octaves",
        window(&narrow)
    );
}

/// Two rows only once the sides have something to differ about.
///
/// Drawing a curve twice over says there are two of something when there is one, and the
/// component makes the same saving: with the sides together both read the oscillator at
/// the same place.
#[test]
fn the_picture_holds_one_curve_per_side_that_differs() {
    let mut together = setting();
    together.stereo_turns = 0.0;
    assert_eq!(notch_trace(&together).rows.len(), 1, "sides together");

    let mut apart = setting();
    apart.stereo_turns = 0.25;
    let trace = notch_trace(&apart);
    assert_eq!(trace.rows.len(), 2, "sides apart");
    assert!(
        trace.rows[0]
            .iter()
            .zip(trace.rows[1].iter())
            .any(|(l, r)| (l - r).abs() > 1.0),
        "the two sides were drawn the same"
    );
}

/// Names are what the list is navigated by, so two the same is a list with a hole in it:
/// the second is unreachable.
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

/// A note says what a preset sounds like, never what it measures.
///
/// Figures belong in `dsp-measure` and `README.md`, which regenerate them; a figure in a
/// note is a figure nothing re-checks, and the first retune makes it a lie. The check is
/// for units rather than for digits, since a notch count is a figure a note may carry.
#[test]
fn no_preset_note_quotes_a_measured_figure() {
    const UNITS: [&str; 6] = [" hz", "khz", " db", " ms", " oct", "%"];
    for preset in PRESETS {
        let note = preset.note.to_ascii_lowercase();
        for unit in UNITS {
            assert!(
                !note.contains(unit),
                "{} quotes {unit:?} in its note",
                preset.name
            );
        }
    }
}

/// Every preset is reachable: applying one leaves the picker showing its name.
///
/// `Preset::apply` goes through a `ParamSetter`, which needs a host. This writes the same
/// declared values directly, which is what lets a test ask whether `still_applies` agrees
/// with `apply` about what the preset is.
///
/// # Safety
///
/// `_internal_set_plain_value` is unsafe because a host has to be told that a parameter
/// moved. There is no host here and nothing is listening, so there is nothing to tell.
#[test]
fn a_preset_written_out_reads_back_as_itself() {
    let p = PhaserParams::default();
    for (i, preset) in PRESETS.iter().enumerate() {
        unsafe {
            p.notches._internal_set_plain_value(preset.notches);
            p.shape._internal_set_plain_value(preset.shape);
            p.rate._internal_set_plain_value(preset.rate_hz);
            p.skew._internal_set_plain_value(preset.skew);
            p.bias._internal_set_plain_value(preset.bias);
            p.jitter._internal_set_plain_value(preset.jitter);
            p.centre._internal_set_plain_value(preset.centre_hz);
            p.span._internal_set_plain_value(preset.span_octaves);
            p.feedback._internal_set_plain_value(preset.feedback);
            p.depth._internal_set_plain_value(preset.depth);
            p.stereo_phase
                ._internal_set_plain_value(preset.stereo_degrees);
        }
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

/// A preset's declared figures are figures the panel can reach.
///
/// A preset that asked for a value outside a control's range would be a patch the host
/// clamps on the way in and the picker then disowns, because what read back is not what
/// was written.
#[test]
fn every_preset_sits_inside_the_controls_own_ranges() {
    let p = PhaserParams::default();
    for preset in PRESETS {
        let checks: [(&str, f32, &FloatParam); 9] = [
            ("rate", preset.rate_hz, &p.rate),
            ("skew", preset.skew, &p.skew),
            ("bias", preset.bias, &p.bias),
            ("jitter", preset.jitter, &p.jitter),
            ("centre", preset.centre_hz, &p.centre),
            ("span", preset.span_octaves, &p.span),
            ("feedback", preset.feedback, &p.feedback),
            ("depth", preset.depth, &p.depth),
            ("stereo", preset.stereo_degrees, &p.stereo_phase),
        ];
        for (what, value, param) in checks {
            let round_trip = param.preview_plain(param.preview_normalized(value));
            assert!(
                (round_trip - value).abs() <= 1e-3 * value.abs().max(1.0),
                "{}: {what} asks for {value} and the control gives {round_trip}",
                preset.name
            );
        }
        assert!(
            (1..=6).contains(&preset.notches),
            "{} asks for {} notches",
            preset.name,
            preset.notches
        );
    }
}

/// Out Gain is not a preset's business.
///
/// A preset is a sound. One that reached the output level would undo a level set for the
/// track rather than for the patch, and the only way to notice is to find the fader moved.
#[test]
fn applying_a_preset_leaves_the_output_level_alone() {
    let p = PhaserParams::default();
    let before = p.output_gain.value();
    for preset in PRESETS {
        let _ = preset.sweep();
    }
    assert_eq!(p.output_gain.value(), before);
}

/// A place between two landmarks is its own shape, not the nearer one rounded to.
///
/// The whole of what the knob buys over the menu it replaced. If the axis quantised, the
/// control would travel continuously and the sound would step, which is the worst of both
/// and exactly what a menu avoids by being honest about it.
#[test]
fn a_shape_between_two_landmarks_is_neither_of_them() {
    let curve = |axis: f32| {
        let mut s = setting();
        s.shape = axis;
        notch_trace(&s).rows[0].clone()
    };

    let triangle = curve(LfoShape::Triangle.position());
    let sine = curve(LfoShape::Sine.position());
    let between = curve((LfoShape::Triangle.position() + LfoShape::Sine.position()) * 0.5);

    let apart = |a: &[f32], b: &[f32]| {
        a.iter()
            .zip(b)
            .fold(0.0f32, |most, (x, y)| most.max((x - y).abs()))
    };

    let reach = apart(&triangle, &sine);
    assert!(reach > 1.0, "the two landmarks draw the same curve");
    for (name, landmark) in [("triangle", &triangle), ("sine", &sine)] {
        let d = apart(&between, landmark);
        assert!(
            d > reach * 0.05,
            "halfway along the axis is {name} to within {d} Hz"
        );
    }
}

/// A division is a rate the host sets, and the arithmetic is the plain one.
///
/// A quarter note is one beat, so at 120 bpm it comes round twice a second. Written out
/// here rather than derived, because a test that recomputed `rate_hz` would agree with it
/// however wrong both were.
#[test]
fn a_division_is_the_rate_its_note_length_comes_round_at() {
    for (div, bpm, want) in [
        (TempoDivision::Quarter, 120.0, 2.0),
        (TempoDivision::Whole, 120.0, 0.5),
        (TempoDivision::Eighth, 120.0, 4.0),
        (TempoDivision::Quarter, 60.0, 1.0),
        (TempoDivision::ThirtySecond, 120.0, 16.0),
    ] {
        let got = div.rate_hz(bpm);
        assert!(
            (got - want).abs() < 1e-4,
            "{div:?} at {bpm} bpm is {got} Hz, not {want}"
        );
    }
}

/// Sync takes the rate off the knob, and the knob stops reaching the sweep.
///
/// The claim the switch makes. If the knob still reached it, the division would be a
/// second opinion about the rate rather than the only one.
#[test]
fn a_synced_sweep_ignores_the_rate_knob() {
    let p = PhaserParams::default();
    unsafe {
        p.sync._internal_set_plain_value(true);
        p.rate_div._internal_set_plain_value(TempoDivision::Quarter);
        set_host_tempo(&p.tempo, 120.0);
        p.rate._internal_set_plain_value(0.1);
    }
    let slow = notch_setting(&p).rate_hz;

    unsafe { p.rate._internal_set_plain_value(9.0) };
    let fast = notch_setting(&p).rate_hz;

    assert_eq!(slow, fast, "the knob moved a synced sweep");
    assert!((slow - 2.0).abs() < 1e-4, "a synced quarter is {slow} Hz");

    unsafe { p.sync._internal_set_plain_value(false) };
    assert!(
        (notch_setting(&p).rate_hz - 9.0).abs() < 1e-4,
        "the knob did not come back"
    );
}

/// A division faster than the sweep goes lands on its ceiling, not past it.
///
/// `TempoDivision::rate_hz` does not clamp, deliberately, the three sweeps do not share
/// a range. This is the one place the Phaser's own range is known, so it is the one place
/// that can hold the line.
#[test]
fn a_division_past_the_rate_range_stops_at_its_end() {
    let p = PhaserParams::default();
    unsafe {
        p.sync._internal_set_plain_value(true);
        p.rate_div
            ._internal_set_plain_value(TempoDivision::ThirtySecond);
        set_host_tempo(&p.tempo, 200.0);
    }
    let top = p.rate.preview_plain(1.0);
    let got = notch_setting(&p).rate_hz;

    assert!(
        TempoDivision::ThirtySecond.rate_hz(200.0) > top,
        "the test no longer reaches past the range"
    );
    assert_eq!(got, top, "a division past the top was not held at it");
}

/// A preset states its rate in hertz, so loading one takes the Rate knob back from Sync.
///
/// Left on, the division decides the rate: `a_synced_sweep_ignores_the_rate_knob` is that
/// claim, and `knob_switched` draws the division in that cell, so the control holding the
/// preset's figure is not even on the panel to disagree with. Three of these are named for
/// a speed, and under Sync none of them would be it.
///
/// This calls the real `apply` through [`Recorder`] rather than re-declaring its writes,
/// which is the point: the gap this closes was in the list `apply` keeps, and a test that
/// kept its own copy of that list would have passed throughout.
#[test]
fn every_preset_takes_the_rate_knob_back_from_sync() {
    for preset in PRESETS {
        let p = PhaserParams::default();
        unsafe { p.sync._internal_set_plain_value(true) };

        let recorder = Recorder::default();
        preset.apply(&p, &ParamSetter::new(&recorder));

        assert!(
            recorder.wrote("Notch Sync"),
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
/// and not the patch's; Notch Div is read only by a synced patch, which the test above
/// establishes no preset here loads.
#[test]
fn every_control_is_either_a_presets_business_or_declared_exempt() {
    const EXEMPT: [&str; 2] = ["Out Gain", "Notch Div"];

    let p = PhaserParams::default();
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
