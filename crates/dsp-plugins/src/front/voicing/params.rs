//! The controls: four intervals, each a pitch and a level, the source's own level, and a
//! trim.
//!
//! No detector controls. The detector's thresholds and hold are measured defaults in
//! `dsp-core/src/dynamics/resonance/README.md`, and a demo that exposed them would be
//! asking the player to tune the analysis before hearing what it is for.

use super::panel::default_state;
use crate::meters::Meters;
use crate::params::{output_gain_param, GAIN_SMOOTH_MS};
use dsp_core::MAX_INTERVALS;
use nice_plug::prelude::*;
use nice_plug_egui::EguiEditorState;
use std::sync::Arc;

/// How far an interval reaches either way, in semitones: two octaves.
pub const REACH: f32 = 24.0;

#[derive(Params)]
pub struct VoicingParams {
    pub editor_state: Arc<EguiEditorState>,

    #[nested(id_prefix = "vc1", group = "Interval 1")]
    pub first: IntervalParams,
    #[nested(id_prefix = "vc2", group = "Interval 2")]
    pub second: IntervalParams,
    #[nested(id_prefix = "vc3", group = "Interval 3")]
    pub third: IntervalParams,
    #[nested(id_prefix = "vc4", group = "Interval 4")]
    pub fourth: IntervalParams,

    /// The input as it arrived. A level and not a Mix, because the voices are added to the
    /// source rather than traded against it, and at zero the plugin plays the voices alone.
    #[id = "vcsrc"]
    pub source: FloatParam,

    #[id = "outgain"]
    pub output_gain: FloatParam,

    /// What the audio thread is seeing, for the balance bar. Not a parameter:
    /// `crate::meters` says why a reading does not travel as one.
    pub meters: Arc<Meters>,
}

impl VoicingParams {
    /// The four rows in order, which is how the panel, the presets and the resolve walk
    /// them.
    pub fn intervals(&self) -> [&IntervalParams; MAX_INTERVALS] {
        [&self.first, &self.second, &self.third, &self.fourth]
    }
}

/// One interval: how far from each partial, and how loud against it.
#[derive(Params)]
pub struct IntervalParams {
    #[id = "st"]
    pub semitones: FloatParam,
    /// Against the partial's own level, so 100 % at a unison is a second copy of the
    /// partial at the level it was read. Zero is off.
    #[id = "lvl"]
    pub level: FloatParam,
}

impl IntervalParams {
    fn new(n: usize, semitones: f32, level: f32) -> Self {
        Self {
            semitones: FloatParam::new(
                format!("Interval {n}"),
                semitones,
                FloatRange::Linear {
                    min: -REACH,
                    max: REACH,
                },
            )
            .with_step_size(1.0)
            .with_unit(" st")
            .with_value_to_string(Arc::new(|v| format!("{v:+.0}")))
            .with_string_to_value(Arc::new(|text| {
                text.trim().trim_end_matches("st").trim().parse().ok()
            })),
            level: FloatParam::new(
                format!("Interval {n} Level"),
                level,
                FloatRange::Linear { min: 0.0, max: 1.0 },
            )
            .with_unit(" %")
            .with_value_to_string(formatters::v2s_f32_percentage(0))
            .with_string_to_value(formatters::s2v_f32_percentage()),
        }
    }

    /// What [`dsp_core::Resynth::set_intervals`] takes for this row: semitones, and a
    /// linear gain. No smoother here, because the component glides every gain itself.
    pub fn resolve(&self) -> (f32, f32) {
        (self.semitones.value(), self.level.value())
    }
}

impl Default for VoicingParams {
    fn default() -> Self {
        Self {
            editor_state: default_state(),

            // An octave up at half, and the rest silent with somewhere useful to be
            // raised from: a fifth over that, a unison, and an octave down.
            first: IntervalParams::new(1, 12.0, 0.5),
            second: IntervalParams::new(2, 19.0, 0.0),
            third: IntervalParams::new(3, 0.0, 0.0),
            fourth: IntervalParams::new(4, -12.0, 0.0),

            source: FloatParam::new("Source", 1.0, FloatRange::Linear { min: 0.0, max: 1.0 })
                .with_smoother(SmoothingStyle::Linear(GAIN_SMOOTH_MS))
                .with_unit(" %")
                .with_value_to_string(formatters::v2s_f32_percentage(0))
                .with_string_to_value(formatters::s2v_f32_percentage()),

            output_gain: output_gain_param("Out Gain"),
            meters: Arc::new(Meters::new()),
        }
    }
}
