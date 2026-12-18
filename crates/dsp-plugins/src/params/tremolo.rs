//! A tremolo's cycle, as a parameter group any front end can nest.
//!
//! The Tremolo nests it without an id prefix, so every control keeps the id it shipped
//! with. Its medium, mix and output gain stay on that plugin, being what a standalone
//! tremolo needs around the cycle rather than the cycle itself.
//! `../front/tremolo/README.md` is what the controls are and why they are these.

use crate::units::{parse_shape, swept_rate_hz, TempoDivision, HALF_TURN_DEGREES};
use dsp_core::effects::tremolo::{DEFAULT_CROSSOVER_HZ, MAX_RATE_HZ};
use dsp_core::{LfoShape, TremoloSetting};
use nice_plug::prelude::*;
use std::sync::Arc;

/// The rate, the depth, the two offsets and the four controls that shape the cycle.
#[derive(Params)]
pub struct TremoloGroup {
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
}

impl Default for TremoloGroup {
    fn default() -> Self {
        Self {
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
            }))
            .with_string_to_value(Arc::new(parse_shape)),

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
        }
    }
}

/// What a group adds up to at `bpm`, in the core's own terms.
///
/// The one place a control's units become the component's: a synced rate becomes a
/// frequency here, and the two offsets, which read in degrees, become turns. Every
/// front end that nests the group resolves it through this.
pub(crate) fn tremolo_setting(g: &TremoloGroup, bpm: f32) -> TremoloSetting {
    TremoloSetting {
        rate_hz: swept_rate_hz(
            g.rate.value(),
            g.rate_div.value(),
            g.sync.value(),
            bpm,
            (g.rate.preview_plain(0.0), g.rate.preview_plain(1.0)),
        ),
        depth: g.depth.value(),
        shape: g.shape.value(),
        skew: g.skew.value(),
        bias: g.bias.value(),
        jitter: g.jitter.value(),
        // Half a turn is the whole of each control's travel, so the divisor is a half
        // turn in degrees and not a whole one.
        stereo_turns: g.stereo_phase.value() / (2.0 * HALF_TURN_DEGREES),
        band_turns: g.band_phase.value() / (2.0 * HALF_TURN_DEGREES),
        crossover_hz: g.crossover.value(),
    }
}
