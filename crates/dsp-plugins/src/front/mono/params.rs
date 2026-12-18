//! The controls, and the one setting they resolve to.
//!
//! [`MonoParams`] is every control the panel and the host see. [`mono_setting`] turns them
//! into the [`DelaySetting`] that `dsp-core` applies, so what a delay time means is one fact
//! and not two (`dsp-core/src/instrument/README.md`). `README.md` is what the controls are
//! and why they are these.

use super::panel::default_state;
use crate::meters::Meters;
use crate::params::output_gain_param;
use crate::params::OutputMode;
use crate::units::{
    format_ms, host_tempo, parse_leading_f32, parse_shape, InputMode, Medium, TempoDivision,
    DEFAULT_TEMPO,
};
use dsp_core::controls::character::Flavour;
use dsp_core::controls::delay::DelaySetting;
use dsp_core::instrument::engine::{POST_HP_MIN_HZ, POST_LP_MAX_HZ};
use dsp_core::ModMapping;
use nice_plug::prelude::*;
use nice_plug_egui::EguiEditorState;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;

const LEVEL_SMOOTH_MS: f32 = 20.0;

/// The longest the base read may be set to.
///
/// The Dual Delay's two seconds, because this plugin has the Dual's reason and not the tap
/// delays'. There a tap sits at a multiple of the base, so the widest spacing already puts
/// the last arrival at four times this figure, and two seconds would send it eight seconds
/// out. One line read once has no multiplier, so the ceiling is the one a delay wants.
pub(crate) const MAX_TIME_MS: f32 = 2_000.0;

/// The shortest, which is a flange rather than a delay.
pub(crate) const MIN_TIME_MS: f32 = 0.1;

/// How much of the knob's travel the short end gets. See the Dual Delay's own note.
const TIME_SKEW: f32 = -2.5;

/// Delay-line allocation bound, in seconds.
///
/// There is one read and the offset adds a whole time on top of it, so the longest is twice
/// [`MAX_TIME_MS`] with the sweep's excursion after it. The tap delays multiply this by
/// their widest spacing as well; this plugin has no taps, and carrying their factor here
/// held four megabytes a channel that nothing could ever read. The delay clamps a read it
/// cannot serve rather than failing, so getting this wrong is silent: the furthest read
/// would quietly collapse onto the end of the line.
pub(super) const MAX_DELAY_SECS: f32 = 2.0 * MAX_TIME_MS / 1000.0 + 0.5;

/// The widest sweep the Depth control will ask for, whatever the time is.
const MAX_SWEEP_MS: f32 = 60.0;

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

#[derive(Params)]
pub struct MonoParams {
    pub editor_state: Arc<EguiEditorState>,

    /// What the line is fed. The dry path is untouched by it.
    #[id = "input"]
    pub input: EnumParam<InputMode>,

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

    // ---- The medium ----
    #[id = "mchar"]
    pub character: FloatParam,
    #[id = "mflav"]
    pub device: EnumParam<Medium>,

    // ---- The sweep ----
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

    /// What the audio thread is seeing, for the bars on the panel. Not a parameter:
    /// `crate::meters` says why a reading does not travel as one.
    pub meters: Arc<Meters>,

    /// Insert or Send: `crate::params::OutputMode`.
    #[nested]
    pub output_mode: OutputMode,

    /// The host's tempo, shared back so the panel reads the same one `process` played.
    #[persist = "tempo"]
    pub tempo: Arc<AtomicU32>,

    /// The resolved base time in milliseconds, for the offset readout and the per-tap
    /// spacing readouts, all of which are closures with no parameters to read. See the
    /// Dual Delay's own note for why the *resolve* does not touch this.
    #[persist = "timems"]
    pub time_state: Arc<AtomicU32>,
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

impl MonoParams {
    pub fn new(time_state: Arc<AtomicU32>) -> Self {
        Self {
            editor_state: default_state(),

            input: EnumParam::new("Input", InputMode::Mono),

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

            character: FloatParam::new(
                "Delay Character",
                0.0,
                FloatRange::Linear { min: 0.0, max: 1.0 },
            )
            .with_unit(" %")
            .with_value_to_string(formatters::v2s_f32_percentage(1))
            .with_string_to_value(formatters::s2v_f32_percentage()),

            device: EnumParam::new("Character Device", Medium::Tape),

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
            .with_value_to_string(Arc::new(crate::front::delay::shape_name))
            .with_string_to_value(Arc::new(parse_shape)),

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

            output_gain: output_gain_param("Out Gain"),
            meters: Arc::new(Meters::new()),
            output_mode: OutputMode::default(),

            tempo: Arc::new(AtomicU32::new(DEFAULT_TEMPO.to_bits())),
            time_state,
        }
    }
}

/// The widest sweep the live time can take, in milliseconds.
pub(crate) fn sweep_ceiling_ms(time_ms: f32) -> f32 {
    (time_ms * SWEEP_SHARE).min(MAX_SWEEP_MS)
}

/// Where the line rests, in milliseconds, whichever control is deciding.
pub(super) fn resolved_time(p: &MonoParams, bpm: f32) -> f32 {
    if p.sync.value() {
        p.div.value().time_ms(bpm)
    } else {
        p.time.value()
    }
}

/// Publish the resolved time for the offset and spacing readouts.
pub(super) fn publish_time(p: &MonoParams) {
    let t = resolved_time(p, host_tempo(&p.tempo));
    p.time_state.store(t.to_bits(), Ordering::Relaxed);
}

/// Every setting this panel holds, as the one thing `dsp-core` applies.
///
/// Both lines get the same time, which is what makes this a single-line delay.
///
/// `StereoDelay` always has two, and holding them together is what leaves nothing for a
/// cross-feed to rotate, the reason there is no such control here, measured rather than
/// assumed. The input mode is read in `process` instead of here: it decides what feeds the
/// pair and what comes out of it, neither of which is a figure the line is set from.
pub fn mono_setting(p: &MonoParams) -> DelaySetting {
    let time = resolved_time(p, host_tempo(&p.tempo));

    DelaySetting {
        time_ms: (time, time),
        offset: (p.offset.value(), p.offset.value()),
        feedback: (p.feedback.value(), p.feedback.value()),
        damping_hz: p.damping.value(),
        diffusion: p.diffusion.value(),
        // Clean is the absence of a medium, so it reaches a clean path through an amount of
        // zero rather than through a set of blocks of its own.
        flavour: p.device.value().to_core().unwrap_or(Flavour::Digital),
        character: match p.device.value().to_core() {
            Some(_) => p.character.value(),
            None => 0.0,
        },
        // Always inside the loop: outside it a medium colours the summed output once and
        // every repeat identically, which is not what a medium does to a train of repeats.
        character_in_loop: true,
        mod_depth_ms: p.mod_depth.value() * sweep_ceiling_ms(time),
        mod_rate_hz: p.mod_rate.value(),
        mod_skew: p.mod_skew.value(),
        mod_shape_axis: p.mod_shape.value(),
        mod_bias: p.mod_bias.value(),
        mod_jitter: p.mod_jitter.value(),
        // Nothing: the two sides read one line at one time, so a phase offset between them
        // would be a stereo relationship the grid has not been told about. Width here is the
        // taps' own pans, which is the point of the plugin.
        mod_stereo_phase_turns: 0.0,
        ..DelaySetting::default()
    }
}

impl Default for MonoParams {
    fn default() -> Self {
        Self::new(Arc::new(AtomicU32::new(300.0f32.to_bits())))
    }
}
