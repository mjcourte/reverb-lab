//! The Multitap Delay front end: one line, read from four places.
//!
//! What it is and why it is shaped this way: `README.md`.
//!
//! **One line, and that is the whole of why this is its own plugin.** A tap is a read on
//! each of the stereo delay's lines, so every tap already exists twice — and at full Spread
//! the two channels put tap `k` in the same place in the image while still reading it at
//! their own times. Two independent times and a tap grid are therefore one mechanism asked
//! to mean two things: the moment the times differ, every tap arrives twice from one point
//! and the layout smears. A pattern of arrivals is only a pattern if the arrivals are where
//! they were put, so here there is one time and the grid is unambiguous. The two-time half
//! is the Dual Delay. See `../README.md`.
//!
//! With the ambiguity gone the grid can say everything a [`Tap`] has, which is six things
//! and not four. `depth_scale` and `phase_turns` give each pickup its own excursion and its
//! own place in the oscillator's cycle — which is what a tri-chorus *is*, three voices at a
//! third of a turn each with its own depth trimmer — and they have been public on `Tap`
//! since R74 with no panel reaching them. They fit now because the two time knobs this
//! front end does not have left room for two rows that it does.
//!
//! **Spacing is signed, and the negative half is the reason the grid exists at all.**
//! Forwards the taps fill the time after the first repeat: a train. Backwards they fill the
//! time before it, so the base read is the *end* of the figure and the lap repeats the
//! pattern rather than averaging it into a wash. That is the PCM70's Circular Delays, which
//! was thought to need a feedback network until issue #25 measured it and found one line
//! with the loop as the whole cluster. [`TapSpine`]'s three axes cannot describe it — its
//! gains fall monotonically from unity and its pans are a fixed alternation — so a layout
//! needs a grid, and that is what this is.
//!
//! [`TapSpine`]: dsp_core::primitives::multitap::TapSpine
//!
//! The resolve is [`multitap_setting`], and the mapping it builds lives in `dsp-core` rather
//! than here: [`DelaySetting`] is what [`dsp_core::Settings::apply_to`] uses too, so what a
//! delay time means is one fact and not two (`dsp-core/src/instrument/README.md`).

mod presets;
#[cfg(test)]
mod tests;

pub use presets::{Preset, PRESETS};

use nice_plug::context::gui::GuiContext;
use nice_plug::editor::dpi::LogicalSize;
use nice_plug::prelude::*;
use nice_plug_egui::{
    baseview, create_egui_editor, EguiEditor, EguiEditorState, EguiNiceSettings, Frame,
    NiceEguiApp, RepaintNotifier,
};
use std::num::NonZeroU32;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;

use crate::editor::{
    choice, chrome, grid_row, knob, knob_enabled, knob_switched, knobs, picker, scope, section,
    sweep_picture, title, user_bank_row, SweepVoice, Trace, UserBank, KNOB_CELL_HEIGHT, KNOB_WIDTH,
};
use crate::params::GAIN_SMOOTH_MS;
use crate::units::{
    format_ms, host_tempo, parse_leading_f32, set_host_tempo, InputMode, Medium, TempoDivision,
    DEFAULT_TEMPO,
};
use crate::VENDOR_NAME;
use dsp_core::controls::character::Flavour;
use dsp_core::controls::delay::DelaySetting;
use dsp_core::dynamics::follower::Dynamics;
use dsp_core::instrument::engine::{BUTTERWORTH_Q, POST_HP_MIN_HZ, POST_LP_MAX_HZ};
use dsp_core::primitives::multitap::{Tap, MAX_TAPS};
use dsp_core::{Biquad, DenormalGuard, ModMapping, StereoDelay};

/// The name on the panel and the name the host lists, which are one fact.
const TITLE: &str = "BitShop Multitap Delay";

/// How small the window may be dragged. Below this the grid starts to clip.
pub(crate) const MIN_SIZE: egui::Vec2 = egui::Vec2::new(900.0, 560.0);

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
/// top of that — so the longest read is `(2 + MAX_SPACING)` times [`MAX_TIME_MS`], with the
/// sweep's own excursion after it. The delay clamps a read it cannot serve rather than
/// failing, so getting this wrong is silent: the furthest tap would quietly collapse onto
/// the end of the line and sound like a tap that had stopped moving.
pub(crate) const MAX_DELAY_SECS: f32 = (2.0 + MAX_SPACING) * MAX_TIME_MS / 1000.0 + 0.5;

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
const SWEEP_MAPPING: ModMapping = ModMapping::Linear;

/// The window this front end opens at, for `cargo xtask render` and the glyph test.
pub fn size() -> (u32, u32) {
    crate::headless::FrontEnd::Multitap.measured_size()
}

/// How wide the sweep picture is drawn, and how tall.
const SCOPE_SIZE: egui::Vec2 = egui::Vec2::new(4.0 * KNOB_WIDTH, 2.0 * KNOB_CELL_HEIGHT);

/// The gap between the picture and the knobs under it.
pub(crate) const SCOPE_KNOB_GAP: f32 = 6.0;

/// How wide the preset menu is drawn, so the longest name does not set the header's width.
const PRESET_MENU_WIDTH: f32 = 4.0 * KNOB_WIDTH;

/// One tap engine: a line, the grid that reads it, the medium it runs through and the
/// sweep over it.
///
/// Split out so the Mega Delay can hold two (`../README.md`). Everything a second engine would
/// need its own copy of is here; everything the plugin has one of — the input mode, the
/// ducker, the output stage — stays outside.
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
    /// spacing readouts — all of which are closures with no parameters to read. See the
    /// Dual Delay's own note for why the *resolve* does not touch this.
    #[persist = "timems"]
    pub time_state: Arc<AtomicU32>,

    /// Which unit the spacing dials read in: 0 the multiple, 1 the milliseconds.
    ///
    /// A view and not a parameter, so it is persisted rather than exposed: a host has no
    /// business automating which of two spellings of one number is on screen, and a
    /// `BoolParam` here would put it in every automation list and every preset.
    ///
    /// It is read by the spacing formatters, which are closures with no parameters of
    /// their own, exactly as `time_state` is. Both dial bounds used to be printed in both
    /// units at once, which wrapped the readout onto two lines and truncated the value.
    #[persist = "tapunit"]
    pub unit_state: Arc<AtomicU32>,
}

/// The medium an engine runs through: which device, and how much of it.
///
/// Its own group rather than part of [`TapEngine`] because the Mega Delay has **one** of
/// these across its two engines. The obstruction that splits the engines is about tap
/// times — a grid needs its own time or its image smears — and says nothing about what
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
/// control for routing a tap elsewhere would have nowhere to point. The general case — tap
/// `j` of line `i` feeding every line — is the network's input matrix, which is the reverb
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
/// last live tap is — and a tap counts as live if it is heard *or* if it feeds the loop,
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
        // One is the depth the delay was given, which is what every tap used to get.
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
        // be dialled in from nothing — the rule `modulation::presets::OFF` follows too.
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
fn publish_time(p: &MultitapParams) {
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
        // Always inside the loop. Outside it the blocks colour the summed output once, so
        // every repeat is coloured identically — which is not what a medium does to a train
        // of repeats, and not what anyone reached for this plugin to hear.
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

pub fn default_state() -> Arc<EguiEditorState> {
    let (w, h) = if crate::editor::measuring() {
        (MIN_SIZE.x as u32, MIN_SIZE.y as u32)
    } else {
        size()
    };
    EguiEditorState::from_size(LogicalSize::new(w as f64, h as f64), 1.0)
}

pub struct BitShopMultitap {
    params: Arc<MultitapParams>,
    delay: StereoDelay,
    duck: Dynamics,
    fed: (Vec<f32>, Vec<f32>),
    dry: (Vec<f32>, Vec<f32>),
    post_hp: [Biquad; 2],
    post_lp: [Biquad; 2],
    post_hp_hz: f32,
    post_lp_hz: f32,
    sample_rate: f32,
}

impl Default for BitShopMultitap {
    fn default() -> Self {
        let sample_rate = 44_100.0;
        Self {
            params: Arc::new(MultitapParams::default()),
            delay: StereoDelay::new(sample_rate, MAX_DELAY_SECS),
            duck: Dynamics::new(sample_rate),
            fed: (Vec::new(), Vec::new()),
            dry: (Vec::new(), Vec::new()),
            post_hp: [Biquad::default(), Biquad::default()],
            post_lp: [Biquad::default(), Biquad::default()],
            post_hp_hz: f32::NAN,
            post_lp_hz: f32::NAN,
            sample_rate,
        }
    }
}

impl Plugin for BitShopMultitap {
    const NAME: &'static str = TITLE;
    const VENDOR: &'static str = VENDOR_NAME;
    const URL: &'static str = env!("CARGO_PKG_HOMEPAGE");
    const EMAIL: &'static str = "noreply@bitshop.dev";
    const VERSION: &'static str = env!("CARGO_PKG_VERSION");

    const AUDIO_IO_LAYOUTS: &'static [AudioIOLayout] = &[AudioIOLayout {
        main_input_channels: NonZeroU32::new(2),
        main_output_channels: NonZeroU32::new(2),
        ..AudioIOLayout::const_default()
    }];

    type Editor = EguiEditor<MultitapApp>;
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
        self.sample_rate = buffer_config.sample_rate;
        self.delay.set_sample_rate(self.sample_rate, MAX_DELAY_SECS);
        self.duck.prepare(self.sample_rate);
        let n = (buffer_config.max_buffer_size as usize).max(1);
        for buf in [
            &mut self.fed.0,
            &mut self.fed.1,
            &mut self.dry.0,
            &mut self.dry.1,
        ] {
            buf.resize(n, 0.0);
        }
        true
    }

    fn reset(&mut self) {
        self.delay.clear();
        self.duck.reset();
        for f in self.post_hp.iter_mut().chain(self.post_lp.iter_mut()) {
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

        set_host_tempo(
            &p.tempo,
            context.transport().tempo.unwrap_or(DEFAULT_TEMPO as f64) as f32,
        );
        publish_time(&p);

        multitap_setting(&p).apply_to(&mut self.delay);

        self.duck.set_amount_db(p.duck_amount.value());
        self.duck.set_threshold_db(p.duck_threshold.value());
        self.duck
            .set_release_ms(p.duck_release.value(), self.sample_rate);

        let (hp_hz, lp_hz) = (p.post_highpass.value(), p.post_lowpass.value());
        if hp_hz != self.post_hp_hz {
            self.post_hp_hz = hp_hz;
            for f in &mut self.post_hp {
                f.set_highpass(hp_hz, BUTTERWORTH_Q, self.sample_rate);
            }
        }
        if lp_hz != self.post_lp_hz {
            self.post_lp_hz = lp_hz;
            for f in &mut self.post_lp {
                f.set_lowpass(lp_hz, BUTTERWORTH_Q, self.sample_rate);
            }
        }
        let hp_on = hp_hz > POST_HP_MIN_HZ * 1.001;
        let lp_on = lp_hz < POST_LP_MAX_HZ * 0.999;
        if !hp_on {
            for f in &mut self.post_hp {
                f.reset();
            }
        }
        if !lp_on {
            for f in &mut self.post_lp {
                f.reset();
            }
        }

        let channels = p.input.value().to_core();

        let slice = buffer.as_slice();
        let (left, right) = slice.split_at_mut(1);
        let (left, right) = (&mut left[0][..n], &mut right[0][..n]);

        self.dry.0[..n].copy_from_slice(left);
        self.dry.1[..n].copy_from_slice(right);

        if channels.stereo_in() {
            self.fed.0[..n].copy_from_slice(&self.dry.0[..n]);
            self.fed.1[..n].copy_from_slice(&self.dry.1[..n]);
        } else {
            for k in 0..n {
                let mono = (self.dry.0[k] + self.dry.1[k]) * 0.5;
                self.fed.0[k] = mono;
                self.fed.1[k] = mono;
            }
        }

        self.delay
            .process(&self.fed.0[..n], &self.fed.1[..n], left, right);

        for k in 0..n {
            let (mut wl, mut wr) = (left[k], right[k]);
            if hp_on {
                wl = self.post_hp[0].process(wl);
                wr = self.post_hp[1].process(wr);
            }
            if lp_on {
                wl = self.post_lp[0].process(wl);
                wr = self.post_lp[1].process(wr);
            }
            let (wl, wr) = self
                .duck
                .process_sample(wl, wr, self.dry.0[k], self.dry.1[k]);

            let mix = p.mix.smoothed.next();
            let gain = p.output_gain.smoothed.next();
            left[k] = (self.dry.0[k] * (1.0 - mix) + wl * mix) * gain;
            right[k] = (self.dry.1[k] * (1.0 - mix) + wr * mix) * gain;
        }

        ProcessStatus::Normal
    }
}

impl ClapPlugin for BitShopMultitap {
    const CLAP_ID: &'static str = "dev.bitshop.multitap";
    const CLAP_DESCRIPTION: Option<&'static str> =
        Some("One delay line read from four placeable taps");
    const CLAP_MANUAL_URL: Option<&'static str> = Some(Self::URL);
    const CLAP_SUPPORT_URL: Option<&'static str> = None;
    const CLAP_FEATURES: &'static [ClapFeature] = &[
        ClapFeature::AudioEffect,
        ClapFeature::Stereo,
        ClapFeature::Delay,
    ];
}

impl Vst3Plugin for BitShopMultitap {
    /// Permanent, and never reused: a host keys a saved session on this, so a collision
    /// loads the wrong plugin's state into this one. New, because this plugin is new — the
    /// Delay kept its own when the taps left, since it is the one that was there.
    const VST3_CLASS_ID: [u8; 16] = *b"BitShopMultitap0";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] =
        &[Vst3SubCategory::Fx, Vst3SubCategory::Delay];
}

pub struct MultitapApp {
    params: Arc<MultitapParams>,
    gui: Option<GuiContext>,
    preset: Option<usize>,
    /// The player's own presets, which are files rather than a table in the source
    /// and so keep their own listing. Editor state for the same reason `preset` is.
    bank: UserBank,
}

impl NiceEguiApp for MultitapApp {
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
        panel(
            ui,
            &self.params,
            &gui.param_setter(),
            &mut self.preset,
            &mut self.bank,
        );
    }
}

pub fn panel(
    ui: &mut egui::Ui,
    p: &MultitapParams,
    setter: &ParamSetter,
    preset: &mut Option<usize>,
    bank: &mut UserBank,
) -> egui::Vec2 {
    publish_time(p);

    chrome(ui, "bitshop-multitap", MIN_SIZE, |ui| {
        title(ui, TITLE, |ui| {
            preset_row(ui, p, setter, preset);
            user_bank_row(ui, bank, &[p as &dyn Params], &[], setter);
            picker(ui, "Input", &p.input, setter);
        });

        ui.vertical(|ui| {
            ui.horizontal_top(|ui| {
                section(ui, "Ducking", None, |ui| {
                    knobs(ui, |ui| {
                        knob(ui, "Duck", &p.duck_amount, setter);
                        let ducking = p.duck_amount.value() > 0.0;
                        knob_enabled(ui, "Threshold", &p.duck_threshold, setter, ducking);
                        knob_enabled(ui, "Release", &p.duck_release, setter, ducking);
                    });
                });

                engine_medium(ui, &p.medium, setter);

                section(ui, "Output", None, |ui| {
                    knobs(ui, |ui| {
                        knob(ui, "Wet HP", &p.post_highpass, setter);
                        knob(ui, "Wet LP", &p.post_lowpass, setter);
                        knob(ui, "Mix", &p.mix, setter);
                        knob(ui, "Out Gain", &p.output_gain, setter);
                    });
                });
            });

            ui.horizontal_top(|ui| {
                engine_body(ui, &p.engine, &p.sweep, setter, host_tempo(&p.tempo));
            });
        });
    })
}

/// The medium section, which both plugins that own a [`TapEngine`] draw.
pub(crate) fn engine_medium(ui: &mut egui::Ui, m: &TapMedium, setter: &ParamSetter) {
    // Damping and Diffusion are NOT here, which is where this parts company with the
    // other delay panels. They moved to the Line box so the Mega can share one of these
    // across two engines and still let each keep its own tone: `Near and Far` is bright
    // against dark, and that difference is a damping cutoff.
    section(ui, "Medium", None, |ui| {
        ui.horizontal_top(|ui| {
            choice(ui, "Device", &m.device, setter);
            ui.vertical(|ui| {
                knobs(ui, |ui| {
                    knob(ui, "Character", &m.character, setter);
                });
            });
        });
    });
}

/// One engine's line, grid and sweep, drawn the same way wherever the engine lives.
///
/// The Mega Delay draws this twice and the Multitap once, which is what makes the two
/// plugins the same engine rather than the same code typed twice (`../README.md`).
/// One engine's line: the time it rests at, the offset and what comes back.
/// The line's own controls, under whatever the caller wants the box called.
///
/// The title is the caller's because the Mega draws two of these in a column and has to
/// say which engine each belongs to; wrapping them in a second `section` to do that drew
/// a box inside a box with "Engine A" over "Line".
pub(crate) fn engine_line(ui: &mut egui::Ui, title: &str, e: &TapEngine, setter: &ParamSetter) {
    section(ui, title, None, |ui| {
        knobs(ui, |ui| {
            knob_switched(ui, "Time", &e.time, &e.div, &e.sync, setter);
            knob(ui, "Offset", &e.offset, setter);
        });
        knobs(ui, |ui| {
            knob(ui, "Feedback", &e.feedback, setter);
            knob(ui, "Damping", &e.damping, setter);
            knob(ui, "Diffusion", &e.diffusion, setter);
        });
    });

    // A column per tap, a row per thing a tap has — the Modulation front end's
    // voice grid, for the same reason: the layout is the sound here, and four
    // taps described one at a time is the only way to say what it is.
}

/// The unit the spacing row reads in, as two words you click between.
///
/// Not a `steps` row and not a parameter: it changes nothing in the signal path and
/// nothing a preset or a host should carry. It sits directly above the row it governs, so
/// the cause is next to the effect, and it is drawn at the label height the grid rows
/// already use rather than as a control of its own.
fn tap_unit_toggle(ui: &mut egui::Ui, e: &TapEngine) {
    let unit = e.unit_state.load(Ordering::Relaxed);
    grid_row(ui, 0.0, |ui| {
        ui.horizontal(|ui| {
            for (value, text) in [(UNIT_MULTIPLE, "multiple"), (UNIT_MS, "ms")] {
                if ui.selectable_label(unit == value, text).clicked() {
                    e.unit_state.store(value, Ordering::Relaxed);
                }
            }
        });
    });
}

/// One engine's grid, which is the tall one: six rows and a footer.
/// The tap grid, under whatever the caller wants the box called. See [`engine_line`].
pub(crate) fn engine_taps(
    ui: &mut egui::Ui,
    title: &str,
    e: &TapEngine,
    cross: Option<(&str, &str, &TapCross)>,
    setter: &ParamSetter,
) {
    section(ui, title, None, |ui| {
        ui.vertical(|ui| {
            let taps = e.taps();
            // Level is the on switch. There is no Count row, because a count and four
            // levels are two ways of saying one thing and they can disagree: a count of
            // two with the third tap at 80 % drew a knob that was set, lit and silent.
            // What `tap_engine_setting` reads is the same thing this draws.
            let live = live_taps(e);
            let row = |ui: &mut egui::Ui,
                       label: Option<&str>,
                       pick: for<'a> fn(&'a TapRefs<'a>) -> &'a FloatParam| {
                grid_row(ui, 0.0, |ui| {
                    for (i, tap) in taps.iter().enumerate() {
                        let text = label
                            .map(|l| l.to_string())
                            .unwrap_or_else(|| format!("T{}", i + 1));
                        knob_enabled(ui, &text, pick(tap), setter, i < live);
                    }
                });
            };
            // Level first, since it is now the control that decides whether the column
            // under it is live at all.
            row(ui, Some("Level"), |t| t.1);
            tap_unit_toggle(ui, e);
            row(ui, None, |t| t.0);
            row(ui, Some("Pan"), |t| t.2);
            // With a second engine to send to, the one Send becomes a pair and each is
            // named for where it lands. They are shares of one budget, not two gains:
            // raising the far one takes from the near one rather than adding. See
            // `dsp-core/src/primitives/multitap/README.md`.
            match cross {
                Some((near, far, c)) => {
                    row(ui, Some(&format!("Send {near}")), |t| t.3);
                    grid_row(ui, 0.0, |ui| {
                        for (i, send) in c.sends().into_iter().enumerate() {
                            knob_enabled(ui, &format!("Send {far}"), send, setter, i < live);
                        }
                    });
                }
                None => row(ui, Some("Send"), |t| t.3),
            }
            // The two a tap has that the old four-row grid could not fit. They
            // are what turns a train of echoes into three machines fed from one
            // input, which is what a tri-chorus is.
            row(ui, Some("Depth"), |t| t.4);
            row(ui, Some("Phase"), |t| t.5);
            // Under the grid rather than beside the count: it decides whether
            // the row of pans above is heard at all, so it reads as the grid's
            // own footer.
            grid_row(ui, 0.0, |ui| {
                knob(ui, "Spread", &e.tap_spread, setter);
            });
        });
    });
}

/// One engine's sweep, and the picture of it.
pub(crate) fn engine_mod(
    ui: &mut egui::Ui,
    e: &TapEngine,
    s: &TapSweep,
    setter: &ParamSetter,
    bpm: f32,
) {
    section(ui, "Modulation", None, |ui| {
        // Depth and Rate beside the picture they describe, the four that shape
        // the curve underneath it, as the Dual Delay and Modulation lay them
        // out. No Stereo here: the Phase row in the grid is where a tap says
        // where it reads the sweep.
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                knob(ui, "Depth", &s.mod_depth, setter);
                knob(ui, "Rate", &s.mod_rate, setter);
            });
            ui.vertical(|ui| {
                sweep_view(ui, e, s, bpm);
                ui.add_space(SCOPE_KNOB_GAP);
                centred_knobs(ui, 4, |ui| {
                    knob(ui, "Shape", &s.mod_shape, setter);
                    knob(ui, "Skew", &s.mod_skew, setter);
                    knob(ui, "Bias", &s.mod_bias, setter);
                    knob(ui, "Jitter", &s.mod_jitter, setter);
                });
            });
        });
    });
}

/// One engine's line, grid and sweep, laid out the way both plugins want them.
///
/// The short boxes stack in a column beside the grid, which is six rows tall: side by side
/// they left a hole under the short ones as deep as the grid.
pub(crate) fn engine_body(
    ui: &mut egui::Ui,
    e: &TapEngine,
    s: &TapSweep,
    setter: &ParamSetter,
    bpm: f32,
) {
    ui.vertical(|ui| {
        engine_line(ui, "Line", e, setter);
        engine_mod(ui, e, s, setter, bpm);
    });
    engine_taps(ui, "Taps", e, None, setter);
}

/// Centre a row of `n` knobs under the picture above it.
///
/// The row is narrower than the trace, and left-aligned it reads as a row that ran out
/// rather than as a row belonging to the picture.
fn centred_knobs(ui: &mut egui::Ui, n: usize, body: impl FnOnce(&mut egui::Ui)) {
    ui.horizontal(|ui| {
        let slack = SCOPE_SIZE.x - n as f32 * KNOB_WIDTH;
        ui.add_space((slack * 0.5).max(0.0));
        body(ui);
    });
}

/// The picture: what the sweep does to each tap, in milliseconds about where it rests.
///
/// One trace per tap that is heard, because each has its own depth and its own place in the
/// cycle — which is the whole of what the two new rows buy, and the only way to see at a
/// glance whether four voices are spread around the turn or stacked on top of each other.
fn sweep_view(ui: &mut egui::Ui, e: &TapEngine, s: &TapSweep, bpm: f32) {
    let time = engine_time(e, bpm);
    let depth = s.mod_depth.value() * sweep_ceiling_ms(time);
    let live = live_taps(e);

    let voices: Vec<SweepVoice> = e
        .taps()
        .iter()
        .take(live)
        .filter(|(_, level, ..)| level.value() > 0.0)
        .map(|(spacing, _, _, _, depth_scale, phase)| SweepVoice {
            centre_ms: time * (1.0 + spacing.value()),
            depth_scale: depth_scale.value(),
            phase_turns: phase.value(),
        })
        .collect();

    // A pattern with every tap silenced still gets a box, drawn for the base read, rather
    // than a panel that loses a section because a level reached zero.
    let voices = if voices.is_empty() {
        vec![SweepVoice {
            centre_ms: time,
            depth_scale: 1.0,
            phase_turns: 0.0,
        }]
    } else {
        voices
    };

    let picture = sweep_picture(
        &voices,
        depth,
        s.mod_rate.value(),
        s.mod_shape.value(),
        s.mod_skew.value(),
        s.mod_bias.value(),
        s.mod_jitter.value(),
        SWEEP_MAPPING,
    );

    let traces: Vec<Trace<'_>> = picture
        .rows
        .iter()
        .enumerate()
        .map(|(i, points)| Trace {
            points,
            // The first tap is the subject and the rest are context, so they fade rather
            // than compete.
            weight: 1.0 - 0.2 * i as f32,
        })
        .collect();

    scope(
        ui,
        SCOPE_SIZE,
        &traces,
        (-picture.half_ms, picture.half_ms),
        0.0,
        picture.cycle_ms,
        " ms",
    );
}

fn preset_row(
    ui: &mut egui::Ui,
    p: &MultitapParams,
    setter: &ParamSetter,
    showing: &mut Option<usize>,
) {
    if let Some(i) = *showing {
        if !PRESETS[i].still_applies(p) {
            *showing = None;
        }
    }
    let label = showing.map(|i| PRESETS[i].name).unwrap_or("");

    ui.label("Presets");
    egui::ComboBox::from_id_salt("bitshop-multitap-presets")
        .selected_text(label)
        .width(PRESET_MENU_WIDTH)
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

pub fn create(params: Arc<MultitapParams>) -> Option<EguiEditor<MultitapApp>> {
    create_egui_editor(
        params.editor_state.clone(),
        RepaintNotifier::new(),
        EguiNiceSettings::default().with_resize_hint(
            nice_plug::prelude::ResizeHint::resizable()
                .with_min_logical_size(LogicalSize::new(MIN_SIZE.x, MIN_SIZE.y)),
        ),
        MultitapApp {
            params,
            gui: None,
            preset: None,
            bank: UserBank::new("multitap"),
        },
    )
}
