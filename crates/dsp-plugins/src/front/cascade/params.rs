//! The controls: the network's decay, size and damping, how much longer its resonances
//! ring, how loud the voices fed back from them are and at what interval, and the send's
//! two levels.
//!
//! No detector controls and no bell width, for the reason the Voicing gives: those are
//! measured defaults, and a demo that asked for them first would be asking the player to
//! do the measurement.

use super::panel::default_state;
use crate::meters::Meters;
use crate::params::{output_gain_param, OutputMode, GAIN_SMOOTH_MS};
use dsp_core::MAX_LENGTHENING;
use nice_plug::prelude::*;
use nice_plug_egui::EguiEditorState;
use std::sync::Arc;

/// The most Voice Feedback goes to. Under one, so each generation of voices is quieter
/// than the last by at least this much and a chain of them dies away; at 90 % an octave
/// chain is still sounding ten generations up, which is past the top from any partial
/// above 20 Hz.
pub const MAX_FEEDBACK: f32 = 0.9;

/// Where the voices fed back sit against the partial they were read from.
///
/// A menu rather than a pitch knob, because unison has to be out of reach: a voice at its
/// own partial's pitch is its own child, which `dsp_core::Lineage` can hold but not bring
/// down, so it would freeze the note. Every step here is far enough from unison that a
/// child is never taken for its parent.
#[derive(Enum, Debug, Clone, Copy, PartialEq, Eq)]
pub enum FeedInterval {
    #[name = "+12 st"]
    OctaveUp,
    #[name = "+7 st"]
    FifthUp,
    #[name = "+5 st"]
    FourthUp,
    #[name = "-5 st"]
    FourthDown,
    #[name = "-7 st"]
    FifthDown,
    #[name = "-12 st"]
    OctaveDown,
}

impl FeedInterval {
    pub fn semitones(self) -> f32 {
        match self {
            Self::OctaveUp => 12.0,
            Self::FifthUp => 7.0,
            Self::FourthUp => 5.0,
            Self::FourthDown => -5.0,
            Self::FifthDown => -7.0,
            Self::OctaveDown => -12.0,
        }
    }
}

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

            // Skewed, because the difference between half a second and one is a room and
            // the difference between fifteen and sixteen is nothing.
            decay: FloatParam::new(
                "Decay (T60)",
                3.0,
                FloatRange::Skewed {
                    min: 0.3,
                    max: 20.0,
                    factor: FloatRange::skew_factor(-2.0),
                },
            )
            .with_unit(" s")
            .with_value_to_string(formatters::v2s_f32_rounded(2)),

            size: FloatParam::new(
                "Size",
                1.0,
                FloatRange::Linear {
                    min: 0.25,
                    max: 2.0,
                },
            )
            .with_value_to_string(formatters::v2s_f32_rounded(2)),

            damping: FloatParam::new(
                "Damping",
                8_000.0,
                FloatRange::Skewed {
                    min: 1_000.0,
                    max: 20_000.0,
                    factor: FloatRange::skew_factor(-1.5),
                },
            )
            .with_unit(" Hz")
            .with_value_to_string(formatters::v2s_f32_rounded(0)),

            // Three, which `dsp-core/src/fdn/README.md` measured: the harmonics ring two
            // and a half to three times longer and the bands between them do not move.
            length: FloatParam::new(
                "Length",
                3.0,
                FloatRange::Skewed {
                    min: 1.0,
                    max: MAX_LENGTHENING,
                    factor: FloatRange::skew_factor(-1.0),
                },
            )
            .with_value_to_string(Arc::new(|v| format!("{v:.2}x")))
            .with_string_to_value(Arc::new(|text| {
                text.trim().trim_end_matches(['x', 'X']).trim().parse().ok()
            })),

            feedback: FloatParam::new(
                "Voice Feedback",
                0.0,
                FloatRange::Linear {
                    min: 0.0,
                    max: MAX_FEEDBACK,
                },
            )
            .with_unit(" %")
            .with_value_to_string(formatters::v2s_f32_percentage(0))
            .with_string_to_value(formatters::s2v_f32_percentage()),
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
