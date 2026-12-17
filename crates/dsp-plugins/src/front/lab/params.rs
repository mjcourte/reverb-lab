//! The Lab's view of the parameter set, which is all of it.
//!
//! [`LabParams`](crate::LabParams) is registered whole rather than cut down, so
//! `engine_params` here names every group there is. `README.md`.

use crate::engine::EngineParams;
use crate::params::LabParams;

impl LabParams {
    /// Every group, since the Lab is the front end that shows all of them.
    pub(crate) fn engine_params(&self) -> EngineParams<'_> {
        EngineParams {
            early: &self.early,
            early_mix: &self.early_mix,
            continuum: &self.continuum,
            network_shape: &self.network_shape,
            taps: &self.taps,
            late_mix: &self.late_mix,
            tail: &self.tail,
            late: &self.late,
            monitor: &self.monitor,
            trem: &self.trem,
            routing: &self.routing,
            output: &self.output,
            limiter: &self.limiter,
            gate: &self.gate,
            dynamics: &self.dynamics,
            micro: &self.micro,
        }
    }
}
