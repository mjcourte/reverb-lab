//! Which presets the Lab's menu offers, and what loading one writes.
//!
//! No table here, as in the Reverb's own preset module and for the same reason: a
//! [`Preset`] is the core's, carrying a whole [`Settings`](dsp_core::Settings). What the
//! Lab decides about them is narrower than what every other front end decides, and that
//! narrowness is the whole of this module.
//!
//! The list is the Lab's own, `dsp_core::instrument::presets::lab`, followed by the
//! Reverb's. A preset still has one home: it is written, measured and named in one core
//! list, and the function it is in is what makes that structural (ADR-0053). What changed
//! is that the Lab also *offers* the Reverb's, because it plays every one of them exactly
//! as the Reverb does (`every_reverb_preset_plays_the_same_in_the_lab`), and a sound the
//! current plugin already makes should not send a player to another one to find it
//! (mjcourte/reverb-lab#143).
//!
//! **A load writes the groups this front end nests and no others**, which here is every
//! group there is. A write to a group a front end only holds would reach a parameter the
//! host never registered, which is why the writers are per group (`crate::presets`).

use nice_plug::prelude::*;

pub(crate) use crate::presets::Preset;

use crate::presets as core_presets;
use crate::LabParams;

/// The presets this front end offers: its own, then the Reverb's, each in the core's order.
pub(crate) fn all() -> Vec<Preset> {
    let mut offered = core_presets::lab();
    offered.extend(core_presets::reverb());
    offered
}

/// Where the menu's run of presets from elsewhere begins, and what it is headed.
pub(crate) fn promoted() -> (usize, &'static str) {
    (core_presets::lab().len(), "From the Reverb")
}

/// Write a preset into the groups this panel registers.
pub(crate) fn apply(preset: &Preset, p: &LabParams, setter: &ParamSetter) {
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
    preset.apply_output(&p.output, &p.output_mode, setter);
}
