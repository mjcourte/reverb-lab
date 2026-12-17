//! The whole set, as the Lab registers it.

use nice_plug::prelude::*;

use super::dynamics::{DynamicsGroup, GateGroup, LimiterGroup};
use super::early::{EarlyGroup, EarlyMixGroup, RoutingGroup, TapsGroup, TremGroup};
use super::late::{
    ContinuumGroup, LateGroup, LateMixGroup, MonitorGroup, NetworkShapeGroup, TailGroup,
};
use super::output::{MicropitchGroup, OutputGroup};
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

    // ---- Post tone, outside every feedback loop ----
    pub micro: MicropitchGroup,
    pub taps: TapsGroup,

    // ---- Delay section ----
    #[nested]
    pub early: EarlyGroup,
    #[nested]
    pub early_mix: EarlyMixGroup,

    #[nested]
    pub routing: RoutingGroup,

    pub trem: TremGroup,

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

impl LabParams {
    /// Every group this panel holds, as `Params`, for walking their parameters.
    ///
    /// The tremolo, the micropitch and the tap spine still run; what they are not is
    /// controls, here or in a host. A stage with no panel must not be left automatable
    /// from a host where the player cannot see it. Each of the three is a plugin of its
    /// own, which is the reason they can be held and the reason the gate cannot: a gate
    /// is on no other panel in the suite (`../front/lab/README.md`).
    fn held_groups(&self) -> [&dyn Params; 3] {
        [&self.micro, &self.trem, &self.taps]
    }

    /// Bring the held groups' smoothers to their parameters' values.
    ///
    /// The wrapper does this at activate for everything in `param_map`, and a held group is
    /// by definition not in it, so without this their smoothers read zero for the life of
    /// the instance. That is not a quiet stage: `trem_level` at zero is silence where the
    /// parameter says unity.
    pub(crate) fn wake_held_smoothers(&self, sample_rate: f32) {
        for group in self.held_groups() {
            for (_, ptr, _) in group.param_map() {
                // Safe: the parameter set outlives this call, which is the requirement.
                unsafe { ptr._internal_update_smoother(sample_rate, true) };
            }
        }
    }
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

            micro: MicropitchGroup::default(),
            taps: TapsGroup::default(),

            early: EarlyGroup::new(),
            early_mix: EarlyMixGroup::default(),
            trem: TremGroup::default(),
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
