//! The front end's tests, in their own file so the module stays readable.

use nice_plug::prelude::*;

use super::*;
use crate::presets::Recorder;
use crate::LabParams;

/// No sound has two routes to it: the two menus share no preset.
///
/// Each list is a function in the core rather than a tag read here, so a preset is in one
/// or the other by construction and this cannot fail by a filter going wrong. What it can
/// still catch is the same sound written into both lists, which nothing else would notice:
/// the Lab is the series path and the Reverb is the tail, and a name on both menus means
/// one of them is offering something it cannot describe.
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
    const UNDEMONSTRATED: [&str; 18] = [
        "Delay Offset L",
        "Delay Sync",
        "Delay Div L",
        "Delay Div R",
        "Delay Input",
        "Delay Cross-feed",
        "Mod Stereo Phase",
        "Input -> Delay",
        "Ring Separation",
        "Reverb Mod Shape",
        "Reverb Mod Skew",
        "Reverb Mod Bias",
        "Reverb Mod Jitter",
        "Matrix Mod Depth",
        "Matrix Mod Rate",
        "Spread Mod Depth",
        "Spread Mod Rate",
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
