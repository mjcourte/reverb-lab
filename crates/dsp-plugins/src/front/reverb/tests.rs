//! The front end's tests, in their own file so the module stays readable.

use nice_plug::params::{InternalParamMut, Params};

use nice_plug::prelude::*;

use super::panel::*;
use super::params::*;
use super::plugin::*;
use super::*;
use crate::presets::Recorder;
use crate::units::DEFAULT_TEMPO;
use std::sync::Arc;

/// The host sees the groups this panel shows and none of the ones it holds.
///
/// The ids are the Lab's own: `#[nested]` without an `id_prefix` inlines a child's fields
/// unprefixed, which is what lets a front end expose a subset without renaming anything,
/// and is why un-holding a group leaves every saved session reading the values it saved.
#[test]
fn the_reverb_front_end_shows_the_groups_it_owns() {
    let params = ReverbParams::default();
    let ids: Vec<String> = params
        .param_map()
        .into_iter()
        .map(|(id, _, _)| id)
        .collect();

    assert_eq!(
        ids.len(),
        43,
        "the panel's groups came to {} parameters, not 43: {ids:?}",
        ids.len()
    );

    // A sample of each held group, `EarlyMixGroup` included. If one of these appears,
    // a group stopped being held and the panel owes it controls. `dlevel` and
    // `dsend` are the early stage's level and its drive into the tail: this front
    // end has no early reflections at all, so it has no amount of them either, and
    // `../DEAD-ENDS.md` is the measurement that says it is owed neither.
    for hidden in [
        "dlevel", "dsend", "outceil", "llevel", "lmute", "dtimel", "dtaps", "dflav", "tremrate",
        "in2dly", "mpcents", "ltopo", "linfocus", "lringamt", "lgsep",
    ] {
        assert!(
            !ids.iter().any(|id| id == hidden),
            "{hidden} is exposed, but nothing on this panel writes it"
        );
    }
}

/// Every parameter the Lab has outside its early stage is either shown by this panel or in
/// a held group.
///
/// `held_groups` is a hand-written list, and a hand-written list of groups is a list
/// that falls behind the struct. It has to be one, a held group is by definition not
/// in `param_map`, so there is nothing to derive it from, but the Lab's own parameter
/// set is the full set, so shown plus held has to come back to it, less the stage this
/// panel does not have at all.
///
/// Without this, a group added to the struct and forgotten here is a group whose
/// smoothers are never woken, which is silence rather than a wrong default.
#[test]
fn every_parameter_this_panel_does_not_show_is_in_a_group_it_holds() {
    let params = ReverbParams::default();
    let mut reached: Vec<String> = params
        .param_map()
        .into_iter()
        .map(|(id, _, _)| id)
        .collect();
    for group in params.held_groups() {
        reached.extend(group.param_map().into_iter().map(|(id, _, _)| id));
    }
    reached.sort();

    // The Lab's set less its early stage, its inserts and its Lengthen and late voices, which
    // this panel has none of and the resolve is told so (`EngineParams::early`,
    // `EngineParams::inserts`, `EngineParams::partials`). Matched on the parameter itself rather than on an
    // id, because a nested group's own map does not carry the prefix the Lab gives it.
    let lab = crate::LabParams::default();
    let (early, inserts, partials) = (
        lab.early_params(),
        lab.insert_params(),
        lab.partials_params(),
    );
    let absent: Vec<ParamPtr> = early
        .groups()
        .into_iter()
        .chain(inserts.groups())
        .chain(partials.groups())
        .flat_map(|g| g.param_map())
        .map(|(_, ptr, _)| ptr)
        .collect();
    let mut all: Vec<String> = lab
        .param_map()
        .into_iter()
        .filter(|(_, ptr, _)| !absent.contains(ptr))
        .map(|(id, _, _)| id)
        .collect();
    all.sort();

    let missed: Vec<&String> = all.iter().filter(|id| !reached.contains(id)).collect();
    assert!(
        missed.is_empty(),
        "neither shown nor held, so never woken and silent: {missed:?}"
    );
}

/// A held group's smoothers read its parameters once the front end has woken them.
///
/// The engine reads several of these smoothed rather than plain, so a smoother left at
/// its construction value is a gain of zero whatever the parameter says. `in2rev` and
/// `in2out` are the two that matter most: at zero, no input reaches the tail and no dry
/// reaches the output, which is a plugin that passes nothing at any Mix setting.
#[test]
fn waking_a_held_group_brings_its_smoothers_to_its_values() {
    let params = ReverbParams::default();

    // What the wrapper does for `param_map` at activate, and does not do for these.
    assert_eq!(
        params.routing.input_to_reverb.smoothed.next(),
        0.0,
        "a held smoother started somewhere other than zero, so this proves nothing"
    );

    params.wake_held_smoothers(48_000.0);

    for (name, smoothed, want) in [
        (
            "in2rev",
            params.routing.input_to_reverb.smoothed.next(),
            params.routing.input_to_reverb.value(),
        ),
        (
            "in2out",
            params.routing.input_to_out.smoothed.next(),
            params.routing.input_to_out.value(),
        ),
        (
            "llevel",
            params.late_mix.late_level.smoothed.next(),
            params.late_mix.late_level.value(),
        ),
    ] {
        assert_eq!(smoothed, want, "{name}'s smoother did not wake");
        assert!(
            want > 0.0,
            "{name} defaults to zero, so this proves nothing"
        );
    }
}

/// Audio in, audio out: the whole front end, through the engine it actually ships.
///
/// The two guards above check the mechanism; this one checks the symptom, because the
/// fault that prompted them was reported as "no sound at any Mix" and neither the
/// parameter count nor the measure crate's bins could see it. Those bins drive
/// `dsp_core` directly, so they never touch a smoother a wrapper was meant to wake,
/// the whole class of fault lived in the gap between the two crates' tests.
#[test]
fn the_reverb_passes_audio_at_its_default_setting() {
    // The plugin's own constructor, so the parameters and the engine share the
    // range cell exactly as they do in the host.
    let mut plugin = BitShopReverb::default();
    let params = Arc::clone(&plugin.params);

    const N: usize = 512;
    // What a wrapper does at activate, and the only thing it can do: walk `param_map`.
    for (_, ptr, _) in params.param_map() {
        unsafe { ptr._internal_update_smoother(48_000.0, true) };
    }
    // And what this front end's own `activate` adds for the groups that walk cannot
    // reach. Take this line out and the test goes silent, which is the bug it is for.
    params.wake_held_smoothers(48_000.0);
    plugin.state.activate(48_000.0, N);
    plugin.state.reset(true, true);

    // A short burst, then silence for the tail to ring into.
    let mut energy = 0.0f32;
    let mut peak = 0.0f32;
    for block in 0..8 {
        let mut l = [0.0f32; N];
        let mut r = [0.0f32; N];
        if block == 0 {
            for (i, (a, b)) in l.iter_mut().zip(r.iter_mut()).enumerate() {
                let s = (i as f32 * 0.05).sin() * 0.5;
                *a = s;
                *b = s;
            }
        }
        let mut buffer = Buffer::default();
        unsafe {
            buffer.set_slices(N, |slices| {
                slices.clear();
                slices.push(&mut l);
                slices.push(&mut r);
            });
        }
        plugin.state.render(
            &params.engine_params(),
            &mut buffer,
            DEFAULT_TEMPO,
            &params.meters,
            true,
        );
        for v in l.iter().chain(r.iter()) {
            energy += v * v;
            peak = peak.max(v.abs());
        }
    }

    assert!(
        peak > 1e-3,
        "the plugin passed nothing: peak {peak:e}, energy {energy:e}"
    );
    assert!(
        peak.is_finite() && peak < 8.0,
        "the plugin ran away: peak {peak}"
    );
}

/// The engine's delays are fed nothing, which is what lets it step over them.
///
/// The Reverb draws no early stage, so a feed left open runs two delays nobody can hear.
#[test]
fn the_reverb_feeds_the_delays_it_does_not_draw_nothing() {
    const N: usize = 64;
    let mut plugin = BitShopReverb::default();
    let params = Arc::clone(&plugin.params);
    plugin.state.activate(48_000.0, N);
    plugin.state.reset(true, true);
    crate::headless::StereoBlock::new(N).with(&[0.5; N], &[0.5; N], |buffer| {
        plugin.state.render(
            &params.engine_params(),
            buffer,
            DEFAULT_TEMPO,
            &params.meters,
            false,
        );
    });
    let feed = plugin.state.engine.levels_mut().input_to_delay;
    assert!(feed.iter().all(|f| *f == 0.0), "the delays were fed");
}

/// The balance bar reads the level the plugin is adding, through the real chain.
///
/// Dry only and a known Out Gain, which is the one setting where the answer is arithmetic:
/// at Mix 0 the output is only the source through that gain, so a bar reading
/// anything but the gain is measuring the wrong side, the wrong window, or the wrong
/// block. The engine renders, as it does in a host, and the figure comes off
/// `Meters::balance_db` exactly as the panel reads it.
///
/// This is also the only run-time check the pair of engine-backed front ends have on the
/// observing in `engine::EngineState::render`: the eleven others call it from their own
/// `process`, which only `tests::no_front_end_allocates_inside_process` drives.
#[test]
fn the_balance_bar_reads_the_gain_the_plugin_is_adding() {
    const WANT_DB: f32 = 6.0;
    const N: usize = 512;

    let mut plugin = BitShopReverb::default();
    let params = Arc::clone(&plugin.params);
    // Safe: there is no host here, so there is nothing to tell that a parameter moved.
    unsafe {
        params.output.mix._internal_set_plain_value(0.0);
        params
            .output
            .output_gain
            ._internal_set_plain_value(nice_plug::util::db_to_gain(WANT_DB));
    }
    for (_, ptr, _) in params.param_map() {
        unsafe { ptr._internal_update_smoother(48_000.0, true) };
    }
    params.wake_held_smoothers(48_000.0);
    plugin.state.activate(48_000.0, N);
    plugin.state.reset(true, true);

    assert!(
        params.meters.balance_db().is_nan(),
        "nothing has played yet, so there is nothing to report"
    );

    // Two seconds, which is five windows: long enough that neither side is still filling.
    let blocks = (48_000 * 2) / N;
    let mut at = 0usize;
    for _ in 0..blocks {
        let mut l = [0.0f32; N];
        let mut r = [0.0f32; N];
        for k in 0..N {
            let x = 0.25 * (std::f32::consts::TAU * 1_000.0 * (at + k) as f32 / 48_000.0).sin();
            l[k] = x;
            r[k] = x;
        }
        at += N;
        let mut buffer = Buffer::default();
        unsafe {
            buffer.set_slices(N, |slices| {
                slices.clear();
                slices.push(&mut l);
                slices.push(&mut r);
            });
        }
        plugin.state.render(
            &params.engine_params(),
            &mut buffer,
            DEFAULT_TEMPO,
            &params.meters,
            true,
        );
    }

    let got = params.meters.balance_db();
    assert!(
        (got - WANT_DB).abs() < 0.2,
        "a dry path at {WANT_DB} dB of output gain read {got} dB"
    );
}

/// The Reverb opens at the dense end, and the axis still runs the whole way down.
///
/// The Delay is a chain over `StereoDelay` and carries no continuum (`../README.md`), so what
/// is checked here is the half that still holds: this front end starts at the cloud, and the
/// identity end is a control away rather than a second signal path.
/// `engine::tests::every_region_is_reachable_with_the_controls` is where the walk down
/// that axis is checked.
#[test]
fn the_reverb_opens_at_the_dense_end_of_the_axis() {
    let reverb = ReverbParams::default();

    assert_eq!(reverb.late_mix.late_level.value(), 1.0);
    assert_eq!(
        reverb.continuum.late_density.default_normalized_value(),
        1.0
    );

    // The same control reaches the other end, which is the claim that survives the
    // Delay leaving: a bank of independent lines is this knob at zero, not another
    // plugin.
    assert_eq!(reverb.continuum.late_density.preview_plain(0.0), 0.0);

    // And there is no early stage, so the reverb is a tail rather than a tail with a
    // delay in front of it.
    assert!(reverb.engine_params().early.is_none());
}

/// No reverb-family preset needs a setting this panel cannot write.
///
/// The equivalent test on the Delay moved the group boundary twice. This one passed
/// first time, including before `EarlyMixGroup` was split out, which is the finding:
/// the reverb presets ask for nothing this panel hides, because `Settings::default` is
/// already a reverb and they restate the early stage rather than change it.
///
/// It still earns its place. It is what would notice a preset added later that reached
/// for a delay time, and it is why the held groups can be held.
///
/// Every mismatch is collected rather than asserted one at a time, because finding
/// them singly costs a round of discovery each.
#[test]
fn no_reverb_preset_needs_a_group_the_panel_hides() {
    let base = dsp_core::Settings::base();
    let mut wrong: Vec<String> = Vec::new();

    for preset in presets::all() {
        let s = &preset.settings;
        let name = preset.name;
        // The delays' own controls, which this panel does not draw. Whole settings, so a
        // field added to a delay later is covered without a line here.
        for (which, (got, want)) in ["A", "B"].iter().zip(s.early.iter().zip(&base.early)) {
            if got != want {
                wrong.push(format!("{name} wants delay {which} changed"));
            }
        }
        let mut differs = |what: &str, got: f32, want: f32| {
            if (got - want).abs() > 1e-6 {
                wrong.push(format!("{name} wants {what} {got} against {want}"));
            }
        };

        differs(
            "delay input focus",
            s.delay_input_focus,
            base.delay_input_focus,
        );
        // The feed matrix, less the send, which is an early-mix control and is shown.
        differs(
            "input to delay",
            s.levels.input_to_delay,
            base.levels.input_to_delay,
        );
        differs(
            "input to reverb",
            s.levels.input_to_reverb,
            base.levels.input_to_reverb,
        );
        differs(
            "input to out",
            s.levels.input_to_out,
            base.levels.input_to_out,
        );

        // The network's shape, which is one chain with the Lab and one panel fewer.
        differs(
            "late input focus",
            s.late_input_focus,
            base.late_input_focus,
        );
        differs("ring amount", s.ring_amount, base.ring_amount);
        differs(
            "group separation",
            s.group_separation,
            base.group_separation,
        );

        // After the closure, which holds `wrong` while it lives.
        if s.topology != base.topology {
            wrong.push(format!("{name} wants a mix topology"));
        }
    }

    assert!(
        wrong.is_empty(),
        "these reverb presets need a group the panel hides:\n  {}",
        wrong.join("\n  ")
    );
}

/// The preset name clears when a shown control moves, and a held one cannot clear it.
///
/// These presets are shared with the Lab and carry a whole `Settings`, so there is no
/// per-preset field list to write a `still_applies` against the way the other front
/// ends do. The snapshot is taken from `param_map` instead, which means it tracks
/// whatever this front end exposes: hold a group and it leaves the snapshot, show one
/// and it joins it, with nothing to keep in step by hand.
///
/// The second half is the half worth having. A held parameter is not in `param_map` at
/// all, so a limiter this panel does not draw cannot make the name flicker off.
#[test]
fn the_preset_name_clears_on_a_shown_control_and_not_a_held_one() {
    let p = ReverbParams::default();
    let before = shown_values(&p);
    assert_eq!(before.len(), 43, "the snapshot is not the shown parameters");

    unsafe {
        p.continuum.late_density._internal_set_plain_value(0.25);
    }
    assert_ne!(
        shown_values(&p),
        before,
        "moving Density left the snapshot alone, so the name would stick"
    );

    let moved = shown_values(&p);
    unsafe {
        p.limiter.output_ceiling._internal_set_plain_value(-6.0);
    }
    assert_eq!(
        shown_values(&p),
        moved,
        "a held control reached the snapshot, so it could clear a name it is not part of"
    );
}

/// The name survives a host that lands the preset's values a frame late.
///
/// This is the whole reason the snapshot chases the panel. `set_parameter` asks the host
/// to change the value and the host hands it back later, so the frame a preset is clicked
/// reads the values from before it. Judging a knob against those cleared the name
/// immediately and this picker showed nothing at all.
#[test]
fn a_preset_keeps_its_name_when_the_host_lands_the_values_late() {
    let p = ReverbParams::default();

    // The click: the panel still reads its old values, because nothing has landed.
    let mut showing: Showing = Some((0, shown_values(&p), false));

    // One frame later the host lands them. A snapshot taken at the click would now
    // disagree with the panel, and the name would go.
    unsafe {
        p.continuum.late_density._internal_set_plain_value(0.42);
    }
    settle(&p, &mut showing);
    assert!(
        showing.is_some(),
        "the name cleared the moment the host landed the preset"
    );

    // And again, in case the host spreads them over several frames.
    unsafe {
        p.continuum.late_decay._internal_set_plain_value(7.5);
    }
    settle(&p, &mut showing);
    assert!(
        showing.is_some(),
        "a host landing values over two frames lost the name"
    );

    // Quiet frame: the panel has stopped moving, so the snapshot is now what a knob is
    // judged against.
    settle(&p, &mut showing);
    assert!(showing.is_some(), "a quiet frame cleared the name");

    // Now the player moves a knob, and the name does go.
    unsafe {
        p.continuum.late_size._internal_set_plain_value(1.4);
    }
    settle(&p, &mut showing);
    assert!(
        showing.is_none(),
        "the name stuck after a knob moved, so it no longer says what is loaded"
    );
}

/// One frame of the picker's bookkeeping, without an `egui::Ui` to draw into.
fn settle(p: &ReverbParams, showing: &mut Showing) {
    if let Some((_, seen, landed)) = showing.as_mut() {
        let now = shown_values(p);
        if *landed {
            if now != *seen {
                *showing = None;
            }
        } else if now == *seen {
            *landed = true;
        } else {
            *seen = now;
        }
    }
}

/// A user preset must carry the groups the host cannot see, or it would not recall.
///
/// This panel is the only one whose `param_map` is deliberately smaller than what it owns,
/// and `capture` built from `param_map` alone would silently drop the network shape: the
/// preset would then recall differently depending on what was loaded before it, which is
/// the worst kind of wrong because it looks right the first time.
#[test]
fn a_user_preset_carries_the_groups_the_host_cannot_see() {
    let p = ReverbParams::default();
    let every: Vec<&dyn Params> = std::iter::once(&p as &dyn Params)
        .chain(p.held_groups())
        .collect();
    let taken = crate::userpresets::capture(&every);

    for id in ["ltopo", "linfocus", "lringamt", "lgsep"] {
        assert!(
            taken.contains_key(id),
            "{id} is held rather than exposed, and a preset without it would not recall"
        );
    }
    // And the ordinary exposed ones are still there, so the held groups were added rather
    // than swapped in.
    assert!(taken.contains_key("ldensity"));

    // The capture describes only this patch: move one held knob and it stops
    // applying, which is what clears the name in the picker.
    assert!(crate::userpresets::still_applies(&taken, &every, &[]));
    unsafe {
        p.network_shape
            .late_input_focus
            ._internal_set_plain_value(0.73);
    }
    assert!(
        !crate::userpresets::still_applies(&taken, &every, &[]),
        "a held parameter moved and the preset still claimed to apply"
    );
}

/// A held parameter must come back from a preset, and the host cannot be the one to set it.
///
/// Sent through the host, a held parameter is dropped without a word: the wrapper looks it
/// up in the map the plugin exposed, does not find it, and takes a branch that is only a
/// debug assertion. In a release build the preset would appear to load while
/// quietly leaving the network shape wherever the last one left it.
#[test]
fn a_held_parameter_comes_back_from_a_preset_without_the_host() {
    let p = ReverbParams::default();
    let held = p.held_groups();

    unsafe {
        p.network_shape
            .late_input_focus
            ._internal_set_plain_value(0.81);
        p.network_shape
            .late_ring_amount
            ._internal_set_plain_value(0.27);
    }
    let taken = crate::userpresets::capture(&held);

    // Move both away, then put the preset back.
    unsafe {
        p.network_shape
            .late_input_focus
            ._internal_set_plain_value(0.12);
        p.network_shape
            .late_ring_amount
            ._internal_set_plain_value(0.93);
    }
    crate::userpresets::apply_held(&taken, &held);

    let focus = p.network_shape.late_input_focus.value();
    let ring = p.network_shape.late_ring_amount.value();
    assert!(
        (focus - 0.81).abs() < 1e-3,
        "input focus came back as {focus}, not the 0.81 the preset carried"
    );
    assert!(
        (ring - 0.27).abs() < 1e-3,
        "ring amount came back as {ring}, not the 0.27 the preset carried"
    );

    // The smoothed value too, since a held parameter's smoother is never woken by the
    // wrapper and a stale one reads zero forever.
    let smoothed = p.network_shape.late_input_focus.smoothed.next();
    assert!(
        (smoothed - 0.81).abs() < 1e-3,
        "the smoother still reads {smoothed} after the preset was applied"
    );
}

/// Every late oscillator a preset states is the one the panel plays once it is loaded.
///
/// The coverage check sees a write only when some preset moves the control, so a shape no
/// preset has used yet could go unwritten and nothing would notice until one did: the
/// load would then leave the previous patch's wave playing. This states all sixteen at
/// once and reads each back off its control.
#[test]
fn a_presets_late_oscillators_reach_the_panel() {
    let mut settings = dsp_core::Settings::default();
    let s = &mut settings;
    let line = [0.3, -0.4, 0.5, 0.2];
    let matrix = [0.6, 0.3, -0.2, 0.7];
    let spread = [0.8, -0.6, 0.25, 0.35];
    [
        s.late_mod_shape,
        s.late_mod_skew,
        s.late_mod_bias,
        s.late_mod_jitter,
    ] = line;
    [
        s.matrix_shape,
        s.matrix_skew,
        s.matrix_bias,
        s.matrix_jitter,
    ] = matrix;
    [s.dist_shape, s.dist_skew, s.dist_bias, s.dist_jitter] = spread;
    (s.dist_depth, s.dist_rate) = (0.6, 0.4);
    let preset = presets::Preset {
        name: "",
        note: "",
        settings,
    };

    let p = ReverbParams::default();
    let recorder = Recorder::default();
    presets::apply(&preset, &p, &ParamSetter::new(&recorder));

    let (t, l) = (&p.tail, &p.late);
    let read = |ps: [&FloatParam; 4]| ps.map(|p| p.value());
    let got = [
        read([
            &t.late_mod_shape,
            &t.late_mod_skew,
            &t.late_mod_bias,
            &t.late_mod_jitter,
        ]),
        read([
            &l.late_matrix_shape,
            &l.late_matrix_skew,
            &l.late_matrix_bias,
            &l.late_matrix_jitter,
        ]),
        read([
            &l.late_dist_shape,
            &l.late_dist_skew,
            &l.late_dist_bias,
            &l.late_dist_jitter,
        ]),
        [
            l.late_dist_depth.value(),
            l.late_dist_rate.value(),
            0.0,
            0.0,
        ],
    ];
    let want = [line, matrix, spread, [0.6, 0.4, 0.0, 0.0]];
    for (name, (w, g)) in ["line", "matrix", "spread", "spread depth and rate"]
        .iter()
        .zip(want.iter().zip(&got))
    {
        let close = w.iter().zip(g).all(|(w, g)| (w - g).abs() < 1e-3);
        assert!(
            close,
            "the {name} oscillator stated {w:?} and the panel holds {g:?}"
        );
    }
}

/// Every control a preset load writes is one the host registered.
///
/// A write to a held group reaches nothing: the wrapper looks the parameter up in the map
/// the plugin exposed, does not find it, and takes a branch that is a debug assertion and
/// no write at all, so in a release build the preset loads as a patch nobody chose. This
/// panel holds eight groups, which makes it the one with the most to get wrong. The real
/// `apply` runs through [`Recorder`], which records the gesture rather than looking the
/// parameter up, so the list is the writes themselves and not a table written here.
///
/// One preset is enough. `apply` calls the same writers whatever it is given, and which
/// writers those are is the whole of what this checks.
#[test]
fn every_control_a_preset_writes_is_one_the_host_can_see() {
    let p = ReverbParams::default();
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
    /// Not sounds. A tap count is a CPU ceiling and `params/late.rs` says so, and freeze
    /// holds whatever is in the tank, so a preset recalled into an empty one arrives silent.
    const EXEMPT: [&str; 2] = ["Lines (Max)", "Freeze"];

    /// Drawn here and reached by no preset on this menu. `README.md` has the list and what
    /// each would need to be worth a preset of its own.
    const UNDEMONSTRATED: [&str; 14] = [
        "Low Decay",
        "High Decay",
        "Matrix Mod Shape",
        "Matrix Mod Skew",
        "Matrix Mod Bias",
        "Matrix Mod Jitter",
        "Spread Mod Shape",
        "Spread Mod Skew",
        "Spread Mod Bias",
        "Spread Mod Jitter",
        "Duck",
        "Duck Thresh",
        "Duck Release",
        "Swell",
    ];

    let p = ReverbParams::default();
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

/// On a send the levels are the send's, the measured make-up gain included.
#[test]
fn in_send_a_preset_leaves_mix_and_gain_alone() {
    let p = ReverbParams::default();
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
