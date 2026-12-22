use nice_plug::prelude::Params;

use super::help;
use super::lookup::TABLES;
use crate::params::LabParams;

/// Every control the suite registers, as (front end, control name).
///
/// The list is written by hand, so adding a plugin and forgetting to add it here leaves
/// the new front end unchecked and the tests below still green. That happened: the spring
/// landed with four unexplained controls and nothing noticed. So the count is tied to the
/// enum every front end is registered in anyway, by the assertion at the end. Lab is the
/// one that is not in it, being the whole parameter set rather than a view of some of it.
fn every_control() -> Vec<(&'static str, String)> {
    let mut all = Vec::new();
    let mut named = |label: &'static str, params: &dyn Params| {
        for (_, ptr, _) in params.param_map() {
            // Safe: the parameter set outlives this call, which is the whole of the
            // requirement.
            all.push((label, unsafe { ptr.name() }.to_string()));
        }
    };
    named("Lab", &LabParams::new());
    named("Delay", &crate::front::delay::DelayParams::default());
    named("Reverb", &crate::front::reverb::ReverbParams::default());
    named("Tremolo", &crate::front::tremolo::TremoloParams::default());
    named(
        "Micropitch",
        &crate::front::micropitch::MicropitchParams::default(),
    );
    named("Mega", &crate::front::mega::MegaParams::default());
    named("Mono", &crate::front::mono::MonoParams::default());
    named(
        "Multitap",
        &crate::front::multitap::MultitapParams::default(),
    );
    named(
        "Modulation",
        &crate::front::modulation::ModulationParams::default(),
    );
    named("Phaser", &crate::front::phaser::PhaserParams::default());
    named("Spring", &crate::front::spring::SpringParams::default());
    named("Flutter", &crate::front::flutter::FlutterParams::default());
    named("Ring", &crate::front::ring::RingParams::default());
    named("Settle", &crate::front::settle::SettleParams::default());
    named("Voicing", &crate::front::voicing::VoicingParams::default());
    named("Cascade", &crate::front::cascade::CascadeParams::default());
    named(
        "Character",
        &crate::front::character::CharacterParams::default(),
    );

    let covered: std::collections::BTreeSet<&str> = all.iter().map(|(front, _)| *front).collect();
    assert_eq!(
        covered.len(),
        crate::headless::FrontEnd::ALL.len(),
        "a front end is missing from this list: covered {covered:?}"
    );
    all
}

#[test]
fn every_parameter_explains_itself() {
    // The failure mode this exists for is a control added with no hover text. That cannot
    // be caught at the call site, because a control helper that is given no text still
    // compiles and still draws its row. Here it is a failing test that names the gap.
    // Every front end, not only the Lab: the others reach these tables through the same
    // control helpers, so a control of theirs with no entry draws a row that explains
    // nothing, and the gap was invisible while this looked at one parameter set.
    let all = every_control();
    let total = all.len();
    let mut unexplained: Vec<String> = all
        .into_iter()
        .filter(|(_, name)| help(name).is_none())
        .map(|(front, name)| format!("{front}/{name}"))
        .collect();
    unexplained.sort_unstable();
    unexplained.dedup();
    assert!(
        unexplained.is_empty(),
        "{} of {total} controls have no hover text: {}",
        unexplained.len(),
        unexplained.join(", ")
    );
}

#[test]
fn no_parameter_is_explained_twice() {
    // What a table per component costs: one name can be answered by two tables, and then
    // which answer is drawn is the order of the list rather than a decision. A control
    // several plugins show belongs to the component they share; one plugin's own table
    // answering for it as well is the mistake this names. `Delay Input` was the live case
    // in the single table it replaced, where the Lab's focus knob and the four delays'
    // channel menu shared one name and four panels drew the wrong text.
    let mut doubled: Vec<String> = Vec::new();
    for (front, name) in every_control() {
        let answers = TABLES.iter().filter(|table| table(&name).is_some()).count();
        if answers > 1 {
            doubled.push(format!("{front}/{name} ({answers} tables)"));
        }
    }
    doubled.sort_unstable();
    doubled.dedup();
    assert!(
        doubled.is_empty(),
        "explained by more than one table: {}",
        doubled.join(", ")
    );
}
