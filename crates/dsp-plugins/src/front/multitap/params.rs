//! The controls, and the settings they resolve to.
//!
//! [`MultitapParams`] is every control the panel and the host see. [`multitap_setting`] turns
//! them into the [`DelaySetting`] that `dsp-core` applies, so what a delay time means is one
//! fact and not two (`dsp-core/src/instrument/README.md`). [`tap_engine_setting`] resolves one
//! [`TapEngine`] on its own, which is what lets the Mega Delay run two of them.
//! `README.md` is what the controls are and why they are these.

use super::panel::default_state;
use crate::params::GAIN_SMOOTH_MS;
use crate::units::{
    format_ms, host_tempo, parse_leading_f32, InputMode, Medium, TempoDivision, DEFAULT_TEMPO,
};
use dsp_core::controls::character::Flavour;
use dsp_core::controls::delay::DelaySetting;
use dsp_core::instrument::engine::{POST_HP_MIN_HZ, POST_LP_MAX_HZ};
use dsp_core::primitives::multitap::{Tap, MAX_TAPS};
use dsp_core::ModMapping;
use nice_plug::prelude::*;
use nice_plug_egui::EguiEditorState;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;

const LEVEL_SMOOTH_MS: f32 = 20.0;

/// The longest the base read may be set to.
///
/// Shorter than the Dual Delay's two seconds, and on purpose: a tap sits at a multiple of
/// this, so the figure a pattern draws is already four times the number here at the widest
/// spacing. Two seconds would put the last arrival eight seconds out, which is a line nobody
/// is listening to by then and three megabytes a channel to hold it.
pub(crate) const MAX_TIME_MS: f32 = 1_200.0;

/// The shortest, which is a flange rather than a delay.
pub(crate) const MIN_TIME_MS: f32 = 0.1;

/// How much of the knob's travel the short end gets. See the Dual Delay's own note.
const TIME_SKEW: f32 = -2.5;

/// The widest a tap may sit from the base read, as a multiple of it.
pub(crate) const MAX_SPACING: f32 = 3.0;

/// Delay-line allocation bound, in seconds.
///
/// A tap reads at the time times one plus its spacing, and the offset adds a whole time on
/// top of that, so the longest read is `(2 + MAX_SPACING)` times [`MAX_TIME_MS`], with the
/// sweep's own excursion after it. The delay clamps a read it cannot serve rather than
/// failing, so getting this wrong is silent: the furthest tap would quietly collapse onto
/// the end of the line and sound like a tap that had stopped moving.
pub(crate) const MAX_DELAY_SECS: f32 = (2.0 + MAX_SPACING) * MAX_TIME_MS / 1000.0 + 0.5;

/// The widest sweep the Depth control will ask for, whatever the time is.
pub(super) const MAX_SWEEP_MS: f32 = 60.0;

/// How much of the base read's own time the sweep may use.
///
/// At most one half, so the deepest swing leaves the read pointer at half the resting time
/// rather than near zero. A tap's own `depth_scale` only ever scales *down* from this, so
/// bounding the base read bounds every tap with it.
const SWEEP_SHARE: f32 = 0.5;

/// How the sweep reaches the delay time. See the Dual Delay's note: Linear is what
/// [`StereoDelay`] defaults to and therefore what is played, and the clock mapping wants a
/// measurement before the device is allowed to choose it.
pub(super) const SWEEP_MAPPING: ModMapping = ModMapping::Linear;

/// One tap engine: a line, the grid that reads it, the medium it runs through and the
/// sweep over it.
///
/// Split out so the Mega Delay can hold two (`../README.md`). Everything a second engine would
/// need its own copy of is here; everything the plugin has one of, the input mode and the
/// ducker and the output stage, stays outside.
#[derive(Params)]
pub struct TapEngine {
    // ---- The line ----
    #[id = "mtime"]
    pub time: FloatParam,
    #[id = "msync"]
    pub sync: BoolParam,
    #[id = "mdiv"]
    pub div: EnumParam<TempoDivision>,
    #[id = "moff"]
    pub offset: FloatParam,
    #[id = "mfb"]
    pub feedback: FloatParam,
    #[id = "mdamp"]
    pub damping: FloatParam,
    #[id = "mdiff"]
    pub diffusion: FloatParam,

    // ---- The grid ----
    #[id = "mspread"]
    pub tap_spread: FloatParam,

    #[id = "t1sp"]
    pub t1_spacing: FloatParam,
    #[id = "t1lvl"]
    pub t1_level: FloatParam,
    #[id = "t1pan"]
    pub t1_pan: FloatParam,
    #[id = "t1snd"]
    pub t1_send: FloatParam,
    #[id = "t1dep"]
    pub t1_depth: FloatParam,
    #[id = "t1ph"]
    pub t1_phase: FloatParam,

    #[id = "t2sp"]
    pub t2_spacing: FloatParam,
    #[id = "t2lvl"]
    pub t2_level: FloatParam,
    #[id = "t2pan"]
    pub t2_pan: FloatParam,
    #[id = "t2snd"]
    pub t2_send: FloatParam,
    #[id = "t2dep"]
    pub t2_depth: FloatParam,
    #[id = "t2ph"]
    pub t2_phase: FloatParam,

    #[id = "t3sp"]
    pub t3_spacing: FloatParam,
    #[id = "t3lvl"]
    pub t3_level: FloatParam,
    #[id = "t3pan"]
    pub t3_pan: FloatParam,
    #[id = "t3snd"]
    pub t3_send: FloatParam,
    #[id = "t3dep"]
    pub t3_depth: FloatParam,
    #[id = "t3ph"]
    pub t3_phase: FloatParam,

    #[id = "t4sp"]
    pub t4_spacing: FloatParam,
    #[id = "t4lvl"]
    pub t4_level: FloatParam,
    #[id = "t4pan"]
    pub t4_pan: FloatParam,
    #[id = "t4snd"]
    pub t4_send: FloatParam,
    #[id = "t4dep"]
    pub t4_depth: FloatParam,
    #[id = "t4ph"]
    pub t4_phase: FloatParam,

    /// The resolved base time in milliseconds, for the offset readout and the per-tap
    /// spacing readouts, all of which are closures with no parameters to read. See the
    /// Dual Delay's own note for why the *resolve* does not touch this.
    #[persist = "timems"]
    pub time_state: Arc<AtomicU32>,

    /// Which unit the spacing dials read in: 0 the multiple, 1 the milliseconds.
    ///
    /// A view and not a parameter, so it is persisted rather than exposed: a host has no
    /// business automating which of two spellings of one number is on screen, and a
    /// `BoolParam` here would put it in every automation list and every preset.
    ///
    /// It is read by the spacing formatters, which are closures with no parameters of their
    /// own, exactly as `time_state` is. One unit at a time: both at once wraps the readout
    /// onto two lines and truncates the value.
    #[persist = "tapunit"]
    pub unit_state: Arc<AtomicU32>,
}

/// The medium an engine runs through: which device, and how much of it.
///
/// Its own group rather than part of [`TapEngine`] because the Mega Delay has **one** of
/// these across its two engines. The obstruction that splits the engines is about tap
/// times, a grid needs its own time or its image smears, and says nothing about what
/// the repeats are made
/// of. Two engines through one tape machine is a patch; two tap grids on one time is not.
/// Damping and Diffusion deliberately stay on the line, where the two engines keep their
/// own: `Near and Far` is bright against dark, and that difference is a damping cutoff.
#[derive(Params)]
pub struct TapMedium {
    #[id = "mchar"]
    pub character: FloatParam,
    #[id = "mflav"]
    pub device: EnumParam<Medium>,
}

/// Where each tap's send goes, for a plugin holding more than one engine.
///
/// A tap's Send is a share of its own line's feedback bus; this is a share of the *other*
/// engine's, weighed in the same sum. So the pair of knobs under a tap is a feed vector
/// over the two lines, and raising one takes from what the other carries rather than
/// adding energy the loop has to absorb (`dsp-core/src/primitives/multitap/README.md`).
///
/// Its own group, and the Multitap does not nest it: that plugin has one engine, so a
/// control for routing a tap elsewhere would have nowhere to point. The general case, tap
/// `j` of line `i` feeding every line, is the network's input matrix, which is the reverb
/// work and not this; two lines is where one knob per tap still says it.
#[derive(Params)]
pub struct TapCross {
    #[id = "t1x"]
    pub t1: FloatParam,
    #[id = "t2x"]
    pub t2: FloatParam,
    #[id = "t3x"]
    pub t3: FloatParam,
    #[id = "t4x"]
    pub t4: FloatParam,
}

impl TapCross {
    pub fn sends(&self) -> [&FloatParam; MAX_TAPS] {
        [&self.t1, &self.t2, &self.t3, &self.t4]
    }
}

impl Default for TapCross {
    fn default() -> Self {
        let one = |name: &str| {
            FloatParam::new(name, 0.0, FloatRange::Linear { min: 0.0, max: 1.0 })
                .with_unit(" %")
                .with_value_to_string(formatters::v2s_f32_percentage(0))
                .with_string_to_value(formatters::s2v_f32_percentage())
        };
        Self {
            t1: one("Tap 1 Cross Send"),
            t2: one("Tap 2 Cross Send"),
            t3: one("Tap 3 Cross Send"),
            t4: one("Tap 4 Cross Send"),
        }
    }
}

/// The sweep over an engine's line. One of these on the Mega too, for [`TapMedium`]'s
/// reason: a sweep is not a time, and each tap still reads it at its own depth and its own
/// place in the cycle, which is where the per-engine difference lives.
#[derive(Params)]
pub struct TapSweep {
    #[id = "moddepth"]
    pub mod_depth: FloatParam,
    #[id = "modrate"]
    pub mod_rate: FloatParam,
    #[id = "modaxis"]
    pub mod_shape: FloatParam,
    #[id = "modskew"]
    pub mod_skew: FloatParam,
    #[id = "modbias"]
    pub mod_bias: FloatParam,
    #[id = "modjit"]
    pub mod_jitter: FloatParam,
}

/// Spacing dials read in multiples of the base time.
pub(crate) const UNIT_MULTIPLE: u32 = 0;

/// Spacing dials read in milliseconds.
pub(crate) const UNIT_MS: u32 = 1;

/// How many taps the engine is actually using.
///
/// Derived rather than stored. **Level is the on switch**, so the count is wherever the
/// last live tap is, and a tap counts as live if it is heard *or* if it feeds the loop,
/// because `send` is independent of `gain` and a tap that is silent at the output while
/// circulating is a configuration the engine allows (`dsp-core/src/primitives/multitap/README.md`).
///
/// It returns the index of the last live tap plus one rather than the number of live
/// taps, so a gap keeps its place: T1 and T3 on with T2 off is three taps with the middle
/// one silent, not two taps moved up.
pub(crate) fn live_taps(e: &TapEngine) -> usize {
    e.taps()
        .iter()
        .rposition(|t| t.1.value() > 0.0 || t.3.value() > 0.0)
        .map_or(1, |i| i + 1)
}

#[derive(Params)]
pub struct MultitapParams {
    pub editor_state: Arc<EguiEditorState>,

    /// What the line is fed. The dry path is untouched by it.
    #[id = "input"]
    pub input: EnumParam<InputMode>,

    /// One engine: a line, its grid, its medium and its sweep.
    ///
    /// Nested without an id prefix, so every control keeps the id it shipped with and a
    /// saved patch still loads. The Mega Delay nests two of these *with* prefixes, which is
    /// what makes it two of this plugin rather than a copy of its field list (`../README.md`).
    #[nested]
    pub engine: TapEngine,
    #[nested]
    pub medium: TapMedium,
    #[nested]
    pub sweep: TapSweep,

    // ---- Ducking ----
    #[id = "duckamt"]
    pub duck_amount: FloatParam,
    #[id = "duckthr"]
    pub duck_threshold: FloatParam,
    #[id = "duckrel"]
    pub duck_release: FloatParam,

    // ---- Output ----
    #[id = "posthp"]
    pub post_highpass: FloatParam,
    #[id = "postlp"]
    pub post_lowpass: FloatParam,
    #[id = "mix"]
    pub mix: FloatParam,
    #[id = "outgain"]
    pub output_gain: FloatParam,

    /// The host's tempo, shared back so the panel reads the same one `process` played.
    #[persist = "tempo"]
    pub tempo: Arc<AtomicU32>,
}

/// One tap's six controls.
///
/// A tuple for the reason `modulation::voice_params` gives: its only job is to be unpacked
/// into the six fields above, and a name for it would be a name for the act of building it.
type TapControls = (
    FloatParam,
    FloatParam,
    FloatParam,
    FloatParam,
    FloatParam,
    FloatParam,
);

fn tap_params(
    n: usize,
    spacing: f32,
    level: f32,
    pan: f32,
    time: Arc<AtomicU32>,
    unit: Arc<AtomicU32>,
) -> TapControls {
    (
        // Reads in the multiple it is or the milliseconds it comes to, whichever the grid
        // is set to show: a multiple is what survives a time change and milliseconds is
        // what anyone checking a layout against a measurement actually needs.
        FloatParam::new(
            format!("Tap {n} Spacing"),
            spacing,
            FloatRange::Linear {
                min: -1.0,
                max: MAX_SPACING,
            },
        )
        .with_value_to_string(Arc::new(move |multiple| {
            // One unit at a time. Printing both is what anyone checking a layout against
            // a measurement wants and what the dial cannot hold: the bounds go through
            // this same closure, so two units wrapped them onto a second line and
            // truncated the value between them.
            if unit.load(Ordering::Relaxed) == UNIT_MS {
                let base = f32::from_bits(time.load(Ordering::Relaxed));
                format_ms(base * (1.0 + multiple))
            } else {
                format!("{multiple:+.3}x")
            }
        })),
        FloatParam::new(
            format!("Tap {n} Level"),
            level,
            FloatRange::Linear { min: 0.0, max: 1.0 },
        )
        .with_smoother(SmoothingStyle::Linear(LEVEL_SMOOTH_MS))
        .with_unit(" %")
        .with_value_to_string(formatters::v2s_f32_percentage(0))
        .with_string_to_value(formatters::s2v_f32_percentage()),
        FloatParam::new(
            format!("Tap {n} Pan"),
            pan,
            FloatRange::Linear {
                min: -1.0,
                max: 1.0,
            },
        )
        .with_value_to_string(formatters::v2s_f32_rounded(2)),
        // A share of the feedback bus rather than a gain: the base read is pinned at one and
        // the sends are weighed against it, so a round trip sums to the Feedback value
        // however many taps send (`dsp-core/src/primitives/multitap/README.md`).
        FloatParam::new(
            format!("Tap {n} Send"),
            0.0,
            FloatRange::Linear { min: 0.0, max: 1.0 },
        )
        .with_unit(" %")
        .with_value_to_string(formatters::v2s_f32_percentage(0))
        .with_string_to_value(formatters::s2v_f32_percentage()),
        // One is the depth the delay was given, which is every tap's default.
        FloatParam::new(
            format!("Tap {n} Depth"),
            1.0,
            FloatRange::Linear { min: 0.0, max: 1.0 },
        )
        .with_unit(" %")
        .with_value_to_string(formatters::v2s_f32_percentage(0))
        .with_string_to_value(formatters::s2v_f32_percentage()),
        // In turns of the shared oscillator. A third of a turn apart is the tri-chorus
        // relationship, which is why the control reads in turns and not in degrees: thirds
        // of a turn are the figures anyone sets here, and 0.333 says that where 120 does not.
        FloatParam::new(
            format!("Tap {n} Phase"),
            0.0,
            FloatRange::Linear { min: 0.0, max: 1.0 },
        )
        .with_unit(" turn")
        .with_value_to_string(formatters::v2s_f32_rounded(3)),
    )
}

fn clamp_axis(name: &'static str, default: f32) -> FloatParam {
    FloatParam::new(
        name,
        default,
        FloatRange::Linear {
            min: -1.0,
            max: 1.0,
        },
    )
    .with_value_to_string(formatters::v2s_f32_rounded(2))
}

impl TapEngine {
    /// The grid, in order, so a caller can walk it instead of naming twenty-four fields.
    pub fn taps(&self) -> [TapRefs<'_>; MAX_TAPS] {
        [
            (
                &self.t1_spacing,
                &self.t1_level,
                &self.t1_pan,
                &self.t1_send,
                &self.t1_depth,
                &self.t1_phase,
            ),
            (
                &self.t2_spacing,
                &self.t2_level,
                &self.t2_pan,
                &self.t2_send,
                &self.t2_depth,
                &self.t2_phase,
            ),
            (
                &self.t3_spacing,
                &self.t3_level,
                &self.t3_pan,
                &self.t3_send,
                &self.t3_depth,
                &self.t3_phase,
            ),
            (
                &self.t4_spacing,
                &self.t4_level,
                &self.t4_pan,
                &self.t4_send,
                &self.t4_depth,
                &self.t4_phase,
            ),
        ]
    }

    pub fn new(time_state: Arc<AtomicU32>) -> Self {
        // Opens on multiples, which is what a layout is stated in and what survives a
        // tempo change; milliseconds are the view you switch to to check one.
        let unit_state = Arc::new(AtomicU32::new(UNIT_MULTIPLE));
        // Tap one is the read the delay already had: spacing zero, unity, centre. Every
        // other starts silent, so turning one up gives a tap rather than a tap that has to
        // be dialled in from nothing, the rule `modulation::presets::OFF` follows too.
        let (t1_spacing, t1_level, t1_pan, t1_send, t1_depth, t1_phase) = tap_params(
            1,
            0.0,
            1.0,
            0.0,
            Arc::clone(&time_state),
            Arc::clone(&unit_state),
        );
        let (t2_spacing, t2_level, t2_pan, t2_send, t2_depth, t2_phase) = tap_params(
            2,
            1.0,
            0.0,
            -1.0,
            Arc::clone(&time_state),
            Arc::clone(&unit_state),
        );
        let (t3_spacing, t3_level, t3_pan, t3_send, t3_depth, t3_phase) = tap_params(
            3,
            2.0,
            0.0,
            1.0,
            Arc::clone(&time_state),
            Arc::clone(&unit_state),
        );
        let (t4_spacing, t4_level, t4_pan, t4_send, t4_depth, t4_phase) = tap_params(
            4,
            3.0,
            0.0,
            -1.0,
            Arc::clone(&time_state),
            Arc::clone(&unit_state),
        );

        Self {
            time: FloatParam::new(
                "Delay Time",
                300.0,
                FloatRange::Skewed {
                    min: MIN_TIME_MS,
                    max: MAX_TIME_MS,
                    factor: FloatRange::skew_factor(TIME_SKEW),
                },
            )
            .with_value_to_string(Arc::new(format_ms))
            .with_string_to_value(Arc::new(parse_leading_f32)),

            sync: BoolParam::new("Delay Sync", false),
            div: EnumParam::new("Delay Div", TempoDivision::Eighth),

            offset: FloatParam::new(
                "Delay Offset",
                0.0,
                FloatRange::Linear { min: 0.0, max: 1.0 },
            )
            .with_unit(" %")
            .with_value_to_string(formatters::v2s_f32_percentage(0))
            .with_string_to_value(formatters::s2v_f32_percentage()),

            feedback: FloatParam::new(
                "Delay Feedback",
                0.35,
                FloatRange::Linear { min: 0.0, max: 1.5 },
            )
            .with_unit(" %")
            .with_value_to_string(formatters::v2s_f32_percentage(1))
            .with_string_to_value(formatters::s2v_f32_percentage()),

            damping: FloatParam::new(
                "Delay Damping",
                8_000.0,
                FloatRange::Skewed {
                    min: 200.0,
                    max: 20_000.0,
                    factor: FloatRange::skew_factor(-2.0),
                },
            )
            .with_unit(" Hz")
            .with_value_to_string(formatters::v2s_f32_rounded(0)),

            diffusion: FloatParam::new(
                "Delay Diffusion",
                0.0,
                FloatRange::Linear { min: 0.0, max: 1.0 },
            )
            .with_unit(" %")
            .with_value_to_string(formatters::v2s_f32_percentage(1))
            .with_string_to_value(formatters::s2v_f32_percentage()),

            tap_spread: FloatParam::new(
                "Tap Spread",
                0.0,
                FloatRange::Linear { min: 0.0, max: 1.0 },
            )
            .with_unit(" %")
            .with_value_to_string(formatters::v2s_f32_percentage(1))
            .with_string_to_value(formatters::s2v_f32_percentage()),

            t1_spacing,
            t1_level,
            t1_pan,
            t1_send,
            t1_depth,
            t1_phase,
            t2_spacing,
            t2_level,
            t2_pan,
            t2_send,
            t2_depth,
            t2_phase,
            t3_spacing,
            t3_level,
            t3_pan,
            t3_send,
            t3_depth,
            t3_phase,
            t4_spacing,
            t4_level,
            t4_pan,
            t4_send,
            t4_depth,
            t4_phase,

            time_state,
            unit_state,
        }
    }
}

impl Default for TapMedium {
    fn default() -> Self {
        Self {
            character: FloatParam::new(
                "Delay Character",
                0.0,
                FloatRange::Linear { min: 0.0, max: 1.0 },
            )
            .with_unit(" %")
            .with_value_to_string(formatters::v2s_f32_percentage(1))
            .with_string_to_value(formatters::s2v_f32_percentage()),

            device: EnumParam::new("Character Device", Medium::Tape),
        }
    }
}

impl Default for TapSweep {
    fn default() -> Self {
        Self {
            mod_depth: FloatParam::new("Mod Depth", 0.0, FloatRange::Linear { min: 0.0, max: 1.0 })
                .with_unit(" %")
                .with_value_to_string(formatters::v2s_f32_percentage(1))
                .with_string_to_value(formatters::s2v_f32_percentage()),

            mod_rate: FloatParam::new(
                "Mod Rate",
                0.3,
                FloatRange::Skewed {
                    min: 0.01,
                    max: 30.0,
                    factor: FloatRange::skew_factor(-1.5),
                },
            )
            .with_unit(" Hz")
            .with_value_to_string(formatters::v2s_f32_rounded(2)),

            mod_shape: FloatParam::new(
                "Mod Shape",
                0.0,
                FloatRange::Linear {
                    min: -1.0,
                    max: 1.0,
                },
            )
            .with_value_to_string(Arc::new(crate::front::delay::shape_name)),

            mod_skew: clamp_axis("Mod Skew", 0.0),
            mod_bias: clamp_axis("Mod Bias", 0.0),

            mod_jitter: FloatParam::new(
                "Mod Jitter",
                0.0,
                FloatRange::Linear { min: 0.0, max: 1.0 },
            )
            .with_unit(" %")
            .with_value_to_string(formatters::v2s_f32_percentage(0))
            .with_string_to_value(formatters::s2v_f32_percentage()),
        }
    }
}

impl MultitapParams {
    pub fn new(time_state: Arc<AtomicU32>) -> Self {
        Self {
            editor_state: default_state(),

            engine: TapEngine::new(Arc::clone(&time_state)),
            medium: TapMedium::default(),
            sweep: TapSweep::default(),

            input: EnumParam::new("Input", InputMode::Mono),

            duck_amount: FloatParam::new(
                "Duck",
                0.0,
                FloatRange::Linear {
                    min: 0.0,
                    max: 24.0,
                },
            )
            .with_unit(" dB")
            .with_value_to_string(formatters::v2s_f32_rounded(1)),

            duck_threshold: FloatParam::new(
                "Duck Thresh",
                -24.0,
                FloatRange::Linear {
                    min: -60.0,
                    max: 0.0,
                },
            )
            .with_unit(" dB")
            .with_value_to_string(formatters::v2s_f32_rounded(1)),

            duck_release: FloatParam::new(
                "Duck Release",
                180.0,
                FloatRange::Skewed {
                    min: 20.0,
                    max: 2_000.0,
                    factor: FloatRange::skew_factor(-1.5),
                },
            )
            .with_unit(" ms")
            .with_value_to_string(formatters::v2s_f32_rounded(0)),

            post_highpass: FloatParam::new(
                "Wet High-pass",
                POST_HP_MIN_HZ,
                FloatRange::Skewed {
                    min: POST_HP_MIN_HZ,
                    max: 2_000.0,
                    factor: FloatRange::skew_factor(-2.0),
                },
            )
            .with_unit(" Hz")
            .with_value_to_string(formatters::v2s_f32_rounded(0)),

            post_lowpass: FloatParam::new(
                "Wet Low-pass",
                POST_LP_MAX_HZ,
                FloatRange::Skewed {
                    min: 1_000.0,
                    max: POST_LP_MAX_HZ,
                    factor: FloatRange::skew_factor(-2.0),
                },
            )
            .with_unit(" Hz")
            .with_value_to_string(formatters::v2s_f32_rounded(0)),

            mix: FloatParam::new("Mix", 0.35, FloatRange::Linear { min: 0.0, max: 1.0 })
                .with_smoother(SmoothingStyle::Linear(LEVEL_SMOOTH_MS))
                .with_unit(" %")
                .with_value_to_string(formatters::v2s_f32_percentage(0))
                .with_string_to_value(formatters::s2v_f32_percentage()),

            output_gain: FloatParam::new(
                "Out Gain",
                1.0,
                FloatRange::Skewed {
                    min: 0.0,
                    max: 2.0,
                    factor: FloatRange::gain_skew_factor(-30.0, 6.0),
                },
            )
            .with_smoother(SmoothingStyle::Logarithmic(GAIN_SMOOTH_MS))
            .with_value_to_string(formatters::v2s_f32_rounded(2)),

            tempo: Arc::new(AtomicU32::new(DEFAULT_TEMPO.to_bits())),
        }
    }
}

/// One tap's six controls, borrowed.
pub type TapRefs<'a> = (
    &'a FloatParam,
    &'a FloatParam,
    &'a FloatParam,
    &'a FloatParam,
    &'a FloatParam,
    &'a FloatParam,
);

/// The widest sweep the live time can take, in milliseconds.
pub(crate) fn sweep_ceiling_ms(time_ms: f32) -> f32 {
    (time_ms * SWEEP_SHARE).min(MAX_SWEEP_MS)
}

/// Where one engine's line rests, whichever control is deciding.
pub(crate) fn engine_time(e: &TapEngine, bpm: f32) -> f32 {
    if e.sync.value() {
        e.div.value().time_ms(bpm)
    } else {
        e.time.value()
    }
}

/// Publish the resolved time for the offset and spacing readouts.
pub(super) fn publish_time(p: &MultitapParams) {
    publish_engine_time(&p.engine, host_tempo(&p.tempo));
}

/// Publish one engine's resolved time, for the readouts that are closures with nothing to
/// read. A plugin with two engines publishes each.
pub(crate) fn publish_engine_time(e: &TapEngine, bpm: f32) {
    e.time_state
        .store(engine_time(e, bpm).to_bits(), Ordering::Relaxed);
}

/// Every setting this panel holds, as the one thing `dsp-core` applies.
///
/// Both lines get the same time, which is what makes this a single-line delay: the stereo
/// delay has two and they are held together here, so a tap's arrival is one time and the
/// image is the grid's to decide.
pub fn multitap_setting(p: &MultitapParams) -> DelaySetting {
    // No cross group: one engine, so a tap has nowhere else to send.
    tap_engine_setting(&p.engine, &p.medium, &p.sweep, None, host_tempo(&p.tempo))
}

/// Resolve one engine on its own, so a plugin holding two of them resolves each the same
/// way this one resolves its only one (`../README.md`).
pub(crate) fn tap_engine_setting(
    e: &TapEngine,
    m: &TapMedium,
    s: &TapSweep,
    cross: Option<&TapCross>,
    bpm: f32,
) -> DelaySetting {
    let time = engine_time(e, bpm);

    let mut taps = [Tap::default(); MAX_TAPS];
    for (i, (slot, (spacing, level, pan, send, depth, phase))) in
        taps.iter_mut().zip(e.taps()).enumerate()
    {
        *slot = Tap {
            spacing: spacing.value(),
            gain: level.value(),
            pan: pan.value(),
            send: send.value(),
            cross: cross.map_or(0.0, |c| c.sends()[i].value()),
            depth_scale: depth.value(),
            phase_turns: phase.value(),
        };
    }

    DelaySetting {
        time_ms: (time, time),
        offset: (e.offset.value(), e.offset.value()),
        feedback: (e.feedback.value(), e.feedback.value()),
        // None, and there is no control for one. Both lines are held at one time, which
        // makes them a stereo pair rather than two delays, and a cross-feed across a pair
        // is dead in every mode this plugin is actually used in: with any mono input the
        // two lines hold identical samples for ever, and at full Spread a tap reads their
        // sum, which a symmetric cross-feed preserves exactly: the null result is in
        // `dsp-core/src/effects/stereo_delay/README.md`. What is
        // left is Stereo -> Stereo below full Spread, where it is a width control that
        // `Input` states better. Cross-feed is the Dual Delay's, where there are two times
        // for it to rotate between. See `the_resolve_asks_for_no_crossfeed`.
        crossfeed: (0.0, 0.0),
        damping_hz: e.damping.value(),
        diffusion: e.diffusion.value(),
        // Clean is the absence of a medium, so it reaches a clean path through an amount of
        // zero rather than through a set of blocks of its own.
        flavour: m.device.value().to_core().unwrap_or(Flavour::Digital),
        character: match m.device.value().to_core() {
            Some(_) => m.character.value(),
            None => 0.0,
        },
        // Always inside the loop: outside it a medium colours the summed output once and
        // every repeat identically, which is not what a medium does to a train of repeats.
        character_in_loop: true,
        taps,
        tap_count: live_taps(e),
        tap_spread: e.tap_spread.value(),
        mod_depth_ms: s.mod_depth.value() * sweep_ceiling_ms(time),
        mod_rate_hz: s.mod_rate.value(),
        mod_skew: s.mod_skew.value(),
        mod_shape_axis: s.mod_shape.value(),
        mod_bias: s.mod_bias.value(),
        mod_jitter: s.mod_jitter.value(),
        // Nothing: the two sides read one line at one time, so a phase offset between them
        // would be a stereo relationship the grid has not been told about. Width here is the
        // taps' own pans, which is the point of the plugin.
        mod_stereo_phase_turns: 0.0,
        ..DelaySetting::default()
    }
}

impl Default for MultitapParams {
    fn default() -> Self {
        Self::new(Arc::new(AtomicU32::new(300.0f32.to_bits())))
    }
}
