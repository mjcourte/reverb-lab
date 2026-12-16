//! Which presets the Lab's menu offers, and what loading one writes.
//!
//! No table here, as in the Reverb's own preset module and for the same reason: a
//! [`Preset`] is the core's, carrying a whole [`Settings`](dsp_core::Settings). What the
//! Lab decides about them is narrower than what every other front end decides, and that
//! narrowness is the whole of this module.
//!
//! It offers **all** of them, filtered only by the [`Application`] on screen, and it writes
//! **all** of each one. Both follow from the Lab nesting every group: there is nothing it
//! holds, so there is no group a load has to step around, and no family whose presets it
//! could not play. The two lists the Reverb's module needs — which presets are mine, which
//! groups may be written — are here a filter and a single call.

use nice_plug::prelude::*;

pub(crate) use crate::presets::Preset;

use crate::presets as core_presets;
use crate::LabParams;

/// Every preset, in the core's order. The Lab offers all of them: it is the front end
/// that holds every group, and the Delay and the Reverb that were views of it now ship
/// as plugins of their own.
pub(crate) fn all() -> Vec<Preset> {
    core_presets::all()
}

/// Write a preset into the Lab, which is every group it has.
pub(crate) fn apply(preset: &Preset, p: &LabParams, setter: &ParamSetter) {
    preset.apply(p, setter);
}
