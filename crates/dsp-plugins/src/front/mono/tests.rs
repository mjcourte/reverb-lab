//! What this front end has to keep true.

use super::presets::PRESETS;
use nice_plug::prelude::*;

use super::params::*;
use crate::presets::Recorder;
use crate::units::TempoDivision;

/// The plugin is one line read once, and the controls say so.
///
/// Not a count for its own sake: the Multitap could express every preset here, and did, by
/// holding its grid at one tap with Spread at zero. The claim is that nothing on this panel
/// can place a second read, so there is no degenerate case to hold it in.
#[test]
fn there_is_no_second_read_to_place() {
    let p = MonoParams::default();
    let s = mono_setting(&p);
    assert_eq!(s.tap_count, 1, "the resolve asked for more than one read");
    assert_eq!(
        s.time_ms.0, s.time_ms.1,
        "the two lines are at different times, which is the Dual Delay's job"
    );
}

/// Cross-feed is absent because it could not be heard, which is measured and not assumed.
///
/// `a_symmetric_crossfeed_is_invisible_through_a_spread_tap` in `dsp-core` holds the
/// general statement; this is the part of it this panel rests on. One time and one read
/// means both lines carry the same samples, and a rotation of a pair that is already equal
/// returns it unchanged.
#[test]
fn the_resolve_asks_for_no_crossfeed() {
    let p = MonoParams::default();
    assert_eq!(
        mono_setting(&p).crossfeed,
        (0.0, 0.0),
        "a cross-feed reached the resolve from a panel that has no control for it"
    );
}

/// Every preset is reachable from the panel, control for control.
///
/// The property the preset tests here exist for: `still_applies` is what greys the name out
/// when a knob moves, so a preset whose own figures do not satisfy it is one the list can
/// never show as selected.
#[test]
fn every_preset_recognises_the_patch_it_just_wrote() {
    for preset in PRESETS {
        let p = MonoParams::default();
        let recorder = Recorder::default();
        preset.apply(&p, &ParamSetter::new(&recorder));
        assert!(
            preset.still_applies(&p),
            "{} does not recognise the patch it writes",
            preset.name
        );
    }
}

/// A preset writes through the host, so the host learns about every control it moved.
#[test]
fn applying_a_preset_tells_the_host_about_each_control() {
    let p = MonoParams::default();
    let recorder = Recorder::default();
    PRESETS[0].apply(&p, &ParamSetter::new(&recorder));
    assert!(
        !recorder.touched().is_empty(),
        "a preset was applied without a single gesture reaching the host"
    );
}

/// Slapback has no loop, and that is the whole of what it is.
///
/// Worth its own test because a feedback of zero is the one figure a "sensible default"
/// would quietly raise: one reflection is the sound, and a second repeat is a different
/// effect wearing the same name.
#[test]
fn slapback_is_one_reflection_and_not_a_short_delay() {
    let preset = PRESETS
        .iter()
        .find(|p| p.name == "Slapback")
        .expect("the preset is in the table");
    assert_eq!(preset.feedback, 0.0, "slapback grew a tail");
    assert!(
        preset.time_ms < 150.0,
        "slapback at {} ms is a delay, not a slap",
        preset.time_ms
    );
}

/// The synced presets state a division and turn Sync on, so the division is what plays.
///
/// The failure this catches has happened: a preset that sets a division while leaving Sync
/// off plays its millisecond time instead, and the panel shows a division that is not the
/// one being heard.
#[test]
fn a_preset_that_names_a_division_is_actually_synced() {
    for preset in PRESETS {
        if preset.div != PLAIN_DIV {
            assert!(
                preset.sync,
                "{} names a division but leaves Sync off",
                preset.name
            );
        }
    }
}

/// The division a preset that says nothing about tempo is left at.
const PLAIN_DIV: TempoDivision = TempoDivision::Eighth;

/// A control nothing reaches for is a control nobody finds.
///
/// Diffusion is on this panel because the simplest front end in the set is the best place
/// to hear what it does, one line, one tap, nothing else moving. A table where every
/// preset left it at zero would make that argument and then not show it.
#[test]
fn at_least_one_preset_actually_diffuses() {
    let diffusing: Vec<&str> = PRESETS
        .iter()
        .filter(|p| p.diffusion > 0.0)
        .map(|p| p.name)
        .collect();
    assert!(
        !diffusing.is_empty(),
        "no preset diffuses, so nothing on the panel demonstrates the control"
    );
}

/// `Diffused Quarter` says the repeats stay on the beat, and at full diffusion that is a
/// claim about the loop-length correction rather than about the time knob.
///
/// Four allpasses in the feedback path lengthen the loop by their summed lengths, so
/// without the correction a synced quarter walks later every lap, and it walks by a fixed
/// number of milliseconds, which means the error is a larger share of the bar the faster
/// the tempo. Checked at three tempos for that reason, and against the host's quarter
/// rather than a figure written here, since a synced preset has no time of its own.
///
/// Measured by energy centroid: at full amount every repeat is a smear tens of
/// milliseconds wide and its brightest sample wanders inside it.
#[test]
fn diffused_quarter_stays_on_the_quarter_at_every_tempo() {
    use crate::units::set_host_tempo;
    use dsp_core::StereoDelay;

    let preset = PRESETS
        .iter()
        .find(|p| p.name == "Diffused Quarter")
        .expect("the preset is in the table");
    assert!(
        preset.diffusion > 0.0,
        "the preset stopped diffusing, so this is measuring the plain one"
    );

    let fs = 48_000.0;
    for bpm in [90.0f32, 120.0, 150.0] {
        let p = MonoParams::default();
        let recorder = Recorder::default();
        preset.apply(&p, &ParamSetter::new(&recorder));
        set_host_tempo(&p.tempo, bpm);

        let s = mono_setting(&p);
        let quarter = 60_000.0 / bpm;
        assert!(
            (s.time_ms.0 - quarter).abs() < 0.5,
            "at {bpm} BPM the preset resolved to {} ms rather than a {quarter:.1} ms quarter",
            s.time_ms.0
        );

        let mut d = StereoDelay::new(fs, 4.0);
        s.apply_to(&mut d);
        assert!(d.diffusion() > 0.0, "the amount did not reach the engine");
        d.clear();

        let n = (fs * 2.6) as usize;
        let (mut il, silence) = (vec![0.0f32; n], vec![0.0f32; n]);
        il[0] = 1.0;
        let (mut ol, mut or_) = (vec![0.0f32; n], vec![0.0f32; n]);
        d.process(&il, &silence, &mut ol, &mut or_);

        // Laps two and three. The first is read from the line rather than from the loop,
        // so no loop length can move it and it would pass whatever the correction did.
        for lap in 2..=3 {
            let want = quarter * lap as f32;
            let half = quarter * 0.45;
            let a = ((want - half) * 1e-3 * fs) as usize;
            let b = (((want + half) * 1e-3 * fs) as usize).min(n);
            let energy: f32 = ol[a..b].iter().map(|v| v * v).sum();
            assert!(energy > 0.0, "nothing arrived near lap {lap} at {bpm} BPM");
            let centroid = ol[a..b]
                .iter()
                .enumerate()
                .map(|(i, v)| ((a + i) as f32 / fs * 1000.0) * v * v)
                .sum::<f32>()
                / energy;
            assert!(
                (centroid - want).abs() < quarter * 0.03,
                "at {bpm} BPM lap {lap} is centred at {centroid:.1} ms rather than \
                 {want:.1}, so the diffusers have walked the beat"
            );
        }
    }
}

/// On a send the levels are the send's: a preset neither writes Mix nor loses its name for
/// leaving it where the send put it.
#[test]
fn in_send_a_preset_leaves_mix_and_gain_alone() {
    let p = MonoParams::default();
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
