//! The controls, and what they set on the detector and the suppressor.
//!
//! Four, which is the whole point of the plugin: two bounds, a macro and a trim, and a
//! switch that changes what is heard rather than what is done. There is no resolve struct, because a chain over components sets its parts directly, and no
//! threshold or persistence control, because `README.md` says why those stay inside.

use super::panel::default_state;
use crate::meters::Meters;
use crate::params::output_gain_param;
use dsp_core::{Analysis, SPEED_RANGE};
use nice_plug::prelude::*;
use nice_plug_egui::EguiEditorState;
use std::sync::Arc;

/// Where Amount rests on a freshly inserted instance.
///
/// Not zero, which is a true bypass and is what the bottom of the dial is for. Nobody
/// reaches for a suppressor in order not to suppress, and the measurements in
/// `dsp-core/src/dynamics/resonance/README.md` put the useful part of the dial in its
/// lower half, so this is inside that and well short of the unnatural end.
const DEFAULT_AMOUNT: f32 = 0.35;

#[derive(Params)]
pub struct SettleParams {
    pub editor_state: Arc<EguiEditorState>,

    #[id = "reslow"]
    pub low: FloatParam,
    #[id = "reshigh"]
    pub high: FloatParam,
    #[id = "resamt"]
    pub amount: FloatParam,
    #[id = "resspd"]
    pub speed: FloatParam,
    /// Play what the cut takes away instead of what it leaves. A way of listening and not
    /// a setting, so no preset writes it: a preset that played only the residue would
    /// sound broken.
    #[id = "resdelta"]
    pub delta: BoolParam,
    #[id = "outgain"]
    pub output_gain: FloatParam,

    /// What the audio thread is seeing, for the bars on the panel. Not a parameter:
    /// `crate::meters` says why a reading does not travel as one.
    pub meters: Arc<Meters>,
}

impl Default for SettleParams {
    fn default() -> Self {
        let span = Analysis::default().span_hz;
        // Both bounds over the whole analysed span, because a bell outside it does not
        // exist and a dial that could be set where nothing happens is a dial that lies.
        let bound = |name: &str, at: f32| {
            FloatParam::new(
                name,
                at,
                FloatRange::Skewed {
                    min: span.0,
                    max: span.1,
                    factor: FloatRange::skew_factor(-2.0),
                },
            )
            .with_unit(" Hz")
            .with_value_to_string(formatters::v2s_f32_rounded(0))
        };

        Self {
            editor_state: default_state(),

            // Broadband at rest. A player who wants only the low mud narrows it; a player
            // who does not should not have to widen it first.
            low: bound("Low", span.0),
            high: bound("High", span.1),

            // The macro. It opens the depth and shortens both time constants together,
            // which is what makes one dial run from doing nothing to doing too much.
            amount: FloatParam::new(
                "Amount",
                DEFAULT_AMOUNT,
                FloatRange::Linear { min: 0.0, max: 1.0 },
            )
            .with_unit(" %")
            .with_value_to_string(formatters::v2s_f32_percentage(0))
            .with_string_to_value(formatters::s2v_f32_percentage()),

            // The trim over the macro's times. Centred, and reading as a factor rather
            // than a percentage, because what it does is multiply.
            speed: FloatParam::new(
                "Speed",
                0.0,
                FloatRange::Linear {
                    min: -1.0,
                    max: 1.0,
                },
            )
            .with_value_to_string(Arc::new(|v| format!("{:.2}x", SPEED_RANGE.powf(-v))))
            // The inverse, so the number a host shows can be typed back in.
            // `every_control_reads_back_its_own_text` is why every formatter here needs
            // one: a control that prints what it cannot parse is a control a host cannot
            // automate by text.
            .with_string_to_value(Arc::new(|text| {
                let factor: f32 = text
                    .trim()
                    .trim_end_matches(['x', 'X'])
                    .trim()
                    .parse()
                    .ok()?;
                (factor > 0.0).then(|| -factor.ln() / SPEED_RANGE.ln())
            })),

            delta: BoolParam::new("Delta", false),

            meters: Arc::new(Meters::new()),
            output_gain: output_gain_param("Out Gain"),
        }
    }
}
