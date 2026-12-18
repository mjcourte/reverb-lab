//! The gate, the expander and the limiter.

use nice_plug::prelude::*;
use std::sync::Arc;

use crate::units::{format_ms, parse_leading_f32};

/// The output limiter's ceiling, alone, so a front end can leave the limiter out.
///
/// Split from [`OutputGroup`](super::OutputGroup) for the Reverb, which has no limiter on its panel: a
/// parameter a panel does not draw is one the host can still automate and the player cannot
/// see, which is the failure the group split exists to avoid. The id is unchanged, so a
/// saved patch still loads.
#[derive(Params)]
pub struct LimiterGroup {
    #[id = "outceil"]
    pub output_ceiling: FloatParam,
}

impl Default for LimiterGroup {
    fn default() -> Self {
        Self {
            // Not smoothed: it is a threshold rather than a gain, and the limiter's own
            // release is what stops a change in it being heard as a step.
            output_ceiling: FloatParam::new(
                "Ceiling",
                -0.3,
                FloatRange::Linear {
                    min: -24.0,
                    max: dsp_core::dynamics::limiter::MAX_CEILING_DB,
                },
            )
            .with_unit(" dB")
            .with_value_to_string(Arc::new(|db| format!("{db:.1}")))
            .with_string_to_value(Arc::new(parse_leading_f32)),
        }
    }
}

/// The gate and expander, across the wet output, which the Lab and the Reverb both draw.
///
/// One knob covers both, and is also the switch: 1:1 is the bypass and 20:1 is
/// indistinguishable from a hard gate, so neither the hardware's mode switch nor a
/// separate bypass is reproduced here (ADR-0029).
#[derive(Params)]
pub struct GateGroup {
    #[id = "gatethr"]
    pub gate_threshold: FloatParam,
    #[id = "gaterng"]
    pub gate_range: FloatParam,
    #[id = "gaterat"]
    pub gate_ratio: FloatParam,
    #[id = "gateatk"]
    pub gate_attack: FloatParam,
    #[id = "gatehld"]
    pub gate_hold: FloatParam,
    #[id = "gaterel"]
    pub gate_release: FloatParam,
}

impl Default for GateGroup {
    fn default() -> Self {
        Self {
            gate_threshold: FloatParam::new(
                "Gate Threshold",
                -40.0,
                FloatRange::Linear {
                    min: -80.0,
                    max: 0.0,
                },
            )
            .with_unit(" dB")
            .with_step_size(0.1),

            // A floor rather than a target: 40 dB down already reads as a gate, and
            // cutting all the way to silence reads as a fault instead.
            gate_range: FloatParam::new(
                "Gate Range",
                40.0,
                FloatRange::Linear {
                    min: 0.0,
                    max: 80.0,
                },
            )
            .with_unit(" dB")
            .with_step_size(0.1),

            // At the bypass, because the gate has no other switch: a default anywhere
            // else is a hard gate across the wet output of a plugin nobody has set up yet.
            gate_ratio: FloatParam::new(
                "Gate Ratio",
                1.0,
                FloatRange::Linear {
                    min: 1.0,
                    max: 20.0,
                },
            )
            .with_step_size(0.1),

            gate_attack: FloatParam::new(
                "Gate Attack",
                1.0,
                FloatRange::Skewed {
                    min: 0.05,
                    max: 100.0,
                    factor: FloatRange::skew_factor(-1.0),
                },
            )
            .with_value_to_string(Arc::new(format_ms))
            .with_string_to_value(Arc::new(parse_leading_f32)),

            gate_hold: FloatParam::new(
                "Gate Hold",
                10.0,
                FloatRange::Skewed {
                    min: 0.0,
                    max: 500.0,
                    factor: FloatRange::skew_factor(-1.0),
                },
            )
            .with_value_to_string(Arc::new(format_ms))
            .with_string_to_value(Arc::new(parse_leading_f32)),

            gate_release: FloatParam::new(
                "Gate Release",
                100.0,
                FloatRange::Skewed {
                    min: 1.0,
                    max: 2_000.0,
                    factor: FloatRange::skew_factor(-1.0),
                },
            )
            .with_value_to_string(Arc::new(format_ms))
            .with_string_to_value(Arc::new(parse_leading_f32)),
        }
    }
}

/// Ducking and swell, which key on the input and act on the whole wet.
///
/// ADR-0053 gives this group to both the Delay and the Reverb front ends: it has no
/// position in the chain to argue about, being keyed on what comes in and applied to what
/// goes out.
#[derive(Params)]
pub struct DynamicsGroup {
    #[id = "duckamt"]
    pub duck_amount: FloatParam,
    #[id = "duckthr"]
    pub duck_threshold: FloatParam,
    #[id = "duckrel"]
    pub duck_release: FloatParam,
    #[id = "swell"]
    pub swell: FloatParam,
}

impl Default for DynamicsGroup {
    fn default() -> Self {
        Self {
            duck_amount: FloatParam::new(
                "Duck",
                dsp_core::dynamics::follower::BYPASS_AMOUNT_DB,
                FloatRange::Linear {
                    min: dsp_core::dynamics::follower::BYPASS_AMOUNT_DB,
                    max: 24.0,
                },
            )
            .with_unit(" dB")
            .with_value_to_string(Arc::new(|db| format!("{db:.1}")))
            .with_string_to_value(Arc::new(parse_leading_f32)),

            duck_threshold: FloatParam::new(
                "Duck Thresh",
                -30.0,
                FloatRange::Linear {
                    min: -60.0,
                    max: 0.0,
                },
            )
            .with_unit(" dB")
            .with_value_to_string(Arc::new(|db| format!("{db:.1}")))
            .with_string_to_value(Arc::new(parse_leading_f32)),

            swell: FloatParam::new("Swell", 0.0, FloatRange::Linear { min: 0.0, max: 1.0 })
                .with_unit(" %")
                .with_value_to_string(formatters::v2s_f32_percentage(1))
                .with_string_to_value(formatters::s2v_f32_percentage()),

            duck_release: FloatParam::new(
                "Duck Release",
                200.0,
                FloatRange::Skewed {
                    min: dsp_core::dynamics::follower::MIN_RELEASE_MS,
                    max: 2_000.0,
                    factor: FloatRange::skew_factor(-1.0),
                },
            )
            .with_value_to_string(Arc::new(format_ms))
            .with_string_to_value(Arc::new(parse_leading_f32)),
        }
    }
}
