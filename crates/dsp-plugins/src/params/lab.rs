//! The whole set, as the Lab registers it.

use nice_plug::prelude::*;

use super::dynamics::{DynamicsGroup, GateGroup, LimiterGroup};
use super::early::{EarlyGroup, EarlyMixGroup, RoutingGroup};
use super::late::{
    ContinuumGroup, LateGroup, LateMixGroup, MonitorGroup, NetworkShapeGroup, TailGroup,
};
use super::output::OutputGroup;
use crate::meters::Meters;
use std::sync::Arc;

#[derive(Params)]
pub struct LabParams {
    /// Not persisted. The framework does not save window size with preset state, and
    /// `Arc<EguiEditorState>` is not a `PersistentField`, so a `#[persist]` here is a
    /// compile error.
    pub editor_state: Arc<nice_plug_egui::EguiEditorState>,

    // ---- Output ----
    #[nested]
    pub output: OutputGroup,

    #[nested]
    pub limiter: LimiterGroup,

    // ---- Delay section ----
    #[nested]
    pub early: EarlyGroup,
    #[nested]
    pub early_mix: EarlyMixGroup,

    #[nested]
    pub routing: RoutingGroup,

    // ---- Late reflections (FDN) ----
    #[nested]
    pub continuum: ContinuumGroup,

    #[nested]
    pub network_shape: NetworkShapeGroup,

    #[nested]
    pub late_mix: LateMixGroup,

    #[nested]
    pub tail: TailGroup,

    #[nested]
    pub late: LateGroup,

    #[nested]
    pub monitor: MonitorGroup,

    // ---- Gate / expander ----
    #[nested]
    pub gate: GateGroup,

    #[nested]
    pub dynamics: DynamicsGroup,

    /// What the audio thread is seeing, for the bars on the panel. Not a parameter:
    /// `crate::meters` says why a reading does not travel as one.
    pub meters: Arc<Meters>,
}

impl Default for LabParams {
    fn default() -> Self {
        Self::new()
    }
}

impl LabParams {
    pub fn new() -> Self {
        Self {
            editor_state: crate::editor::default_state(),

            output: OutputGroup::default(),
            limiter: LimiterGroup::default(),

            meters: Arc::new(Meters::new()),

            early: EarlyGroup::new(),
            early_mix: EarlyMixGroup::default(),
            routing: RoutingGroup::default(),

            // ---- Late ----
            continuum: ContinuumGroup::default(),
            network_shape: NetworkShapeGroup::default(),
            late_mix: LateMixGroup::default(),
            monitor: MonitorGroup::default(),

            tail: TailGroup::default(),

            late: LateGroup::default(),

            gate: GateGroup::default(),

            dynamics: DynamicsGroup::default(),
        }
    }
}
