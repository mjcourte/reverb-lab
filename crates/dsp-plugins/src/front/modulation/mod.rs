//! The Modulation front end: chorus, vibrato and flange over one swept delay.
//!
//! One structure, not three effects, and one set of controls that walks between them.
//! There is no Mix knob: the dry and the four voices are each a channel with a level and a
//! place, and the balance is whatever they add up to. Depth belongs to the voice rather
//! than the panel, the flavour decides the sweep's mapping as well as its blocks, and the
//! filters sit on the wet alone. `docs/applications/modulation.md` has the reasoning for
//! each of those; what is repeated here is only what a reader of this file needs in order
//! not to undo one of them.
//!
//! ADR-0029 for why these are knobs and not a mode switch, ADR-0056 for why the phaser is
//! a separate plugin, ADR-0053 and issue #74 for why the presets are a local table.

mod presets;
mod sweep;
#[cfg(test)]
mod tests;

pub use presets::{Preset, Voice, PRESETS};
pub use sweep::{sweep_setting, sweep_trace, SweepSetting, SweepTrace};

use nice_plug::context::gui::GuiContext;
use nice_plug::editor::dpi::LogicalSize;
use nice_plug::prelude::*;
use nice_plug_egui::{
    baseview, create_egui_editor, EguiEditor, EguiEditorState, EguiNiceSettings, Frame,
    NiceEguiApp, RepaintNotifier,
};
use std::num::NonZeroU32;
use std::sync::Arc;

use crate::editor::{
    choice, chrome, grid_row, knob, knob_enabled, knob_switched, scope, section, title, Trace,
    KNOB_WIDTH,
};
use crate::params::GAIN_SMOOTH_MS;
use crate::units::{set_host_tempo, TempoDivision, DEFAULT_TEMPO};
use crate::VENDOR_NAME;
use dsp_core::controls::character::{CharacterSpine, Flavour};
use dsp_core::effects::stereo_delay::Placement;
use dsp_core::instrument::engine::{BUTTERWORTH_Q, POST_HP_MIN_HZ, POST_LP_MAX_HZ};
use dsp_core::primitives::multitap::{pan_gains, MAX_TAPS};
use dsp_core::{Biquad, DenormalGuard, LfoShape, ModMapping, OnePoleLp, StereoDelay};
use std::sync::atomic::AtomicU32;

/// The name on the panel and the name the host lists, which are one fact.
const TITLE: &str = "BitShop Modulation";

/// How small the window may be dragged. Below this the voice grid starts to clip.
pub(crate) const MIN_SIZE: egui::Vec2 = egui::Vec2::new(880.0, 560.0);

/// Longest the sweep's delay line has to be, in seconds.
///
/// The time reaches 50 ms and the deepest sweep in clock space reaches a multiple of it,
/// so the line is sized for the pair rather than for the time alone.
const MAX_SWEEP_SECS: f32 = 0.4;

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

const MAX_DEPTH_SHARE: f32 = 0.95;

/// The wet filters' own bounds, borrowed from the Lab's post pair so there is one answer
/// in the suite to "how low does a low cut go". Each reaches a value at which it is off,
/// which is why neither needs a switch beside it.
const HP_MAX_HZ: f32 = 1_000.0;
const LP_MIN_HZ: f32 = 1_000.0;

/// The damping the sweep runs at before a flavour darkens it.
///
/// Open, because the wet pair is the tone control here and the flavour is the colour. A
/// figure under Nyquist with neither chosen would be a third one nobody asked for.
const BASE_DAMPING_HZ: f32 = 20_000.0;

/// The scope's box, in points. Large, because it is the one part of this panel that says
/// what all the others add up to.
const SCOPE_WIDTH: f32 = 404.0;
const SCOPE_HEIGHT: f32 = 206.0;

/// How many knobs sit under the scope. Here so the centring arithmetic has a name for the
/// thing it is halving rather than a bare four.
/// Between the picture and the knobs under it.
///
/// The scope draws its own border, so without this the top row of dials sits against it
/// and reads as part of the frame rather than as a row of controls.
const SCOPE_KNOB_GAP: f32 = 10.0;

const SHAPE_KNOBS: usize = 4;

/// The window this front end opens at, for `cargo xtask render` and the glyph test, which
/// need a size without building a window to ask one.
pub fn size() -> (u32, u32) {
    crate::headless::FrontEnd::Modulation.measured_size()
}

/// Which machine the sweep is pretending to be.
///
/// Its own enumeration rather than `crate::Device`, which has no Clean: the Lab and
/// the Delay reach a clean sound by winding Character to zero, and on a panel where the
/// flavour is four buttons in a row that is a state with no button. Clean here is the
/// absence of a medium rather than a medium of its own, which is why it has no core
/// flavour to map onto.
#[derive(Enum, Debug, PartialEq, Eq, Clone, Copy)]
pub enum SweepFlavour {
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

/// Every flavour, in the order the panel shows them. Here rather than in the panel
/// because the tests walk the same list, as the tremolo's `MEDIA` is.
pub const FLAVOURS: [SweepFlavour; 6] = [
    SweepFlavour::Clean,
    SweepFlavour::Bbd,
    SweepFlavour::Dig,
    SweepFlavour::Tape,
    SweepFlavour::Tube,
    SweepFlavour::Solid,
];

impl SweepFlavour {
    /// The core flavour this stands for, and `None` for the one that stands for nothing.
    pub fn to_core(self) -> Option<Flavour> {
        match self {
            SweepFlavour::Clean => None,
            SweepFlavour::Bbd => Some(Flavour::Analog),
            SweepFlavour::Dig => Some(Flavour::Digital),
            SweepFlavour::Tape => Some(Flavour::Tape),
            SweepFlavour::Tube => Some(Flavour::Tube),
            SweepFlavour::Solid => Some(Flavour::SolidState),
        }
    }

    /// How the sweep lands on the delay time.
    ///
    /// Clock space for the bucket brigade and nothing else. A BBD has a clock where the
    /// others have a read pointer, and modulating a clock is a reciprocal on the time: the
    /// sweep reaches further out than in. Part of what the machine is, not a taste.
    pub fn mapping(self) -> ModMapping {
        match self {
            SweepFlavour::Bbd => ModMapping::Clock,
            _ => ModMapping::Linear,
        }
    }

    /// The character this flavour asks of the core, with Clean reaching a clean path
    /// through an amount of zero rather than through a fourth set of blocks.
    fn spine(self, amount: f32) -> CharacterSpine {
        match self.to_core() {
            Some(core) => CharacterSpine::new(core, amount),
            None => CharacterSpine::new(Flavour::Digital, 0.0),
        }
    }
}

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
    pub flavour: EnumParam<SweepFlavour>,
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
        // unit — `Tap::phase_turns` — and the conversion happens once, where the taps are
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

            flavour: EnumParam::new("Sweep Flavour", SweepFlavour::Clean),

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
            })),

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
                "Wet Low Cut",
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
                "Wet High Cut",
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

            output_gain: FloatParam::new(
                "Out Gain",
                1.0,
                FloatRange::Linear { min: 0.0, max: 2.0 },
            )
            .with_smoother(SmoothingStyle::Linear(GAIN_SMOOTH_MS))
            .with_value_to_string(formatters::v2s_f32_rounded(2)),
        }
    }
}

impl ModulationParams {
    /// The four voices' controls, in order, so the panel, the engine and the presets all
    /// walk one list rather than each spelling out sixteen field names.
    fn voices(&self) -> [(&FloatParam, &FloatParam, &FloatParam, &FloatParam); MAX_TAPS] {
        [
            (&self.v1_level, &self.v1_pan, &self.v1_depth, &self.v1_phase),
            (&self.v2_level, &self.v2_pan, &self.v2_depth, &self.v2_phase),
            (&self.v3_level, &self.v3_pan, &self.v3_depth, &self.v3_phase),
            (&self.v4_level, &self.v4_pan, &self.v4_depth, &self.v4_phase),
        ]
    }
}

pub fn default_state() -> Arc<EguiEditorState> {
    let (w, h) = if crate::editor::measuring() {
        (MIN_SIZE.x as u32, MIN_SIZE.y as u32)
    } else {
        size()
    };
    EguiEditorState::from_size(LogicalSize::new(w as f64, h as f64), 1.0)
}

pub struct BitShopModulation {
    params: Arc<ModulationParams>,
    sweep: StereoDelay,
    /// The input, kept so the voices can be heard against it and so the delay reads from a
    /// buffer it is not writing. Allocated in `activate` and never on the audio thread,
    /// which is `dsp-core`'s contract and holds on this side of it too.
    dry: (Vec<f32>, Vec<f32>),
    /// Two biquads a side, on the wet alone. Retuned only when the control moves and reset
    /// when it reaches the end of its range, which is how `Engine` runs its own pair: a
    /// filter nobody asked for should cost nothing and change nothing.
    wet_hp: [Biquad; 2],
    wet_lp: [Biquad; 2],
    wet_hp_hz: f32,
    wet_lp_hz: f32,
    /// The medium's own loss, applied to what is heard rather than only to what
    /// circulates. See the note beside its use in `process`.
    medium_lp: [OnePoleLp; 2],
    medium_lp_hz: f32,
    sample_rate: f32,
}

impl Default for BitShopModulation {
    fn default() -> Self {
        let sample_rate = 48_000.0;
        Self {
            params: Arc::new(ModulationParams::default()),
            sweep: StereoDelay::new(sample_rate, MAX_SWEEP_SECS),
            dry: (Vec::new(), Vec::new()),
            wet_hp: [Biquad::highpass(POST_HP_MIN_HZ, BUTTERWORTH_Q, sample_rate); 2],
            wet_lp: [Biquad::lowpass(POST_LP_MAX_HZ, BUTTERWORTH_Q, sample_rate); 2],
            wet_hp_hz: POST_HP_MIN_HZ,
            wet_lp_hz: POST_LP_MAX_HZ,
            medium_lp: [OnePoleLp::new(BASE_DAMPING_HZ, sample_rate); 2],
            medium_lp_hz: BASE_DAMPING_HZ,
            sample_rate,
        }
    }
}

impl Plugin for BitShopModulation {
    const NAME: &'static str = TITLE;
    const VENDOR: &'static str = VENDOR_NAME;
    const URL: &'static str = env!("CARGO_PKG_HOMEPAGE");
    const EMAIL: &'static str = "";
    const VERSION: &'static str = env!("CARGO_PKG_VERSION");

    const AUDIO_IO_LAYOUTS: &'static [AudioIOLayout] = &[AudioIOLayout {
        main_input_channels: NonZeroU32::new(2),
        main_output_channels: NonZeroU32::new(2),
        ..AudioIOLayout::const_default()
    }];

    type Editor = EguiEditor<ModulationApp>;
    type SysExMessage = ();
    type BackgroundTask = ();

    fn editor(&mut self, _async_executor: AsyncExecutor<Self>) -> Option<Self::Editor> {
        create(self.params.clone())
    }

    fn params(&self) -> Arc<dyn Params> {
        self.params.clone()
    }

    fn activate(
        &mut self,
        _layout: &AudioIOLayout,
        buffer_config: &BufferConfig,
        _context: &mut impl ActivateContext<Self>,
    ) -> bool {
        self.sweep
            .set_sample_rate(buffer_config.sample_rate, MAX_SWEEP_SECS);
        self.sample_rate = buffer_config.sample_rate;
        // Forced out of step so the first block redesigns both at the new rate: the
        // coefficients held here were computed against whatever rate came before.
        self.wet_hp_hz = f32::NAN;
        self.wet_lp_hz = f32::NAN;
        self.medium_lp_hz = f32::NAN;
        let max_block = (buffer_config.max_buffer_size as usize).max(1);
        self.dry.0.resize(max_block, 0.0);
        self.dry.1.resize(max_block, 0.0);
        true
    }

    fn reset(&mut self) {
        self.sweep.clear();
        // Snapped rather than glided: the delay eases to a new time over tens of
        // milliseconds, which is right for a knob and wrong for the first block after a
        // transport jump, where it would be heard as a pitch dive into the patch.
        self.sweep.snap_times();
        for f in &mut self.medium_lp {
            f.reset();
        }
        for f in self.wet_hp.iter_mut().chain(self.wet_lp.iter_mut()) {
            f.reset();
        }
    }

    fn process(
        &mut self,
        buffer: &mut Buffer,
        _aux: &mut AuxiliaryBuffers,
        context: &mut impl ProcessContext<Self>,
    ) -> ProcessStatus {
        let _denormals = DenormalGuard::new();

        let n = buffer.samples();
        if n > self.dry.0.len() {
            return ProcessStatus::Error("block larger than the negotiated maximum");
        }
        let p = Arc::clone(&self.params);

        // Before `sweep_setting`, which reads it back out when Sync is on, as the panel
        // does: one tempo, so the drawn sweep and the played one cannot differ.
        set_host_tempo(
            &p.tempo,
            context.transport().tempo.unwrap_or(DEFAULT_TEMPO as f64) as f32,
        );

        let s = sweep_setting(&p);
        configure(&mut self.sweep, &s, p.sweep_feedback.value());

        // The medium's loss, on the way out.
        //
        // `configure` sets this on the delay too, where it damps the feedback path only,
        // for the same reason the character blocks moved. A voice is a read off the line
        // and the line is the medium, so what is heard has been through it once; this is
        // that once. It stays on the delay as well, which is what makes a repeat darker
        // than the one before.
        //
        // One pole, matching the delay's own damping, so the medium is one thing and not
        // two slopes. Retuned only on a change, like the two filters below it.
        //
        // `apply_to` sets this on the delay, where it damps the feedback path only, for
        // the same reason as above. A voice is a read off the line and the line is the
        // medium, so what is heard has been through it once; this is that once. It stays
        // on the delay as well, which is what makes a repeat darker than the one before.
        //
        // One pole, matching the delay's own damping, so that the medium is one thing and
        // not two slopes.
        let medium_hz = BASE_DAMPING_HZ * s.spine.settings().damping_scale;
        if medium_hz != self.medium_lp_hz {
            self.medium_lp_hz = medium_hz;
            for f in &mut self.medium_lp {
                f.set_cutoff(medium_hz, self.sample_rate);
            }
        }
        let medium_on = medium_hz < BASE_DAMPING_HZ;
        // Retuned only on a change, because a biquad recomputes five coefficients and a
        // control that is not moving should not pay for that every block. At the ends of
        // their ranges both are stepped over outright, so "off" is off rather than nearly
        // off — `Engine::run` does the same and for the same reason.
        let (hp_hz, lp_hz) = (p.wet_hp.value(), p.wet_lp.value());
        if hp_hz != self.wet_hp_hz {
            self.wet_hp_hz = hp_hz;
            for f in &mut self.wet_hp {
                f.set_highpass(hp_hz, BUTTERWORTH_Q, self.sample_rate);
            }
        }
        if lp_hz != self.wet_lp_hz {
            self.wet_lp_hz = lp_hz;
            for f in &mut self.wet_lp {
                f.set_lowpass(lp_hz, BUTTERWORTH_Q, self.sample_rate);
            }
        }
        let hp_on = hp_hz > POST_HP_MIN_HZ * 1.001;
        let lp_on = lp_hz < POST_LP_MAX_HZ * 0.999;
        if !hp_on {
            for f in &mut self.wet_hp {
                f.reset();
            }
        }
        if !lp_on {
            for f in &mut self.wet_lp {
                f.reset();
            }
        }

        let channels = buffer.as_slice();
        let (left, right) = channels.split_at_mut(1);
        let (left, right) = (&mut left[0][..n], &mut right[0][..n]);

        self.dry.0[..n].copy_from_slice(left);
        self.dry.1[..n].copy_from_slice(right);
        self.sweep
            .process(&self.dry.0[..n], &self.dry.1[..n], left, right);

        // The same law the voices are placed by, so the dry sent to a voice's place lands
        // in the same place rather than a decibel and a half away from it.
        let (dry_l, dry_r) = pan_gains(p.dry_pan.value());
        for k in 0..n {
            let (mut wl, mut wr) = (left[k], right[k]);
            if medium_on {
                wl = self.medium_lp[0].process(wl);
                wr = self.medium_lp[1].process(wr);
            }
            if hp_on {
                wl = self.wet_hp[0].process(wl);
                wr = self.wet_hp[1].process(wr);
            }
            if lp_on {
                wl = self.wet_lp[0].process(wl);
                wr = self.wet_lp[1].process(wr);
            }
            let dry = p.dry_level.smoothed.next();
            let gain = p.output_gain.smoothed.next();
            left[k] = (wl + self.dry.0[k] * dry * dry_l) * gain;
            right[k] = (wr + self.dry.1[k] * dry * dry_r) * gain;
        }

        ProcessStatus::Normal
    }
}

impl ClapPlugin for BitShopModulation {
    const CLAP_ID: &'static str = "dev.bitshop.modulation";
    const CLAP_DESCRIPTION: Option<&'static str> =
        Some("Chorus, vibrato and flange over one swept delay, with up to four voices");
    const CLAP_MANUAL_URL: Option<&'static str> = Some(Self::URL);
    const CLAP_SUPPORT_URL: Option<&'static str> = None;
    const CLAP_FEATURES: &'static [ClapFeature] = &[
        ClapFeature::AudioEffect,
        ClapFeature::Stereo,
        ClapFeature::Chorus,
        ClapFeature::Flanger,
    ];
}

impl Vst3Plugin for BitShopModulation {
    // Exactly 16 bytes, stable forever, and distinct from every other plugin this crate
    // exports: `every_exported_plugin_has_an_identity_of_its_own` enforces the last.
    const VST3_CLASS_ID: [u8; 16] = *b"BitShopModulatn1";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] =
        &[Vst3SubCategory::Fx, Vst3SubCategory::Modulation];
}

pub struct ModulationApp {
    params: Arc<ModulationParams>,
    gui: Option<GuiContext>,
    /// Which preset the picker is showing, if the patch is still that preset.
    ///
    /// Editor state rather than a parameter: which preset a patch came from is not
    /// something the host should save or automate, and a reloaded session that shows no
    /// name is telling the truth about a patch it cannot know the origin of.
    preset: Option<usize>,
}

impl NiceEguiApp for ModulationApp {
    fn build(
        &mut self,
        _egui_ctx: egui::Context,
        nice_gui_ctx: GuiContext,
        _frame: &mut Frame,
    ) -> Result<(), baseview::HandlerError> {
        self.gui = Some(nice_gui_ctx);
        Ok(())
    }

    fn editor_closed(&mut self) {
        self.gui = None;
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut Frame) {
        let Some(gui) = self.gui.as_ref() else {
            return;
        };
        panel(ui, &self.params, &gui.param_setter(), &mut self.preset);
    }
}

/// Set a delay up to be this sweep, which is everything `process` decides before audio.
///
/// Shared with the tests rather than written twice: a test that configured its own delay
/// would be measuring a second engine that merely resembles this one, and the point of the
/// placement decision below is exactly the kind of thing that drifts apart unnoticed.
fn configure(sweep: &mut StereoDelay, s: &SweepSetting, feedback: f32) {
    sweep.set_times_ms(s.centre_ms, s.centre_ms);
    sweep.set_feedback(feedback);
    s.spine.apply_to(sweep, BASE_DAMPING_HZ);

    // The character blocks colour the output rather than the feedback.
    //
    // ADR-0007 and ADR-0022 put them inside the loop, which is right where the repeats are
    // the point: each pass takes the medium again. Here they are not. A chorus runs at no
    // feedback at all, and `in_loop_character_is_silent_when_nothing_circulates` in
    // `stereo_delay` is the measurement — with nothing going back on the line an in-loop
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

/// The panel itself, taking only what it draws from, so it is reachable without a host.
/// See `tremolo::panel` for why `ui` cannot be that entry point.
pub fn panel(
    ui: &mut egui::Ui,
    p: &ModulationParams,
    setter: &ParamSetter,
    preset: &mut Option<usize>,
) -> egui::Vec2 {
    chrome(ui, "bitshop-modulation", MIN_SIZE, |ui| {
        title(ui, TITLE, |ui| preset_row(ui, p, setter, preset));

        // What the delay is, before anything is said about voices.
        ui.horizontal_top(|ui| {
            section(ui, "Sweep", None, |ui| {
                grid_row(ui, 0.0, |ui| {
                    knob(ui, "Delay Time", &p.sweep_time, setter);
                    knob_switched(ui, "Rate", &p.sweep_rate, &p.rate_div, &p.sync, setter);
                    knob(ui, "Feedback", &p.sweep_feedback, setter);
                });
            });
            section(ui, "Medium", None, |ui| {
                ui.horizontal_top(|ui| {
                    choice(ui, "Flavour", &p.flavour, setter);
                    // Clean is no medium at all, so Character has nothing to drive and
                    // `character_moves_a_medium_and_does_nothing_at_all_on_clean` is the
                    // measurement that says so.
                    let has_medium = p.flavour.value() != SweepFlavour::Clean;
                    knob_enabled(ui, "Character", &p.character, setter, has_medium);
                });
            });
            section(ui, "Output", None, |ui| {
                grid_row(ui, 0.0, |ui| {
                    knob(ui, "Wet HPF", &p.wet_hp, setter);
                    knob(ui, "Wet LPF", &p.wet_lp, setter);
                    knob(ui, "Gain", &p.output_gain, setter);
                });
            });
        });

        ui.horizontal_top(|ui| {
            // A column per channel, a row per thing a channel has. The dry has two of the
            // four, which is why its column stops after Pan rather than carrying two
            // controls that would mean nothing on it.
            section(ui, "Voices", None, |ui| {
                // Explicit, because this section sits in a horizontal row and a frame's
                // contents inherit the layout around it: without this the four rows below
                // lay themselves out side by side.
                ui.vertical(|ui| {
                    let voices = p.voices();
                    grid_row(ui, 0.0, |ui| {
                        knob(ui, "Dry", &p.dry_level, setter);
                        for (i, (level, _, _, _)) in voices.iter().enumerate() {
                            knob(ui, &format!("V{}", i + 1), *level, setter);
                        }
                    });
                    grid_row(ui, 0.0, |ui| {
                        knob(ui, "Bal", &p.dry_pan, setter);
                        for (_, pan, _, _) in voices.iter() {
                            knob(ui, "Pan", *pan, setter);
                        }
                    });
                    grid_row(ui, KNOB_WIDTH, |ui| {
                        for (_, _, depth, _) in voices.iter() {
                            knob(ui, "Depth", *depth, setter);
                        }
                    });
                    grid_row(ui, KNOB_WIDTH, |ui| {
                        for (_, _, _, phase) in voices.iter() {
                            knob(ui, "Phase", *phase, setter);
                        }
                    });
                });
            });

            // One panel, not two. The picture and these four knobs are the same subject:
            // the knobs say what the sweep's shape is and the picture says what that
            // looks like, and a frame between them made the picture read as a readout
            // belonging to nothing in particular. It sits here rather than beside the
            // controls that feed it because every section on this panel feeds it — the
            // depths and phases to the left, the mapping from Medium — so under any one
            // of them it would read as that section's own.
            section(ui, "Sweep Shape", None, |ui| {
                ui.vertical(|ui| {
                    let trace = sweep_trace(&sweep_setting(p));
                    let traces: Vec<Trace<'_>> = trace
                        .voices
                        .iter()
                        .enumerate()
                        .map(|(i, points)| Trace {
                            points,
                            // The first voice drawn is the subject and the rest are
                            // context, so they fade rather than compete.
                            weight: 1.0 - 0.2 * i as f32,
                        })
                        .collect();
                    scope(
                        ui,
                        egui::vec2(SCOPE_WIDTH, SCOPE_HEIGHT),
                        &traces,
                        (trace.low_ms, trace.high_ms),
                        trace.centre_ms,
                        trace.cycle_ms,
                        " ms",
                    );
                    // The picture is a box with a border; the knobs need to be clear of
                    // it rather than hard against its bottom edge.
                    ui.add_space(SCOPE_KNOB_GAP);
                    // Centred under the picture rather than flush with its left edge:
                    // four knobs are narrower than the box above them, and left-aligned
                    // they read as a column that ran out rather than as a row belonging
                    // to the whole picture.
                    let lead = (SCOPE_WIDTH - SHAPE_KNOBS as f32 * KNOB_WIDTH) * 0.5;
                    grid_row(ui, lead.max(0.0), |ui| {
                        knob(ui, "Shape", &p.sweep_shape, setter);
                        knob(ui, "Skew", &p.sweep_skew, setter);
                        knob(ui, "Bias", &p.sweep_bias, setter);
                        knob(ui, "Jitter", &p.sweep_jitter, setter);
                    });
                });
            });
        });
    })
}

/// The preset list, as a dropdown that never shows a selection.
///
/// Nothing selected, ever, for the reason the Lab's own "Start from" gives: a box claiming
/// a preset is loaded could contradict itself the moment a knob moved, and these are
/// starting points rather than states the plugin is in.
/// The picker, showing the loaded preset for as long as the patch is still that preset.
///
/// `showing` is read back through [`Preset::still_applies`] rather than trusted, so the
/// name disappears the moment any control the preset set is moved. Clearing it on an edit
/// needs no hook in the knobs: the check is a comparison, and the picker is redrawn every
/// frame anyway.
fn preset_row(
    ui: &mut egui::Ui,
    p: &ModulationParams,
    setter: &ParamSetter,
    showing: &mut Option<usize>,
) {
    if showing.is_some_and(|i| !PRESETS[i].still_applies(p)) {
        *showing = None;
    }

    ui.label("Presets");
    egui::ComboBox::from_id_salt("modulation-presets")
        .selected_text(showing.map_or("", |i| PRESETS[i].name))
        .width(180.0)
        .show_ui(ui, |ui| {
            for (i, preset) in PRESETS.iter().enumerate() {
                if ui
                    .selectable_label(*showing == Some(i), preset.name)
                    .on_hover_text(preset.note)
                    .clicked()
                {
                    preset.apply(p, setter);
                    *showing = Some(i);
                }
            }
        });
}

pub fn create(params: Arc<ModulationParams>) -> Option<EguiEditor<ModulationApp>> {
    create_egui_editor(
        params.editor_state.clone(),
        RepaintNotifier::new(),
        EguiNiceSettings::default().with_resize_hint(
            nice_plug::prelude::ResizeHint::resizable()
                .with_min_logical_size(LogicalSize::new(MIN_SIZE.x, MIN_SIZE.y)),
        ),
        ModulationApp {
            params,
            gui: None,
            preset: None,
        },
    )
}
