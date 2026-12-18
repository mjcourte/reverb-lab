//! The controls, and what they set on the swept delay.
//!
//! [`ModulationParams`] is every control the panel and the host see; the resolve is
//! [`sweep_setting`](super::sweep::sweep_setting), beside the trace it draws, and
//! [`configure`] is what applies it. `README.md`.

use super::panel::default_state;
use super::sweep::SweepSetting;
use crate::meters::Meters;
use crate::params::output_gain_param;
use crate::params::OutputMode;
use crate::units::{parse_shape, Medium, TempoDivision, DEFAULT_TEMPO};
use dsp_core::effects::stereo_delay::Placement;
use dsp_core::instrument::engine::{POST_HP_MIN_HZ, POST_LP_MAX_HZ};
use dsp_core::primitives::multitap::MAX_TAPS;
use dsp_core::{LfoShape, StereoDelay};
use nice_plug::prelude::*;
use nice_plug_egui::EguiEditorState;
use std::sync::atomic::AtomicU32;
use std::sync::Arc;

/// Longest the sweep's delay line has to be, in seconds.
///
/// The time reaches 50 ms and the deepest sweep in clock space reaches a multiple of it,
/// so the line is sized for the pair rather than for the time alone.
pub(super) const MAX_SWEEP_SECS: f32 = 0.4;

/// How long a level takes to follow its control, in milliseconds.
const LEVEL_SMOOTH_MS: f32 = 20.0;

/// The deepest a voice may sweep, as a share of Delay Time.
///
/// Short of one, and the reason is arithmetic rather than taste: in clock space a swing of
/// the whole clock is a pole, and in delay space a sweep as deep as the time it is centred
/// on reaches zero. `CLOCK_SWING_CEILING` is the same bound seen from the component's side.
/// One whole cycle, in the units the Phase controls are written in.
///
/// The controls read in degrees and `Tap::phase_turns` is in turns; this is the only
/// place the two meet.
pub(super) const FULL_TURN_DEGREES: f32 = 360.0;

pub(super) const MAX_DEPTH_SHARE: f32 = 0.95;

/// The wet filters' own bounds, borrowed from the Lab's post pair so there is one answer
/// in the suite to "how low does a low cut go". Each reaches a value at which it is off,
/// which is why neither needs a switch beside it.
const HP_MAX_HZ: f32 = 1_000.0;

const LP_MIN_HZ: f32 = 1_000.0;

/// The damping the sweep runs at before a flavour darkens it.
///
/// Open, because the wet pair is the tone control here and the flavour is the colour. A
/// figure under Nyquist with neither chosen would be a third one nobody asked for.
pub(super) const BASE_DAMPING_HZ: f32 = 20_000.0;

#[derive(Params)]
pub struct ModulationParams {
    pub editor_state: Arc<EguiEditorState>,

    #[id = "swtime"]
    pub sweep_time: FloatParam,
    #[id = "swrate"]
    pub sweep_rate: FloatParam,
    #[id = "swsync"]
    pub sync: BoolParam,
    #[id = "swdiv"]
    pub rate_div: EnumParam<TempoDivision>,
    #[id = "swfb"]
    pub sweep_feedback: FloatParam,

    #[id = "swflav"]
    pub flavour: EnumParam<Medium>,
    #[id = "swchar"]
    pub character: FloatParam,

    #[id = "swmorph"]
    pub sweep_shape: FloatParam,
    #[id = "swskew"]
    pub sweep_skew: FloatParam,
    #[id = "swbias"]
    pub sweep_bias: FloatParam,
    #[id = "swjit"]
    pub sweep_jitter: FloatParam,

    #[id = "swhp"]
    pub wet_hp: FloatParam,
    #[id = "swlp"]
    pub wet_lp: FloatParam,

    #[id = "drylvl"]
    pub dry_level: FloatParam,
    #[id = "drypan"]
    pub dry_pan: FloatParam,

    #[id = "v1lvl"]
    pub v1_level: FloatParam,
    #[id = "v1pan"]
    pub v1_pan: FloatParam,
    #[id = "v1dep"]
    pub v1_depth: FloatParam,
    #[id = "v1pha"]
    pub v1_phase: FloatParam,

    #[id = "v2lvl"]
    pub v2_level: FloatParam,
    #[id = "v2pan"]
    pub v2_pan: FloatParam,
    #[id = "v2dep"]
    pub v2_depth: FloatParam,
    #[id = "v2pha"]
    pub v2_phase: FloatParam,

    #[id = "v3lvl"]
    pub v3_level: FloatParam,
    #[id = "v3pan"]
    pub v3_pan: FloatParam,
    #[id = "v3dep"]
    pub v3_depth: FloatParam,
    #[id = "v3pha"]
    pub v3_phase: FloatParam,

    #[id = "v4lvl"]
    pub v4_level: FloatParam,
    #[id = "v4pan"]
    pub v4_pan: FloatParam,
    #[id = "v4dep"]
    pub v4_depth: FloatParam,
    #[id = "v4pha"]
    pub v4_phase: FloatParam,

    #[id = "outgain"]
    pub output_gain: FloatParam,

    /// What the audio thread is seeing, for the bars on the panel. Not a parameter:
    /// `crate::meters` says why a reading does not travel as one.
    pub meters: Arc<Meters>,

    /// Insert or Send: `crate::params::OutputMode`.
    #[nested]
    pub output_mode: OutputMode,

    /// The last tempo the host reported, for the panel to draw a synced sweep with.
    #[persist = "tempo"]
    pub tempo: Arc<AtomicU32>,
}

/// One voice's four controls, built from the figures a default or a preset gives.
///
/// Returned as a tuple rather than a struct because its only job is to be unpacked into
/// the four fields above; a name for it would be a name for the act of construction.
fn voice_params(
    n: usize,
    level: f32,
    pan: f32,
    depth: f32,
    phase: f32,
) -> (FloatParam, FloatParam, FloatParam, FloatParam) {
    (
        FloatParam::new(
            format!("Voice {n} Level"),
            level,
            FloatRange::Linear { min: 0.0, max: 1.0 },
        )
        .with_smoother(SmoothingStyle::Linear(LEVEL_SMOOTH_MS))
        .with_unit(" %")
        .with_value_to_string(formatters::v2s_f32_percentage(0))
        .with_string_to_value(formatters::s2v_f32_percentage()),
        FloatParam::new(
            format!("Voice {n} Pan"),
            pan,
            FloatRange::Linear {
                min: -1.0,
                max: 1.0,
            },
        )
        .with_value_to_string(formatters::v2s_f32_rounded(2)),
        // Skewed the way Delay Time is, and for the same reason: a chorus lives in the
        // bottom tenth of this range and a flanger in the top half, so a linear taper
        // would spend most of the travel between two sounds nobody is reaching for.
        FloatParam::new(
            format!("Voice {n} Depth"),
            depth,
            FloatRange::Skewed {
                min: 0.0,
                max: MAX_DEPTH_SHARE,
                factor: FloatRange::skew_factor(-1.0),
            },
        )
        .with_unit(" %")
        .with_value_to_string(formatters::v2s_f32_percentage(1))
        .with_string_to_value(formatters::s2v_f32_percentage()),
        // Degrees, because that is what every other unit with this control prints and
        // what a player means by "a quarter of the way round". Turns are the internal
        // unit, `Tap::phase_turns`, and the conversion happens once, where the taps are
        // built.
        FloatParam::new(
            format!("Voice {n} Phase"),
            phase,
            FloatRange::Linear {
                min: 0.0,
                max: FULL_TURN_DEGREES,
            },
        )
        .with_unit(" °")
        .with_value_to_string(formatters::v2s_f32_rounded(0)),
    )
}

impl Default for ModulationParams {
    fn default() -> Self {
        // A two-voice chorus in opposition, at about equal energy against the dry: the
        // first preset, so the plugin opens sounding like the thing it is named after.
        // The two that are off still carry a depth and a phase, so turning one up gives a
        // third voice rather than a silent one at zero depth.
        let v1 = voice_params(1, 0.7, -1.0, 0.11, 0.0);
        let v2 = voice_params(2, 0.7, 1.0, 0.11, 180.0);
        let v3 = voice_params(3, 0.0, -0.4, 0.08, 90.0);
        let v4 = voice_params(4, 0.0, 0.4, 0.06, 270.0);

        Self {
            editor_state: default_state(),

            // Skewed, because the three effects this reaches are crowded into the bottom
            // of the range: a flange is a millisecond or two, a chorus is ten to
            // twenty-five, and everything above that is a doubler.
            sweep_time: FloatParam::new(
                "Delay Time",
                14.0,
                FloatRange::Skewed {
                    min: 0.5,
                    max: 50.0,
                    factor: FloatRange::skew_factor(-1.5),
                },
            )
            .with_unit(" ms")
            .with_value_to_string(formatters::v2s_f32_rounded(2)),

            sweep_rate: FloatParam::new(
                "Sweep Rate",
                0.8,
                FloatRange::Skewed {
                    min: 0.02,
                    max: 20.0,
                    factor: FloatRange::skew_factor(-1.5),
                },
            )
            .with_unit(" Hz")
            .with_value_to_string(formatters::v2s_f32_rounded(2)),

            sync: BoolParam::new("Sweep Sync", false),
            rate_div: EnumParam::new("Sweep Div", TempoDivision::Whole),

            // The control that turns a chorus into a flanger, and the reason it stops
            // short of unity is `StereoDelay`'s own stability bound.
            sweep_feedback: FloatParam::new(
                "Sweep Feedback",
                0.0,
                FloatRange::Linear {
                    min: 0.0,
                    max: 0.95,
                },
            )
            .with_unit(" %")
            .with_value_to_string(formatters::v2s_f32_percentage(0))
            .with_string_to_value(formatters::s2v_f32_percentage()),

            flavour: EnumParam::new("Sweep Flavour", Medium::Clean),

            character: FloatParam::new(
                "Sweep Character",
                0.0,
                FloatRange::Linear { min: 0.0, max: 1.0 },
            )
            .with_unit(" %")
            .with_value_to_string(formatters::v2s_f32_percentage(0))
            .with_string_to_value(formatters::s2v_f32_percentage()),

            // The axis, with the three named shapes as places to stand on it: -1
            // triangle, 0 sine, +1 square. A knob and not a menu, because the places
            // between them are the point. The readout names a landmark when it is
            // standing on one, so the panel can still say "Sine".
            sweep_shape: FloatParam::new(
                "Sweep Shape",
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

            sweep_skew: FloatParam::new(
                "Sweep Skew",
                0.0,
                FloatRange::Linear {
                    min: -1.0,
                    max: 1.0,
                },
            )
            .with_value_to_string(formatters::v2s_f32_rounded(2)),

            // Shifts where the sweep sits without widening how far it reaches, which is
            // why a depth chosen to clear the floor still clears it at any bias.
            sweep_bias: FloatParam::new(
                "Sweep Bias",
                0.0,
                FloatRange::Linear {
                    min: -1.0,
                    max: 1.0,
                },
            )
            .with_value_to_string(formatters::v2s_f32_rounded(2)),

            // A blend into the sweep and not an addition to it: at one there is no
            // oscillator left and the delay wanders on its own.
            sweep_jitter: FloatParam::new(
                "Sweep Jitter",
                0.0,
                FloatRange::Linear { min: 0.0, max: 1.0 },
            )
            .with_unit(" %")
            .with_value_to_string(formatters::v2s_f32_percentage(0))
            .with_string_to_value(formatters::s2v_f32_percentage()),

            wet_hp: FloatParam::new(
                "Wet High-pass",
                POST_HP_MIN_HZ,
                FloatRange::Skewed {
                    min: POST_HP_MIN_HZ,
                    max: HP_MAX_HZ,
                    factor: FloatRange::skew_factor(-1.0),
                },
            )
            .with_unit(" Hz")
            .with_value_to_string(formatters::v2s_f32_rounded(0)),

            wet_lp: FloatParam::new(
                "Wet Low-pass",
                POST_LP_MAX_HZ,
                FloatRange::Skewed {
                    min: LP_MIN_HZ,
                    max: POST_LP_MAX_HZ,
                    factor: FloatRange::skew_factor(-1.0),
                },
            )
            .with_unit(" Hz")
            .with_value_to_string(formatters::v2s_f32_rounded(0)),

            // Zero is vibrato: nothing left for the voice to beat against.
            dry_level: FloatParam::new("Dry Level", 1.0, FloatRange::Linear { min: 0.0, max: 1.0 })
                .with_smoother(SmoothingStyle::Linear(LEVEL_SMOOTH_MS))
                .with_unit(" %")
                .with_value_to_string(formatters::v2s_f32_percentage(0))
                .with_string_to_value(formatters::s2v_f32_percentage()),

            // A balance, not a pan, and the difference matters: the dry may be a stereo
            // source, and summing it in order to place it would throw away the image the
            // voices are there to widen. Each voice sums its input because a voice is one
            // read of one line and has nowhere else to come from; the dry is two channels
            // and stays two.
            dry_pan: FloatParam::new(
                "Dry Balance",
                0.0,
                FloatRange::Linear {
                    min: -1.0,
                    max: 1.0,
                },
            )
            .with_value_to_string(formatters::v2s_f32_rounded(2)),

            v1_level: v1.0,
            v1_pan: v1.1,
            v1_depth: v1.2,
            v1_phase: v1.3,
            v2_level: v2.0,
            v2_pan: v2.1,
            v2_depth: v2.2,
            v2_phase: v2.3,
            v3_level: v3.0,
            v3_pan: v3.1,
            v3_depth: v3.2,
            v3_phase: v3.3,
            v4_level: v4.0,
            v4_pan: v4.1,
            v4_depth: v4.2,
            v4_phase: v4.3,

            tempo: Arc::new(AtomicU32::new(DEFAULT_TEMPO.to_bits())),

            output_gain: output_gain_param("Out Gain"),
            meters: Arc::new(Meters::new()),
            output_mode: OutputMode::default(),
        }
    }
}

impl ModulationParams {
    /// The four voices' controls, in order, so the panel, the engine and the presets all
    /// walk one list rather than each spelling out sixteen field names.
    pub(super) fn voices(
        &self,
    ) -> [(&FloatParam, &FloatParam, &FloatParam, &FloatParam); MAX_TAPS] {
        [
            (&self.v1_level, &self.v1_pan, &self.v1_depth, &self.v1_phase),
            (&self.v2_level, &self.v2_pan, &self.v2_depth, &self.v2_phase),
            (&self.v3_level, &self.v3_pan, &self.v3_depth, &self.v3_phase),
            (&self.v4_level, &self.v4_pan, &self.v4_depth, &self.v4_phase),
        ]
    }
}

/// Set a delay up to be this sweep, which is everything `process` decides before audio.
///
/// Shared with the tests rather than written twice: a test that configured its own delay
/// would be measuring a second engine that merely resembles this one, and the point of the
/// placement decision below is exactly the kind of thing that drifts apart unnoticed.
pub(super) fn configure(sweep: &mut StereoDelay, s: &SweepSetting, feedback: f32) {
    sweep.set_times_ms(s.centre_ms, s.centre_ms);
    sweep.set_feedback(feedback);
    s.spine.apply_to(sweep, BASE_DAMPING_HZ);

    // The character blocks colour the output rather than the feedback.
    //
    // `dsp-core/src/controls/character/README.md` puts them inside the loop, which is
    // right where the repeats are the point: each pass takes the medium again. Here they
    // are not. A chorus runs at no
    // feedback at all, and `in_loop_character_is_silent_when_nothing_circulates` in
    // `stereo_delay` is the measurement, with nothing going back on the line an in-loop
    // block changes the output by exactly zero. Flavour and Character moved nothing a
    // listener could hear on every preset but the two flanges.
    sweep.set_placement(Placement::Post);

    // The landmark is here only because the signature asks for one; the axis below is what
    // this panel actually has, and it has to be set afterwards because `set_modulation`
    // writes the shape.
    sweep.set_modulation(s.base_depth_ms(), s.rate_hz, LfoShape::Sine, 0.0);
    sweep.set_mod_shape_axis(s.shape);
    sweep.set_mod_skew(s.skew);
    sweep.set_mod_bias(s.bias);
    sweep.set_mod_jitter(s.jitter);
    sweep.set_mod_mapping(s.mapping);

    let (taps, used) = s.taps();
    sweep.set_taps(&taps[..used]);
    // Every voice sits where its own pan puts it, on both channels. That is what a voice is
    // here: one read of one line, summed from both sides on the way in and placed by hand.
    // The dry is what carries the input's own image through.
    sweep.set_tap_spread(1.0);
}
