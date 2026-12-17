//! The front end's tests, in their own file so the module stays readable.

use nice_plug::prelude::*;

use super::*;
use crate::presets::Recorder;
use crate::LabParams;

#[test]
fn the_lab_offers_the_series_path_presets_and_only_those() {
    // The menu's job is the Reverb's: offer this front end's family, whole. The core's
    // delay and modulation entries stay where they are, being what
    // `dsp-measure --bin presets` measures, and the panel that owns each
    // sound is where a player reaches for it.
    let offered = presets::all();
    let core = dsp_core::instrument::presets::all();
    let mine: Vec<_> = core
        .iter()
        .filter(|p| p.family == dsp_core::Family::Lab)
        .collect();

    assert_eq!(
        offered.len(),
        mine.len(),
        "the Lab offers {} of its own {} presets",
        offered.len(),
        mine.len()
    );
    for preset in &mine {
        assert!(
            offered.iter().any(|p| p.name == preset.name),
            "the Lab hides {}",
            preset.name
        );
    }
    for preset in &offered {
        assert_eq!(
            preset.family,
            dsp_core::Family::Lab,
            "{} is {:?}, which another panel owns",
            preset.name,
            preset.family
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

/// No Lab preset needs a setting this panel cannot write.
///
/// The test above is the writing side and this is the asking side. A preset that wants a
/// tremolo depth asks for one in its `Settings` whether or not `apply` writes it, and the
/// Lab has no tremolo, no detuner and no tap spine to write it with, so what loads is the
/// sound the last preset left behind. `character_in_loop` is the engine's own: it is
/// pinned, with no parameter anywhere to carry it.
///
/// Every mismatch is collected rather than asserted one at a time, because finding them
/// singly costs a round of discovery each.
#[test]
fn no_lab_preset_needs_a_group_the_panel_hides() {
    let base = dsp_core::Settings::base();
    let mut wrong: Vec<String> = Vec::new();

    for preset in presets::all() {
        let s = &preset.settings;
        let name = preset.name;
        let mut differs = |what: &str, got: f32, want: f32| {
            if (got - want).abs() > 1e-6 {
                wrong.push(format!("{name} wants {what} {got} against {want}"));
            }
        };

        // The tap spine.
        differs("taps", s.taps as f32, base.taps as f32);
        differs("tap spacing", s.tap_spacing, base.tap_spacing);
        differs("tap decay", s.tap_decay_db, base.tap_decay_db);
        differs("tap spread", s.tap_spread, base.tap_spread);

        // The tremolo, both its own settings and the three feeds that reach it.
        differs("tremolo rate", s.trem.rate_hz, base.trem.rate_hz);
        differs("tremolo depth", s.trem.depth, base.trem.depth);
        differs("tremolo phase", s.trem.stereo_phase, base.trem.stereo_phase);
        differs("tremolo level", s.levels.trem_level, base.levels.trem_level);
        differs(
            "input to tremolo",
            s.levels.input_to_trem,
            base.levels.input_to_trem,
        );
        differs(
            "tremolo to delay",
            s.levels.trem_to_delay,
            base.levels.trem_to_delay,
        );
        differs(
            "tremolo to reverb",
            s.levels.trem_to_reverb,
            base.levels.trem_to_reverb,
        );

        // The detuner.
        differs(
            "micropitch cents",
            s.micropitch_cents,
            base.micropitch_cents,
        );
        differs("micropitch mix", s.micropitch_mix, base.micropitch_mix);

        // After the closure, which holds `wrong` while it lives.
        if s.trem.shape != base.trem.shape {
            wrong.push(format!("{name} wants a tremolo shape"));
        }
        if s.character_in_loop != base.character_in_loop {
            wrong.push(format!("{name} wants character in the loop"));
        }
    }

    assert!(
        wrong.is_empty(),
        "these Lab presets need a group the panel hides:\n  {}",
        wrong.join("\n  ")
    );
}
