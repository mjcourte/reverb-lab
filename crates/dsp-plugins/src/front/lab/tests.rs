//! The front end's tests, in their own file so the module stays readable.

use super::*;

#[test]
fn the_lab_offers_the_series_path_presets_and_only_those() {
    // The Lab used to offer every preset the core named, because the views that filtered
    // the menu had become plugins and nothing else was offering them. The plugins carry
    // their own re-cut tables now, so the menu's job is the Reverb's: offer this front
    // end's family, whole. The core's delay and modulation entries stay where they are —
    // they are what `dsp-measure --bin presets` measures — and the panel that owns each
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
