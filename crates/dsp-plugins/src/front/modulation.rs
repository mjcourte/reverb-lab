//! The Modulation front end: chorus, vibrato and flange over one swept delay.
//!
//! One structure and one set of controls, because those three effects *are* one structure:
//! a delay a few milliseconds long, swept, summed against the dry. Vibrato is that at full
//! wet, chorus is it at half, and flange is it with the sweep short and the loop fed back.
//! Nothing here switches between them — the knobs walk from one to the next, which is
//! ADR-0029's preferred shape for a control and the same argument ADR-0028 makes one tier
//! down.
//!
//! **The phaser used to live here and now has its own plugin.** ADR-0056 established that
//! a cascade is a second structure rather than a setting of this one, and carrying both was
//! the consequence. What moved it out is what this panel grew: voices, bias, jitter and a
//! shape axis are a chorus's controls, and a window holding all of that beside a cascade is
//! two instruments sharing a frame. `front::phaser` has the ids, unchanged.
//!
//! **Depth is a share of the time, not a number of milliseconds.** A sweep deeper than the
//! delay it is centred on would ask the read pointer for a negative position, and what the
//! clamp makes of that is a sweep flattened against the end of the line — audible as the
//! movement stopping at one extreme. Expressing depth as a fraction makes that unreachable
//! rather than merely unlikely, and it is the same quantity the clock mapping needs: the
//! fractional clock swing *is* depth over centre, so one control serves the arithmetic of
//! both mappings.
//!
//! **A flavour decides the mapping as well as the blocks.** Analog means a bucket brigade,
//! and a bucket brigade has no read pointer to move — it has a clock, and modulating the
//! clock lands on the delay time as its reciprocal, so the sweep reaches further out than
//! it reaches in. That is not a separate preference from "sounds like a BBD"; it is part of
//! what a BBD is, so it is not a separate control. ADR-0022's rule applied to a mapping:
//! the flavour decides what the amount drives.
//!
//! **Voices are taps, each with its own depth and its own place in the cycle.** Three at a
//! third of a turn is a tri-stereo chorus and two opposed is a Dimension, both out of one
//! rule rather than as named modes. `multitap`'s header has why a per-tap sweep models
//! several machines rather than pickups on one, and why a voice has a depth trim and not a
//! level: no unit ever had a mixer for them.
//!
//! **Spread is the one genuine trade on this panel.** At zero each channel's voices stay on
//! that channel's side, so a stereo input survives and the voices cannot be placed. At one
//! every voice sits where its own pan puts it, for both channels, so the voices spread
//! across the field and the input is summed on the way. A chorus usually wants the second
//! and a stereo source usually wants the first, and no law reaches both — which is why this
//! is a knob and not a decision taken on the user's behalf.
//!
//! No presets: the Chorus, Flange and Dimension presets in the core are `Settings` for
//! `Engine`, and ADR-0053 says they are re-cut per front end rather than re-tagged.
//! Re-cutting needs `PresetId` and `Surface` to say what a preset means for a front end
//! that is a chain over components, which is issue #74.

use nice_plug::context::gui::GuiContext;
use nice_plug::editor::dpi::LogicalSize;
use nice_plug::prelude::*;
use nice_plug_egui::{
    baseview, create_egui_editor, EguiEditor, EguiEditorState, EguiNiceSettings, Frame,
    NiceEguiApp, RepaintNotifier,
};
use std::num::NonZeroU32;
use std::sync::Arc;

use crate::assets;
use crate::editor::{choice, chrome, knob, knobs, scope, section, steps, title, Trace};
use crate::params::GAIN_SMOOTH_MS;
use crate::DelayFlavour;
use crate::VENDOR_NAME;
use dsp_core::controls::character::CharacterSpine;
use dsp_core::instrument::engine::{BUTTERWORTH_Q, POST_HP_MIN_HZ, POST_LP_MAX_HZ};
use dsp_core::primitives::multitap::MAX_TAPS;
use dsp_core::{
    swept_position, Biquad, DenormalGuard, Lfo, LfoShape, ModMapping, StereoDelay, Tap,
};

/// The post filter's own bounds, borrowed from the Lab's so there is one answer in the
/// suite to "how low does a low-cut go". Each reaches a value at which it is off, which is
/// why neither needs a switch beside it.
const HP_MAX_HZ: f32 = 1_000.0;
const LP_MIN_HZ: f32 = 1_000.0;

/// The name on the panel and the name the host lists, which are one fact.
const TITLE: &str = "BitShop Modulation";

/// How small the window may be dragged. Below this the sections start to clip.
const MIN_SIZE: egui::Vec2 = egui::Vec2::new(440.0, 320.0);

/// Longest the sweep's delay line has to be, in seconds.
///
/// The centre reaches 50 ms and the deepest sweep in clock space reaches a multiple of it,
/// so the line is sized for the pair rather than for the time alone.
const MAX_SWEEP_SECS: f32 = 0.4;

/// How long the sweep's dry/wet blend takes to follow the control, in milliseconds.
const MIX_SMOOTH_MS: f32 = 20.0;

/// The deepest sweep, as a share of the centre time.
///
/// Short of one, and the reason is arithmetic rather than taste: in clock space a swing of
/// the whole clock is a pole, and in delay space a sweep as deep as the time it is centred
/// on reaches zero. `CLOCK_SWING_CEILING` is the same bound from the component's side.
const MAX_DEPTH_SHARE: f32 = 0.95;

/// The damping the sweep runs at before a flavour darkens it.
///
/// Open, because this is a modulator and not a delay: what colours the wet path here is the
/// flavour, and a figure below Nyquist with no flavour chosen would be a tone control
/// nobody asked for.
const BASE_DAMPING_HZ: f32 = 20_000.0;

/// The window this front end opens at, for `cargo xtask render` and the glyph test, which
/// need a size without building a window to ask one.
pub fn size() -> (u32, u32) {
    crate::headless::FrontEnd::Modulation.measured_size()
}

#[derive(Params)]
pub struct ModulationParams {
    pub editor_state: Arc<EguiEditorState>,

    #[id = "swtime"]
    pub sweep_time: FloatParam,
    #[id = "swdepth"]
    pub sweep_depth: FloatParam,
    #[id = "swrate"]
    pub sweep_rate: FloatParam,
    // A new id rather than `swshape`, which was an enumeration. The control means
    // something else now — a position on an axis instead of a choice from a table — and a
    // host reading an old session would map the stored index onto the axis and call it a
    // setting. A missing parameter is visible; a misread one is not.
    #[id = "swmorph"]
    pub sweep_shape: FloatParam,
    #[id = "swskew"]
    pub sweep_skew: FloatParam,
    #[id = "swbias"]
    pub sweep_bias: FloatParam,
    #[id = "swjit"]
    pub sweep_jitter: FloatParam,
    #[id = "swphase"]
    pub sweep_stereo_phase: FloatParam,
    #[id = "swfb"]
    pub sweep_feedback: FloatParam,
    #[id = "swmix"]
    pub sweep_mix: FloatParam,

    #[id = "swvoice"]
    pub voices: IntParam,
    #[id = "swv2"]
    pub voice_2_depth: FloatParam,
    #[id = "swv3"]
    pub voice_3_depth: FloatParam,
    #[id = "swv4"]
    pub voice_4_depth: FloatParam,
    #[id = "swsprd"]
    pub spread: FloatParam,

    #[id = "swflav"]
    pub flavour: EnumParam<DelayFlavour>,
    #[id = "swchar"]
    pub character: FloatParam,

    #[id = "swhp"]
    pub high_pass: FloatParam,
    #[id = "swlp"]
    pub low_pass: FloatParam,

    #[id = "outgain"]
    pub output_gain: FloatParam,
}

impl Default for ModulationParams {
    fn default() -> Self {
        Self {
            editor_state: default_state(),

            // Skewed, because the three effects this reaches are crowded into the bottom
            // of the range: a flange is a millisecond or two, a chorus is ten to
            // twenty-five, and everything above that is a doubler.
            sweep_time: FloatParam::new(
                "Sweep Time",
                14.0,
                FloatRange::Skewed {
                    min: 0.5,
                    max: 50.0,
                    factor: FloatRange::skew_factor(-1.5),
                },
            )
            .with_unit(" ms")
            .with_value_to_string(formatters::v2s_f32_rounded(2)),

            // A share of the time rather than a figure in milliseconds, so no setting can
            // ask the read pointer for a position it does not have. See MAX_DEPTH_SHARE.
            sweep_depth: FloatParam::new(
                "Sweep Depth",
                0.11,
                FloatRange::Skewed {
                    min: 0.0,
                    max: MAX_DEPTH_SHARE,
                    factor: FloatRange::skew_factor(-1.0),
                },
            )
            .with_unit(" %")
            .with_value_to_string(formatters::v2s_f32_percentage(1))
            .with_string_to_value(formatters::s2v_f32_percentage()),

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

            // Half a turn is the two sides opposed, which is what makes a Dimension a
            // Dimension rather than a chorus: the width comes from the sides disagreeing
            // about when, so the range reaches it deliberately.
            sweep_stereo_phase: FloatParam::new(
                "Sweep Phase",
                0.25,
                FloatRange::Linear { min: 0.0, max: 0.5 },
            )
            .with_unit(" turns")
            .with_value_to_string(formatters::v2s_f32_rounded(3)),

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

            // Half is the deepest notch, since a null needs equal parts; full wet is
            // vibrato, which is the one place the whole range earns its top end.
            sweep_mix: FloatParam::new("Sweep Mix", 0.5, FloatRange::Linear { min: 0.0, max: 1.0 })
                .with_smoother(SmoothingStyle::Linear(MIX_SMOOTH_MS))
                .with_unit(" %")
                .with_value_to_string(formatters::v2s_f32_percentage(0))
                .with_string_to_value(formatters::s2v_f32_percentage()),

            // Four, because that is what a line can carry: every voice is a cubic read,
            // and `MAX_TAPS` is where the cost was drawn.
            voices: IntParam::new(
                "Voices",
                2,
                IntRange::Linear {
                    min: 1,
                    max: MAX_TAPS as i32,
                },
            ),

            // Trims, not levels. The first voice is the reference and has none: a depth
            // control for it would be the Depth knob said twice.
            voice_2_depth: FloatParam::new(
                "Voice 2 Depth",
                1.0,
                FloatRange::Linear { min: 0.0, max: 1.0 },
            )
            .with_unit(" %")
            .with_value_to_string(formatters::v2s_f32_percentage(0))
            .with_string_to_value(formatters::s2v_f32_percentage()),
            voice_3_depth: FloatParam::new(
                "Voice 3 Depth",
                0.6,
                FloatRange::Linear { min: 0.0, max: 1.0 },
            )
            .with_unit(" %")
            .with_value_to_string(formatters::v2s_f32_percentage(0))
            .with_string_to_value(formatters::s2v_f32_percentage()),
            voice_4_depth: FloatParam::new(
                "Voice 4 Depth",
                0.3,
                FloatRange::Linear { min: 0.0, max: 1.0 },
            )
            .with_unit(" %")
            .with_value_to_string(formatters::v2s_f32_percentage(0))
            .with_string_to_value(formatters::s2v_f32_percentage()),

            spread: FloatParam::new(
                "Voice Spread",
                1.0,
                FloatRange::Linear { min: 0.0, max: 1.0 },
            )
            .with_unit(" %")
            .with_value_to_string(formatters::v2s_f32_percentage(0))
            .with_string_to_value(formatters::s2v_f32_percentage()),

            flavour: EnumParam::new("Sweep Flavour", DelayFlavour::Analog),

            // At zero every flavour is clean, which is the one point they share, so this
            // is also the control that takes the flavour out of the picture.
            character: FloatParam::new(
                "Sweep Character",
                0.0,
                FloatRange::Linear { min: 0.0, max: 1.0 },
            )
            .with_unit(" %")
            .with_value_to_string(formatters::v2s_f32_percentage(0))
            .with_string_to_value(formatters::s2v_f32_percentage()),

            // At the very end, so it catches the dry as well as the wet. A chorus on a
            // bass is the case that wants it: the dry and the swept copy beat against
            // each other hardest at the bottom, where the ear reads it as the level
            // moving rather than as the pitch.
            high_pass: FloatParam::new(
                "Low Cut",
                POST_HP_MIN_HZ,
                FloatRange::Skewed {
                    min: POST_HP_MIN_HZ,
                    max: HP_MAX_HZ,
                    factor: FloatRange::skew_factor(-1.0),
                },
            )
            .with_unit(" Hz")
            .with_value_to_string(formatters::v2s_f32_rounded(0)),

            low_pass: FloatParam::new(
                "High Cut",
                POST_LP_MAX_HZ,
                FloatRange::Skewed {
                    min: LP_MIN_HZ,
                    max: POST_LP_MAX_HZ,
                    factor: FloatRange::skew_factor(-1.0),
                },
            )
            .with_unit(" Hz")
            .with_value_to_string(formatters::v2s_f32_rounded(0)),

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

pub fn default_state() -> Arc<EguiEditorState> {
    let (w, h) = if crate::editor::measuring() {
        (MIN_SIZE.x as u32, MIN_SIZE.y as u32)
    } else {
        size()
    };
    EguiEditorState::from_size(LogicalSize::new(w as f64, h as f64), 1.0)
}

/// Where voice `i` of `count` sits in the stereo field.
///
/// Evenly from left to right, and a single voice sits in the middle. A free function
/// because it is the whole of what "spread the voices" means and is worth checking without
/// a buffer: a law that put two voices anywhere but hard apart would make a Dimension
/// narrower than a chorus.
pub fn voice_pan(i: usize, count: usize) -> f32 {
    if count <= 1 {
        0.0
    } else {
        -1.0 + 2.0 * i as f32 / (count - 1) as f32
    }
}

/// `count` voices with the given depth trims, as taps.
///
/// Takes the figures rather than the parameter set, for two reasons. It is the arrangement
/// a tri-chorus is named for, and that claim should be checkable at any count without a
/// host to set a knob. And it returns a fixed array because `process` calls it every block:
/// a `Vec` here would be an allocation on the audio thread, which is the one thing
/// `dsp-core`'s header forbids outright.
pub fn voices_of(count: usize, trims: [f32; MAX_TAPS]) -> ([Tap; MAX_TAPS], usize) {
    let count = count.clamp(1, MAX_TAPS);
    let mut taps = [Tap::default(); MAX_TAPS];
    for (i, tap) in taps[..count].iter_mut().enumerate() {
        *tap = Tap {
            // All at one centre time. Real units stagger the centres too, and `spacing`
            // is what would do it; left at zero because a chorus's voices are the same
            // delay heard several times, and staggering them is a different effect with
            // a different name.
            spacing: 0.0,
            gain: 1.0,
            pan: voice_pan(i, count),
            // Heard and never recirculated, which is what a voice is. The feedback that
            // makes a flanger is the base read's, around the one line.
            send: 0.0,
            depth_scale: trims[i],
            phase_turns: i as f32 / count as f32,
        };
    }
    (taps, count)
}

/// What a parameter set asks [`voices_of`] for.
fn voice_request(p: &ModulationParams) -> (usize, [f32; MAX_TAPS]) {
    (
        p.voices.value().max(0) as usize,
        [
            1.0,
            p.voice_2_depth.value(),
            p.voice_3_depth.value(),
            p.voice_4_depth.value(),
        ],
    )
}

/// The scope's box, in points.
///
/// Wide enough for a cycle to read as a cycle and tall enough that a shallow sweep is
/// still a visible wiggle, and sized to the column the Voices section sets.
const SCOPE_WIDTH: f32 = 172.0;
const SCOPE_HEIGHT: f32 = 92.0;

/// How many points the scope draws per cycle of the sweep.
///
/// Enough that a square edge is a step rather than a ramp, and few enough that the whole
/// curve is rebuilt every frame without anyone noticing.
pub const SCOPE_POINTS: usize = 192;

/// The smallest window the scope will draw, as a share of the centre time either side.
///
/// Without a floor the box would auto-range, and then every depth would fill it equally —
/// which is to say the Depth knob would change the numbers beside the picture and nothing
/// in the picture itself. With one, a shallow sweep is a shallow wiggle.
const SCOPE_MIN_HALF: f32 = 0.5;

/// Everything the sweep is, read off the parameters once.
///
/// One derivation, used by `process` and by the scope alike. Two would be two chances to
/// decide differently what Depth means or which mapping a flavour implies, and the picture
/// would then be a drawing of a plugin that does not exist.
#[derive(Clone, Copy, Debug)]
pub struct SweepSetting {
    pub centre_ms: f32,
    /// Already a figure in milliseconds: the share and the flavour's own wow are added up
    /// here so neither caller has to know they are two things.
    pub depth_ms: f32,
    pub rate_hz: f32,
    pub shape: f32,
    pub skew: f32,
    pub bias: f32,
    pub jitter: f32,
    pub stereo_phase_turns: f32,
    pub mapping: ModMapping,
    pub spine: CharacterSpine,
    pub voices: usize,
    pub trims: [f32; MAX_TAPS],
}

/// The three figures that are not simply copied off a control.
///
/// A free function because both a parameter set and a preset need them, and a second copy
/// of this arithmetic is a second answer to what Depth means.
fn derived(
    centre_ms: f32,
    depth_share: f32,
    flavour: DelayFlavour,
    character: f32,
) -> (f32, ModMapping, CharacterSpine) {
    let spine = CharacterSpine::new(flavour.to_core(), character);
    (
        // The flavour's own modulation on top of the knob's: a tape transport has wow
        // whatever the sweep is set to, and the spine reports it rather than applying it,
        // because the shape and the stereo phase are this front end's business.
        centre_ms * depth_share + spine.settings().mod_depth_ms,
        // A bucket brigade has a clock and no read pointer, so the mapping is part of the
        // flavour rather than a preference beside it.
        match flavour {
            DelayFlavour::Analog => ModMapping::Clock,
            _ => ModMapping::Linear,
        },
        spine,
    )
}

/// What a parameter set adds up to.
pub fn sweep_setting(p: &ModulationParams) -> SweepSetting {
    let centre_ms = p.sweep_time.value();
    let (voices, trims) = voice_request(p);
    let (depth_ms, mapping, spine) = derived(
        centre_ms,
        p.sweep_depth.value(),
        p.flavour.value(),
        p.character.value(),
    );
    SweepSetting {
        centre_ms,
        depth_ms,
        rate_hz: p.sweep_rate.value(),
        shape: p.sweep_shape.value(),
        skew: p.sweep_skew.value(),
        bias: p.sweep_bias.value(),
        jitter: p.sweep_jitter.value(),
        stereo_phase_turns: p.sweep_stereo_phase.value(),
        mapping,
        spine,
        voices,
        trims,
    }
}

/// What the sweep does to the delay time, one trace per voice.
pub struct SweepTrace {
    /// Delay in milliseconds, one row per voice, `SCOPE_POINTS + 1` points covering one
    /// whole cycle so the curve closes where it started.
    pub voices: Vec<Vec<f32>>,
    pub centre_ms: f32,
    pub low_ms: f32,
    pub high_ms: f32,
    pub cycle_ms: f32,
}

/// Walk the sweep for one cycle and report where the read pointer goes.
///
/// Built from `Lfo` and `swept_position` — the same two pieces `StereoDelay` uses — rather
/// than from a formula written out again here. A picture drawn from its own idea of the
/// waveform is a second implementation of it, and the first time the two disagree the
/// picture is the one that convinces.
///
/// One channel. The stereo phase slides the whole curve sideways and changes nothing about
/// its shape, so a second set of traces for the other side would say only what the Stereo
/// knob already says, at the cost of doubling what is on screen.
///
/// Jitter is drawn from a fresh oscillator every time, so the wobble is a fixed picture of
/// what jitter does rather than a live trace of what it is doing. The oscillator's own
/// sample rate here is `SCOPE_POINTS` per cycle, which leaves the jitter's corner the same
/// number of wobbles per cycle as it has at audio rate, since the corner and the rate scale
/// together — the wobble is drawn at the rate it is heard, down to where one cycle holds
/// more wobbles than the box holds points.
pub fn sweep_trace(s: &SweepSetting) -> SweepTrace {
    let (centre, depth, rate) = (s.centre_ms, s.depth_ms, s.rate_hz.max(1e-4));
    let (taps, count) = voices_of(s.voices, s.trims);

    let mut lfo = Lfo::new(rate, SCOPE_POINTS as f32 * rate);
    lfo.set_shape_axis(s.shape);
    lfo.set_skew(s.skew);
    lfo.set_bias(s.bias);
    lfo.set_jitter(s.jitter);

    let mut voices: Vec<Vec<f32>> = (0..count)
        .map(|_| Vec::with_capacity(SCOPE_POINTS + 1))
        .collect();
    for _ in 0..=SCOPE_POINTS {
        for (row, tap) in voices.iter_mut().zip(taps[..count].iter()) {
            let m = lfo.value_offset(tap.phase_turns);
            row.push(swept_position(
                s.mapping,
                centre,
                depth * tap.depth_scale,
                m,
            ));
        }
        lfo.advance(1);
    }

    // Centred on the resting time, so a clock-space sweep's reach out being longer than
    // its reach in is a curve sitting high in the box rather than a curve the box has
    // quietly recentred.
    let mut half = centre * SCOPE_MIN_HALF;
    for row in &voices {
        for &v in row {
            if v.is_finite() {
                half = half.max((v - centre).abs());
            }
        }
    }
    SweepTrace {
        voices,
        centre_ms: centre,
        low_ms: (centre - half).max(0.0),
        high_ms: centre + half,
        cycle_ms: 1000.0 / rate,
    }
}

/// A named starting point for this front end.
///
/// Its own type, holding figures rather than a `dsp_core::Settings`. The core's presets
/// are settings for `Engine`, and this front end is a chain over components with no engine
/// in it (ADR-0053), so there is nothing here for one to resolve against. What a shared
/// preset would mean for a front end of this kind is issue #74; until that is answered,
/// re-cut is the honest word for these and a local table is the honest shape.
///
/// Every field is a control on the panel, deliberately: a preset that set something the
/// panel does not show would be a patch the user cannot get back to by hand.
pub struct Preset {
    pub name: &'static str,
    pub note: &'static str,
    pub time_ms: f32,
    /// A share of `time_ms`, the same quantity the Depth knob carries.
    pub depth: f32,
    pub rate_hz: f32,
    pub shape: f32,
    pub skew: f32,
    pub bias: f32,
    pub jitter: f32,
    pub stereo: f32,
    pub feedback: f32,
    pub mix: f32,
    pub voices: i32,
    /// Voices two, three and four. The first is the reference and has no trim.
    pub trims: [f32; 3],
    pub spread: f32,
    pub flavour: DelayFlavour,
    pub character: f32,
    pub hp_hz: f32,
    pub lp_hz: f32,
}

impl Preset {
    /// The sweep this preset asks for, so what it does can be read without a host.
    ///
    /// Through `derived`, the same way a parameter set reaches one: a preset that worked
    /// out its own depth could disagree with the panel about what its own numbers mean.
    pub fn sweep(&self) -> SweepSetting {
        let (depth_ms, mapping, spine) =
            derived(self.time_ms, self.depth, self.flavour, self.character);
        SweepSetting {
            centre_ms: self.time_ms,
            depth_ms,
            rate_hz: self.rate_hz,
            shape: self.shape,
            skew: self.skew,
            bias: self.bias,
            jitter: self.jitter,
            stereo_phase_turns: self.stereo,
            mapping,
            spine,
            voices: self.voices.max(0) as usize,
            trims: [1.0, self.trims[0], self.trims[1], self.trims[2]],
        }
    }

    /// Write every control, through the host, as one gesture each.
    pub fn apply(&self, p: &ModulationParams, setter: &ParamSetter) {
        let set_f = |param: &FloatParam, v: f32| {
            setter.begin_set_parameter(param);
            setter.set_parameter(param, v);
            setter.end_set_parameter(param);
        };
        set_f(&p.sweep_time, self.time_ms);
        set_f(&p.sweep_depth, self.depth);
        set_f(&p.sweep_rate, self.rate_hz);
        set_f(&p.sweep_shape, self.shape);
        set_f(&p.sweep_skew, self.skew);
        set_f(&p.sweep_bias, self.bias);
        set_f(&p.sweep_jitter, self.jitter);
        set_f(&p.sweep_stereo_phase, self.stereo);
        set_f(&p.sweep_feedback, self.feedback);
        set_f(&p.sweep_mix, self.mix);
        set_f(&p.voice_2_depth, self.trims[0]);
        set_f(&p.voice_3_depth, self.trims[1]);
        set_f(&p.voice_4_depth, self.trims[2]);
        set_f(&p.spread, self.spread);
        set_f(&p.character, self.character);
        set_f(&p.high_pass, self.hp_hz);
        set_f(&p.low_pass, self.lp_hz);

        setter.begin_set_parameter(&p.voices);
        setter.set_parameter(&p.voices, self.voices);
        setter.end_set_parameter(&p.voices);

        setter.begin_set_parameter(&p.flavour);
        setter.set_parameter(&p.flavour, self.flavour);
        setter.end_set_parameter(&p.flavour);
        // Out Gain is left where it is. A preset is a sound, and a preset that reached the
        // output level would undo a level the user set for the track rather than for the
        // patch.
    }
}

/// Every named starting point, in the order the list shows them.
///
/// Arranged from least to most movement rather than alphabetically, so the list reads as a
/// walk along the one axis these effects share: width, then depth, then the comb.
pub const PRESETS: &[Preset] = &[
    Preset {
        name: "Chorus",
        note: "The plain one. Two voices half a cycle apart, shallow and slow.",
        time_ms: 14.0,
        depth: 0.11,
        rate_hz: 0.8,
        shape: 0.0,
        skew: 0.0,
        bias: 0.0,
        jitter: 0.0,
        stereo: 0.25,
        feedback: 0.0,
        mix: 0.5,
        voices: 2,
        trims: [1.0, 0.6, 0.3],
        spread: 1.0,
        flavour: DelayFlavour::Digital,
        character: 0.0,
        hp_hz: 20.0,
        lp_hz: 20_000.0,
    },
    Preset {
        name: "Dimension",
        note: "Two voices in opposition, barely moving: width with no audible wobble.",
        time_ms: 11.0,
        depth: 0.05,
        rate_hz: 0.4,
        shape: 0.0,
        skew: 0.0,
        bias: 0.0,
        jitter: 0.0,
        stereo: 0.5,
        feedback: 0.0,
        mix: 0.5,
        voices: 2,
        trims: [1.0, 0.6, 0.3],
        spread: 1.0,
        flavour: DelayFlavour::Analog,
        character: 0.22,
        hp_hz: 20.0,
        lp_hz: 20_000.0,
    },
    Preset {
        name: "Ensemble",
        note: "A bucket brigade swept in clock space: thick, dark, and leaning long.",
        time_ms: 8.0,
        depth: 0.3,
        rate_hz: 0.6,
        shape: -0.6,
        skew: 0.0,
        bias: 0.0,
        jitter: 0.0,
        stereo: 0.25,
        feedback: 0.0,
        mix: 0.5,
        voices: 2,
        trims: [1.0, 0.6, 0.3],
        spread: 1.0,
        flavour: DelayFlavour::Analog,
        character: 0.5,
        hp_hz: 80.0,
        lp_hz: 8_000.0,
    },
    Preset {
        name: "Tri-Stereo",
        note: "Three voices a third of a cycle apart at falling depths, spread across \
               the field.",
        time_ms: 14.0,
        depth: 0.25,
        rate_hz: 0.35,
        shape: 0.0,
        skew: 0.0,
        bias: 0.0,
        jitter: 0.0,
        stereo: 0.0,
        feedback: 0.0,
        mix: 0.5,
        voices: 3,
        trims: [1.0, 0.62, 0.3],
        spread: 1.0,
        flavour: DelayFlavour::Analog,
        character: 0.3,
        hp_hz: 20.0,
        lp_hz: 20_000.0,
    },
    Preset {
        name: "Symphonic",
        note: "Four voices, slow and wide, with a little jitter so they never quite \
               line up. More a wash than a wobble.",
        time_ms: 22.0,
        depth: 0.18,
        rate_hz: 0.22,
        shape: 0.0,
        skew: 0.0,
        bias: 0.0,
        jitter: 0.15,
        stereo: 0.25,
        feedback: 0.0,
        mix: 0.45,
        voices: 4,
        trims: [0.8, 0.55, 0.3],
        spread: 1.0,
        flavour: DelayFlavour::Tape,
        character: 0.25,
        hp_hz: 20.0,
        lp_hz: 9_000.0,
    },
    Preset {
        name: "Vibrato",
        note: "Full wet and one voice, so there is no dry left to beat against it: \
               pitch on its own.",
        time_ms: 6.0,
        depth: 0.3,
        rate_hz: 5.0,
        shape: 0.0,
        skew: 0.0,
        bias: 0.0,
        jitter: 0.0,
        stereo: 0.0,
        feedback: 0.0,
        mix: 1.0,
        voices: 1,
        trims: [1.0, 0.6, 0.3],
        spread: 0.0,
        flavour: DelayFlavour::Digital,
        character: 0.0,
        hp_hz: 20.0,
        lp_hz: 20_000.0,
    },
    Preset {
        name: "Flange",
        note: "A sweep short enough that the comb is the sound, fed back so the peaks \
               ring.",
        time_ms: 2.5,
        depth: 0.6,
        rate_hz: 0.3,
        shape: -0.6,
        skew: 0.0,
        bias: 0.0,
        jitter: 0.0,
        stereo: 0.0,
        feedback: 0.65,
        mix: 0.5,
        voices: 1,
        trims: [1.0, 0.6, 0.3],
        spread: 0.0,
        flavour: DelayFlavour::Digital,
        character: 0.0,
        hp_hz: 20.0,
        lp_hz: 20_000.0,
    },
    Preset {
        name: "Jet Flange",
        note: "Feedback near the limit and a sweep that nearly closes the gap. Skewed, \
               so the climb is slower than the fall.",
        time_ms: 1.2,
        depth: 0.85,
        rate_hz: 0.12,
        shape: -1.0,
        skew: 0.45,
        bias: 0.0,
        jitter: 0.0,
        stereo: 0.0,
        feedback: 0.92,
        mix: 0.5,
        voices: 1,
        trims: [1.0, 0.6, 0.3],
        spread: 0.0,
        flavour: DelayFlavour::Digital,
        character: 0.0,
        hp_hz: 120.0,
        lp_hz: 20_000.0,
    },
];

pub struct BitShopModulation {
    params: Arc<ModulationParams>,
    sweep: StereoDelay,
    /// The input, kept so the sweep's wet can be blended against it and so the delay reads
    /// from a buffer it is not writing. Allocated in `activate` and never on the audio
    /// thread, which is `dsp-core`'s contract and holds here too.
    dry: (Vec<f32>, Vec<f32>),
    /// Two biquads a side, after the mix. Retuned only when the control moves and reset
    /// when it reaches the end of its range, which is how `Engine` runs its own pair: a
    /// filter nobody asked for should cost nothing and change nothing.
    post_hp: [Biquad; 2],
    post_lp: [Biquad; 2],
    post_hp_hz: f32,
    post_lp_hz: f32,
    sample_rate: f32,
}

impl Default for BitShopModulation {
    fn default() -> Self {
        let sample_rate = 48_000.0;
        Self {
            params: Arc::new(ModulationParams::default()),
            sweep: StereoDelay::new(sample_rate, MAX_SWEEP_SECS),
            dry: (Vec::new(), Vec::new()),
            post_hp: [Biquad::highpass(POST_HP_MIN_HZ, BUTTERWORTH_Q, sample_rate); 2],
            post_lp: [Biquad::lowpass(POST_LP_MAX_HZ, BUTTERWORTH_Q, sample_rate); 2],
            post_hp_hz: POST_HP_MIN_HZ,
            post_lp_hz: POST_LP_MAX_HZ,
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
        self.post_hp_hz = f32::NAN;
        self.post_lp_hz = f32::NAN;
        let max_block = (buffer_config.max_buffer_size as usize).max(1);
        self.dry.0.resize(max_block, 0.0);
        self.dry.1.resize(max_block, 0.0);
        true
    }

    fn reset(&mut self) {
        self.sweep.clear();
        for f in self.post_hp.iter_mut().chain(self.post_lp.iter_mut()) {
            f.reset();
        }
        // Snapped rather than glided: the delay eases to a new time over tens of
        // milliseconds, which is right for a knob and wrong for the first block after a
        // transport jump, where it would be heard as a pitch dive into the patch.
        self.sweep.snap_times();
    }

    fn process(
        &mut self,
        buffer: &mut Buffer,
        _aux: &mut AuxiliaryBuffers,
        _context: &mut impl ProcessContext<Self>,
    ) -> ProcessStatus {
        let _denormals = DenormalGuard::new();

        let n = buffer.samples();
        if n > self.dry.0.len() {
            return ProcessStatus::Error("block larger than the negotiated maximum");
        }
        let p = Arc::clone(&self.params);

        let s = sweep_setting(&p);
        self.sweep.set_times_ms(s.centre_ms, s.centre_ms);
        self.sweep.set_feedback(p.sweep_feedback.value());
        s.spine.apply_to(&mut self.sweep, BASE_DAMPING_HZ);

        self.sweep
            .set_modulation(s.depth_ms, s.rate_hz, LfoShape::Sine, s.stereo_phase_turns);
        // Set after `set_modulation`, which takes a landmark: the axis is what this panel
        // has, and the landmark above is there only because the signature asks for one.
        self.sweep.set_mod_shape_axis(s.shape);
        self.sweep.set_mod_skew(s.skew);
        self.sweep.set_mod_bias(s.bias);
        self.sweep.set_mod_jitter(s.jitter);
        self.sweep.set_mod_mapping(s.mapping);

        let (voices, count) = voices_of(s.voices, s.trims);
        self.sweep.set_taps(&voices[..count]);
        self.sweep.set_tap_spread(p.spread.value());

        // Retuned only on a change, because a biquad recomputes five coefficients and a
        // control that is not moving should not pay for that every block. At the ends of
        // their ranges both are stepped over outright, so "off" is off rather than nearly
        // off — `Engine::run` does the same and for the same reason.
        let (hp_hz, lp_hz) = (p.high_pass.value(), p.low_pass.value());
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

        let channels = buffer.as_slice();
        let (left, right) = channels.split_at_mut(1);
        let (left, right) = (&mut left[0][..n], &mut right[0][..n]);

        self.dry.0[..n].copy_from_slice(left);
        self.dry.1[..n].copy_from_slice(right);
        self.sweep
            .process(&self.dry.0[..n], &self.dry.1[..n], left, right);

        for k in 0..n {
            let mix = p.sweep_mix.smoothed.next();
            let gain = p.output_gain.smoothed.next();
            let mut l = self.dry.0[k] * (1.0 - mix) + left[k] * mix;
            let mut r = self.dry.1[k] * (1.0 - mix) + right[k] * mix;
            // After the mix, so the filters catch the dry too. A chorus on a bass is the
            // case that wants the low cut: the dry and the swept copy beat hardest at the
            // bottom, where the ear reads the beating as the level moving rather than as
            // the pitch.
            if hp_on {
                l = self.post_hp[0].process(l);
                r = self.post_hp[1].process(r);
            }
            if lp_on {
                l = self.post_lp[0].process(l);
                r = self.post_lp[1].process(r);
            }
            left[k] = l * gain;
            right[k] = r * gain;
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
    //
    // Kept across the split, even though the parameter set changed under it. The
    // alternative is a session that cannot find this plugin at all, and the one control
    // that changed meaning took a new id instead, which is the narrower fix.
    const VST3_CLASS_ID: [u8; 16] = *b"BitShopModulatn1";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] =
        &[Vst3SubCategory::Fx, Vst3SubCategory::Modulation];
}

pub struct ModulationApp {
    params: Arc<ModulationParams>,
    /// Held rather than rebuilt per frame: see [`assets::Background`].
    background: assets::Background,
    gui: Option<GuiContext>,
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
        panel(ui, &self.params, &gui.param_setter(), &mut self.background);
    }
}

/// The panel itself, taking only what it draws from, so it is reachable without a host.
/// See `tremolo::panel` for why `ui` cannot be that entry point.
pub fn panel(
    ui: &mut egui::Ui,
    p: &ModulationParams,
    setter: &ParamSetter,
    background: &mut assets::Background,
) -> egui::Vec2 {
    chrome(ui, "bitshop-modulation", MIN_SIZE, background, |ui| {
        title(ui, TITLE);
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                section(ui, "Presets", None, |ui| {
                    preset_row(ui, p, setter);
                });

                section(ui, "Sweep", None, |ui| {
                    knobs(ui, |ui| {
                        knob(ui, "Time", &p.sweep_time, setter);
                        knob(ui, "Depth", &p.sweep_depth, setter);
                        knob(ui, "Rate", &p.sweep_rate, setter);
                    });
                    knobs(ui, |ui| {
                        knob(ui, "Shape", &p.sweep_shape, setter);
                        knob(ui, "Skew", &p.sweep_skew, setter);
                        knob(ui, "Bias", &p.sweep_bias, setter);
                    });
                    knobs(ui, |ui| {
                        knob(ui, "Jitter", &p.sweep_jitter, setter);
                        knob(ui, "Stereo", &p.sweep_stereo_phase, setter);
                        knob(ui, "Feedback", &p.sweep_feedback, setter);
                    });
                });

                section(ui, "Output", None, |ui| {
                    knobs(ui, |ui| {
                        knob(ui, "Mix", &p.sweep_mix, setter);
                        knob(ui, "Out Gain", &p.output_gain, setter);
                    });
                    knobs(ui, |ui| {
                        knob(ui, "Low Cut", &p.high_pass, setter);
                        knob(ui, "High Cut", &p.low_pass, setter);
                    });
                });
            });

            ui.vertical(|ui| {
                // The picture goes above the voices rather than beside the knobs that
                // feed it, because every section on this panel feeds it: shape, bias and
                // jitter from Sweep, the trims from Voices, the mapping from Medium.
                // Under any one of them it would read as that section's readout.
                section(ui, "Sweep Shape", None, |ui| {
                    let trace = sweep_trace(&sweep_setting(p));
                    let traces: Vec<Trace<'_>> = trace
                        .voices
                        .iter()
                        .enumerate()
                        .map(|(i, points)| Trace {
                            points,
                            // The first voice is the subject and the others are context,
                            // so they fade rather than compete; past the fourth there is
                            // nothing left to fade, which is why `MAX_TAPS` is four.
                            weight: 1.0 - 0.22 * i as f32,
                        })
                        .collect();
                    scope(
                        ui,
                        egui::vec2(SCOPE_WIDTH, SCOPE_HEIGHT),
                        &traces,
                        (trace.low_ms, trace.high_ms),
                        trace.centre_ms,
                        trace.cycle_ms,
                    );
                });

                // Only the trims that have a voice. ADR-0035's rule: the panel shows what
                // is live, and a knob for a voice that is not running is a control that
                // does nothing and says nothing about why.
                section(ui, "Voices", None, |ui| {
                    // A count is a choice: see `editor::steps` for why this is not a knob.
                    steps(ui, "Voices", &p.voices, setter);
                    knobs(ui, |ui| {
                        knob(ui, "Spread", &p.spread, setter);
                    });
                    let count = p.voices.value();
                    knobs(ui, |ui| {
                        if count >= 2 {
                            knob(ui, "V2", &p.voice_2_depth, setter);
                        }
                        if count >= 3 {
                            knob(ui, "V3", &p.voice_3_depth, setter);
                        }
                        if count >= 4 {
                            knob(ui, "V4", &p.voice_4_depth, setter);
                        }
                    });
                });

                section(ui, "Medium", None, |ui| {
                    knob(ui, "Character", &p.character, setter);
                    choice(ui, "Flavour", &p.flavour, setter);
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
fn preset_row(ui: &mut egui::Ui, p: &ModulationParams, setter: &ParamSetter) {
    ui.horizontal(|ui| {
        ui.label("Start from");
        egui::ComboBox::from_id_salt("modulation-presets")
            .selected_text("")
            .width(SCOPE_WIDTH - 72.0)
            .show_ui(ui, |ui| {
                for preset in PRESETS {
                    if ui
                        .selectable_label(false, preset.name)
                        .on_hover_text(preset.note)
                        .clicked()
                    {
                        preset.apply(p, setter);
                    }
                }
            });
    });
}

pub fn create(params: Arc<ModulationParams>) -> Option<EguiEditor<ModulationApp>> {
    create_egui_editor(
        params.editor_state.clone(),
        RepaintNotifier::new(),
        EguiNiceSettings::default().with_resize_hint(
            nice_plug::prelude::ResizeHint::resizable()
                .with_min_logical_size(LogicalSize::new(460.0, 340.0)),
        ),
        ModulationApp {
            params,
            gui: None,
            background: assets::Background::default(),
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The front end carries the sweep's parameters and none of the cascade's: the phaser
    /// took those with it, ids and all.
    #[test]
    fn the_modulation_front_end_owns_only_what_it_uses() {
        let params = ModulationParams::default();
        let ids: Vec<String> = Params::param_map(&params)
            .into_iter()
            .map(|(id, _, _)| id)
            .collect();

        let mut expected = vec![
            "swtime", "swdepth", "swrate", "swmorph", "swskew", "swbias", "swjit", "swphase",
            "swfb", "swmix", "swvoice", "swv2", "swv3", "swv4", "swsprd", "swflav", "swchar",
            "swhp", "swlp", "outgain",
        ];
        expected.sort_unstable();
        let mut got: Vec<&str> = ids.iter().map(String::as_str).collect();
        got.sort_unstable();
        assert_eq!(got, expected, "the modulation front end's parameters");

        // Nothing of the cascade's survived the split, or a host would show a control
        // this plugin no longer has.
        for id in [
            "phnotch", "phrate", "phcentre", "phspan", "phdepth", "phshape",
        ] {
            assert!(!got.contains(&id), "{id} is still here");
        }
    }

    /// No setting of Depth can ask the read pointer for a position it does not have, which
    /// is the whole reason depth is a share and not a figure in milliseconds.
    #[test]
    fn the_deepest_sweep_still_leaves_the_delay_a_delay() {
        let p = ModulationParams::default();
        let deepest = p.sweep_depth.preview_plain(1.0);
        assert!(deepest <= MAX_DEPTH_SHARE, "depth reaches {deepest}");
        assert!(
            deepest < 1.0,
            "a sweep as deep as its centre reaches zero, and {deepest} does"
        );
        // At the shortest time the panel offers too: a share is a share at any centre,
        // which is the property a figure in milliseconds did not have.
        let shortest = p.sweep_time.preview_plain(0.0);
        assert!(shortest * deepest < shortest, "{shortest} ms at {deepest}");
    }

    /// The voices are evenly spread around the cycle, which is what makes three of them a
    /// tri-chorus and two of them a Dimension, out of one rule.
    #[test]
    fn the_voices_are_evenly_spread_around_the_cycle_and_across_the_field() {
        let p = ModulationParams::default();
        assert_eq!(
            p.voices.default_plain_value(),
            2,
            "the default is a two-voice chorus"
        );
        let (_, trims) = voice_request(&p);

        let (two, count) = voices_of(2, trims);
        assert_eq!(count, 2);
        assert_eq!(two[0].phase_turns, 0.0);
        assert_eq!(two[1].phase_turns, 0.5, "two voices are opposed");
        assert_eq!((two[0].pan, two[1].pan), (-1.0, 1.0), "and hard apart");

        // Three is the relationship the line count could never reach.
        let (three, count) = voices_of(3, trims);
        assert_eq!(count, 3);
        assert!((three[1].phase_turns - 1.0 / 3.0).abs() < 1e-6);
        assert!((three[2].phase_turns - 2.0 / 3.0).abs() < 1e-6);
        assert_eq!(three[1].pan, 0.0, "the middle voice sits in the middle");

        // Every voice is heard and none recirculates, at any count. Zero asks for one,
        // because a sweep with no voices is a plugin that cannot be heard.
        for asked in 0..=MAX_TAPS {
            let (voices, count) = voices_of(asked, trims);
            assert_eq!(count, asked.max(1), "{asked} voices");
            for (i, v) in voices[..count].iter().enumerate() {
                assert_eq!(v.send, 0.0, "voice {i} of {count} feeds the loop");
                assert_eq!(v.spacing, 0.0, "voice {i} of {count} left the centre time");
            }
        }
    }

    /// The first voice is the reference, and the trims belong to the others. A trim on the
    /// first would be the Depth knob under a second name.
    #[test]
    fn the_first_voice_carries_the_depth_the_knob_asks_for() {
        let p = ModulationParams::default();
        let (_, trims) = voice_request(&p);
        let (voices, _) = voices_of(MAX_TAPS, trims);
        assert_eq!(voices[0].depth_scale, 1.0);
        assert_eq!(voices[1].depth_scale, p.voice_2_depth.value());
        assert_eq!(voices[2].depth_scale, p.voice_3_depth.value());
        assert_eq!(voices[3].depth_scale, p.voice_4_depth.value());
    }

    /// A single voice sits in the middle rather than at an end, or a mono patch would
    /// arrive off to one side.
    #[test]
    fn one_voice_sits_in_the_middle() {
        assert_eq!(voice_pan(0, 1), 0.0);
        for count in 2..=MAX_TAPS {
            assert_eq!(voice_pan(0, count), -1.0, "{count} voices start left");
            assert_eq!(voice_pan(count - 1, count), 1.0, "{count} voices end right");
        }
    }

    /// A plain sweep, so each test below changes exactly the one thing it is about.
    fn setting() -> SweepSetting {
        SweepSetting {
            centre_ms: 14.0,
            depth_ms: 1.54,
            rate_hz: 0.8,
            shape: 0.0,
            skew: 0.0,
            bias: 0.0,
            jitter: 0.0,
            stereo_phase_turns: 0.0,
            mapping: ModMapping::Linear,
            spine: CharacterSpine::default(),
            voices: 1,
            trims: [1.0; MAX_TAPS],
        }
    }

    fn excursion(trace: &SweepTrace, voice: usize) -> (f32, f32) {
        let row = &trace.voices[voice];
        let up = row.iter().fold(f32::MIN, |a, &b| a.max(b)) - trace.centre_ms;
        let down = trace.centre_ms - row.iter().fold(f32::MAX, |a, &b| a.min(b));
        (up, down)
    }

    /// The trace covers one whole cycle, so the curve closes rather than ending wherever
    /// the point count happened to land. A trace that fell short would draw a sweep with a
    /// step in it and invite someone to go looking for the step in the audio.
    #[test]
    fn the_trace_closes_where_it_started() {
        for shape in [-1.0, 0.0, 1.0] {
            let trace = sweep_trace(&SweepSetting { shape, ..setting() });
            let row = &trace.voices[0];
            assert_eq!(row.len(), SCOPE_POINTS + 1, "shape {shape}");
            assert!(
                (row[0] - row[SCOPE_POINTS]).abs() < 1e-4,
                "shape {shape} ends at {} having started at {}",
                row[SCOPE_POINTS],
                row[0]
            );
        }
    }

    /// Depth is visible as height, and the window has two regimes rather than one.
    ///
    /// Under the floor the box holds still and the curve grows inside it, which is the
    /// whole point of having a floor: an auto-ranged box would draw every depth the same
    /// size. Past the floor the box follows, because a curve that grew past its frame
    /// would read as clipping.
    #[test]
    fn a_deeper_sweep_draws_a_taller_curve_and_only_then_a_taller_window() {
        let trace = |depth_ms| {
            sweep_trace(&SweepSetting {
                depth_ms,
                ..setting()
            })
        };
        let floor = setting().centre_ms * SCOPE_MIN_HALF;

        let (shallow, deeper) = (trace(floor * 0.2), trace(floor * 0.6));
        assert!(
            excursion(&deeper, 0).0 > excursion(&shallow, 0).0 * 2.0,
            "the curve did not grow"
        );
        assert_eq!(
            (shallow.low_ms, shallow.high_ms),
            (deeper.low_ms, deeper.high_ms),
            "the window moved while both sweeps still fit inside it"
        );

        let past = trace(floor * 2.0);
        assert!(past.high_ms > deeper.high_ms, "the window did not follow");
        assert!(
            excursion(&past, 0).0 <= past.high_ms - past.centre_ms + 1e-4,
            "the curve left the box"
        );
    }

    /// The asymmetry a bucket brigade has is the thing the Analog flavour is for, and the
    /// picture is where it can be seen: the clock sweep reaches further out than in, and
    /// the linear one reaches equally both ways.
    #[test]
    fn the_clock_mapping_leans_the_curve_the_way_a_bucket_brigade_does() {
        let (up, down) = excursion(&sweep_trace(&setting()), 0);
        assert!(
            (up - down).abs() < 1e-3,
            "linear leans: {up} out, {down} in"
        );

        let clock = sweep_trace(&SweepSetting {
            mapping: ModMapping::Clock,
            depth_ms: 5.0,
            ..setting()
        });
        let (up, down) = excursion(&clock, 0);
        assert!(up > down * 1.2, "clock should lean: {up} out, {down} in");
        // And the window stays centred on the resting time, so the lean is what is seen
        // rather than being normalised away.
        assert!(
            clock.high_ms - clock.centre_ms >= clock.centre_ms - clock.low_ms,
            "the window recentred and hid the lean"
        );
    }

    /// Every voice gets a curve, and a voice told not to sweep draws the flat line that
    /// says so. A trimmed voice drawn at full depth would make the trims look like they
    /// do nothing.
    #[test]
    fn a_voice_told_not_to_sweep_draws_a_flat_line() {
        let mut trims = [1.0; MAX_TAPS];
        trims[1] = 0.0;
        let trace = sweep_trace(&SweepSetting {
            voices: 3,
            trims,
            ..setting()
        });
        assert_eq!(trace.voices.len(), 3);

        let (up, down) = excursion(&trace, 1);
        assert!(
            up < 1e-6 && down < 1e-6,
            "the still voice moved {up}/{down}"
        );
        for v in [0, 2] {
            let (up, _) = excursion(&trace, v);
            assert!(up > 1e-3, "voice {v} stopped sweeping too");
        }
    }

    /// The window always has height, including at zero depth, where every point is the
    /// same. The scope divides by this span, and a flat trace is the ordinary picture of a
    /// plugin sitting at its default with Depth wound off.
    #[test]
    fn the_window_is_never_a_single_point() {
        let flat = sweep_trace(&SweepSetting {
            depth_ms: 0.0,
            ..setting()
        });
        assert!(
            flat.high_ms > flat.low_ms,
            "{} to {}",
            flat.low_ms,
            flat.high_ms
        );
        assert!(flat.voices[0].iter().all(|&v| v == flat.centre_ms));
    }

    /// The shape axis reaches the picture, and reaches it as a shape rather than as a
    /// scale: a square spends most of the cycle at one end or the other, a triangle spends
    /// none of it there, and the sine is in between. Counting where the curve sits is what
    /// separates the three; their heights are the same.
    #[test]
    fn the_shape_axis_changes_where_the_curve_spends_its_time() {
        let at_the_ends = |shape: f32| {
            let trace = sweep_trace(&SweepSetting { shape, ..setting() });
            let (up, _) = excursion(&trace, 0);
            trace.voices[0]
                .iter()
                .filter(|&&v| (v - trace.centre_ms).abs() > up * 0.9)
                .count()
        };
        let (triangle, sine, square) = (at_the_ends(-1.0), at_the_ends(0.0), at_the_ends(1.0));
        assert!(
            triangle < sine && sine < square,
            "triangle {triangle}, sine {sine}, square {square}"
        );
    }

    /// Jitter is drawn, and it is drawn inside the excursion rather than on top of it: it
    /// is a blend into the sweep and the picture has to say so, or the Jitter knob reads
    /// as something that makes the sweep deeper.
    #[test]
    fn jitter_wanders_inside_the_curve_it_replaces() {
        let plain = sweep_trace(&setting());
        let jittered = sweep_trace(&SweepSetting {
            jitter: 0.5,
            ..setting()
        });

        let (up, down) = excursion(&jittered, 0);
        let (plain_up, _) = excursion(&plain, 0);
        assert!(
            up <= plain_up + 1e-4 && down <= plain_up + 1e-4,
            "jitter reached past the sweep: {up} out, {down} in, against {plain_up}"
        );
        assert!(
            jittered.voices[0]
                .iter()
                .zip(plain.voices[0].iter())
                .any(|(a, b)| (a - b).abs() > 1e-4),
            "jitter changed nothing"
        );
    }

    /// Every preset asks for values its own controls can actually take.
    ///
    /// A figure outside a parameter's range is not an error: the host clamps it, quietly,
    /// and the preset then sounds like something nobody wrote. The ranges are the only
    /// place that knows, so this asks them rather than repeating the numbers.
    #[test]
    fn every_preset_sets_values_its_own_controls_can_reach() {
        let p = ModulationParams::default();
        let within = |name: &str, preset: &str, param: &FloatParam, v: f32| {
            let (lo, hi) = (param.preview_plain(0.0), param.preview_plain(1.0));
            assert!(
                v >= lo && v <= hi,
                "{preset}'s {name} is {v}, outside {lo}..={hi}"
            );
        };
        for preset in PRESETS {
            let n = preset.name;
            within("Time", n, &p.sweep_time, preset.time_ms);
            within("Depth", n, &p.sweep_depth, preset.depth);
            within("Rate", n, &p.sweep_rate, preset.rate_hz);
            within("Shape", n, &p.sweep_shape, preset.shape);
            within("Skew", n, &p.sweep_skew, preset.skew);
            within("Bias", n, &p.sweep_bias, preset.bias);
            within("Jitter", n, &p.sweep_jitter, preset.jitter);
            within("Stereo", n, &p.sweep_stereo_phase, preset.stereo);
            within("Feedback", n, &p.sweep_feedback, preset.feedback);
            within("Mix", n, &p.sweep_mix, preset.mix);
            within("Spread", n, &p.spread, preset.spread);
            within("Character", n, &p.character, preset.character);
            within("Low Cut", n, &p.high_pass, preset.hp_hz);
            within("High Cut", n, &p.low_pass, preset.lp_hz);
            for (i, trim) in preset.trims.iter().enumerate() {
                assert!(
                    (0.0..=1.0).contains(trim),
                    "{n}'s voice {} trim is {trim}",
                    i + 2
                );
            }
            assert!(
                (1..=MAX_TAPS as i32).contains(&preset.voices),
                "{n} asks for {} voices",
                preset.voices
            );
        }
    }

    /// No two presets are the same sound.
    ///
    /// The same rule `--regions` holds the landmarks to: a name is only worth having if
    /// what it names measures differently from its neighbours. Read off the trace rather
    /// than off the fields, so two presets that differ only in something inaudible would
    /// still fail — which is the point.
    #[test]
    fn no_two_presets_draw_the_same_sweep() {
        let traces: Vec<(&str, SweepTrace)> = PRESETS
            .iter()
            .map(|preset| (preset.name, sweep_trace(&preset.sweep())))
            .collect();

        for (i, (a_name, a)) in traces.iter().enumerate() {
            for (b_name, b) in traces.iter().skip(i + 1) {
                let same_window = (a.high_ms - b.high_ms).abs() < 1e-3
                    && (a.low_ms - b.low_ms).abs() < 1e-3
                    && (a.cycle_ms - b.cycle_ms).abs() < 1e-3;
                let same_voices = a.voices.len() == b.voices.len()
                    && a.voices
                        .iter()
                        .zip(b.voices.iter())
                        .all(|(x, y)| x.iter().zip(y.iter()).all(|(p, q)| (p - q).abs() < 1e-4));
                assert!(
                    !(same_window && same_voices),
                    "{a_name} and {b_name} are the same sweep"
                );
            }
        }
    }

    /// Names are what the list is navigated by, so two the same is a list with a hole in
    /// it: the second is unreachable.
    #[test]
    fn every_preset_has_a_name_and_a_note_of_its_own() {
        let mut names: Vec<&str> = PRESETS.iter().map(|p| p.name).collect();
        let count = names.len();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), count, "two presets share a name");
        for preset in PRESETS {
            assert!(!preset.note.is_empty(), "{} has no note", preset.name);
        }
    }
}
