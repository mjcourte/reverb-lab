//! The controls, and the medium they pick.
//!
//! [`TremoloParams`] is every control the panel and the host see; the resolve is
//! [`cycle_setting`](super::cycle::cycle_setting), beside the trace it draws. [`Medium`] is
//! this panel's own choice of character device. `README.md`.

use super::panel::default_state;
use crate::meters::Meters;
use crate::params::output_gain_param;
use crate::units::{TempoDivision, DEFAULT_TEMPO, HALF_TURN_DEGREES};
use dsp_core::controls::character::{CharacterSpine, Flavour};
use dsp_core::effects::tremolo::{DEFAULT_CROSSOVER_HZ, MAX_RATE_HZ};
use dsp_core::LfoShape;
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

    #[id = "rate"]
    pub rate: FloatParam,
    #[id = "trsync"]
    pub sync: BoolParam,
    #[id = "trdiv"]
    pub rate_div: EnumParam<TempoDivision>,
    #[id = "depth"]
    pub depth: FloatParam,
    #[id = "phase"]
    pub stereo_phase: FloatParam,
    #[id = "bands"]
    pub band_phase: FloatParam,
    #[id = "xover"]
    pub crossover: FloatParam,

    #[id = "shapeax"]
    pub shape: FloatParam,
    #[id = "skew"]
    pub skew: FloatParam,
    #[id = "bias"]
    pub bias: FloatParam,
    #[id = "jitter"]
    pub jitter: FloatParam,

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

            // Skewed, because the musically useful half of a tremolo's range is the slow
            // half and a linear control spends most of its travel above it.
            rate: FloatParam::new(
                "Trem Rate",
                4.0,
                FloatRange::Skewed {
                    min: 0.05,
                    max: MAX_RATE_HZ,
                    factor: FloatRange::skew_factor(-1.5),
                },
            )
            .with_unit(" Hz")
            .with_value_to_string(formatters::v2s_f32_rounded(2)),

            sync: BoolParam::new("Trem Sync", false),
            rate_div: EnumParam::new("Trem Div", TempoDivision::Quarter),

            depth: FloatParam::new("Trem Depth", 0.5, FloatRange::Linear { min: 0.0, max: 1.0 })
                .with_unit(" %")
                .with_value_to_string(formatters::v2s_f32_percentage(0))
                .with_string_to_value(formatters::s2v_f32_percentage()),

            // Half a turn is the two channels in opposition, which is an auto-pan rather
            // than a tremolo: the same control reaching a different effect, so the range
            // goes all the way there deliberately.
            stereo_phase: FloatParam::new(
                "Trem Stereo",
                0.0,
                FloatRange::Linear {
                    min: 0.0,
                    max: HALF_TURN_DEGREES,
                },
            )
            .with_unit(" \u{b0}")
            .with_value_to_string(formatters::v2s_f32_rounded(0)),

            // The other offset, and the one that reaches a different effect rather than a
            // different placement of this one. Half a turn is the two bands in
            // opposition, which is a harmonic tremolo: the balance between them swings
            // while the level barely moves. Degrees, as Stereo is, because the two are
            // the same quantity about different things.
            band_phase: FloatParam::new(
                "Trem Bands",
                0.0,
                FloatRange::Linear {
                    min: 0.0,
                    max: HALF_TURN_DEGREES,
                },
            )
            .with_unit(" \u{b0}")
            .with_value_to_string(formatters::v2s_f32_rounded(0)),

            // Skewed, because where a crossover is heard is a ratio and not a distance:
            // the step from 200 to 400 Hz moves the sound far more than 2 to 2.2 kHz.
            crossover: FloatParam::new(
                "Trem Split",
                DEFAULT_CROSSOVER_HZ,
                FloatRange::Skewed {
                    min: 100.0,
                    max: 3_000.0,
                    factor: FloatRange::skew_factor(-1.0),
                },
            )
            .with_unit(" Hz")
            .with_value_to_string(formatters::v2s_f32_rounded(0)),

            // The axis, with the three named shapes as places to stand on it: -1
            // triangle, 0 sine, +1 square. A knob and not a menu, because the places
            // between them are the point. The readout names a landmark when it is
            // standing on one, so the panel can still say "Sine".
            shape: FloatParam::new(
                "Trem Shape",
                0.0,
                FloatRange::Linear {
                    min: -1.0,
                    max: 1.0,
                },
            )
            .with_value_to_string(Arc::new(|v| {
                let name = LfoShape::nearest(v);
                if (v - name.position()).abs() < 1e-3 {
                    format!("{name:?}")
                } else {
                    format!("{v:+.2}")
                }
            })),

            // On a delay this decides which way a sweep leans. On a gain it is the
            // difference between a shape that opens quickly and shuts slowly and one that
            // does the reverse, which is most of what separates one tremolo circuit from
            // another: an optical cell dies faster than it recovers, and a bias-wobble
            // stage does neither.
            skew: FloatParam::new(
                "Trem Skew",
                0.0,
                FloatRange::Linear {
                    min: -1.0,
                    max: 1.0,
                },
            )
            .with_value_to_string(formatters::v2s_f32_rounded(2)),

            // Which end of the cycle the gain loiters at. Positive is mostly open and
            // dips; negative is mostly shut and pulses. It does not widen the excursion,
            // and what that costs is in `Tremolo::set_bias`.
            bias: FloatParam::new(
                "Trem Bias",
                0.0,
                FloatRange::Linear {
                    min: -1.0,
                    max: 1.0,
                },
            )
            .with_value_to_string(formatters::v2s_f32_rounded(2)),

            // A blend into the cycle and not an addition to it: at one there is no
            // oscillator left and the gain wanders on its own.
            jitter: FloatParam::new(
                "Trem Jitter",
                0.0,
                FloatRange::Linear { min: 0.0, max: 1.0 },
            )
            .with_unit(" %")
            .with_value_to_string(formatters::v2s_f32_percentage(0))
            .with_string_to_value(formatters::s2v_f32_percentage()),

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
