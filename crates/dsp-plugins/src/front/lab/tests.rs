//! The front end's tests, in their own file so the module stays readable.

use super::*;

#[test]
fn every_application_is_a_panel_and_a_menu_that_exist() {
    // An application that showed no columns would be an empty window, and one whose
    // families have no presets would be a menu that opens on nothing. Both are the
    // kind of mistake that only shows up in a host.
    let presets = presets::all();
    for app in Application::ALL {
        assert!(
            app.columns().iter().any(|shown| *shown),
            "{} shows no columns",
            app.label()
        );
        assert!(
            presets.iter().any(|p| app.shows(p.family)),
            "{} offers no presets",
            app.label()
        );
        assert_eq!(
            Application::from_u32(app.to_u32()),
            app,
            "{} does not survive being saved",
            app.label()
        );
    }
    // Every column belongs to somebody: a column no application draws is a section
    // of the panel that has become unreachable without anyone noticing, which is the
    // failure R82 and the audit after it turned up twice in the DSP.
    for column in 0..4 {
        assert!(
            Application::ALL.iter().any(|app| app.columns()[column]),
            "column {column} is drawn by no application"
        );
    }
    // The Lab is the whole thing, which is what makes it the default and the
    // fallback: nothing can be reachable only from a narrower view.
    assert_eq!(Application::Lab.columns(), [true; 4]);
    assert!(
        presets.iter().all(|p| Application::Lab.shows(p.family)),
        "the Lab hides a preset"
    );
}

#[test]
fn an_unknown_saved_application_opens_the_lab() {
    // Sessions outlive versions: one saved by a build that had more applications than
    // this one must open on everything rather than on an empty window.
    assert_eq!(Application::from_u32(99), Application::Lab);
}
