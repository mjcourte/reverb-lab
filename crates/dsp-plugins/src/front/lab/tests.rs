//! The front end's tests, in their own file so the module stays readable.

use super::*;

#[test]
fn the_lab_offers_every_preset_the_core_has() {
    // The Lab used to be four views of one window, and the view decided which families
    // the menu offered. The views are plugins now, so the menu's job is only to not
    // lose anything: a preset the core names and no front end offers is a preset that
    // has become unreachable without anyone noticing, which is the failure R82 and the
    // audit after it turned up twice in the DSP.
    let offered = presets::all();
    let core = dsp_core::instrument::presets::all();
    assert_eq!(
        offered.len(),
        core.len(),
        "the Lab offers {} of the core's {} presets",
        offered.len(),
        core.len()
    );
    for preset in &core {
        assert!(
            offered.iter().any(|p| p.name == preset.name),
            "the Lab hides {}",
            preset.name
        );
    }
}
