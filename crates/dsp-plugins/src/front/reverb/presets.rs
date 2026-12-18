//! Which presets this front end offers, and what loading one writes.
//!
//! Unlike the other front ends' preset modules, there is no table here. These presets are
//! the core's own and a [`Preset`] carries a whole [`Settings`](dsp_core::Settings), so what
//! this module owns is one decision: which of the Reverb's parameter groups a load may write.
//!
//! The list is `dsp_core::instrument::presets::reverb`, which is the tail with nothing in
//! front of it. The Lab's own run the delay and the reverb together and are a disjoint list,
//! so no sound has two routes to it (ADR-0053).

use nice_plug::prelude::*;

pub(crate) use crate::presets::Preset;

use crate::presets as core_presets;

use super::ReverbParams;

/// The presets this front end offers, in the core's order.
pub(crate) fn all() -> Vec<Preset> {
    core_presets::reverb()
}

/// Write a preset into the groups this panel shows.
///
/// The held groups are not written, and the omission is the point rather than an oversight:
/// a held parameter is one the host never saw, and the module header has what writing one
/// through the setter does.
pub(crate) fn apply(preset: &Preset, p: &ReverbParams, setter: &ParamSetter) {
    preset.apply_continuum(&p.continuum, setter);
    preset.apply_tail(&p.tail, setter);
    preset.apply_late(&p.late, setter);
    preset.apply_gate(&p.gate, setter);
    preset.apply_dynamics(&p.dynamics, setter);
    preset.apply_output(&p.output, &p.output_mode, setter);
}
