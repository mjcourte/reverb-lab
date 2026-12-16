//! Which presets the Lab's menu offers, and what loading one writes.
//!
//! No table here, as in the Reverb's own preset module and for the same reason: a
//! [`Preset`] is the core's, carrying a whole [`Settings`](dsp_core::Settings). What the
//! Lab decides about them is narrower than what every other front end decides, and that
//! narrowness is the whole of this module.
//!
//! It offers the [`Family::Lab`] presets — the ones that run the series path, a delay into
//! a reverb, which is the thing no other front end can be asked for. The delay and
//! modulation families the menu used to carry are each a plugin's own subject now, re-cut
//! against the panel that owns them, and a menu that offered them here offered a second
//! route to a sound the player already has a panel for. It still writes **all** of each
//! one, because the Lab nests every group: there is nothing it holds, so there is no group
//! a load has to step around.

use dsp_core::Family;
use nice_plug::prelude::*;

pub(crate) use crate::presets::Preset;

use crate::presets as core_presets;
use crate::LabParams;

/// The presets this front end offers, in the core's order.
pub(crate) fn all() -> Vec<Preset> {
    core_presets::all()
        .into_iter()
        .filter(|preset| preset.family == Family::Lab)
        .collect()
}

/// Write a preset into the Lab, which is every group it has.
pub(crate) fn apply(preset: &Preset, p: &LabParams, setter: &ParamSetter) {
    preset.apply(p, setter);
}
