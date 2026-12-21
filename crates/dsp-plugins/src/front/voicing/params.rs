//! The controls: four intervals, each a pitch, a level and a pan, what the voices hear,
//! the decay and damping of the rooms they are heard through, and the send's two levels.
//!
//! No detector controls. The detector's thresholds and hold are measured defaults in
//! `dsp-core/src/dynamics/resonance/README.md`, and a demo that exposed them would be
//! asking the player to tune the analysis before hearing what it is for.

use super::panel::default_state;
use crate::meters::Meters;
use crate::params::{
    network_damping_param, network_decay_param, output_gain_param, OutputMode, GAIN_SMOOTH_MS,
};
use crate::units::InputMode;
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

    /// What the voices hear. In Mono each starts from the centre; in Stereo each starts
    /// from where its own partial sits in the input. The source is never summed: as in the
    /// Delay, this is a choice about what is added and not about what was already there.
    #[id = "input"]
    pub input: EnumParam<InputMode>,

    /// The network the voices are heard through, and only through: a sine played dry is a
    /// test tone over the source, and through a tail it is part of the room. Decay and
    /// Damping only, the rest of it the dense end of the axis as the Cascade's is.
    #[id = "vcdecay"]
    pub decay: FloatParam,
    #[id = "vcdamp"]
    pub damping: FloatParam,

    /// The rooms against the input, as on the reverbs: the voices are heard only through
    /// the rooms, so the rooms are the wet and the input is the dry. At zero the plugin is
    /// a wire, and at full the voices are heard alone.
    #[id = "vcmix"]
    pub mix: FloatParam,

    #[id = "outgain"]
    pub output_gain: FloatParam,

    /// What the audio thread is seeing, for the balance bar. Not a parameter:
    /// `crate::meters` says why a reading does not travel as one.
    pub meters: Arc<Meters>,

    /// Insert or Send: `crate::params::OutputMode`.
    #[nested]
    pub output_mode: OutputMode,
}

impl VoicingParams {
    /// The four rows in order, which is how the panel, the presets and the resolve walk
    /// them.
    pub fn intervals(&self) -> [&IntervalParams; MAX_INTERVALS] {
        [&self.first, &self.second, &self.third, &self.fourth]
    }
}

/// One interval: how far from each partial, how loud against it, and where.
#[derive(Params)]
pub struct IntervalParams {
    #[id = "st"]
    pub semitones: FloatParam,
    /// Against the partial's own level, so 100 % at a unison is a second copy of the
    /// partial at the level it was read. Zero is off.
    #[id = "lvl"]
    pub level: FloatParam,
    /// From where its partial sits, a quarter turn either way, so from the centre the ends
    /// are hard left and hard right.
    #[id = "pan"]
    pub pan: FloatParam,
}

impl IntervalParams {
    fn new(n: usize, semitones: f32, level: f32, pan: f32) -> Self {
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
            pan: FloatParam::new(
                format!("Interval {n} Pan"),
                pan,
                FloatRange::Linear {
                    min: -1.0,
                    max: 1.0,
                },
            )
            .with_value_to_string(formatters::v2s_f32_rounded(2)),
        }
    }

    /// What [`dsp_core::Resynth::set_intervals`] takes for this row: semitones, and a
    /// linear gain. No smoother here, or on the pan, because the component glides every
    /// gain itself.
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
            first: IntervalParams::new(1, 12.0, 0.5, 0.0),
            second: IntervalParams::new(2, 19.0, 0.0, 0.0),
            third: IntervalParams::new(3, 0.0, 0.0, 0.0),
            fourth: IntervalParams::new(4, -12.0, 0.0, 0.0),
            input: EnumParam::new("Input", InputMode::Mono),
            decay: network_decay_param(),
            damping: network_damping_param(),

            // The Cascade's and the Reverb's own default, so the three sit alike on insert.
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
