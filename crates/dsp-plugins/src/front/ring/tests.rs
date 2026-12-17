use dsp_core::{RingMod, RingRegion, MAX_CARRIER_HZ, SIGN_CHANGE_DEPTH};
use nice_plug::params::InternalParamMut;

use nice_plug::prelude::*;

use super::panel::*;
use super::params::*;
use super::*;
use crate::editor::SCOPE_POINTS;
use crate::presets::Recorder;
use crate::units::{set_host_tempo, TempoDivision, HALF_TURN_DEGREES};

/// The front end carries one component's controls and none of the engine's.
#[test]
fn the_ring_front_end_owns_only_what_it_uses() {
    let params = RingParams::default();
    let ids: Vec<String> = params
        .param_map()
        .into_iter()
        .map(|(id, _, _)| id)
        .collect();

    let mut expected = vec![
        "rmcar", "rmsync", "rmdiv", "rmdepth", "rmphase", "rmshape", "rmskew", "rmbias", "rmjit",
        "outgain",
    ];
    expected.sort_unstable();
    let mut got: Vec<&str> = ids.iter().map(String::as_str).collect();
    got.sort_unstable();
    assert_eq!(got, expected, "the ring front end's parameters");
}

/// The carrier knob reaches the whole of what the component offers.
///
/// A range narrower than the component's would make carriers unreachable from the panel,
/// and a wider one would be silently clamped, so the knob would stop doing anything before
/// it stopped turning.
#[test]
fn the_carrier_knob_covers_exactly_the_components_own_ceiling() {
    let p = RingParams::default();
    assert_eq!(p.carrier.preview_plain(0.0), MIN_CARRIER_HZ);
    assert_eq!(p.carrier.preview_plain(1.0), MAX_CARRIER_HZ);
}

/// There is no Mix on this panel, and there must not be one.
///
/// Blending the dry against the wet at `m` is the gain law again at depth `m * depth`, so
/// a Mix knob here would be a second copy of Depth under another name, two controls that
/// cannot disagree, and a patch reachable two ways. The component's
/// `a_blend_against_the_dry_is_this_control_again` is the arithmetic; this is the promise
/// that nobody adds the knob anyway, and it walks `param_map` rather than a list written
/// here so a control added later has to answer for itself (ADR-0018).
#[test]
fn the_panel_offers_no_blend_because_depth_is_the_blend() {
    let params = RingParams::default();
    for (id, _, _) in params.param_map() {
        let id = id.to_ascii_lowercase();
        for forbidden in ["mix", "wet", "dry", "blend"] {
            assert!(
                !id.contains(forbidden),
                "{id} looks like a blend, which Depth already is"
            );
        }
    }
}

/// A synced carrier reaches the slow end of the axis and cannot reach the other.
///
/// The honest shape of Sync here. A division is a rate, and the shortest one a host can
/// ask for at the fastest tempo the clamp allows is still a small fraction of the
/// carrier's ceiling, so the clangorous end of this plugin is simply not reachable in
/// time with a track. Worth stating as a test because the panel offers Sync on the same
/// knob as the free rate, which invites the assumption that the two cover the same ground.
#[test]
fn a_synced_carrier_cannot_reach_the_clangorous_end() {
    let p = RingParams::default();
    unsafe {
        p.sync._internal_set_plain_value(true);
    }
    let mut fastest = 0.0f32;
    for division in TempoDivision::variants().iter().enumerate() {
        let (i, _) = division;
        unsafe {
            p.carrier_div._internal_set_normalized_value(
                i as f32 / (TempoDivision::variants().len() - 1) as f32,
            );
        }
        // The fastest tempo `TempoDivision::rate_hz` will accept; past this it clamps.
        set_host_tempo(&p.tempo, 999.0);
        fastest = fastest.max(carrier_hz(&p));
    }
    assert!(
        fastest < MAX_CARRIER_HZ / 10.0,
        "a synced carrier reaches {fastest} Hz, which is no longer only the slow end"
    );
    // And it does leave the tremolo region, which is why the readout is a readout and not
    // a label fixed to the Sync switch.
    assert!(
        fastest > dsp_core::PITCH_FLOOR_HZ,
        "a synced carrier never leaves the tremolo region, so the readout cannot change"
    );
}

/// The plugin opens as the thing on the box.
#[test]
fn the_plugin_opens_as_the_effect_it_is_named_for() {
    let p = RingParams::default();
    assert_eq!(region(&p), RingRegion::Ring);
}

/// The presets tour the axis rather than crowding one end of it.
///
/// The list is this plugin's whole argument written as settings: one control walks from a
/// tremolo through amplitude modulation to ring modulation. A list that reached only one
/// region would be a ring modulator with a wide knob, which is the thing
/// `dsp-core/src/effects/README.md` says this is not.
#[test]
fn the_presets_stand_in_all_three_regions() {
    let mut seen: Vec<RingRegion> = Vec::new();
    for preset in PRESETS {
        let region = dsp_core::ring_region(preset.carrier_hz, preset.depth);
        if !seen.contains(&region) {
            seen.push(region);
        }
    }
    for region in [RingRegion::Tremolo, RingRegion::Amplitude, RingRegion::Ring] {
        assert!(
            seen.contains(&region),
            "no preset stands in the {} region",
            region.label()
        );
    }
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
        let p = RingParams::default();
        unsafe {
            p.sync._internal_set_plain_value(true);
            preset.apply(&p, &ParamSetter::new(&Recorder::default()));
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
    let p = RingParams::default();
    let within = |param: &FloatParam, v: f32, what: &str, name: &str| {
        let (lo, hi) = (param.preview_plain(0.0), param.preview_plain(1.0));
        assert!(
            v >= lo.min(hi) && v <= lo.max(hi),
            "{name} asks for {v} {what}, outside {lo}..{hi}"
        );
    };
    for preset in PRESETS {
        within(&p.carrier, preset.carrier_hz, "of carrier", preset.name);
        within(&p.depth, preset.depth, "of depth", preset.name);
        within(&p.stereo_phase, preset.stereo, "of stereo", preset.name);
        within(&p.shape, preset.shape, "of shape", preset.name);
        within(&p.skew, preset.skew, "of skew", preset.name);
        within(&p.bias, preset.bias, "of bias", preset.name);
        within(&p.jitter, preset.jitter, "of jitter", preset.name);
    }
}

/// A preset's stereo offset converts to the turns the component takes.
///
/// The control reads in degrees and the component takes turns, and the conversion lives in
/// two places: `process` and [`Preset::stereo_turns`]. A preset at a quarter turn that
/// reached the component as something else would be a width nobody chose.
#[test]
fn a_quarter_turn_of_stereo_reads_as_a_quarter_turn() {
    let wide = PRESETS
        .iter()
        .find(|p| p.name == "Wide Ring")
        .expect("the preset this checks");
    assert!((wide.stereo_turns() - 0.25).abs() < 1e-6);
}

/// The plugin modulates at the setting it opens on.
///
/// What `process` does to audio, through the one function that hands the panel's settings
/// to the carrier. At full depth the input tone is suppressed and the two sidebands are
/// what is left, so the output is loud and shares almost nothing with what went in, which
/// is the check that would fail if a control reached the component wrong, or did not reach
/// it at all. The equivalent of the Reverb's own default-setting test, which exists
/// because that plugin once shipped silent.
#[test]
fn the_plugin_modulates_at_the_setting_it_opens_on() {
    const N: usize = 4096;
    let p = RingParams::default();
    let mut ring = RingMod::new(48_000.0);
    configure(&mut ring, &p);

    let tone: Vec<f32> = (0..N)
        .map(|k| (std::f32::consts::TAU * 1_000.0 * k as f32 / 48_000.0).sin())
        .collect();
    let (mut l, mut r) = (tone.clone(), tone.clone());
    ring.process_in_place(&mut l, &mut r);

    let energy: f32 = l.iter().map(|x| x * x).sum();
    assert!(energy > 0.1 * N as f32, "the plugin opens silent: {energy}");

    let dot: f32 = l.iter().zip(&tone).map(|(a, b)| a * b).sum();
    let share = dot / tone.iter().map(|x| x * x).sum::<f32>();
    assert!(
        share.abs() < 0.05,
        "{share} of the input survives at the default depth, which is not a ring modulator"
    );
}

/// The stereo control reaches the carrier in the unit the carrier takes.
///
/// Degrees on the panel, turns in the component, and one conversion between them. At the
/// top of the knob's travel the two carriers are in opposition, which is the setting whose
/// cost the component's own test states, so a conversion that was out by a factor would
/// put that cost somewhere other than where the panel says it is.
#[test]
fn the_top_of_the_stereo_knob_reaches_half_a_turn() {
    let p = RingParams::default();
    unsafe {
        p.stereo_phase
            ._internal_set_plain_value(p.stereo_phase.preview_plain(1.0));
    }
    let mut ring = RingMod::new(48_000.0);
    configure(&mut ring, &p);
    assert!((ring.stereo_phase() - 0.5).abs() < 1e-6);
}

/// Every control is either a preset's business or declared not to be.
///
/// Walks `param_map` rather than a list written here, so a control added later is a
/// failing test until someone says which it is (ADR-0018). Out Gain is exempt because it
/// is where the player set their level; the division is exempt because a preset that
/// states a rate in hertz turns Sync off instead, which leaves the division doing nothing
/// and off the panel.
#[test]
fn every_control_is_either_a_presets_business_or_declared_exempt() {
    const EXEMPT: [&str; 2] = ["Out Gain", "Ring Div"];

    let p = RingParams::default();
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

/// The picture is the gain law, not a drawing of the oscillator.
///
/// The module header makes two arithmetic claims about that law, the gain averages
/// `1 - depth` over a cycle and bottoms out at `1 - 2 depth`, and the trace is the place a
/// reader meets them. If the picture and the claims ever disagree, one of them is wrong and
/// the picture is the one people will believe.
#[test]
fn the_carrier_picture_is_the_gain_law_itself() {
    for depth in [0.0, 0.25, 0.5, 0.75, 1.0] {
        let p = RingParams::default();
        unsafe { p.depth._internal_set_plain_value(depth) };
        // A sine, so the mean of the cycle is the mean of the law.
        unsafe { p.shape._internal_set_plain_value(0.0) };
        unsafe { p.skew._internal_set_plain_value(0.0) };
        unsafe { p.bias._internal_set_plain_value(0.0) };
        unsafe { p.jitter._internal_set_plain_value(0.0) };

        let (left, _, _) = carrier_trace(&p);
        let mean = left.iter().sum::<f32>() / left.len() as f32;
        let floor = left.iter().copied().fold(f32::INFINITY, f32::min);

        assert!(
            (mean - (1.0 - depth)).abs() < 0.02,
            "at depth {depth} the picture averages {mean} where the law says {}",
            1.0 - depth
        );
        assert!(
            (floor - (1.0 - 2.0 * depth)).abs() < 0.02,
            "at depth {depth} the picture bottoms out at {floor} where the law says {}",
            1.0 - 2.0 * depth
        );
    }
}

/// The trace crosses zero exactly where the region does.
///
/// Which of the three names a setting has earned is a readout on this panel, and the
/// boundary between two of them is the gain changing sign. That is a thing a picture can
/// show happening, so the picture and the readout have to agree about where it happens.
#[test]
fn the_picture_crosses_zero_where_the_region_says_it_does() {
    let below = RingParams::default();
    unsafe {
        below
            .depth
            ._internal_set_plain_value(SIGN_CHANGE_DEPTH - 0.05)
    };
    let (left, _, _) = carrier_trace(&below);
    assert!(
        left.iter().all(|&g| g >= -0.02),
        "under the sign-change depth the gain went to {}",
        left.iter().copied().fold(f32::INFINITY, f32::min)
    );

    let above = RingParams::default();
    unsafe {
        above
            .depth
            ._internal_set_plain_value(SIGN_CHANGE_DEPTH + 0.1)
    };
    let (left, _, _) = carrier_trace(&above);
    assert!(
        left.iter().any(|&g| g < 0.0),
        "over the sign-change depth nothing crossed zero"
    );
}

/// One cycle in the box, whatever the carrier is doing.
///
/// A tremolo at half a hertz and a ring at a kilohertz are the same picture of a different
/// cycle, which is the only way the shape knobs can be read at both ends of the axis.
#[test]
fn the_carrier_window_is_one_cycle_of_whatever_the_rate_is() {
    for hz in [0.5, 20.0, 440.0, 4000.0] {
        let p = RingParams::default();
        unsafe { p.sync._internal_set_plain_value(false) };
        unsafe { p.carrier._internal_set_plain_value(hz) };
        let (left, _, window_ms) = carrier_trace(&p);
        let expected = 1000.0 / carrier_hz(&p);
        assert!(
            (window_ms - expected).abs() < expected * 0.001,
            "at {hz} Hz the box says {window_ms} ms where one cycle is {expected} ms"
        );
        assert_eq!(left.len(), SCOPE_POINTS + 1);
    }
}

/// Half a turn of stereo puts the two traces in opposition.
///
/// The panel's own `half_a_turn_of_carrier_phase_cancels_in_mono` says what that setting
/// costs in the audio; this is the same fact in the picture, and it is why the right
/// channel is drawn at all.
#[test]
fn the_two_traces_separate_when_the_stereo_knob_turns() {
    let together = RingParams::default();
    unsafe { together.depth._internal_set_plain_value(1.0) };
    unsafe { together.stereo_phase._internal_set_plain_value(0.0) };
    let (l, r, _) = carrier_trace(&together);
    assert!(
        l.iter().zip(&r).all(|(a, b)| (a - b).abs() < 1e-6),
        "with no stereo offset the two channels drew different curves"
    );

    let apart = RingParams::default();
    unsafe { apart.depth._internal_set_plain_value(1.0) };
    unsafe {
        apart
            .stereo_phase
            ._internal_set_plain_value(HALF_TURN_DEGREES)
    };
    let (l, r, _) = carrier_trace(&apart);
    let worst = l
        .iter()
        .zip(&r)
        .map(|(a, b)| (a + b).abs())
        .fold(0.0f32, f32::max);
    assert!(
        worst < 0.05,
        "half a turn should leave the two channels as each other's negative, worst sum {worst}"
    );
}
