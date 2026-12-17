//! The controls: the cut of the Lab's parameter set this panel shows.
//!
//! [`ReverbParams`] registers the groups the tail needs and holds the rest, so the engine
//! resolve in [`crate::engine`] serves this front end unchanged. `README.md`.

use super::panel::default_state;
use crate::meters::Meters;
use crate::{
    ContinuumGroup, DynamicsGroup, EarlyGroup, EarlyMixGroup, EngineParams, GateGroup, LateGroup,
    LateMixGroup, LimiterGroup, MicropitchGroup, MonitorGroup, NetworkShapeGroup, OutputGroup,
    RoutingGroup, TailGroup, TapsGroup, TremGroup,
};
use nice_plug::prelude::*;
use nice_plug_egui::EguiEditorState;
use std::sync::Arc;

#[derive(Params)]
pub struct ReverbParams {
    pub editor_state: Arc<EguiEditorState>,

    // ---- Shown ----
    #[nested]
    pub continuum: ContinuumGroup,

    #[nested]
    pub tail: TailGroup,

    #[nested]
    pub late: LateGroup,

    #[nested]
    pub dynamics: DynamicsGroup,

    #[nested]
    pub output: OutputGroup,

    // ---- Held, not shown ----
    //
    // No `#[nested]`, so the host never sees them. They exist because the resolve reads
    // every group; each stays at its default for the life of the instance. Writing one
    // through the setter would fault rather than be ignored: see the Delay's module header.
    // No limiter on this panel: a ceiling is a mastering control and a reverb is a
    // send. Held at its default, which is -0.3 dB, so the tail is still caught before it
    // clips, the limiter runs, it just is not a knob here.
    // No reverb level on this panel: with no early stage to balance against it is Mix in
    // series with Mix, and all seven presets set it to full. Held there.
    // No reverb mute on this panel: it is one side of the Lab's A/B pair, the other side
    // is in a group this front end already holds, and muting the only stage is the
    // bypass the host already provides.
    // No gate on this panel. Gated reverb is a real sound, but it is a sound the host
    // already makes with a gate after this plugin, and keeping it here cost the panel a
    // column for seven controls that are not about the tail. The code stays: it is a
    // front end of its own waiting to happen, not something to delete.
    pub network_shape: NetworkShapeGroup,
    pub taps: TapsGroup,
    pub gate: GateGroup,
    pub monitor: MonitorGroup,
    pub late_mix: LateMixGroup,
    pub limiter: LimiterGroup,
    pub early: EarlyGroup,
    pub early_mix: EarlyMixGroup,
    pub trem: TremGroup,
    pub routing: RoutingGroup,
    pub micro: MicropitchGroup,

    /// What the audio thread is seeing, for the bars on the panel. Not a parameter:
    /// `crate::meters` says why a reading does not travel as one.
    pub meters: Arc<Meters>,
}

impl ReverbParams {
    /// Every group this front end holds, as `Params`, for walking their parameters.
    pub(crate) fn held_groups(&self) -> [&dyn Params; 11] {
        [
            &self.network_shape,
            &self.taps,
            &self.gate,
            &self.monitor,
            &self.late_mix,
            &self.limiter,
            &self.early,
            &self.early_mix,
            &self.trem,
            &self.routing,
            &self.micro,
        ]
    }

    /// Bring the held groups' smoothers to their parameters' values.
    ///
    /// A wrapper walks `param_map` to do this at `activate`, and a held group is not in
    /// `param_map`, which is what holding one means. A smoother that is never woken
    /// reads zero for ever, however the parameter itself reads, and the engine reads
    /// several of these smoothed rather than plain: `input_to_reverb` and `input_to_out`
    /// among them, so the panel was silent at every Mix setting, wet and dry alike.
    ///
    /// Held is still the right answer for these groups, the alternative is a parameter
    /// the host can automate and the player cannot see. Holding one simply has a second
    /// obligation attached, and this is it.
    pub(super) fn wake_held_smoothers(&self, sample_rate: f32) {
        for group in self.held_groups() {
            for (_, ptr, _) in group.param_map() {
                // Safe: the parameter set outlives this call, which is the requirement.
                unsafe { ptr._internal_update_smoother(sample_rate, true) };
            }
        }
    }

    pub fn new() -> Self {
        Self {
            editor_state: default_state(),

            // The dense end of the axis with the network up, which is what makes this open
            // as a reverb rather than as a delay: `ContinuumGroup::for_delay` is the same
            // group at the other end.
            continuum: ContinuumGroup::default(),
            tail: TailGroup::default(),
            late: LateGroup::default(),
            gate: GateGroup::default(),
            dynamics: DynamicsGroup::default(),
            output: OutputGroup::default(),

            meters: Arc::new(Meters::new()),

            monitor: MonitorGroup::default(),
            network_shape: NetworkShapeGroup::default(),
            taps: TapsGroup::default(),
            late_mix: LateMixGroup::default(),
            limiter: LimiterGroup::default(),
            early: EarlyGroup::new(),
            early_mix: EarlyMixGroup::default(),
            trem: TremGroup::default(),
            routing: RoutingGroup::default(),
            micro: MicropitchGroup::default(),
        }
    }

    /// The groups the shared resolve reads: the seven on the panel and the four held.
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

impl Default for ReverbParams {
    fn default() -> Self {
        Self::new()
    }
}
