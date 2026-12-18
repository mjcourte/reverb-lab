//! The inserts' cells of the feed matrix: what the pitch voices and the tremolo are given,
//! and what they give.
//!
//! Apart from `RoutingGroup` because only a front end that draws the inserts may have
//! them. The Reverb holds `RoutingGroup`, and a held group's smoothers have to be woken by
//! hand, so nine levels it never shows would be nine more things to wake.

use super::early::level;
use nice_plug::prelude::*;

/// The nine cells, each from silent to unity.
///
/// All of them open at zero, so an insert is out of the path until something is fed to it,
/// and a session that carries none of these ids opens without the inserts. Both ends have to
/// be up for an insert to be heard: a feed in, and a level or a feed out.
#[derive(Params)]
pub struct InsertFeedGroup {
    #[id = "inpitch"]
    pub input_to_pitch: FloatParam,
    #[id = "pitdly"]
    pub pitch_to_delay: FloatParam,
    #[id = "pitrev"]
    pub pitch_to_reverb: FloatParam,
    #[id = "pittrm"]
    pub pitch_to_trem: FloatParam,
    #[id = "pitlvl"]
    pub pitch_level: FloatParam,

    #[id = "intrem"]
    pub input_to_trem: FloatParam,
    #[id = "dlytrm"]
    pub delay_to_trem: FloatParam,
    #[id = "revtrm"]
    pub late_to_trem: FloatParam,
    #[id = "trmlvl"]
    pub trem_level: FloatParam,
}

impl Default for InsertFeedGroup {
    fn default() -> Self {
        Self {
            input_to_pitch: level("Input -> Pitch", 0.0),
            pitch_to_delay: level("Pitch -> Delay", 0.0),
            pitch_to_reverb: level("Pitch -> Reverb", 0.0),
            pitch_to_trem: level("Pitch -> Tremolo", 0.0),
            pitch_level: level("Pitch -> Out", 0.0),

            input_to_trem: level("Input -> Tremolo", 0.0),
            delay_to_trem: level("Delay -> Tremolo", 0.0),
            late_to_trem: level("Reverb -> Tremolo", 0.0),
            trem_level: level("Tremolo -> Out", 0.0),
        }
    }
}
