//! The front end's tests, in their own file so the module stays readable.

use nice_plug::params::InternalParamMut;
use nice_plug::prelude::*;

use super::*;
use crate::presets::Recorder;
use crate::LabParams;

/// No sound has two routes to it: the two menus share no preset.
///
/// Each list is a function in the core rather than a tag read here, so a preset is in one
/// or the other by construction and this cannot fail by a filter going wrong. What it can
/// still catch is the same sound written into both lists, which nothing else would notice:
/// the Lab is the delay and the reverb together and the Reverb is the tail, and a name on
/// both menus means one of them is offering something it cannot describe.
#[test]
fn the_two_menus_share_no_preset() {
    for mine in presets::all() {
        assert!(
            !crate::front::reverb::presets::all()
                .iter()
                .any(|theirs| theirs.name == mine.name),
            "{} is on both menus",
            mine.name
        );
    }
}

/// Every control a preset load writes is one the host registered.
///
/// A write to a held group reaches nothing: the wrapper looks the parameter up in the map
/// the plugin exposed, does not find it, and takes a branch that is a debug assertion and
/// no write at all, so in a release build the preset loads as a patch nobody chose. The
/// real `apply` runs through [`Recorder`], which records the gesture rather than looking
/// the parameter up, so the list is the writes themselves and not a table written here.
///
/// One preset is enough. `apply` calls the same writers whatever it is given, and which
/// writers those are is the whole of what this checks.
#[test]
fn every_control_a_preset_writes_is_one_the_host_can_see() {
    let p = LabParams::default();
    let shown: Vec<String> = p
        .param_map()
        .into_iter()
        // Safe: the parameter set outlives this call.
        .map(|(_, ptr, _)| unsafe { ptr.name() }.to_owned())
        .collect();

    let recorder = Recorder::default();
    presets::apply(&presets::all()[0], &p, &ParamSetter::new(&recorder));

    let unseen: Vec<String> = recorder
        .touched()
        .into_iter()
        .filter(|name| !shown.iter().any(|id| id == name))
        .collect();
    assert!(
        unseen.is_empty(),
        "a preset load writes controls the host never registered: {unseen:?}"
    );
}

/// No Lab preset asks for a setting that no parameter carries.
///
/// The Lab registers every group there is, so there is nothing for it to hide. What is
/// left are the three settings `crate::engine` pins: the tank's amplifier, its drive and
/// the character's position in the loop. A preset moving any of them would describe a
/// sound no front end in the suite can play, and it would load silently as whatever the
/// resolve pins instead.
///
/// Every mismatch is collected rather than asserted one at a time, because finding them
/// singly costs a round of discovery each.
#[test]
fn no_lab_preset_asks_for_a_setting_no_parameter_carries() {
    let base = dsp_core::Settings::base();
    let mut wrong: Vec<String> = Vec::new();

    for preset in presets::all() {
        let s = &preset.settings;
        let name = preset.name;
        if s.early
            .iter()
            .zip(&base.early)
            .any(|(d, b)| d.character_in_loop != b.character_in_loop)
        {
            wrong.push(format!("{name} wants character in the loop"));
        }
        if s.tank_amp != base.tank_amp {
            wrong.push(format!("{name} wants a tank amplifier"));
        }
        if (s.tank_drive - base.tank_drive).abs() > 1e-6 {
            wrong.push(format!("{name} wants tank drive {}", s.tank_drive));
        }
    }

    assert!(
        wrong.is_empty(),
        "these Lab presets ask for a setting nothing can write:\n  {}",
        wrong.join("\n  ")
    );
}

/// Every control this panel shows is one some preset puts somewhere.
///
/// The stronger half of the pair `crate::presets::controls_no_preset_moves` documents: a
/// control nothing demonstrates is a control nobody finds, and this menu is the only
/// documentation of the parameter space a player of this panel reads.
///
/// Two lists, because the two answers are not the same answer. [`EXEMPT`] is a decision,
/// one per control and for a reason that is not taste. [`UNDEMONSTRATED`] is a gap: a
/// control the panel draws and no preset here reaches, which `README.md` names. Checked
/// both ways, so a gap that gets filled fails here until it leaves the list, and the list
/// cannot outlive the gap.
#[test]
fn every_control_is_either_a_presets_business_or_declared_exempt() {
    /// Not sounds. The channel menu says what arrives, which is the host's question and not
    /// the patch's; the two mutes are monitoring, and `crate/presets.rs` is why a preset
    /// that cleared them would break auditioning; freeze holds whatever is in the tank, so a
    /// preset recalled into an empty one arrives silent.
    const EXEMPT: [&str; 4] = ["Channel Mode", "Mute Delay", "Mute Reverb", "Freeze"];

    /// Drawn here and reached by no preset on this menu. `README.md` has the list and the
    /// reason it is longer here than on any other panel.
    const UNDEMONSTRATED: [&str; 19] = [
        "Delay Sync",
        "Delay Div",
        "Trem Sync",
        "Trem Div",
        "Delay Offset",
        "Ring Separation",
        "Reverb Mod Bias",
        "Reverb Mod Jitter",
        "Matrix Mod Depth",
        "Matrix Mod Rate",
        "Matrix Mod Shape",
        "Matrix Mod Skew",
        "Matrix Mod Bias",
        "Matrix Mod Jitter",
        "Spread Mod Shape",
        "Spread Mod Skew",
        "Spread Mod Bias",
        "Spread Mod Jitter",
        "Width",
    ];

    let p = LabParams::default();
    let list = presets::all();
    let unmoved = crate::presets::controls_no_preset_moves(&p, list.len(), |index, setter| {
        presets::apply(&list[index], &p, setter)
    });

    let undeclared: Vec<&str> = unmoved
        .iter()
        .map(String::as_str)
        .filter(|name| !EXEMPT.contains(name) && !UNDEMONSTRATED.contains(name))
        .collect();
    assert!(
        undeclared.is_empty(),
        "neither demonstrated by a preset nor declared: {undeclared:?}"
    );

    let filled: Vec<&str> = UNDEMONSTRATED
        .into_iter()
        .filter(|name| !unmoved.iter().any(|got| got == name))
        .collect();
    assert!(
        filled.is_empty(),
        "a preset now demonstrates these, so they are no gap: {filled:?}"
    );
}

/// Every Lab preset is what the panel plays once it is loaded.
///
/// A preset is `Settings` and this panel is two tap engines with one medium and one sweep
/// between them, so a preset can say what no setting of the controls reaches: a medium per
/// engine, a cross-feed, a stereo phase, two times on one line. Loading it would be a patch
/// nobody chose, and `--bin presets` would be measuring a sound the plugin cannot make. So
/// each preset goes through the real `apply` and back through the real
/// `tap_engine_setting`, and every engine that can be heard must return as it was stated.
///
/// An engine can be heard through its own level, or through the other's taps crossing into
/// it, and only while the stage itself reaches the output or the tail. One that cannot be
/// heard is not compared: it is the default a preset leaves a silent engine at, and what it
/// holds cannot reach anything.
#[test]
fn every_lab_preset_survives_the_trip_through_the_panel() {
    use crate::params::taps::tap_engine_setting;
    use crate::params::{pitch_setting, tremolo_setting};
    use crate::units::DEFAULT_TEMPO;
    use dsp_core::controls::delay::DelaySetting;
    use dsp_core::{PitchSetting, TremoloSetting};

    // Taken apart field by field, so a setting that gains one fails to compile here.
    fn pitch_figures(s: &PitchSetting) -> Vec<f32> {
        let PitchSetting {
            cents,
            delay_ms,
            level,
            pan,
            mod_depth,
            mod_rate_hz,
            mod_shape,
            mod_skew,
            mod_bias,
            mod_jitter,
        } = *s;
        let wobble = [
            mod_depth,
            mod_rate_hz,
            mod_shape,
            mod_skew,
            mod_bias,
            mod_jitter,
        ];
        [&cents[..], &delay_ms, &level, &pan, &wobble].concat()
    }
    fn trem_figures(s: &TremoloSetting) -> Vec<f32> {
        let TremoloSetting {
            rate_hz,
            depth,
            shape,
            skew,
            bias,
            jitter,
            stereo_turns,
            band_turns,
            crossover_hz,
        } = *s;
        vec![
            rate_hz,
            depth,
            shape,
            skew,
            bias,
            jitter,
            stereo_turns,
            band_turns,
            crossover_hz,
        ]
    }
    fn near(want: &[f32], got: &[f32]) -> bool {
        want.iter()
            .zip(got)
            .all(|(w, g)| (w - g).abs() <= 1e-3 * w.abs().max(1.0))
    }

    fn differences(want: &DelaySetting, got: &DelaySetting) -> Vec<String> {
        let mut out = Vec::new();
        let mut close = |what: &str, w: f32, g: f32| {
            if (w - g).abs() > 1e-3 * w.abs().max(1.0) {
                out.push(format!("{what} {w} came back {g}"));
            }
        };
        close("time L", want.time_ms.0, got.time_ms.0);
        close("time R", want.time_ms.1, got.time_ms.1);
        close("offset L", want.offset.0, got.offset.0);
        close("offset R", want.offset.1, got.offset.1);
        close("feedback L", want.feedback.0, got.feedback.0);
        close("feedback R", want.feedback.1, got.feedback.1);
        close("cross-feed L", want.crossfeed.0, got.crossfeed.0);
        close("cross-feed R", want.crossfeed.1, got.crossfeed.1);
        close("damping", want.damping_hz, got.damping_hz);
        close("diffusion", want.diffusion, got.diffusion);
        close("character", want.character, got.character);
        close("spread", want.tap_spread, got.tap_spread);
        close("tap count", want.tap_count as f32, got.tap_count as f32);
        close("sweep depth", want.mod_depth_ms, got.mod_depth_ms);
        close("sweep rate", want.mod_rate_hz, got.mod_rate_hz);
        close("sweep shape", want.mod_shape_axis, got.mod_shape_axis);
        close("sweep skew", want.mod_skew, got.mod_skew);
        close("sweep bias", want.mod_bias, got.mod_bias);
        close("sweep jitter", want.mod_jitter, got.mod_jitter);
        close(
            "stereo phase",
            want.mod_stereo_phase_turns,
            got.mod_stereo_phase_turns,
        );
        for (i, (w, g)) in want
            .taps
            .iter()
            .zip(&got.taps)
            .take(want.tap_count)
            .enumerate()
        {
            let n = i + 1;
            close(&format!("tap {n} spacing"), w.spacing, g.spacing);
            close(&format!("tap {n} level"), w.gain, g.gain);
            close(&format!("tap {n} pan"), w.pan, g.pan);
            close(&format!("tap {n} send"), w.send, g.send);
            close(&format!("tap {n} cross"), w.cross, g.cross);
            close(&format!("tap {n} depth"), w.depth_scale, g.depth_scale);
            close(&format!("tap {n} phase"), w.phase_turns, g.phase_turns);
        }
        if want.flavour != got.flavour {
            out.push(format!(
                "medium {:?} came back {:?}",
                want.flavour, got.flavour
            ));
        }
        if want.character_in_loop != got.character_in_loop {
            out.push("the character left the loop".to_owned());
        }
        out
    }

    let mut wrong: Vec<String> = Vec::new();
    for preset in presets::all() {
        let p = LabParams::default();
        let recorder = Recorder::default();
        presets::apply(&preset, &p, &ParamSetter::new(&recorder));

        let e = p.early_params();
        let back = [
            tap_engine_setting(e.a, e.medium, e.sweep, Some(e.cross_a), DEFAULT_TEMPO),
            tap_engine_setting(e.b, e.medium, e.sweep, Some(e.cross_b), DEFAULT_TEMPO),
        ];
        let s = &preset.settings;

        // The inserts whether or not they are fed: a preset writes both whole, and one that
        // did not would leave them at the last one's.
        let i = p.insert_params();
        let pitch = pitch_setting(i.pitch);
        if !near(&pitch_figures(&s.pitch), &pitch_figures(&pitch)) {
            wrong.push(format!(
                "{}: {:?} came back {pitch:?}",
                preset.name, s.pitch
            ));
        }
        let trem = tremolo_setting(i.tremolo, DEFAULT_TEMPO);
        if !near(&trem_figures(&s.tremolo), &trem_figures(&trem)) {
            wrong.push(format!(
                "{}: {:?} came back {trem:?}",
                preset.name, s.tremolo
            ));
        }

        let reaches_a_sum =
            s.levels.delay_level + s.levels.send + s.levels.delay_to_trem * s.levels.trem_level;
        if reaches_a_sum == 0.0 {
            continue;
        }
        let levels = [s.levels.early_a, s.levels.early_b];
        for (i, name) in ["A", "B"].into_iter().enumerate() {
            let other = &s.early[1 - i];
            let crossed_into = other
                .taps
                .iter()
                .take(other.tap_count)
                .any(|t| t.cross > 0.0);
            if levels[i] == 0.0 && !crossed_into {
                continue;
            }
            for d in differences(&s.early[i], &back[i]) {
                wrong.push(format!("{} engine {name}: {d}", preset.name));
            }
        }
    }

    assert!(
        wrong.is_empty(),
        "these Lab presets say what the panel cannot play:\n  {}",
        wrong.join("\n  ")
    );
}

/// On a send the levels are the send's, the measured make-up gain included.
#[test]
fn in_send_a_preset_leaves_mix_and_gain_alone() {
    let p = crate::LabParams::default();
    let send = crate::params::SendTargets {
        mix: Some(&p.output.mix),
        gain: &p.output.output_gain,
        dry: None,
    };
    for preset in presets::all() {
        let written = crate::presets::sent_and_written(&p.output_mode, &send, |s| {
            presets::apply(&preset, &p, s)
        });
        assert!(
            written.is_empty(),
            "{} wrote {written:?} on a send",
            preset.name
        );
    }
}

/// A Lab with its smoothers woken at `set`'s values, as a host's activate leaves one.
fn awake(set: impl FnOnce(&LabParams)) -> BitShopLab {
    let mut plugin = BitShopLab::default();
    let params = plugin.params();
    let lab = LabParams::default();
    set(&lab);
    for ((_, from, _), (_, to, _)) in lab.param_map().into_iter().zip(params.param_map()) {
        // Safe: both parameter sets outlive this loop, and there is no host to tell.
        unsafe {
            to._internal_set_normalized_value(from.unmodulated_normalized_value());
            to._internal_update_smoother(48_000.0, true);
        }
    }
    plugin.state.activate(48_000.0, BLOCK);
    plugin.state.reset(true, true);
    plugin
}

const BLOCK: usize = 512;

/// Two seconds of a held tone through the plugin, left side.
fn played(set: impl FnOnce(&LabParams)) -> Vec<f32> {
    let mut plugin = awake(set);
    let mut out = Vec::new();
    for block in 0..(96_000 / BLOCK) {
        let at = |k: usize| (block * BLOCK + k) as f32;
        let tone = |k: usize| 0.25 * (std::f32::consts::TAU * 500.0 * at(k) / 48_000.0).sin();
        out.extend_from_slice(&render(&mut plugin, std::array::from_fn(tone)));
    }
    out
}

/// One block through the engine as `process` runs it, left side.
fn render(plugin: &mut BitShopLab, input: [f32; BLOCK]) -> [f32; BLOCK] {
    let (mut l, mut r) = (input, input);
    let mut buffer = Buffer::default();
    unsafe {
        buffer.set_slices(BLOCK, |slices| {
            slices.clear();
            slices.push(&mut l);
            slices.push(&mut r);
        });
    }
    plugin.render_for_test(&mut buffer);
    l
}

/// Each of the inserts' nine cells reaches the engine's level of the same name.
///
/// Nine rows filled by nine lines that differ in one word, so a pair swapped is the mistake
/// to expect, and it is one no sound announces: a feed arrives somewhere whichever it is.
/// Every cell is given a level of its own and read back off the ramp the engine plays.
#[test]
fn every_insert_feed_reaches_the_level_of_its_name() {
    let mut plugin = awake(|p| {
        let f = &p.feeds;
        let cells = [
            &f.input_to_pitch,
            &f.pitch_to_delay,
            &f.pitch_to_reverb,
            &f.pitch_to_trem,
            &f.pitch_level,
            &f.input_to_trem,
            &f.delay_to_trem,
            &f.late_to_trem,
            &f.trem_level,
        ];
        for (i, cell) in cells.into_iter().enumerate() {
            // Safe: there is no host here to tell that a parameter moved.
            unsafe { cell._internal_set_plain_value(0.1 * (i + 1) as f32) };
        }
    });
    render(&mut plugin, [0.0; BLOCK]);

    let ramps = plugin.state.engine.levels_mut();
    let rows = [
        ("In -> Pitch", &ramps.input_to_pitch),
        ("Pitch -> Early", &ramps.pitch_to_delay),
        ("Pitch -> Late", &ramps.pitch_to_reverb),
        ("Pitch -> Trem", &ramps.pitch_to_trem),
        ("Pitch -> Out", &ramps.pitch_level),
        ("In -> Trem", &ramps.input_to_trem),
        ("Early -> Trem", &ramps.delay_to_trem),
        ("Late -> Trem", &ramps.late_to_trem),
        ("Trem -> Out", &ramps.trem_level),
    ];
    for (i, (name, row)) in rows.into_iter().enumerate() {
        let want = 0.1 * (i + 1) as f32;
        assert!(
            (row[BLOCK - 1] - want).abs() < 1e-5,
            "{name} is set to {want} and the engine plays {}",
            row[BLOCK - 1]
        );
    }
}

/// The inserts play what their controls say, and say nothing until something feeds them.
///
/// The half the cells cannot show: a feed into a tremolo left at its defaults is still a
/// tremolo, so a resolve that dropped the group would pass every test of the routing. Each
/// insert is heard alone and wet, at two settings of one of its own controls.
#[test]
fn an_insert_plays_its_own_controls_and_only_when_fed() {
    let alone = |p: &LabParams| unsafe {
        p.output.mix._internal_set_plain_value(1.0);
        p.routing.input_to_delay._internal_set_plain_value(0.0);
        p.routing.input_to_reverb._internal_set_plain_value(0.0);
    };
    let apart = |a: &[f32], b: &[f32]| {
        a.iter()
            .zip(b)
            .map(|(x, y)| (x - y).abs())
            .fold(0.0f32, f32::max)
    };

    let trem = |fed: f32, depth: f32| {
        played(|p| unsafe {
            alone(p);
            p.feeds.input_to_trem._internal_set_plain_value(fed);
            p.feeds.trem_level._internal_set_plain_value(1.0);
            p.tremolo.depth._internal_set_plain_value(depth);
        })
    };
    assert!(apart(&trem(1.0, 0.0), &trem(1.0, 1.0)) > 0.1, "Trem Depth");
    assert_eq!(
        apart(&trem(0.0, 0.0), &trem(0.0, 1.0)),
        0.0,
        "unfed tremolo"
    );

    let pitch = |fed: f32, cents: f32| {
        played(|p| unsafe {
            alone(p);
            p.feeds.input_to_pitch._internal_set_plain_value(fed);
            p.feeds.pitch_level._internal_set_plain_value(1.0);
            p.pitch.cents_1._internal_set_plain_value(cents);
        })
    };
    assert!(apart(&pitch(1.0, 5.0), &pitch(1.0, 40.0)) > 0.1, "V1 Cents");
    assert_eq!(
        apart(&pitch(0.0, 5.0), &pitch(0.0, 40.0)),
        0.0,
        "unfed voices"
    );
}
