//! Which presets this front end offers, and what loading one writes.
//!
//! Unlike the other front ends' preset modules, there is no table here. These presets are
//! the core's own — a [`Preset`] carries a whole [`Settings`](dsp_core::Settings), and the
//! Lab plays the same ones — so what this module owns is the two decisions the Reverb makes
//! about them: which of them are its, and which of its parameter groups a load may write.
//!
//! Both were written out twice before this module existed, once in the picker and once in
//! the test that checks the picker, which is how a list of six `apply_` calls and a list of
//! five come to be in one file.

use dsp_core::Family;
use nice_plug::prelude::*;

pub(crate) use crate::presets::Preset;

use crate::presets as core_presets;

use super::ReverbParams;

/// The presets this front end offers, in the core's order.
pub(crate) fn all() -> Vec<Preset> {
    core_presets::all()
        .into_iter()
        .filter(|preset| preset.family == Family::Reverb)
        .collect()
}

/// Write a preset into the groups this panel shows.
///
/// The held groups are not written, and the omission is the point rather than an oversight:
/// a held parameter is one the host never saw, and the module header has what writing one
/// through the setter does.
pub(crate) fn apply(preset: &Preset, p: &ReverbParams, setter: &ParamSetter) {
    preset.apply_continuum(&p.continuum, setter);
    preset.apply_network_shape(&p.network_shape, setter);
    preset.apply_tail(&p.tail, setter);
    preset.apply_late(&p.late, setter);
    preset.apply_gate(&p.gate, setter);
    preset.apply_dynamics(&p.dynamics, setter);
    preset.apply_output(&p.output, setter);
}
