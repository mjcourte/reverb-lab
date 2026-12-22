//! The Lab's view of the parameter set, which is all of it.
//!
//! [`LabParams`](crate::LabParams) is registered whole rather than cut down, so
//! `engine_params` here names every group there is. `README.md`.

use crate::engine::{EarlyParams, EngineParams, InsertParams, PartialsParams};
use crate::params::LabParams;

impl LabParams {
    /// The early stage's groups, which the resolve reads and a preset writes.
    pub(crate) fn early_params(&self) -> EarlyParams<'_> {
        EarlyParams {
            stage: &self.early,
            mix: &self.early_mix,
            a: &self.engine_a,
            b: &self.engine_b,
            cross_a: &self.cross_a,
            cross_b: &self.cross_b,
            medium: &self.medium,
            sweep: &self.sweep,
        }
    }

    /// The two inserts and what feeds them, which the resolve reads and a preset writes.
    pub(crate) fn insert_params(&self) -> InsertParams<'_> {
        InsertParams {
            feeds: &self.feeds,
            pitch: &self.pitch,
            tremolo: &self.tremolo,
        }
    }

    /// The loop and the voices around the late network, which the resolve reads and a
    /// preset writes.
    pub(crate) fn partials_params(&self) -> PartialsParams<'_> {
        PartialsParams {
            lengthen: &self.lengthen,
            voices: &self.late_voices,
        }
    }

    /// Every group, since the Lab is the front end that shows all of them.
    pub(crate) fn engine_params(&self) -> EngineParams<'_> {
        EngineParams {
            early: Some(self.early_params()),
            inserts: Some(self.insert_params()),
            partials: Some(self.partials_params()),
            continuum: &self.continuum,
            network_shape: &self.network_shape,
            late_mix: &self.late_mix,
            tail: &self.tail,
            late: &self.late,
            monitor: &self.monitor,
            routing: &self.routing,
            output: &self.output,
            limiter: &self.limiter,
            gate: &self.gate,
            dynamics: &self.dynamics,
        }
    }
}
