//! The front end's tests, in their own file so the module stays readable.

use nice_plug::prelude::*;

use super::*;
use crate::headless::Rig;
use crate::presets::Recorder;
use crate::LabParams;

/// The Lab offers its own presets, then the Reverb's, then the Mega's, and neither of
/// those offers the Lab's.
///
/// Promotion runs one way, into the plugin that contains another: the Lab plays the tail
/// and the two tap engines, and neither home can play the rest. Every name on the Lab's
/// menu is its own, so a name used in two homes, which nothing else would notice, fails
/// here as a name twice on one menu.
#[test]
fn the_lab_offers_its_own_presets_then_the_reverbs_then_the_megas() {
    let offered = presets::offered();
    let own = crate::presets::lab();
    let reverb = crate::front::reverb::presets::all();
    let mega = crate::front::mega::PRESETS;
    let want: Vec<(&str, Option<&str>)> = own
        .iter()
        .map(|p| (p.name, None))
        .chain(reverb.iter().map(|p| (p.name, Some("From the Reverb"))))
        .chain(mega.iter().map(|p| (p.name, Some("From the Mega"))))
        .collect();
    let got: Vec<(&str, Option<&str>)> = offered.iter().map(|p| (p.name(), p.heading())).collect();
    assert_eq!(
        got, want,
        "each home's presets, in its order, under its name"
    );
    for (i, a) in offered.iter().enumerate() {
        assert!(
            !offered[..i].iter().any(|b| b.name() == a.name()),
            "{} is twice on the Lab's menu",
            a.name()
        );
    }
}

/// The core presets on the menu, for a check that reads `Settings` rather than what a
/// load writes. The Mega's are not among them, and what they hold is the Mega's own
/// panel, which `every_mega_preset_plays_the_same_in_the_lab` holds them to.
fn core_offered() -> Vec<presets::Preset> {
    let mut list = crate::presets::lab();
    list.extend(crate::presets::reverb());
    list
}

/// Two seconds of one burst through a preset's home and through the Lab, and what is wrong.
///
/// The condition for a promotion (ADR-0077): the preset is loaded into both real plugins
/// through their own writers, the same signal is played through both, and the outputs
/// have to agree to the bit, tail included. The Lab as it opens plays beside them, so a
/// load that wrote nothing cannot pass as a match.
fn against_the_lab<H: Plugin + Default>(
    name: &str,
    mut home: Rig<H>,
    mut lab: Rig<BitShopLab>,
) -> Option<String> {
    let mut untouched = Rig::<BitShopLab>::new(48_000.0, COMPARE_BLOCK);
    let (mut worst, mut peak, mut moved) = (0.0f32, 0.0f32, 0.0f32);
    let mut seed = 0x2545_f491u32;
    // A quarter second of signal, then the tail.
    for block in 0..(96_000 / COMPARE_BLOCK) {
        let (mut l, mut r) = ([0.0f32; COMPARE_BLOCK], [0.0f32; COMPARE_BLOCK]);
        for k in 0..COMPARE_BLOCK {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let noise = (seed >> 8) as f32 / (1u32 << 24) as f32 - 0.5;
            let t = (block * COMPARE_BLOCK + k) as f32 / 48_000.0;
            let on = if t < 0.25 { 1.0 } else { 0.0 };
            l[k] = on * (0.3 * (std::f32::consts::TAU * 330.0 * t).sin() + 0.1 * noise);
            r[k] = on * (0.3 * (std::f32::consts::TAU * 440.0 * t).sin() - 0.1 * noise);
        }
        let (hl, hr) = home.process(&l, &r);
        let theirs: Vec<f32> = hl.iter().chain(hr).copied().collect();
        let (ul, ur) = untouched.process(&l, &r);
        let opened: Vec<f32> = ul.iter().chain(ur).copied().collect();
        let (ll, lr) = lab.process(&l, &r);
        for ((a, b), o) in theirs.iter().zip(ll.iter().chain(lr)).zip(&opened) {
            worst = worst.max((a - b).abs());
            peak = peak.max(a.abs());
            moved = moved.max((b - o).abs());
        }
    }
    if peak < 1e-3 {
        Some(format!("{name}: silent at home, so nothing was compared"))
    } else if moved < 1e-3 {
        Some(format!(
            "{name}: plays as the Lab opens, so the load wrote nothing"
        ))
    } else if worst > 0.0 {
        Some(format!(
            "{name}: differs by {worst:.3e} against a peak of {peak:.3}"
        ))
    } else {
        None
    }
}

const COMPARE_BLOCK: usize = 256;

/// A rig of `P` with a preset loaded through `load` and every smoother arrived.
fn loaded<P: Plugin + Default>(load: impl FnOnce(&mut P, &ParamSetter)) -> Rig<P> {
    let mut rig = Rig::<P>::new(48_000.0, COMPARE_BLOCK);
    load(rig.plugin(), &ParamSetter::new(&Recorder::default()));
    rig.arrive();
    rig
}

/// Every Reverb preset plays in the Lab exactly as it plays in the Reverb.
///
/// The Reverb holds the groups it hides at the values the Lab is written to, which is
/// what `no_reverb_preset_needs_a_group_the_panel_hides` keeps true from the other side.
#[test]
fn every_reverb_preset_plays_the_same_in_the_lab() {
    use crate::front::reverb::{self, BitShopReverb};
    let wrong: Vec<String> = reverb::presets::all()
        .iter()
        .filter_map(|preset| {
            let home =
                loaded(|h: &mut BitShopReverb, s| reverb::presets::apply(preset, &h.params, s));
            let lab = loaded(|l: &mut BitShopLab, s| presets::apply(preset, &l.params, s));
            against_the_lab(preset.name, home, lab)
        })
        .collect();
    assert!(wrong.is_empty(), "\n{}", wrong.join("\n"));
}

/// Every Mega preset plays in the Lab exactly as it plays in the Mega.
///
/// The Mega is a chain over components and the Lab is a view of `Engine`, so unlike the
/// Reverb's this is two implementations agreeing, not one plugin hiding part of another.
#[test]
fn every_mega_preset_plays_the_same_in_the_lab() {
    use crate::front::mega::{BitShopMega, PRESETS};
    let wrong: Vec<String> = PRESETS
        .iter()
        .filter_map(|preset| {
            let home = loaded(|h: &mut BitShopMega, s| preset.apply(&h.params, s));
            let lab = loaded(|l: &mut BitShopLab, s| presets::apply_mega(preset, &l.params, s));
            against_the_lab(preset.name, home, lab)
        })
        .collect();
    assert!(wrong.is_empty(), "\n{}", wrong.join("\n"));
}

/// Every control a preset load writes is one the host registered.
///
/// A write to a held group reaches nothing: the wrapper looks the parameter up in the map
/// the plugin exposed, does not find it, and takes a branch that is a debug assertion and
/// no write at all, so in a release build the preset loads as a patch nobody chose. The
/// real `apply` runs through [`Recorder`], which records the gesture rather than looking
/// the parameter up, so the list is the writes themselves and not a table written here.
///
/// One preset of each kind is enough: a core preset goes through the same writers whichever
/// it is, and a Mega one through those and the Mega's own, and which writers those are is
/// the whole of what this checks.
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
    let setter = ParamSetter::new(&recorder);
    presets::apply(&crate::presets::lab()[0], &p, &setter);
    presets::apply_mega(&crate::front::mega::PRESETS[0], &p, &setter);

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

    for preset in core_offered() {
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
    const UNDEMONSTRATED: [&str; 12] = [
        "Trem Sync",
        "Trem Div",
        "Delay Offset",
        "Ring Separation",
        "Matrix Mod Shape",
        "Matrix Mod Skew",
        "Matrix Mod Bias",
        "Matrix Mod Jitter",
        "Spread Mod Shape",
        "Spread Mod Skew",
        "Spread Mod Bias",
        "Spread Mod Jitter",
    ];

    let p = LabParams::default();
    let list = presets::offered();
    let unmoved = crate::presets::controls_no_preset_moves(&p, list.len(), |index, setter| {
        list[index].apply(&p, setter)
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
    for preset in core_offered() {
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
    for preset in presets::offered() {
        let written =
            crate::presets::sent_and_written(&p.output_mode, &send, |s| preset.apply(&p, s));
        assert!(
            written.is_empty(),
            "{} wrote {written:?} on a send",
            preset.name()
        );
    }
}

const BLOCK: usize = 512;

/// Two seconds of a held tone through the Lab with `set` applied, left side.
fn played(set: &[(&str, f32)]) -> Vec<f32> {
    let mut rig = Rig::<BitShopLab>::new(48_000.0, BLOCK);
    for (id, plain) in set {
        rig.set(id, *plain);
    }
    let mut out = Vec::new();
    for block in 0..(96_000 / BLOCK) {
        let at = |k: usize| (block * BLOCK + k) as f32;
        let tone: [f32; BLOCK] = std::array::from_fn(|k| {
            0.25 * (std::f32::consts::TAU * 500.0 * at(k) / 48_000.0).sin()
        });
        out.extend_from_slice(rig.process(&tone, &tone).0);
    }
    out
}

/// Each of the inserts' nine cells reaches the engine's level of the same name.
///
/// Nine rows filled by nine lines that differ in one word, so a pair swapped is the mistake
/// to expect, and it is one no sound announces: a feed arrives somewhere whichever it is.
/// Every cell is given a level of its own and read back off the ramp the engine plays.
#[test]
fn every_insert_feed_reaches_the_level_of_its_name() {
    const CELLS: [&str; 9] = [
        "inpitch", "pitdly", "pitrev", "pittrm", "pitlvl", "intrem", "dlytrm", "revtrm", "trmlvl",
    ];
    let level = |i: usize| 0.1 * (i + 1) as f32;

    let mut rig = Rig::<BitShopLab>::new(48_000.0, BLOCK);
    for (i, id) in CELLS.into_iter().enumerate() {
        rig.set(id, level(i));
    }
    rig.process(&[0.0; BLOCK], &[0.0; BLOCK]);

    let ramps = rig.plugin().state.engine.levels_mut();
    let rows = [
        &ramps.input_to_pitch,
        &ramps.pitch_to_delay,
        &ramps.pitch_to_reverb,
        &ramps.pitch_to_trem,
        &ramps.pitch_level,
        &ramps.input_to_trem,
        &ramps.delay_to_trem,
        &ramps.late_to_trem,
        &ramps.trem_level,
    ];
    for (i, (id, row)) in CELLS.into_iter().zip(rows).enumerate() {
        let (want, got) = (level(i), row[BLOCK - 1]);
        assert!(
            (got - want).abs() < 1e-5,
            "`{id}` is set to {want} and the engine plays {got}"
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
    // The widest the output moves between two settings of `control`, with `feed` at `fed`.
    let moved = |feed: &str, fed: f32, level: &str, control: &str, settings: [f32; 2]| {
        let [a, b] = settings.map(|value| {
            played(&[
                ("mix", 1.0),
                ("infeedd", 0.0),
                ("infeedr", 0.0),
                (feed, fed),
                (level, 1.0),
                (control, value),
            ])
        });
        a.iter()
            .zip(&b)
            .map(|(x, y)| (x - y).abs())
            .fold(0.0f32, f32::max)
    };

    let depth = |fed| moved("intrem", fed, "trmlvl", "t_depth", [0.0, 1.0]);
    assert!(depth(1.0) > 0.1, "Trem Depth");
    assert_eq!(depth(0.0), 0.0, "an unfed tremolo is heard");

    let cents = |fed| moved("inpitch", fed, "pitlvl", "p_cents1", [5.0, 40.0]);
    assert!(cents(1.0) > 0.1, "V1 Cents");
    assert_eq!(cents(0.0), 0.0, "unfed voices are heard");
}
