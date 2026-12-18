//! The controls, and the medium they pick.
//!
//! [`TremoloParams`] is every control the panel and the host see; the resolve is
//! [`cycle_setting`](super::cycle::cycle_setting), beside the trace it draws. [`Medium`] is
//! this panel's own choice of character device. `README.md`.

use super::panel::default_state;
use crate::meters::Meters;
use crate::params::output_gain_param;
use crate::params::TremoloGroup;
use crate::units::DEFAULT_TEMPO;
use dsp_core::controls::character::{CharacterSpine, Flavour};
use nice_plug::prelude::*;
use nice_plug_egui::EguiEditorState;
use std::sync::atomic::AtomicU32;
use std::sync::Arc;

/// How long the dry/wet blend takes to follow the control, in milliseconds.
const MIX_SMOOTH_MS: f32 = 20.0;

/// The damping the signal runs at before a medium darkens it.
///
/// Open, so that a figure under Nyquist with no medium chosen is not a tone control
/// nobody asked for. The Modulation front end names the same constant for the same reason.
pub(super) const BASE_DAMPING_HZ: f32 = 20_000.0;

/// Which machine the signal is pretending to have come through.
///
/// Its own enumeration rather than [`crate::Device`], which has no Clean: Clean here is
/// the absence of a medium rather than a medium of its own, so it has no core flavour to
/// map onto. The Modulation front end keeps a list of its own for the same reason and the
/// two differ, which is the point: nothing in `front/` is shared, and a front end that
/// wants a control another one has reaches *down* for it.
///
/// All five amplifiers and media are offered, including the bucket brigade, whose clock
/// coupling and register wobble both need a delay line to be on and so are simply absent
/// here. What is left of it is the drive and the compander, and whether that is still a
/// sound of its own is a measurement rather than an opinion:
/// `every_medium_measures_apart_from_the_others_without_a_line` is it.
#[derive(Enum, Debug, PartialEq, Eq, Clone, Copy)]
pub enum Medium {
    #[name = "Clean"]
    Clean,
    #[name = "BBD"]
    Bbd,
    #[name = "Dig"]
    Dig,
    #[name = "Tape"]
    Tape,
    #[name = "Tube"]
    Tube,
    #[name = "Solid"]
    Solid,
}

impl Medium {
    /// The core flavour this stands for, and `None` for the one that stands for nothing.
    pub fn to_core(self) -> Option<Flavour> {
        match self {
            Medium::Clean => None,
            Medium::Bbd => Some(Flavour::Analog),
            Medium::Dig => Some(Flavour::Digital),
            Medium::Tape => Some(Flavour::Tape),
            Medium::Tube => Some(Flavour::Tube),
            Medium::Solid => Some(Flavour::SolidState),
        }
    }

    /// The character this medium asks of the core, with Clean reaching a clean path
    /// through an amount of zero rather than through a sixth set of blocks.
    pub fn spine(self, amount: f32) -> CharacterSpine {
        match self.to_core() {
            Some(core) => CharacterSpine::new(core, amount),
            None => CharacterSpine::new(Flavour::Digital, 0.0),
        }
    }
}

#[derive(Params)]
pub struct TremoloParams {
    pub editor_state: Arc<EguiEditorState>,

    /// The cycle itself, nested without a prefix so every id is the one it shipped with.
    #[nested]
    pub tremolo: TremoloGroup,

    #[id = "medium"]
    pub medium: EnumParam<Medium>,
    #[id = "charact"]
    pub character: FloatParam,

    #[id = "mix"]
    pub mix: FloatParam,
    #[id = "outgain"]
    pub output_gain: FloatParam,

    /// What the audio thread is seeing, for the bars on the panel. Not a parameter:
    /// `crate::meters` says why a reading does not travel as one.
    pub meters: Arc<Meters>,

    /// The last tempo the host reported, for the panel to draw a synced cycle with.
    #[persist = "tempo"]
    pub tempo: Arc<AtomicU32>,
}

impl Default for TremoloParams {
    fn default() -> Self {
        Self {
            editor_state: default_state(),

            tremolo: TremoloGroup::default(),

            medium: EnumParam::new("Trem Medium", Medium::Clean),

            character: FloatParam::new(
                "Trem Character",
                0.0,
                FloatRange::Linear { min: 0.0, max: 1.0 },
            )
            .with_unit(" %")
            .with_value_to_string(formatters::v2s_f32_percentage(0))
            .with_string_to_value(formatters::s2v_f32_percentage()),

            mix: FloatParam::new("Trem Mix", 1.0, FloatRange::Linear { min: 0.0, max: 1.0 })
                .with_smoother(SmoothingStyle::Linear(MIX_SMOOTH_MS))
                .with_unit(" %")
                .with_value_to_string(formatters::v2s_f32_percentage(0))
                .with_string_to_value(formatters::s2v_f32_percentage()),

            tempo: Arc::new(AtomicU32::new(DEFAULT_TEMPO.to_bits())),

            output_gain: output_gain_param("Out Gain"),
            meters: Arc::new(Meters::new()),
        }
    }
}
