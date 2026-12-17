//! The controls the tank and its amplifier are set from.
//!
//! [`SpringParams`] is every control the panel and the host see; the chain it drives is
//! [`SpringTank`](dsp_core::SpringTank), which assembles itself from them. `README.md`.

use super::panel::default_state;
use crate::params::GAIN_SMOOTH_MS;
use dsp_core::SPRING_SIZE_RANGE;
use nice_plug::prelude::*;
use nice_plug_egui::EguiEditorState;
use std::sync::Arc;

#[derive(Params)]
pub struct SpringParams {
    pub editor_state: Arc<EguiEditorState>,

    #[id = "sprsize"]
    pub size: FloatParam,
    #[id = "sprdrv"]
    pub drive: FloatParam,
    #[id = "spremph"]
    pub emphasis: FloatParam,
    #[id = "sprmix"]
    pub mix: FloatParam,
    #[id = "outgain"]
    pub output_gain: FloatParam,
}

impl Default for SpringParams {
    fn default() -> Self {
        Self {
            editor_state: default_state(),

            // One at the middle, which is the tank the lengths were written for. The ends
            // are the component's, because past them the springs stop being springs:
            // too short and the modes spread out of the band, too long and the line runs
            // out.
            size: FloatParam::new(
                "Tank Size",
                1.0,
                FloatRange::Linear {
                    min: SPRING_SIZE_RANGE.0,
                    max: SPRING_SIZE_RANGE.1,
                },
            )
            .with_value_to_string(formatters::v2s_f32_rounded(2)),

            // Zero is a wire on both stages, as every point on the character axis is at
            // zero, so a session that never touches this is the clean tank. See
            // `dsp-core/src/controls/character/README.md`.
            drive: FloatParam::new(
                "Tank Drive",
                0.25,
                FloatRange::Linear { min: 0.0, max: 1.0 },
            )
            .with_unit(" %")
            .with_value_to_string(formatters::v2s_f32_percentage(0))
            .with_string_to_value(formatters::s2v_f32_percentage()),

            emphasis: FloatParam::new("Emphasis", 0.0, FloatRange::Linear { min: 0.0, max: 1.0 })
                .with_unit(" %")
                .with_value_to_string(formatters::v2s_f32_percentage(0))
                .with_string_to_value(formatters::s2v_f32_percentage()),

            // A third, because a spring in an amplifier is an effect you add to a sound
            // rather than one you replace it with.
            mix: FloatParam::new("Spring Mix", 0.3, FloatRange::Linear { min: 0.0, max: 1.0 })
                .with_unit(" %")
                .with_value_to_string(formatters::v2s_f32_percentage(0))
                .with_string_to_value(formatters::s2v_f32_percentage()),

            output_gain: FloatParam::new(
                "Out Gain",
                1.0,
                FloatRange::Linear { min: 0.0, max: 2.0 },
            )
            .with_smoother(SmoothingStyle::Linear(GAIN_SMOOTH_MS))
            .with_value_to_string(formatters::v2s_f32_rounded(2)),
        }
    }
}
