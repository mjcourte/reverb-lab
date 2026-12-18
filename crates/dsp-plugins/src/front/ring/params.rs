//! The controls, and what they resolve to.
//!
//! [`RingParams`] is every control the panel and the host see. [`configure`] applies them to
//! a [`RingMod`], [`carrier_hz`] is where the carrier actually sits once Sync has had its
//! say, and [`region`] names which of the three effects that setting has earned.
//! `README.md`.

use super::panel::default_state;
use crate::meters::Meters;
use crate::params::output_gain_param;
use crate::units::{
    host_tempo, parse_shape, swept_rate_hz, TempoDivision, DEFAULT_TEMPO, HALF_TURN_DEGREES,
};
use dsp_core::{ring_region, LfoShape, RingMod, RingRegion, MAX_CARRIER_HZ};
use nice_plug::prelude::*;
use nice_plug_egui::EguiEditorState;
use std::sync::atomic::AtomicU32;
use std::sync::Arc;

/// The slowest carrier the knob reaches, in hertz.
///
/// Twenty seconds a cycle, which is the far end of the tremolo region rather than a rate
/// anybody plays. The knob has to reach it because the axis is continuous and the bottom of
/// it is where one of the three names lives.
pub(super) const MIN_CARRIER_HZ: f32 = 0.05;

#[derive(Params)]
pub struct RingParams {
    pub editor_state: Arc<EguiEditorState>,

    #[id = "rmcar"]
    pub carrier: FloatParam,
    #[id = "rmsync"]
    pub sync: BoolParam,
    #[id = "rmdiv"]
    pub carrier_div: EnumParam<TempoDivision>,
    #[id = "rmdepth"]
    pub depth: FloatParam,
    #[id = "rmphase"]
    pub stereo_phase: FloatParam,

    #[id = "rmshape"]
    pub shape: FloatParam,
    #[id = "rmskew"]
    pub skew: FloatParam,
    #[id = "rmbias"]
    pub bias: FloatParam,
    #[id = "rmjit"]
    pub jitter: FloatParam,

    #[id = "outgain"]
    pub output_gain: FloatParam,

    /// What the audio thread is seeing, for the bars on the panel. Not a parameter:
    /// `crate::meters` says why a reading does not travel as one.
    pub meters: Arc<Meters>,

    /// The last tempo the host reported, for the panel to name the region a synced carrier
    /// stands in.
    #[persist = "tempo"]
    pub tempo: Arc<AtomicU32>,
}

impl Default for RingParams {
    fn default() -> Self {
        Self {
            editor_state: default_state(),

            // Skewed hard, because this knob spans four and a half decades and the three
            // regions are not the same size on a linear scale: a linear control would
            // spend its first hundredth of travel on the whole tremolo region and the
            // rest above it.
            carrier: FloatParam::new(
                "Ring Carrier",
                220.0,
                FloatRange::Skewed {
                    min: MIN_CARRIER_HZ,
                    max: MAX_CARRIER_HZ,
                    factor: FloatRange::skew_factor(-2.5),
                },
            )
            .with_unit(" Hz")
            .with_value_to_string(formatters::v2s_f32_rounded(2)),

            sync: BoolParam::new("Ring Sync", false),
            carrier_div: EnumParam::new("Ring Div", TempoDivision::Eighth),

            // Full, because the plugin is called Ring and that is the setting the name
            // describes: the carrier swinging the whole way through zero with none of the
            // input tone left. Everything milder is down the same knob.
            depth: FloatParam::new("Ring Depth", 1.0, FloatRange::Linear { min: 0.0, max: 1.0 })
                .with_unit(" %")
                .with_value_to_string(formatters::v2s_f32_percentage(0))
                .with_string_to_value(formatters::s2v_f32_percentage()),

            // Half a turn is the two carriers in opposition, which cancels on a mono sum.
            // The range goes all the way there because it is a real setting with a real
            // cost rather than a mistake to be fenced off, and the component's
            // `half_a_turn_of_carrier_phase_cancels_in_mono` is where the cost is written.
            stereo_phase: FloatParam::new(
                "Ring Stereo",
                0.0,
                FloatRange::Linear {
                    min: 0.0,
                    max: HALF_TURN_DEGREES,
                },
            )
            .with_unit(" \u{b0}")
            .with_value_to_string(formatters::v2s_f32_rounded(0)),

            // The axis, with the three named shapes as places to stand on it, exactly as
            // the Tremolo's is. What it means here is different: at audio rate the
            // carrier's harmonics each bring a sideband pair, so this is the difference
            // between two partials and a cluster of them.
            shape: FloatParam::new(
                "Ring Shape",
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

            skew: FloatParam::new(
                "Ring Skew",
                0.0,
                FloatRange::Linear {
                    min: -1.0,
                    max: 1.0,
                },
            )
            .with_value_to_string(formatters::v2s_f32_rounded(2)),

            bias: FloatParam::new(
                "Ring Bias",
                0.0,
                FloatRange::Linear {
                    min: -1.0,
                    max: 1.0,
                },
            )
            .with_value_to_string(formatters::v2s_f32_rounded(2)),

            jitter: FloatParam::new(
                "Ring Jitter",
                0.0,
                FloatRange::Linear { min: 0.0, max: 1.0 },
            )
            .with_unit(" %")
            .with_value_to_string(formatters::v2s_f32_percentage(0))
            .with_string_to_value(formatters::s2v_f32_percentage()),

            output_gain: output_gain_param("Out Gain"),
            meters: Arc::new(Meters::new()),

            tempo: Arc::new(AtomicU32::new(DEFAULT_TEMPO.to_bits())),
        }
    }
}

/// What the carrier is set to, derived once and read by both `process` and the panel.
///
/// One derivation, so the region the readout names is the region being played. Two would be
/// two chances to decide what Sync means, and the label would then describe a plugin that
/// does not exist; `tremolo::cycle` is the same argument on the gain side.
pub fn carrier_hz(p: &RingParams) -> f32 {
    swept_rate_hz(
        p.carrier.value(),
        p.carrier_div.value(),
        p.sync.value(),
        host_tempo(&p.tempo),
        (MIN_CARRIER_HZ, MAX_CARRIER_HZ),
    )
}

/// Which of the three names the panel's settings have earned.
pub fn region(p: &RingParams) -> RingRegion {
    ring_region(carrier_hz(p), p.depth.value())
}

/// Hand the panel's settings to the carrier.
///
/// Split out of `process` because `process` needs a host's `ProcessContext` and so cannot
/// be run from a test, which would leave the one place that converts degrees to turns and
/// the one place that decides what Sync means unreachable by anything but a DAW.
/// `tremolo::cycle::configure` is the same split for the same reason.
pub fn configure(ring: &mut RingMod, p: &RingParams) {
    ring.set_carrier_hz(carrier_hz(p));
    ring.set_depth(p.depth.value());
    ring.set_shape_axis(p.shape.value());
    ring.set_skew(p.skew.value());
    ring.set_bias(p.bias.value());
    ring.set_jitter(p.jitter.value());
    ring.set_stereo_phase(p.stereo_phase.value() / (2.0 * HALF_TURN_DEGREES));
}
