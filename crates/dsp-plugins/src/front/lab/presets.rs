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

use super::Application;

/// Every preset, in the core's order, whatever is on screen.
///
/// Filtering happens when the menu is drawn rather than here, because the application can
/// change while the editor is open and the list is built once when it opens. [`offered`]
/// is the predicate that menu uses.
pub(crate) fn all() -> Vec<Preset> {
    core_presets::all()
}

/// Whether this application's menu offers this preset.
pub(crate) fn offered(application: Application, preset: &Preset) -> bool {
    application.shows(preset.family)
}

/// Write a preset into the Lab, which is every group it has.
pub(crate) fn apply(preset: &Preset, p: &LabParams, setter: &ParamSetter) {
    preset.apply(p, setter);
}
