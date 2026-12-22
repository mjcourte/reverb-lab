//! The controls: a medium, how far into it, and the output.

use super::panel::default_state;
use crate::meters::Meters;
use crate::params::output_gain_param;
use crate::units::Medium;
use nice_plug::prelude::*;
use nice_plug_egui::EguiEditorState;
use std::sync::Arc;

/// How long the dry/wet blend takes to follow the control, in milliseconds.
const MIX_SMOOTH_MS: f32 = 20.0;

#[derive(Params)]
pub struct CharacterParams {
    pub editor_state: Arc<EguiEditorState>,

    #[id = "chmode"]
    pub medium: EnumParam<Medium>,
    #[id = "chamt"]
    pub character: FloatParam,

    #[id = "chmix"]
    pub mix: FloatParam,
    #[id = "outgain"]
    pub output_gain: FloatParam,

    /// What the audio thread is seeing, for the bars on the panel. Not a parameter:
    /// `crate::meters` says why a reading does not travel as one.
    pub meters: Arc<Meters>,
}

impl Default for CharacterParams {
    fn default() -> Self {
        Self {
            editor_state: default_state(),

            // Tape half way, so a plugin inserted and left alone does something a player
            // can hear rather than opening as a wire.
            medium: EnumParam::new("Character Mode", Medium::Tape),

            character: FloatParam::new(
                "Character Amount",
                0.5,
                FloatRange::Linear { min: 0.0, max: 1.0 },
            )
            .with_unit(" %")
            .with_value_to_string(formatters::v2s_f32_percentage(0))
            .with_string_to_value(formatters::s2v_f32_percentage()),

            mix: FloatParam::new(
                "Character Mix",
                1.0,
                FloatRange::Linear { min: 0.0, max: 1.0 },
            )
            .with_smoother(SmoothingStyle::Linear(MIX_SMOOTH_MS))
            .with_unit(" %")
            .with_value_to_string(formatters::v2s_f32_percentage(0))
            .with_string_to_value(formatters::s2v_f32_percentage()),

            output_gain: output_gain_param("Out Gain"),
            meters: Arc::new(Meters::new()),
        }
    }
}
