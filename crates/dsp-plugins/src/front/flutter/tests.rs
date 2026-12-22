use nice_plug::params::InternalParamMut;

use nice_plug::prelude::*;

use super::panel::*;
use super::params::*;
use super::*;
use crate::presets::Recorder;

/// The front end carries the compressor's parameters and none of the engine's.
#[test]
fn the_flutter_front_end_owns_only_what_it_uses() {
    let params = FlutterParams::default();
    let ids: Vec<String> = params
        .param_map()
        .into_iter()
        .map(|(id, _, _)| id)
        .collect();

    let mut expected = vec![
        "cmpthr", "cmprat", "cmpknee", "cmpatk", "cmprel", "cmpmk", "cmpfswp", "cmpfdep",
        "cmpfrate", "cmpfshp", "cmpfskw", "cmpfbia", "cmpfjit", "cmpmix", "outgain",
    ];
    expected.sort_unstable();
    let mut got: Vec<&str> = ids.iter().map(String::as_str).collect();
    got.sort_unstable();
    assert_eq!(got, expected, "the flutter front end's parameters");
}

/// The plugin opens as an ordinary compressor, with the sweep at rest.
///
/// A plugin that opened fluttering would be making its own case badly: the first thing
/// anyone hears would be the effect rather than whether the compressor underneath it is
/// any good, and nobody could tell the two apart afterwards.
#[test]
fn the_plugin_opens_as_a_plain_compressor_with_the_sweep_at_rest() {
    let p = FlutterParams::default();
    assert_eq!(
        p.flutter_sweep.default_plain_value(),
        0.0,
        "the threshold sweep is open by default"
    );
    assert_eq!(
        p.flutter_release.default_plain_value(),
        0.0,
        "the release sweep is open by default"
    );
    assert_eq!(p.mix.default_plain_value(), 1.0, "the plugin opens blended");
}

/// The release control reaches far enough either side for the sweep to have somewhere
/// to go.
///
/// The sweep is multiplicative over [`dsp_core::FLUTTER_OCTAVES`] octaves, so a release
/// range narrower than that would clamp at both ends and the depth knob would stop doing
/// anything partway up. Written against the component's own constant so that widening the
/// sweep without widening the knob fails here.
#[test]
fn the_release_range_is_wide_enough_for_the_sweep_to_fit_inside_it() {
    let p = FlutterParams::default();
    let lo = p.release.preview_plain(0.0);
    let hi = p.release.preview_plain(1.0);
    let span_octaves = (hi / lo).log2();
    assert!(
        span_octaves >= 2.0 * dsp_core::FLUTTER_OCTAVES,
        "the release spans {span_octaves:.1} octaves, which cannot hold a sweep of \
         {:.1} either way from the middle",
        dsp_core::FLUTTER_OCTAVES
    );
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
#[test]
fn no_preset_note_quotes_a_measured_figure() {
    for preset in PRESETS {
        let note = preset.note.to_ascii_lowercase();
        for bad in [" hz", "khz", " db", " ms", " oct", "%", " cents"] {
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
        let p = FlutterParams::default();
        unsafe {
            p.threshold._internal_set_plain_value(preset.threshold);
            p.ratio._internal_set_plain_value(preset.ratio);
            p.knee._internal_set_plain_value(preset.knee);
            p.attack._internal_set_plain_value(preset.attack);
            p.release._internal_set_plain_value(preset.release);
            p.makeup._internal_set_plain_value(preset.makeup);
            p.flutter_sweep._internal_set_plain_value(preset.sweep);
            p.flutter_rate._internal_set_plain_value(preset.rate);
            p.flutter_shape._internal_set_plain_value(preset.shape);
            p.flutter_skew._internal_set_plain_value(preset.skew);
            p.flutter_bias._internal_set_plain_value(preset.bias);
            p.flutter_jitter._internal_set_plain_value(preset.jitter);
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
#[test]
fn every_preset_sits_inside_the_controls_own_ranges() {
    let p = FlutterParams::default();
    let within = |param: &FloatParam, v: f32, what: &str, name: &str| {
        let (lo, hi) = (param.preview_plain(0.0), param.preview_plain(1.0));
        assert!(
            v >= lo.min(hi) && v <= lo.max(hi),
            "{name} asks for {v} {what}, outside {lo}..{hi}"
        );
    };
    for preset in PRESETS {
        within(&p.threshold, preset.threshold, "of threshold", preset.name);
        within(&p.ratio, preset.ratio, "of ratio", preset.name);
        within(&p.knee, preset.knee, "of knee", preset.name);
        within(&p.attack, preset.attack, "of attack", preset.name);
        within(&p.release, preset.release, "of release", preset.name);
        within(&p.makeup, preset.makeup, "of makeup", preset.name);
        within(&p.flutter_sweep, preset.sweep, "of sweep", preset.name);
        within(&p.flutter_rate, preset.rate, "of rate", preset.name);
        within(&p.flutter_shape, preset.shape, "of shape", preset.name);
        within(&p.flutter_skew, preset.skew, "of skew", preset.name);
        within(&p.flutter_bias, preset.bias, "of bias", preset.name);
        within(&p.flutter_jitter, preset.jitter, "of jitter", preset.name);
        within(&p.mix, preset.mix, "of mix", preset.name);
    }
}

/// One preset leaves the sweep shut, and it is the first.
///
/// So that the list opens on the compressor rather than on the effect, and so that there
/// is somewhere to go back to after trying the others.
#[test]
fn the_first_preset_is_the_compressor_with_the_sweep_shut() {
    assert_eq!(
        PRESETS[0].sweep, 0.0,
        "{} is first and already flutters",
        PRESETS[0].name
    );
    assert!(
        PRESETS[1..].iter().any(|p| p.sweep > 0.0),
        "no preset uses the sweep at all"
    );
}

/// No preset writes Release Flutter, because it measures as nothing.
///
/// `--bin flutter` has the table: sweeping the release earns between -0.40 and +0.05 dB of
/// envelope movement, which is none. A preset that set it would be promising a sound the
/// control does not make. This is a test rather than a comment because the obvious thing
/// to do when adding a preset is to set every control it has.
#[test]
fn no_preset_claims_the_release_sweep_does_something() {
    let p = FlutterParams::default();
    let recorder = Recorder::default();
    for preset in PRESETS {
        preset.apply(&p, &ParamSetter::new(&recorder));
    }
    assert!(
        !recorder.wrote("Release Flutter"),
        "a preset writes Release Flutter, which measures as nothing"
    );
}

/// Every control is either a preset's business or declared not to be.
///
/// Walks `param_map` rather than a list written here, so a control added later is a
/// failing test until someone says which it is (ADR-0018).
#[test]
fn every_control_is_either_a_presets_business_or_declared_exempt() {
    const EXEMPT: [&str; 2] = ["Out Gain", "Release Flutter"];

    let p = FlutterParams::default();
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

/// With the sweep shut the picture is a flat line at the threshold.
///
/// Not a blank box and not a waveform drawn for decoration: nothing is moving, and the
/// scope says so. The shape controls look dead until Sweep is raised because they are.
#[test]
fn the_scope_draws_a_flat_line_at_the_threshold_when_the_sweep_is_shut() {
    let p = FlutterParams::default();
    unsafe {
        p.threshold._internal_set_plain_value(-24.0);
        p.flutter_sweep._internal_set_plain_value(0.0);
    }
    let (points, _) = sweep_trace(&p);
    assert!(
        points.iter().all(|v| (*v + 24.0).abs() < 1e-5),
        "the trace moves with the sweep shut"
    );
}

/// The trace reaches the sweep either side of the threshold, and no further.
///
/// The claim that makes the picture worth drawing: its height is the depth, in the same
/// decibels the Threshold knob reads. A trace that was normalised, or that auto-ranged,
/// would draw every sweep the same size and the control would be unreadable.
#[test]
fn the_trace_reaches_the_sweep_either_side_of_the_threshold() {
    let p = FlutterParams::default();
    unsafe {
        p.threshold._internal_set_plain_value(-24.0);
        p.flutter_sweep._internal_set_plain_value(9.0);
        p.flutter_shape._internal_set_plain_value(0.0);
        p.flutter_skew._internal_set_plain_value(0.0);
        p.flutter_bias._internal_set_plain_value(0.0);
        p.flutter_jitter._internal_set_plain_value(0.0);
    }
    let (points, _) = sweep_trace(&p);
    let lo = points.iter().cloned().fold(f32::INFINITY, f32::min);
    let hi = points.iter().cloned().fold(f32::NEG_INFINITY, f32::max);
    assert!(
        (lo + 33.0).abs() < 0.3 && (hi + 15.0).abs() < 0.3,
        "a sweep of 9 either side of -24 drew {lo:.2}..{hi:.2}"
    );

    // And half the sweep draws half as tall, which is what "the height is the depth"
    // means and what a normalised trace would break.
    unsafe {
        p.flutter_sweep._internal_set_plain_value(4.5);
    }
    let (half, _) = sweep_trace(&p);
    let half_span = half.iter().cloned().fold(f32::NEG_INFINITY, f32::max)
        - half.iter().cloned().fold(f32::INFINITY, f32::min);
    assert!(
        (half_span - (hi - lo) * 0.5).abs() < 0.3,
        "half the sweep drew a span of {half_span:.2} against {:.2}",
        hi - lo
    );
}

/// The window is one cycle of the rate, so the picture shows the shape and not the speed.
#[test]
fn the_scope_window_is_one_cycle_of_whatever_the_rate_is() {
    let p = FlutterParams::default();
    for (rate, expected_ms) in [(1.0, 1000.0), (4.0, 250.0), (20.0, 50.0)] {
        unsafe {
            p.flutter_rate._internal_set_plain_value(rate);
        }
        let (_, window_ms) = sweep_trace(&p);
        assert!(
            (window_ms - expected_ms).abs() < 0.5,
            "at {rate} Hz the window was {window_ms} ms, not {expected_ms}"
        );
    }
}

/// The waveform picture moves when the threshold trace cannot.
///
/// With Sweep shut the trace above it is flat, and that is the honest picture: the
/// threshold is not moving. The oscillator still is: it sets the release as well, and the
/// four shape knobs are live controls either way. The picture beside them is the only thing
/// on the panel that shows that, which is the whole reason it is there.
#[test]
fn the_waveform_picture_moves_with_the_sweep_shut() {
    let p = FlutterParams::default();
    unsafe { p.flutter_sweep._internal_set_plain_value(0.0) };

    let (threshold, _) = sweep_trace(&p);
    let flat = threshold
        .windows(2)
        .all(|pair| (pair[0] - pair[1]).abs() < 1e-6);
    assert!(flat, "the threshold trace moved with the sweep shut");

    let (wave, _) = wave(&p);
    let lo = wave.iter().copied().fold(f32::INFINITY, f32::min);
    let hi = wave.iter().copied().fold(f32::NEG_INFINITY, f32::max);
    assert!(
        hi - lo > 1.5,
        "the waveform picture spans {} with the sweep shut, which is nearly flat",
        hi - lo
    );
    assert!(
        wave.iter().all(|v| (-1.001..=1.001).contains(v)),
        "the picture left the oscillator's own range: {lo} to {hi}"
    );
}

/// The meters start at rest rather than at whatever the last session saw.
///
/// A patch does not carry them and a freshly built plugin has processed nothing, so the
/// bars have nothing to report: a level bar that opened part-full would be the one reading
/// on the panel that was not a measurement.
#[test]
fn the_meters_open_with_nothing_to_report() {
    let p = FlutterParams::default();
    assert_eq!(p.meters.comp.level_db(), crate::meters::METER_FLOOR_DB);
    assert_eq!(p.meters.comp.reduction_db(), 0.0);
}

/// How far the plugin's output level swings, in dB, on a steady tone held over the threshold.
///
/// The real plugin through a host rig, in blocks, because that is where the sweep has to
/// move: the component's own tests drive `Compressor::process` and cannot see a plugin
/// that reaches it some other way. The windows are whole periods of the tone, so a still
/// compressor reads flat.
fn level_swing_db(sweep_db: f32) -> f32 {
    use crate::headless::Rig;
    const BLOCK: usize = 256;
    const WINDOW: usize = 1_000; // ten periods of 480 Hz at 48 kHz
    let mut rig = Rig::<BitShopFlutter>::new(48_000.0, BLOCK);
    rig.set("cmpthr", -30.0);
    rig.set("cmprat", 8.0);
    rig.set("cmpatk", 1.0);
    rig.set("cmprel", 20.0);
    rig.set("cmpfswp", sweep_db);
    rig.set("cmpfrate", 2.0);

    let (mut phase, mut sum, mut filled) = (0usize, 0.0f64, 0usize);
    let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
    // Half a second to settle, then two seconds, four cycles of the sweep, read.
    for block in 0..(2.5 * 48_000.0 / BLOCK as f32) as usize {
        let tone: Vec<f32> = (0..BLOCK)
            .map(|k| {
                0.5 * (std::f32::consts::TAU * 480.0 * ((phase + k) % 100) as f32 / 48_000.0).sin()
            })
            .collect();
        phase += BLOCK;
        let (l, _) = rig.process(&tone, &tone);
        if block * BLOCK < 24_000 {
            continue;
        }
        for &y in l {
            sum += f64::from(y) * f64::from(y);
            filled += 1;
            if filled == WINDOW {
                let db = 10.0 * (sum / WINDOW as f64).log10();
                (lo, hi) = (lo.min(db), hi.max(db));
                (sum, filled) = (0.0, 0);
            }
        }
    }
    (hi - lo) as f32
}

/// The sweep moves the plugin's level, and with it shut the level holds still.
///
/// The plugin once ran the compressor a sample at a time through a path that never
/// advanced the oscillator, so Sweep and Release Flutter did nothing in a host while the
/// component measured them working.
#[test]
fn the_sweep_moves_the_level_in_the_plugin_and_not_without_it() {
    let shut = level_swing_db(0.0);
    let swept = level_swing_db(12.0);
    assert!(
        shut < 0.5,
        "the level swung {shut:.2} dB with the sweep shut"
    );
    assert!(
        swept > 3.0,
        "a 12 dB sweep swung the level only {swept:.2} dB"
    );
}
