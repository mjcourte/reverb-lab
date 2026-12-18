//! The controls, and the voices they describe.
//!
//! [`MicropitchParams`] is every control the panel and the host see; a voice resolves
//! through [`voice_setting`](super::voices::voice_setting), beside the rest of what a voice
//! is. `README.md`.

use super::panel::default_state;
use crate::meters::Meters;
use crate::params::output_gain_param;
use crate::params::MicropitchGroup;
use crate::params::OutputMode;
use nice_plug::prelude::*;
use nice_plug_egui::EguiEditorState;
use std::sync::Arc;

#[derive(Params)]
pub struct MicropitchParams {
    pub editor_state: Arc<EguiEditorState>,

    /// The voices and their wobble, nested without a prefix so every id is the one it
    /// shipped with.
    #[nested]
    pub voices: MicropitchGroup,

    #[id = "mix"]
    pub mix: FloatParam,
    #[id = "outgain"]
    pub output_gain: FloatParam,

    /// What the audio thread is seeing, for the bars on the panel. Not a parameter:
    /// `crate::meters` says why a reading does not travel as one.
    pub meters: Arc<Meters>,

    /// Insert or Send: `crate::params::OutputMode`.
    #[nested]
    pub output_mode: OutputMode,
}

impl Default for MicropitchParams {
    fn default() -> Self {
        Self {
            editor_state: default_state(),

            voices: MicropitchGroup::default(),

            // The component's own blend, not a second one over it: see the module note.
            mix: FloatParam::new(
                "Micropitch Mix",
                1.0,
                FloatRange::Linear { min: 0.0, max: 1.0 },
            )
            .with_unit(" %")
            .with_value_to_string(formatters::v2s_f32_percentage(0))
            .with_string_to_value(formatters::s2v_f32_percentage()),

            output_gain: output_gain_param("Out Gain"),
            meters: Arc::new(Meters::new()),
            output_mode: OutputMode::default(),
        }
    }
}
