//! The controls: the network's decay, size and damping, how much longer its resonances
//! ring, how loud the voices fed back from them are and at what interval, and the send's
//! two levels.
//!
//! No detector controls and no bell width, for the reason the Voicing gives: those are
//! measured defaults, and a demo that asked for them first would be asking the player to
//! do the measurement.

use super::panel::default_state;
use crate::meters::Meters;
use crate::params::{
    feedback_param, length_param, network_damping_param, network_decay_param, output_gain_param,
    FeedInterval, OutputMode, GAIN_SMOOTH_MS,
};
use nice_plug::prelude::*;
use nice_plug_egui::EguiEditorState;
use std::sync::Arc;

#[derive(Params)]
pub struct CascadeParams {
    pub editor_state: Arc<EguiEditorState>,

    #[id = "csdecay"]
    pub decay: FloatParam,
    #[id = "cssize"]
    pub size: FloatParam,
    #[id = "csdamp"]
    pub damping: FloatParam,
    /// How many times longer the tail's resonances ring than the rest of it. One is the
    /// network as it ships.
    #[id = "cslen"]
    pub length: FloatParam,
    /// Each voice's level against the partial it was read from, and so also the most a
    /// generation of voices can be against the one before (`dsp_core::Lineage`). Zero is
    /// off, and the voices are not run at all.
    #[id = "csfb"]
    pub feedback: FloatParam,
    #[id = "csint"]
    pub interval: EnumParam<FeedInterval>,
    #[id = "csmix"]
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

impl Default for CascadeParams {
    fn default() -> Self {
        Self {
            editor_state: default_state(),

            decay: network_decay_param(),

            size: FloatParam::new(
                "Size",
                1.0,
                FloatRange::Linear {
                    min: 0.25,
                    max: 2.0,
                },
            )
            .with_value_to_string(formatters::v2s_f32_rounded(2)),

            damping: network_damping_param(),

            // Three, which `dsp-core/src/fdn/README.md` measured: the harmonics ring two
            // and a half to three times longer and the bands between them do not move.
            length: length_param("Length", 3.0),

            feedback: feedback_param("Voice Feedback"),
            // An octave up, the interval a tail most plainly grows by.
            interval: EnumParam::new("Voice Interval", FeedInterval::OctaveUp),

            mix: FloatParam::new("Mix", 0.35, FloatRange::Linear { min: 0.0, max: 1.0 })
                .with_smoother(SmoothingStyle::Linear(GAIN_SMOOTH_MS))
                .with_unit(" %")
                .with_value_to_string(formatters::v2s_f32_percentage(0))
                .with_string_to_value(formatters::s2v_f32_percentage()),

            output_gain: output_gain_param("Out Gain"),
            meters: Arc::new(Meters::new()),
            output_mode: OutputMode::default(),
        }
    }
}
