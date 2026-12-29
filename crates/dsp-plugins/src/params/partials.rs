//! What is made of the partials a signal holds: the loop that lengthens a tail's and feeds
//! voices of them back, and voices at intervals of what a network is fed.
//!
//! The Cascade and the Voicing each own a whole plugin of one of these, and the Lab carries
//! both in its Late stage. The figures and the menu are here so the three build each
//! control from one place; the ids are each front end's own.

use dsp_core::{LengthenSetting, VoicesSetting, MAX_INTERVALS, MAX_LENGTHENING};
use nice_plug::prelude::*;
use std::sync::Arc;

use super::wave_shape;

/// The most Voice Feedback goes to. Under one, so each generation of voices is quieter
/// than the last by at least this much and a chain of them dies away; at 90 % an octave
/// chain is still sounding ten generations up, which is past the top from any partial
/// above 20 Hz.
pub const MAX_FEEDBACK: f32 = 0.9;

/// How far an interval reaches either way, in semitones: two octaves.
pub const REACH: f32 = 24.0;

/// Where the voices fed back sit against the partial they were read from.
///
/// Steps rather than a free pitch, because unison has to be out of reach: a voice at its
/// own partial's pitch is its own child, which `dsp_core::Lineage` can hold but not bring
/// down, so it would freeze the note. Every step here is far enough from unison that a
/// child is never taken for its parent.
///
/// Down to up, so a knob turned clockwise climbs. The order is what a session saves, so
/// one saved before it was flipped reads back the mirrored interval.
#[derive(Enum, Debug, Clone, Copy, PartialEq, Eq)]
pub enum FeedInterval {
    #[name = "-12 st"]
    OctaveDown,
    #[name = "-7 st"]
    FifthDown,
    #[name = "-5 st"]
    FourthDown,
    #[name = "+5 st"]
    FourthUp,
    #[name = "+7 st"]
    FifthUp,
    #[name = "+12 st"]
    OctaveUp,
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

/// How many times longer a tail's resonances ring than the rest of it. One is off.
pub(crate) fn length_param(name: &str, default: f32) -> FloatParam {
    FloatParam::new(
        name,
        default,
        FloatRange::Skewed {
            min: 1.0,
            max: MAX_LENGTHENING,
            factor: FloatRange::skew_factor(-1.0),
        },
    )
    .with_value_to_string(Arc::new(|v| format!("{v:.2}x")))
    .with_string_to_value(Arc::new(|text| {
        text.trim().trim_end_matches(['x', 'X']).trim().parse().ok()
    }))
}

/// Each fed-back voice's level against its partial. Zero is off.
pub(crate) fn feedback_param(name: &str) -> FloatParam {
    FloatParam::new(
        name,
        0.0,
        FloatRange::Linear {
            min: 0.0,
            max: MAX_FEEDBACK,
        },
    )
    .with_unit(" %")
    .with_value_to_string(formatters::v2s_f32_percentage(0))
    .with_string_to_value(formatters::s2v_f32_percentage())
}

/// How far a voice sits from its partial, in whole semitones within [`REACH`].
pub(crate) fn interval_param(name: String, semitones: f32) -> FloatParam {
    FloatParam::new(
        name,
        semitones,
        FloatRange::Linear {
            min: -REACH,
            max: REACH,
        },
    )
    .with_step_size(1.0)
    .with_unit(" st")
    // The added zero turns -0 into 0, which would otherwise read back as a different text.
    .with_value_to_string(Arc::new(|v| format!("{:+.0}", v.round() + 0.0)))
    .with_string_to_value(Arc::new(|text| {
        text.trim().trim_end_matches("st").trim().parse().ok()
    }))
}

/// A voice's level against its partial's, so 100 % at a unison is a second copy of the
/// partial. Zero is off. No smoother: the voices glide every gain themselves.
pub(crate) fn interval_level_param(name: String, level: f32) -> FloatParam {
    FloatParam::new(name, level, FloatRange::Linear { min: 0.0, max: 1.0 })
        .with_unit(" %")
        .with_value_to_string(formatters::v2s_f32_percentage(0))
        .with_string_to_value(formatters::s2v_f32_percentage())
}

/// The Lab's loop around its late network, the Cascade's three controls. Off at defaults:
/// a Length of one and no feedback, so a preset that writes nothing here runs no detector.
#[derive(Params)]
pub struct LengthenGroup {
    #[id = "lnlen"]
    pub length: FloatParam,
    #[id = "lnfb"]
    pub feedback: FloatParam,
    #[id = "lnint"]
    pub interval: EnumParam<FeedInterval>,
}

impl Default for LengthenGroup {
    fn default() -> Self {
        Self {
            length: length_param("Lengthen", 1.0),
            feedback: feedback_param("Lengthen Feedback"),
            interval: EnumParam::new("Lengthen Interval", FeedInterval::OctaveUp),
        }
    }
}

impl LengthenGroup {
    pub(crate) fn setting(&self) -> LengthenSetting {
        LengthenSetting {
            factor: self.length.value(),
            feedback: self.feedback.value(),
            semitones: self.interval.value().semitones(),
        }
    }
}

/// One of the Lab's late voices: how far from each partial, and how loud. No pan: the
/// network places a held sine by its pitch, so a pan would not hold (`../front/lab/README.md`).
#[derive(Params)]
pub struct VoiceRow {
    #[id = "st"]
    pub semitones: FloatParam,
    #[id = "lvl"]
    pub level: FloatParam,
}

impl VoiceRow {
    fn new(n: usize, semitones: f32) -> Self {
        Self {
            semitones: interval_param(format!("Late Voice {n}"), semitones),
            level: interval_level_param(format!("Late Voice {n} Level"), 0.0),
        }
    }
}

/// The Lab's voices into its late network: the Voicing's four rows without their pans, and
/// one shape. Every level zero at defaults, so a preset that writes nothing here runs no
/// detector.
#[derive(Params)]
pub struct LateVoicesGroup {
    #[nested(id_prefix = "lv1", group = "Late Voice 1")]
    pub first: VoiceRow,
    #[nested(id_prefix = "lv2", group = "Late Voice 2")]
    pub second: VoiceRow,
    #[nested(id_prefix = "lv3", group = "Late Voice 3")]
    pub third: VoiceRow,
    #[nested(id_prefix = "lv4", group = "Late Voice 4")]
    pub fourth: VoiceRow,
    #[id = "lvshape"]
    pub shape: FloatParam,
}

impl Default for LateVoicesGroup {
    fn default() -> Self {
        let semitones = VoicesSetting::default().intervals.map(|(st, _)| st);
        Self {
            first: VoiceRow::new(1, semitones[0]),
            second: VoiceRow::new(2, semitones[1]),
            third: VoiceRow::new(3, semitones[2]),
            fourth: VoiceRow::new(4, semitones[3]),
            shape: wave_shape("Late Voice Shape"),
        }
    }
}

impl LateVoicesGroup {
    /// The four rows in order, as the panel and the resolve walk them.
    pub fn rows(&self) -> [&VoiceRow; MAX_INTERVALS] {
        [&self.first, &self.second, &self.third, &self.fourth]
    }

    pub(crate) fn setting(&self) -> VoicesSetting {
        VoicesSetting {
            intervals: self.rows().map(|r| (r.semitones.value(), r.level.value())),
            shape: self.shape.value(),
        }
    }
}
