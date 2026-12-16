//! The Dual Delay front end: two delay lines, a medium and a sweep.
//!
//! What it is and why it is shaped this way: `docs/applications/delay.md`.
//!
//! A chain over [`StereoDelay`] rather than a view of [`dsp_core::Engine`]. It was an engine
//! view, and the argument for that was one preset: `Circulating Delay` ran entirely on the
//! FDN with the stereo delay silent, so a front end built on `StereoDelay` alone could not
//! play it. Issue #25 then measured the thing properly and found the layout was reachable on
//! one line all along. With that, nothing a delay is asked to do needs a network, and
//! carrying one it could never use cost this front end forty parameters it held at their
//! defaults and never showed. ADR-0062.
//!
//! **The taps left too, and they took half the plugin with them.** A tap is a read on each
//! line, so every tap already existed twice — and at full Spread the two channels put tap
//! `k` in the same place in the image while still reading it at their own times. Two lines
//! and a tap grid are therefore not two features sharing a panel; they are one mechanism
//! asked to mean two things, and the moment the times differ the grid smears. The taps are
//! now the Multitap Delay, over a single line where the layout is unambiguous, and what is
//! left here is the thing two lines are for. ADR-0063.
//!
//! So this front end has no Range either. One logarithmic sweep from a flange to two seconds
//! replaces the four-position picker, which means a time is a number of milliseconds rather
//! than a fraction of whichever range was loaded — and a preset can state the figure it
//! means. `MAX_TIME_MS` is the one fact the allocation, the taper and the presets share.
//!
//! The resolve is [`delay_setting`], and the mapping it builds lives in `dsp-core` rather
//! than here: [`DelaySetting`] is what [`dsp_core::Settings::apply_to`] uses too, so what a
//! delay time means is one fact and not two (ADR-0044).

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
    choice, chrome, knob, knob_enabled, knob_linked, knob_switched, knobs, picker, scope, section,
    sweep_picture, title, SweepVoice, Trace, KNOB_CELL_HEIGHT, KNOB_WIDTH,
};
use crate::params::GAIN_SMOOTH_MS;
use crate::units::{
    format_ms, host_tempo, parse_leading_f32, set_host_tempo, ChannelMode, Medium, TempoDivision,
    DEFAULT_TEMPO,
};
use crate::VENDOR_NAME;
use dsp_core::controls::character::Flavour;
use dsp_core::controls::delay::DelaySetting;
use dsp_core::dynamics::follower::Dynamics;
use dsp_core::instrument::engine::{BUTTERWORTH_Q, POST_HP_MIN_HZ, POST_LP_MAX_HZ};
use dsp_core::{Biquad, DenormalGuard, ModMapping, StereoDelay};

/// The name on the panel and the name the host lists, which are one fact.
const TITLE: &str = "BitShop Dual Delay";

/// How small the window may be dragged.
pub(crate) const MIN_SIZE: egui::Vec2 = egui::Vec2::new(820.0, 520.0);

const LEVEL_SMOOTH_MS: f32 = 20.0;

/// The longest either line may be set to.
///
/// Two seconds, which is where a delay stops being a delay and becomes a looper. A constant
/// rather than a literal because three things have to agree about it: the taper both time
/// knobs are drawn on, the allocation below, and every preset's stated figure.
pub(crate) const MAX_TIME_MS: f32 = 2_000.0;

/// The shortest, which is a flange rather than a delay.
pub(crate) const MIN_TIME_MS: f32 = 0.1;

/// How much of the knob's travel the short end gets.
///
/// Negative widens the start of the range. At this value the knob's midpoint lands near
/// forty milliseconds — between a chorus and a slap, which is where a delay control spends
/// most of its life — and the flange times sit in the first third rather than in the first
/// percent. The cost of one knob covering four decades is that the short end is tighter than
/// a dedicated Flange range was; that was the trade removing the range picker bought.
const TIME_SKEW: f32 = -2.5;

/// Delay-line allocation bound, in seconds.
///
/// Not the crate's [`crate::MAX_DELAY_SECS`], which sizes the Lab's line: here the output tap
/// sits at the time *plus* the offset, and the offset is a share of the time reaching one, so
/// the longest read is twice [`MAX_TIME_MS`] with the sweep's own excursion on top. The delay
/// clamps a read it cannot serve rather than failing, so getting this wrong is silent — the
/// offset would simply stop moving once it reached the end of the line.
const MAX_DELAY_SECS: f32 = 2.0 * MAX_TIME_MS / 1000.0 + 0.5;

/// The widest sweep the Depth control will ask for, whatever the times are.
///
/// Past this a "modulated delay" is a delay being dragged around. It is a ceiling and not
/// the depth: the real one is [`sweep_ceiling_ms`], which is usually smaller.
const MAX_SWEEP_MS: f32 = 60.0;

/// How much of the shorter line's own time the sweep may use.
///
/// At most one half, so the deepest swing leaves the read pointer at half the resting time
/// rather than near zero: the oscillator's excursion stays bounded by the depth whatever the
/// bias is set to, which makes this a floor and not a hope.
const SWEEP_SHARE: f32 = 0.5;

/// How the sweep reaches the delay time.
///
/// Linear, which is what [`StereoDelay`] defaults to and therefore what is actually played.
/// The clock mapping is the bucket-brigade one and it belongs with the Analog device —
/// a BBD sweeps by its clock and the reciprocal is the whole difference — but wiring the
/// device to the mapping changes what an existing patch sounds like, so it wants a
/// measurement before it happens rather than after. Named here so the picture and the audio
/// cannot drift apart; `the_picture_draws_the_mapping_the_delay_plays` holds them together.
const SWEEP_MAPPING: ModMapping = ModMapping::Linear;

/// The window this front end opens at, for `cargo xtask render` and the glyph test, which
/// need a size without building a window to ask one.
pub fn size() -> (u32, u32) {
    crate::headless::FrontEnd::Delay.measured_size()
}

/// How wide the sweep picture is drawn, and how tall.
/// Wide enough that the bottom row of the panel reaches the same width as the three sections
/// above it, and exactly two knob cells tall.
///
/// The height is not a look: the picture sits over one row of knobs and beside a column of
/// three, so at two cells the two columns end level and the section needs no packing to
/// square itself off.
const SCOPE_SIZE: egui::Vec2 = egui::Vec2::new(7.0 * KNOB_WIDTH, 2.0 * KNOB_CELL_HEIGHT);

/// The gap between the picture and the knobs under it, so they are not hard against it.
const SCOPE_KNOB_GAP: f32 = 6.0;

/// How wide the preset menu is drawn, so the longest name does not set the header's width.
const PRESET_MENU_WIDTH: f32 = 4.0 * KNOB_WIDTH;

#[derive(Params)]
pub struct DelayParams {
    pub editor_state: Arc<EguiEditorState>,

    /// What the two lines are fed. The dry path is untouched by it: the mode is a statement
    /// about the delay's input, not about the plugin's.
    #[id = "input"]
    pub input: EnumParam<ChannelMode>,

    // ---- The two lines ----
    #[id = "dtimel"]
    pub time_l: FloatParam,
    #[id = "dtimer"]
    pub time_r: FloatParam,
    #[id = "dsync"]
    pub sync: BoolParam,
    #[id = "ddivl"]
    pub div_l: EnumParam<TempoDivision>,
    #[id = "ddivr"]
    pub div_r: EnumParam<TempoDivision>,
    #[id = "doffl"]
    pub offset_l: FloatParam,
    #[id = "doffr"]
    pub offset_r: FloatParam,
    #[id = "dfb"]
    pub feedback: FloatParam,
    #[id = "dfbr"]
    pub feedback_r: FloatParam,
    #[id = "dfblink"]
    pub fb_link: BoolParam,
    /// How much of the right line is written into the left.
    #[id = "dcross"]
    pub cross_l: FloatParam,
    /// How much of the left line is written into the right.
    #[id = "dcrossr"]
    pub cross_r: FloatParam,
    #[id = "dcflink"]
    pub cf_link: BoolParam,
    #[id = "ddamp"]
    pub damping: FloatParam,
    #[id = "ddiff"]
    pub diffusion: FloatParam,

    // ---- The medium ----
    #[id = "dchar"]
    pub character: FloatParam,
    #[id = "dflav"]
    pub device: EnumParam<Medium>,

    // ---- The sweep ----
    #[id = "moddepth"]
    pub mod_depth: FloatParam,
    #[id = "modrate"]
    pub mod_rate: FloatParam,
    #[id = "modphase"]
    pub mod_stereo_phase: FloatParam,
    /// The shape as a position on one axis, not a named choice.
    ///
    /// A new id rather than the old `modshape`: that one held an enum, and a host restoring
    /// a stored variant into a float would be restoring a number that never meant this.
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

    /// The host's tempo, shared back so the panel reads the same one `process` played.
    #[persist = "tempo"]
    pub tempo: Arc<AtomicU32>,

    /// The left line's resolved time in milliseconds, for its offset's readout.
    ///
    /// An offset is a share of its own line's time, and a share is not a number anyone can
    /// act on: "thirty percent" says nothing about whether the two sides interleave. The
    /// readout therefore prints the milliseconds it comes to — and a formatter is a closure
    /// with no parameters to read, so the resolved time has to reach it some other way.
    ///
    /// Written by the panel and by `process`, read by nothing else. The resolve takes its
    /// times from the controls, which is the rule ADR-0062 records paying to learn.
    #[persist = "timel"]
    pub time_state_l: Arc<AtomicU32>,
    #[persist = "timer"]
    pub time_state_r: Arc<AtomicU32>,
}

/// A time control: milliseconds on a logarithmic taper.
///
/// Milliseconds rather than a normalised position the Range picker used to map. A preset can
/// then state the figure it means, a host shows the figure a musician would say out loud,
/// and `norm_from_ms` — a conversion that existed only to undo this one — is gone with it.
fn time_param(name: &'static str, default_ms: f32) -> FloatParam {
    FloatParam::new(
        name,
        default_ms,
        FloatRange::Skewed {
            min: MIN_TIME_MS,
            max: MAX_TIME_MS,
            factor: FloatRange::skew_factor(TIME_SKEW),
        },
    )
    .with_value_to_string(Arc::new(format_ms))
    .with_string_to_value(Arc::new(parse_leading_f32))
}

/// An offset control, reading in the milliseconds it comes to as well as the share it is.
fn offset_param(name: &'static str, time: Arc<AtomicU32>) -> FloatParam {
    FloatParam::new(name, 0.0, FloatRange::Linear { min: 0.0, max: 1.0 }).with_value_to_string(
        Arc::new(move |share| {
            let ms = f32::from_bits(time.load(Ordering::Relaxed));
            // A percentage alone. The field is narrow and the milliseconds it used to carry
            // beside it were the one number already shown on the knob above.
            let _ = ms;
            format!("{:.0} %", share * 100.0)
        }),
    )
}

fn crossfeed_param(name: &'static str) -> FloatParam {
    FloatParam::new(name, 0.0, FloatRange::Linear { min: 0.0, max: 1.0 })
        .with_unit(" %")
        .with_value_to_string(formatters::v2s_f32_percentage(1))
        .with_string_to_value(formatters::s2v_f32_percentage())
}

fn feedback_param(name: &'static str) -> FloatParam {
    FloatParam::new(name, 0.35, FloatRange::Linear { min: 0.0, max: 1.5 })
        .with_unit(" %")
        .with_value_to_string(formatters::v2s_f32_percentage(1))
        .with_string_to_value(formatters::s2v_f32_percentage())
}

impl DelayParams {
    pub fn new(time_state_l: Arc<AtomicU32>, time_state_r: Arc<AtomicU32>) -> Self {
        Self {
            editor_state: default_state(),

            input: EnumParam::new("Delay Input", ChannelMode::MonoToStereo),

            time_l: time_param("Delay Time L", 350.0),
            time_r: time_param("Delay Time R", 525.0),

            sync: BoolParam::new("Delay Sync", false),
            div_l: EnumParam::new("Delay Div L", TempoDivision::Eighth),
            div_r: EnumParam::new("Delay Div R", TempoDivision::QuarterDotted),

            // A fraction of that channel's own time rather than a time in ms, so the
            // interleave survives a tempo change. The offset sits outside the loop, so the
            // repeat spacing is unchanged: a ping-pong pattern with no cross-feed.
            offset_l: offset_param("Delay Offset L", Arc::clone(&time_state_l)),
            offset_r: offset_param("Delay Offset R", Arc::clone(&time_state_r)),

            feedback: feedback_param("Delay Feedback"),
            feedback_r: feedback_param("Delay Feedback R"),
            // Defaults on, so a patch that says nothing has one decay.
            fb_link: BoolParam::new("Feedback Link R to L", true),

            cross_l: crossfeed_param("Delay Cross-feed"),
            cross_r: crossfeed_param("Delay Cross-feed R"),
            // Defaults on, so a patch that says nothing has one cross-feed: the asymmetric
            // pair is the new reach, not the new normal.
            cf_link: BoolParam::new("Cross-feed Link R to L", true),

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

            // In the loop each repeat passes the blocks again, so grain and distortion
            // build as the echo dies; measured at +3.18 dB of accumulated quantisation
            // noise by repeat 6 against a post quantiser's +0.04 dB.

            // A share of whatever the live times allow, not milliseconds: one knob cannot be
            // calibrated in milliseconds across four decades of delay time, which is what
            // `sweep_ceiling_ms` works out per block.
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

            mod_stereo_phase: FloatParam::new(
                "Mod Stereo",
                90.0,
                FloatRange::Linear {
                    min: 0.0,
                    max: 180.0,
                },
            )
            .with_unit(" deg")
            .with_value_to_string(formatters::v2s_f32_rounded(0)),

            mod_shape: FloatParam::new(
                "Mod Shape",
                0.0,
                FloatRange::Linear {
                    min: -1.0,
                    max: 1.0,
                },
            )
            .with_value_to_string(Arc::new(shape_name)),

            mod_skew: FloatParam::new(
                "Mod Skew",
                0.0,
                FloatRange::Linear {
                    min: -1.0,
                    max: 1.0,
                },
            )
            .with_value_to_string(formatters::v2s_f32_rounded(2)),

            mod_bias: FloatParam::new(
                "Mod Bias",
                0.0,
                FloatRange::Linear {
                    min: -1.0,
                    max: 1.0,
                },
            )
            .with_value_to_string(formatters::v2s_f32_rounded(2)),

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
            time_state_l,
            time_state_r,
        }
    }
}

/// What to call a position on the shape axis.
///
/// The three names are landmarks on one control rather than a list it steps through, so a
/// position between two of them is named for the nearer and marked as being on the way.
pub(crate) fn shape_name(axis: f32) -> String {
    let (name, at) = if axis < -0.5 {
        ("Triangle", -1.0)
    } else if axis > 0.5 {
        ("Square", 1.0)
    } else {
        ("Sine", 0.0)
    };
    if (axis - at).abs() < 1e-3 {
        name.to_string()
    } else {
        format!("{name} {axis:+.2}")
    }
}

/// The widest sweep the two live times can take, in milliseconds.
///
/// Keyed on the **shorter** of the two, because a swing that would carry the short line's
/// read pointer through zero is not made safe by the long line having room: the depth is one
/// control over both. The ceiling is capped outright as well, so a two-second delay does not
/// offer a sweep that would drag it half a second either way.
///
/// This is what the Range picker used to answer with a table of four numbers. One rule
/// instead, and a rule that follows the times actually set rather than the band they were
/// chosen from — which is the difference that made the table wrong in the first place, since
/// two lines inside one range can be an order of magnitude apart.
pub(crate) fn sweep_ceiling_ms(time_l: f32, time_r: f32) -> f32 {
    (time_l.min(time_r) * SWEEP_SHARE).min(MAX_SWEEP_MS)
}

/// The right side's feedback, computed so both sides decay at the same rate in time.
///
/// A repeat train at gain `g` and time `t` falls to `g^(T/t)` after `T` seconds, so the two
/// sides share an envelope exactly when `ln(g_l)/t_l == ln(g_r)/t_r` — which is this. The
/// consequence is the part worth knowing: **the longer line needs the lower feedback**, since
/// it gets fewer repeats per second and so has to lose more in each one. That is the opposite
/// of what a linked pair of knobs suggests, and the reason this is computed rather than
/// dialled.
///
/// It is an equal *decay*, not an equal number of repeats: the long side still gets fewer,
/// and that is the point of running two.
///
/// Feedback at or past unity is left alone. There the train does not decay, there is no rate
/// to match, and raising the other side to match would turn one runaway into two.
pub(crate) fn linked_feedback(g_l: f32, time_l: f32, time_r: f32, max: f32) -> f32 {
    if g_l <= 0.0 || g_l >= 1.0 || time_l <= 0.0 || time_r <= 0.0 {
        return g_l;
    }
    g_l.powf(time_r / time_l).clamp(0.0, max)
}

/// Every setting this panel holds, as the one thing `dsp-core` applies.
///
/// The two sides become two values, the two links become two more, and the sweep's share
/// becomes the milliseconds the live times allow. What it returns is applied by `dsp-core`,
/// not here — see the module header.
pub fn delay_setting(p: &DelayParams) -> DelaySetting {
    let (time_l, time_r) = resolved_times(p, host_tempo(&p.tempo));

    let fb_l = p.feedback.value();
    let fb_r = if p.fb_link.value() {
        linked_feedback(fb_l, time_l, time_r, p.feedback_r.preview_plain(1.0))
    } else {
        p.feedback_r.value()
    };

    let channels = p.input.value().to_core();

    DelaySetting {
        time_ms: (time_l, time_r),
        offset: (p.offset_l.value(), p.offset_r.value()),
        feedback: (fb_l, fb_r),
        // The mode is a promise about independence, so it is the one thing allowed to
        // overrule a cross-feed someone dialled in.
        crossfeed: if channels.isolate_sides() {
            (0.0, 0.0)
        } else {
            let l = p.cross_l.value();
            (
                l,
                if p.cf_link.value() {
                    l
                } else {
                    p.cross_r.value()
                },
            )
        },
        damping_hz: p.damping.value(),
        diffusion: p.diffusion.value(),
        // Clean is the absence of a medium, so it reaches a clean path through an amount of
        // zero rather than through a set of blocks of its own.
        flavour: p.device.value().to_core().unwrap_or(Flavour::Digital),
        character: match p.device.value().to_core() {
            Some(_) => p.character.value(),
            None => 0.0,
        },
        // Always inside the loop. Outside it the blocks colour the summed output once, so
        // every repeat is coloured identically — which is not what a medium does to a train
        // of repeats, and not what anyone reached for this plugin to hear.
        character_in_loop: true,
        mod_depth_ms: p.mod_depth.value() * sweep_ceiling_ms(time_l, time_r),
        mod_rate_hz: p.mod_rate.value(),
        mod_skew: p.mod_skew.value(),
        mod_shape_axis: p.mod_shape.value(),
        mod_bias: p.mod_bias.value(),
        mod_jitter: p.mod_jitter.value(),
        mod_stereo_phase_turns: p.mod_stereo_phase.value() / 360.0,
        // One tap, where the delay has always read. The grid is the Multitap Delay's.
        ..DelaySetting::default()
    }
}

/// Where the two lines rest, in milliseconds, whichever control is deciding.
fn resolved_times(p: &DelayParams, bpm: f32) -> (f32, f32) {
    if p.sync.value() {
        (p.div_l.value().time_ms(bpm), p.div_r.value().time_ms(bpm))
    } else {
        (p.time_l.value(), p.time_r.value())
    }
}

/// Publish the resolved times for the two offset readouts.
///
/// Called by the panel and by `process`, so a time moved on screen reaches them in the same
/// frame rather than on the next block the audio thread runs.
fn publish_times(p: &DelayParams) {
    let (l, r) = resolved_times(p, host_tempo(&p.tempo));
    p.time_state_l.store(l.to_bits(), Ordering::Relaxed);
    p.time_state_r.store(r.to_bits(), Ordering::Relaxed);
}

impl Default for DelayParams {
    fn default() -> Self {
        Self::new(
            Arc::new(AtomicU32::new(350.0f32.to_bits())),
            Arc::new(AtomicU32::new(525.0f32.to_bits())),
        )
    }
}

pub fn default_state() -> Arc<EguiEditorState> {
    // While a panel is being measured the window size is the number being computed, so it
    // cannot be asked for here. Any size will do then: the editor state does not move a
    // control.
    let (w, h) = if crate::editor::measuring() {
        (MIN_SIZE.x as u32, MIN_SIZE.y as u32)
    } else {
        size()
    };
    EguiEditorState::from_size(LogicalSize::new(w as f64, h as f64), 1.0)
}

pub struct BitShopDelay {
    params: Arc<DelayParams>,
    delay: StereoDelay,
    /// The ducker, keyed on the input and acting on the wet alone.
    duck: Dynamics,
    /// What the lines are fed, which is the input after the channel mode has had it, and the
    /// dry the wet is blended against. Allocated in `activate` and never on the audio thread,
    /// which is `dsp-core`'s contract and holds on this side of it too.
    fed: (Vec<f32>, Vec<f32>),
    dry: (Vec<f32>, Vec<f32>),
    post_hp: [Biquad; 2],
    post_lp: [Biquad; 2],
    post_hp_hz: f32,
    post_lp_hz: f32,
    sample_rate: f32,
}

impl Default for BitShopDelay {
    fn default() -> Self {
        let sample_rate = 44_100.0;
        Self {
            params: Arc::new(DelayParams::default()),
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

impl Plugin for BitShopDelay {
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

    type Editor = EguiEditor<DelayApp>;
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
        // Flush denormals for the duration of the callback and restore the host's MXCSR on
        // the way out. Without this a dying tail costs more than the signal.
        let _denormals = DenormalGuard::new();

        let n = buffer.samples();
        if n > self.dry.0.len() {
            return ProcessStatus::Error("block larger than the negotiated maximum");
        }
        let p = Arc::clone(&self.params);

        // Before `delay_setting`, which reads it back when Sync is on, as the panel does:
        // one tempo, so the drawn time and the played one cannot differ.
        set_host_tempo(
            &p.tempo,
            context.transport().tempo.unwrap_or(DEFAULT_TEMPO as f64) as f32,
        );
        publish_times(&p);

        delay_setting(&p).apply_to(&mut self.delay);

        self.duck.set_amount_db(p.duck_amount.value());
        self.duck.set_threshold_db(p.duck_threshold.value());
        self.duck
            .set_release_ms(p.duck_release.value(), self.sample_rate);

        // Retuned only on a change, because a biquad recomputes five coefficients and a
        // control that is not moving should not pay for that every block. At the ends of
        // their ranges both are stepped over outright, so "off" is off rather than nearly
        // off — `Engine::run` does the same and for the same reason.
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

        // The mode speaks about what feeds the lines, not about the plugin's own input, so
        // the dry above is untouched by it: a mono feed on a stereo source is a choice about
        // the echoes and not about the part of the signal that was never delayed.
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

        let mono_out = channels.mono_out();
        for k in 0..n {
            let (mut wl, mut wr) = (left[k], right[k]);
            if mono_out {
                let mono = (wl + wr) * 0.5;
                wl = mono;
                wr = mono;
            }
            if hp_on {
                wl = self.post_hp[0].process(wl);
                wr = self.post_hp[1].process(wr);
            }
            if lp_on {
                wl = self.post_lp[0].process(wl);
                wr = self.post_lp[1].process(wr);
            }
            // Keyed on the input and acting on the wet alone, so a long repeat can stay long
            // without sitting on top of the next phrase.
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

impl ClapPlugin for BitShopDelay {
    const CLAP_ID: &'static str = "dev.bitshop.delay";
    const CLAP_DESCRIPTION: Option<&'static str> =
        Some("Two delay lines with a shared medium and sweep");
    const CLAP_MANUAL_URL: Option<&'static str> = Some(Self::URL);
    const CLAP_SUPPORT_URL: Option<&'static str> = None;
    const CLAP_FEATURES: &'static [ClapFeature] = &[
        ClapFeature::AudioEffect,
        ClapFeature::Stereo,
        ClapFeature::Delay,
    ];
}

impl Vst3Plugin for BitShopDelay {
    /// Permanent, and never reused: a host keys a saved session on this, so a collision loads
    /// the wrong plugin's state into this one. Unchanged across two reworks, because this is
    /// still the Delay — the taps left for a plugin of their own and the name gained a word,
    /// and neither of those is an identity. A host matches parameters by id, so the controls
    /// that survived keep their values and the rest arrive at their defaults.
    const VST3_CLASS_ID: [u8; 16] = *b"BitShopDelay0001";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] =
        &[Vst3SubCategory::Fx, Vst3SubCategory::Delay];
}

pub struct DelayApp {
    params: Arc<DelayParams>,
    gui: Option<GuiContext>,
    /// Which preset the picker is showing, if the patch is still that preset.
    ///
    /// Editor state rather than a parameter: which preset a patch came from is not something
    /// the host should save or automate, and a reloaded session that shows no name is telling
    /// the truth about a patch it cannot know the origin of.
    preset: Option<usize>,
}

impl NiceEguiApp for DelayApp {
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

/// The panel itself, taking only what it draws from, so it is reachable without a host.
/// See `tremolo::panel` for why `ui` cannot be that entry point.
pub fn panel(
    ui: &mut egui::Ui,
    p: &DelayParams,
    setter: &ParamSetter,
    preset: &mut Option<usize>,
) -> egui::Vec2 {
    publish_times(p);

    chrome(ui, "bitshop-delay", MIN_SIZE, |ui| {
        title(ui, TITLE, |ui| {
            preset_row(ui, p, setter, preset);
            picker(ui, "Input", &p.input, setter);
        });

        ui.vertical(|ui| {
            // Three short sections over two tall ones. The tall pair are the two halves of
            // what this plugin is — the lines, and what sweeps them — and giving them the
            // full height is what lets the picture be big enough to read.
            ui.horizontal_top(|ui| {
                section(ui, "Ducking", None, |ui| {
                    knobs(ui, |ui| {
                        knob(ui, "Duck", &p.duck_amount, setter);
                        // Zero is off, which is why there is no separate switch — and why
                        // the two that serve it are greyed rather than absent.
                        let ducking = p.duck_amount.value() > 0.0;
                        knob_enabled(ui, "Threshold", &p.duck_threshold, setter, ducking);
                        knob_enabled(ui, "Release", &p.duck_release, setter, ducking);
                    });
                });

                // Damping sits here rather than with the lines, because it and Character are
                // the two halves of one question — what dulls a repeat. Damping is the loss
                // coming off the medium and Character is the electronics after it, and the
                // spine already takes the one as an argument to the other, so a panel that
                // put them in different boxes was describing two things where there is one.
                section(ui, "Medium", None, |ui| {
                    ui.horizontal_top(|ui| {
                        choice(ui, "Device", &p.device, setter);
                        ui.vertical(|ui| {
                            knobs(ui, |ui| {
                                knob(ui, "Character", &p.character, setter);
                                knob(ui, "Damping", &p.damping, setter);
                                knob(ui, "Diffusion", &p.diffusion, setter);
                            });
                        });
                    });
                });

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
                section(ui, "Delay Lines", None, |ui| {
                    knobs(ui, |ui| {
                        // Sync sits in each cell because it speaks about that knob: on, the
                        // division drives the side and the ms knob is not in the path at
                        // all. One switch over two cells would put the cause a column from
                        // the effect.
                        knob_switched(ui, "Time L", &p.time_l, &p.div_l, &p.sync, setter);
                        // No link holding the right at the left: this plugin is the two
                        // times, and the patch that wants one is the Multitap, which holds
                        // one by construction (ADR-0063). A preset that wants the sides
                        // together states the same figure twice.
                        knob_switched(ui, "Time R", &p.time_r, &p.div_r, &p.sync, setter);
                    });
                    knobs(ui, |ui| {
                        knob(ui, "Offset L", &p.offset_l, setter);
                        knob(ui, "Offset R", &p.offset_r, setter);
                    });
                    knobs(ui, |ui| {
                        knob(ui, "Feedback", &p.feedback, setter);
                        // Linked, the right side is computed from the ratio of the two times
                        // rather than copied, so the two decay together. Greyed for the same
                        // reason Time R is: it is a readout then, not a control.
                        knob_linked(ui, "Fb R", &p.feedback_r, &p.fb_link, setter);
                    });
                    knobs(ui, |ui| {
                        // Cross-feed is what the mode is allowed to overrule, so it says so
                        // rather than sitting there apparently in charge.
                        let coupled = !p.input.value().to_core().isolate_sides();
                        knob_enabled(ui, "Cross L", &p.cross_l, setter, coupled);
                        // The sides need not agree: at full left and none right the left
                        // keeps its own train and the right only echoes it, which no single
                        // cross-feed reaches (ADR-0064).
                        if coupled {
                            knob_linked(ui, "Cross R", &p.cross_r, &p.cf_link, setter);
                        } else {
                            // The mode has overruled both, so neither the dial nor the link
                            // it carries is in charge of anything.
                            knob_enabled(ui, "Cross R", &p.cross_r, setter, false);
                        }
                    });
                });

                // One section, not two. The picture and the knobs under it are the same
                // subject: the knobs say what the sweep's shape is and the picture says what
                // that looks like, and a frame between them made the picture read as a
                // readout belonging to nothing in particular.
                section(ui, "Modulation", None, |ui| {
                    // The three that say how far and how fast stand beside the picture they
                    // describe; the four that shape the curve run underneath it, as
                    // Modulation lays the same four out. Grouping by what a control does
                    // rather than by how many fit on a line.
                    ui.horizontal_top(|ui| {
                        ui.vertical(|ui| {
                            knob(ui, "Depth", &p.mod_depth, setter);
                            knob(ui, "Rate", &p.mod_rate, setter);
                            knob(ui, "Stereo", &p.mod_stereo_phase, setter);
                        });
                        ui.vertical(|ui| {
                            sweep_view(ui, p);
                            ui.add_space(SCOPE_KNOB_GAP);
                            centred_knobs(ui, 4, |ui| {
                                knob(ui, "Shape", &p.mod_shape, setter);
                                knob(ui, "Skew", &p.mod_skew, setter);
                                knob(ui, "Bias", &p.mod_bias, setter);
                                knob(ui, "Jitter", &p.mod_jitter, setter);
                            });
                        });
                    });
                });
            });
        });
    })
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

/// The picture: what the sweep does to each line, in milliseconds about where it rests.
///
/// Deviation rather than absolute time, because the two lines may rest an order of magnitude
/// apart and no absolute window holds both. `editor::sweep` carries the whole of that
/// argument — it is also what makes the difference between the two mappings visible, for
/// when the device is allowed to choose one.
fn sweep_view(ui: &mut egui::Ui, p: &DelayParams) {
    let (time_l, time_r) = resolved_times(p, host_tempo(&p.tempo));
    let depth = p.mod_depth.value() * sweep_ceiling_ms(time_l, time_r);

    let picture = sweep_picture(
        &[
            SweepVoice {
                centre_ms: time_l,
                depth_scale: 1.0,
                phase_turns: 0.0,
            },
            SweepVoice {
                centre_ms: time_r,
                depth_scale: 1.0,
                phase_turns: p.mod_stereo_phase.value() / 360.0,
            },
        ],
        depth,
        p.mod_rate.value(),
        p.mod_shape.value(),
        p.mod_skew.value(),
        p.mod_bias.value(),
        p.mod_jitter.value(),
        SWEEP_MAPPING,
    );

    let traces: Vec<Trace<'_>> = picture
        .rows
        .iter()
        .enumerate()
        .map(|(i, points)| Trace {
            points,
            // The left line is the subject and the right is context, so it fades rather than
            // competes — which is also true of the sound, since the right side is the left
            // side's relationship in every patch where the two are linked.
            weight: 1.0 - 0.35 * i as f32,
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

/// The picker, showing the loaded preset for as long as the patch is still that preset.
///
/// `showing` is read back through [`Preset::still_applies`] rather than trusted, so the name
/// disappears the moment any control the preset set is moved. Clearing it on an edit needs no
/// hook in the knobs: the check is a comparison, and the picker is redrawn every frame.
fn preset_row(
    ui: &mut egui::Ui,
    p: &DelayParams,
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
    egui::ComboBox::from_id_salt("bitshop-delay-presets")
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

pub fn create(params: Arc<DelayParams>) -> Option<EguiEditor<DelayApp>> {
    create_egui_editor(
        params.editor_state.clone(),
        RepaintNotifier::new(),
        EguiNiceSettings::default().with_resize_hint(
            nice_plug::prelude::ResizeHint::resizable()
                .with_min_logical_size(LogicalSize::new(MIN_SIZE.x, MIN_SIZE.y)),
        ),
        DelayApp {
            params,
            gui: None,
            preset: None,
        },
    )
}
