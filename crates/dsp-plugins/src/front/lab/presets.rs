//! Which presets the Lab's menu offers, and what loading one writes.
//!
//! No table here, as in the Reverb's own preset module and for the same reason: a
//! [`Preset`] is the core's, carrying a whole [`Settings`](dsp_core::Settings). What the
//! Lab decides about them is narrower than what every other front end decides, and that
//! narrowness is the whole of this module.
//!
//! The list is the Lab's own, `dsp_core::instrument::presets::lab`, then the Reverb's,
//! then the Mega's. A preset still has one home: it is written, measured and named in one
//! list, and the function or table it is in is what makes that structural (ADR-0053). What
//! changed is that the Lab also *offers* the others', because it plays every one of them
//! exactly as its home does (`every_reverb_preset_plays_the_same_in_the_lab`,
//! `every_mega_preset_plays_the_same_in_the_lab`), and a sound the current plugin already
//! makes should not send a player to another one to find it (mjcourte/reverb-lab#143).
//!
//! **A load writes the groups this front end nests and no others**, which here is every
//! group there is. A write to a group a front end only holds would reach a parameter the
//! host never registered, which is why the writers are per group (`crate::presets`).

use nice_plug::prelude::*;

pub(crate) use crate::presets::Preset;

use crate::front::mega::{Preset as MegaPreset, OFFERED as MEGA};
use crate::presets as core_presets;
use crate::LabParams;
use dsp_core::{DuckSettings, Levels, Settings};

/// One entry on the Lab's menu, in whichever form its home keeps it.
#[derive(Clone)]
pub(crate) enum Offered {
    /// The Lab's own, or the Reverb's, which are the same kind of preset and are written
    /// whole. The heading is `None` for the Lab's own.
    Core(Box<Preset>, Option<&'static str>),
    /// What the Mega's menu offers, a table of its own panel's controls and not a
    /// `Settings`, with the heading of its home: the Mega, or the plugin the Mega offers it
    /// from.
    Mega(&'static MegaPreset, &'static str),
}

impl Offered {
    pub(crate) fn name(&self) -> &'static str {
        match self {
            Self::Core(p, _) => p.name,
            Self::Mega(p, _) => p.name,
        }
    }

    pub(crate) fn note(&self) -> &'static str {
        match self {
            Self::Core(p, _) => p.note,
            Self::Mega(p, _) => p.note,
        }
    }

    /// What the menu heads this entry's run with: the plugin it comes from, or `None` for
    /// the Lab's own.
    pub(crate) fn heading(&self) -> Option<&'static str> {
        match self {
            Self::Core(_, heading) => *heading,
            Self::Mega(_, heading) => Some(heading),
        }
    }

    /// Load it into the Lab.
    pub(crate) fn apply(&self, p: &LabParams, setter: &ParamSetter) {
        match self {
            Self::Core(preset, _) => apply(preset, p, setter),
            Self::Mega(preset, _) => apply_mega(preset, p, setter),
        }
    }
}

/// The presets this front end offers: its own, then the Reverb's, then everything the Mega's
/// menu offers, each in its home's order and under its home's name.
pub(crate) fn offered() -> Vec<Offered> {
    let own = core_presets::lab()
        .into_iter()
        .map(|p| Offered::Core(Box::new(p), None));
    let reverb = core_presets::reverb()
        .into_iter()
        .map(|p| Offered::Core(Box::new(p), Some("From the Reverb")));
    let mega = MEGA
        .iter()
        .map(|o| Offered::Mega(&o.preset, o.heading.unwrap_or("From the Mega")));
    own.chain(reverb).chain(mega).collect()
}

/// A Mega preset as the Lab plays it: the Mega's figures on the early stage, and every
/// stage the Mega does not have closed.
///
/// Out of circuit rather than at the Lab's defaults, which have the reverb up (ADR-0077).
/// A core preset closes everything first: the delay fed from the input and heard at the
/// output, nothing into the reverb or the inserts, and the Mega's channel mode, levels,
/// ducker, post filters and mix. Out Gain is left where the player put it, as the Mega's
/// own presets leave it. The two engines, the medium and the sweep then go on through the
/// Mega's own writer, because they are the same groups.
pub(crate) fn apply_mega(preset: &MegaPreset, p: &LabParams, setter: &ParamSetter) {
    let base = Settings::base();
    let closed = Preset {
        name: preset.name,
        note: preset.note,
        settings: Settings {
            channels: preset.input.to_core(),
            levels: Levels {
                input_to_delay: 1.0,
                input_to_reverb: 0.0,
                send: 0.0,
                delay_level: 1.0,
                late_level: 0.0,
                early_a: preset.level_a,
                early_b: preset.level_b,
                mix: preset.mix,
                ..base.levels
            },
            duck: DuckSettings {
                amount_db: preset.duck_db,
                threshold_db: preset.duck_threshold_db,
                release_ms: preset.duck_release_ms,
                ..base.duck
            },
            post_hp_hz: preset.post_hp_hz,
            post_lp_hz: preset.post_lp_hz,
            ..base
        },
    };
    apply_stages(&closed, p, setter);
    closed.apply_output_but_gain(&p.output, &p.output_mode, setter);

    let e = p.early_params();
    preset.write_engines(
        [(e.a, e.cross_a), (e.b, e.cross_b)],
        e.medium,
        e.sweep,
        setter,
    );
}

/// Write a preset into the groups this panel registers.
pub(crate) fn apply(preset: &Preset, p: &LabParams, setter: &ParamSetter) {
    apply_stages(preset, p, setter);
    preset.apply_output(&p.output, &p.output_mode, setter);
}

/// Every group but the output's, which is where a promoted preset and the Lab's own part.
fn apply_stages(preset: &Preset, p: &LabParams, setter: &ParamSetter) {
    preset.apply_early(&p.early_params(), setter);
    preset.apply_continuum(&p.continuum, setter);
    preset.apply_network_shape(&p.network_shape, setter);
    preset.apply_tail(&p.tail, setter);
    preset.apply_late(&p.late, setter);
    preset.apply_late_mix(&p.late_mix, setter);
    preset.apply_routing(&p.routing, setter);
    preset.apply_inserts(&p.insert_params(), setter);
    preset.apply_gate(&p.gate, setter);
    preset.apply_dynamics(&p.dynamics, setter);
    preset.apply_limiter(&p.limiter, setter);
}
