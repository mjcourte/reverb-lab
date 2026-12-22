//! The whole set, as the Lab registers it.

use nice_plug::prelude::*;

use super::dynamics::{DynamicsGroup, GateGroup, LimiterGroup};
use super::early::{EarlyGroup, EarlyMixGroup, RoutingGroup};
use super::feeds::InsertFeedGroup;
use super::late::{
    ContinuumGroup, LateGroup, LateMixGroup, MonitorGroup, NetworkShapeGroup, TailGroup,
};
use super::micropitch::MicropitchGroup;
use super::output::OutputGroup;
use super::output_mode::OutputMode;
use super::partials::{LateVoicesGroup, LengthenGroup};
use super::taps::{TapCross, TapEngine, TapMedium, TapSweep};
use super::tremolo::TremoloGroup;
use crate::meters::Meters;
use crate::units::DEFAULT_TEMPO;
use std::sync::atomic::AtomicU32;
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

    // ---- Early reflections: two tap engines ----
    //
    // Nested as the Mega nests them, prefixed so one declaration gives each engine its own
    // ids. The medium and the sweep are one across both, prefixed too: unprefixed they
    // would take `moddepth` and `modrate`, ids a saved Lab session already holds with
    // another meaning (`../front/lab/README.md`).
    #[nested]
    pub early: EarlyGroup,
    #[nested(id_prefix = "a", group = "Engine A")]
    pub engine_a: TapEngine,
    #[nested(id_prefix = "b", group = "Engine B")]
    pub engine_b: TapEngine,
    #[nested(id_prefix = "a", group = "Engine A")]
    pub cross_a: TapCross,
    #[nested(id_prefix = "b", group = "Engine B")]
    pub cross_b: TapCross,
    #[nested(id_prefix = "e", group = "Early")]
    pub medium: TapMedium,
    #[nested(id_prefix = "e", group = "Early")]
    pub sweep: TapSweep,
    #[nested]
    pub early_mix: EarlyMixGroup,

    #[nested]
    pub routing: RoutingGroup,

    // ---- The inserts, pitch first and tremolo last ----
    //
    // Prefixed, so a tremolo's `rate` and `depth` say whose they are beside ids that are
    // the whole plugin's.
    #[nested]
    pub feeds: InsertFeedGroup,
    #[nested(id_prefix = "p", group = "Micropitch")]
    pub pitch: MicropitchGroup,
    #[nested(id_prefix = "t", group = "Tremolo")]
    pub tremolo: TremoloGroup,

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

    // What Late makes of the partials it holds: the Cascade's loop and the Voicing's
    // voices. Unprefixed groups with ids of their own, as the rest of Late is.
    #[nested]
    pub lengthen: LengthenGroup,
    #[nested]
    pub late_voices: LateVoicesGroup,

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

    /// Insert or Send: `crate::params::OutputMode`.
    #[nested]
    pub output_mode: OutputMode,

    /// The host's tempo, shared back so the panel reads the same one `process` played.
    #[persist = "tempo"]
    pub tempo: Arc<AtomicU32>,

    /// Which tab the panel has open, an index into `editor::LabTab::ALL`. A view and not
    /// a parameter, so the host cannot automate it, saved with the session as
    /// `TapEngine::unit_state` is.
    #[persist = "labtab"]
    pub tab: Arc<AtomicU32>,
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
            output_mode: OutputMode::default(),

            early: EarlyGroup::default(),
            engine_a: TapEngine::new(Arc::new(AtomicU32::new(300.0f32.to_bits()))),
            engine_b: TapEngine::new(Arc::new(AtomicU32::new(300.0f32.to_bits()))),
            cross_a: TapCross::default(),
            cross_b: TapCross::default(),
            medium: TapMedium::default(),
            sweep: TapSweep::default(),
            early_mix: EarlyMixGroup::default(),
            routing: RoutingGroup::default(),

            feeds: InsertFeedGroup::default(),
            pitch: MicropitchGroup::default(),
            tremolo: TremoloGroup::default(),

            // ---- Late ----
            continuum: ContinuumGroup::default(),
            network_shape: NetworkShapeGroup::default(),
            late_mix: LateMixGroup::default(),
            monitor: MonitorGroup::default(),

            tail: TailGroup::default(),

            late: LateGroup::default(),
            lengthen: LengthenGroup::default(),
            late_voices: LateVoicesGroup::default(),

            gate: GateGroup::default(),

            dynamics: DynamicsGroup::default(),

            tempo: Arc::new(AtomicU32::new(DEFAULT_TEMPO.to_bits())),
            tab: Arc::new(AtomicU32::new(0)),
        }
    }
}
