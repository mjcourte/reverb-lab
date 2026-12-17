//! Which presets the Lab's menu offers, and what loading one writes.
//!
//! No table here, as in the Reverb's own preset module and for the same reason: a
//! [`Preset`] is the core's, carrying a whole [`Settings`](dsp_core::Settings). What the
//! Lab decides about them is narrower than what every other front end decides, and that
//! narrowness is the whole of this module.
//!
//! It offers the [`Family::Lab`] presets, the ones that run the series path, a delay into
//! a reverb, which is the thing no other front end can be asked for. The delay and
//! modulation families are each a plugin's own subject, re-cut against the panel that owns
//! them, so offering them here would be a second route to a sound the player already has a
//! panel for.
//!
//! **A load writes the groups this front end nests and no others.** The tremolo, the
//! detuner and the tap spine are held, so a write to one of them reaches a parameter the
//! host never registered: CLAP and VST3 both answer that with a debug assertion and no
//! write at all, which is a preset that loads as something nobody chose. Calling only the
//! writers for the groups it composes is what makes that structural rather than a rule
//! somebody remembers, as the Delay's module header says.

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

/// Write a preset into the groups this panel registers.
pub(crate) fn apply(preset: &Preset, p: &LabParams, setter: &ParamSetter) {
    preset.apply_early(&p.early, setter);
    preset.apply_early_mix(&p.early_mix, setter);
    preset.apply_continuum(&p.continuum, setter);
    preset.apply_network_shape(&p.network_shape, setter);
    preset.apply_tail(&p.tail, setter);
    preset.apply_late(&p.late, setter);
    preset.apply_late_mix(&p.late_mix, setter);
    preset.apply_routing(&p.routing, setter);
    preset.apply_gate(&p.gate, setter);
    preset.apply_dynamics(&p.dynamics, setter);
    preset.apply_limiter(&p.limiter, setter);
    preset.apply_output(&p.output, setter);
}
