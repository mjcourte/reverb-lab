//! VST3 / CLAP wrapper around the reverb-lab DSP.
//!
//! Every parameter is exposed through the plain plugin API as a named, ranged,
//! formattable value, so a host such as REAPER builds a working generic panel even
//! though `editor` provides a custom one. That is a constraint rather than a leftover:
//! a control that cannot be expressed that way does not belong in the plugin.
//!
//! # Signal flow
//!
//! The chain itself is [`dsp_core::Engine`], whose header carries the diagram and the
//! table of what the feeds reach. It lives there rather than here so that a preset can be
//! measured through the path it describes (R53); this crate decides what the parameters
//! are, what the panel shows, and how a host's smoothed values become the engine's level
//! ramps.
//!
//! Five controls decide what you hear: the two input feeds, the send between the halves,
//! and the two output levels. Series and parallel are positions on them rather than a
//! routing mode (ADR-0029, R21), and the positions worth knowing are in the engine's
//! header.
//!
//! A feed and a level are not the same control seen twice: a feed decides what a half is
//! given, a level decides what it returns, and a tail already ringing hears which one you
//! moved.

pub mod assets;
pub mod background;
pub mod delay;
mod editor;
pub mod headless;
mod help;
pub mod micropitch;
mod presets;
pub(crate) mod raster;
pub mod reverb;
pub mod tremolo;

/// The vendor every front end in the suite reports to the host.
///
/// One copy, because a host groups plugins by it, and a suite that disagrees with itself
/// about its own vendor is listed twice.
pub const VENDOR_NAME: &str = "BitShop";

/// The Lab's name on its panel and in the host.
///
/// The front ends are `BitShop <module>`; this is the one that is all of them at once.
pub const TITLE: &str = "BitShop Lab";

/// The size the editor opens at, which is the size of its background artwork.
///
/// Public because `cargo xtask render` draws at this size by default, and a build tool
/// guessing the editor size is a build tool that goes stale.
pub const DEFAULT_EDITOR_SIZE: (u32, u32) = (assets::SIZE.0, assets::SIZE.1);

use dsp_core::{Channels, DenormalGuard, Engine, Family, GateAt, LfoShape, Settings, Topology};
use nice_plug::prelude::*;
use std::num::NonZeroU32;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;

/// Delay-line allocation bound. Changing this reallocates on `initialize`, never in
/// `process`.
const MAX_DELAY_SECS: f32 = 2.0;
/// Pre-delay allocation bound, in milliseconds.
const MAX_PREDELAY_MS: f32 = 500.0;
/// Fallback scratch size before the host tells us its real maximum block size.
const DEFAULT_MAX_BLOCK: usize = 1 << 14;

/// Which band of delay times the time control spans.
///
/// A single time parameter covering 0.1 ms to 2 s is four decades on one slider, and a
/// host's generic UI gives you a few hundred pixels for it: the flanger end ends up
/// unusable. A range selector trades one discrete choice for full resolution inside each
/// band, and additionally scales the available modulation depth, since a sweep depth
/// that suits a 1 ms flange is absurd on a 1 s delay.
///
/// Changing range re-interprets the time control rather than preserving the time in
/// milliseconds; switching from Long to Flange jumps the delay.
#[derive(Enum, Debug, Clone, Copy, PartialEq, Eq)]
pub enum DelayRange {
    #[name = "Flange: 0.1-20 ms"]
    Flange,
    #[name = "Chorus: 5-60 ms"]
    Chorus,
    #[name = "Short: 20-400 ms"]
    Short,
    #[name = "Long: 0.1-2 s"]
    Long,
}

impl DelayRange {
    /// Minimum and maximum delay time in milliseconds.
    pub const fn bounds_ms(self) -> (f32, f32) {
        match self {
            Self::Flange => (0.1, 20.0),
            Self::Chorus => (5.0, 60.0),
            Self::Short => (20.0, 400.0),
            Self::Long => (100.0, 2000.0),
        }
    }

    /// Modulation depth, in milliseconds, at a depth setting of 100 %.
    pub const fn max_mod_depth_ms(self) -> f32 {
        match self {
            Self::Flange => 5.0,
            Self::Chorus => 15.0,
            Self::Short => 30.0,
            Self::Long => 60.0,
        }
    }

    /// Map a normalised control value to milliseconds, logarithmically, so the control
    /// has constant *relative* resolution across the range.
    pub fn time_ms(self, norm: f32) -> f32 {
        let (lo, hi) = self.bounds_ms();
        lo * (hi / lo).powf(norm.clamp(0.0, 1.0))
    }

    /// Inverse of [`time_ms`](Self::time_ms), for typed-in values.
    pub fn norm_from_ms(self, ms: f32) -> f32 {
        let (lo, hi) = self.bounds_ms();
        (ms.max(1e-4) / lo).log(hi / lo).clamp(0.0, 1.0)
    }

    const fn to_u32(self) -> u32 {
        match self {
            Self::Flange => 0,
            Self::Chorus => 1,
            Self::Short => 2,
            Self::Long => 3,
        }
    }

    const fn from_u32(v: u32) -> Self {
        match v {
            0 => Self::Flange,
            1 => Self::Chorus,
            3 => Self::Long,
            _ => Self::Short,
        }
    }
}

/// How the plugin should treat the host's channels.
///
/// REAPER has no mono tracks, so a mono source arrives as two identical channels and the
/// plugin cannot tell that from genuinely stereo material. This says which it is.
#[derive(Enum, Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChannelMode {
    /// Sum to mono, process, and send the same signal to both outputs.
    #[name = "Mono -> Mono"]
    MonoToMono,
    /// Sum to mono, but let the stereo field develop in the wet path. The usual choice
    /// for a mono source, and the default.
    #[name = "Mono -> Stereo"]
    MonoToStereo,
    /// Keep left and right separate all the way through.
    #[name = "Stereo -> Stereo"]
    StereoToStereo,
    /// Stereo in and out with no coupling between the sides: the delay's cross-feed is
    /// forced off.
    #[name = "Dual Mono"]
    DualMono,
}

impl ChannelMode {
    /// The same choice as the engine understands it. The three questions this answers —
    /// sum the input, sum the output, keep the sides apart — are the engine's business;
    /// the names and their order in a menu are this crate's.
    fn from_core(channels: Channels) -> Self {
        match channels {
            Channels::MonoToMono => Self::MonoToMono,
            Channels::MonoToStereo => Self::MonoToStereo,
            Channels::StereoToStereo => Self::StereoToStereo,
            Channels::DualMono => Self::DualMono,
        }
    }

    fn to_core(self) -> Channels {
        match self {
            Self::MonoToMono => Channels::MonoToMono,
            Self::MonoToStereo => Channels::MonoToStereo,
            Self::StereoToStereo => Channels::StereoToStereo,
            Self::DualMono => Channels::DualMono,
        }
    }
}

/// Musical note lengths, as multiples of a quarter note.
///
/// `D` is dotted (one and a half) and `T` is a triplet (two thirds).
/// Which medium the character blocks imitate.
///
/// A choice rather than a position on the character axis, because the three differ in
/// kind and not in degree: a bucket brigade has no quantiser, a digital rack has no
/// clock-coupled filter, tape has neither and has wow that neither has. See
/// `dsp_core::controls::character::Flavour`.
#[derive(Enum, Debug, PartialEq, Eq, Clone, Copy)]
pub enum DelayFlavour {
    #[name = "Analog (BBD)"]
    Analog,
    #[name = "Tape"]
    Tape,
    #[name = "Digital"]
    Digital,
}

impl DelayFlavour {
    fn from_core(flavour: dsp_core::controls::character::Flavour) -> Self {
        use dsp_core::controls::character::Flavour;
        match flavour {
            Flavour::Analog => Self::Analog,
            Flavour::Tape => Self::Tape,
            Flavour::Digital => Self::Digital,
        }
    }

    fn to_core(self) -> dsp_core::controls::character::Flavour {
        match self {
            DelayFlavour::Analog => dsp_core::controls::character::Flavour::Analog,
            DelayFlavour::Tape => dsp_core::controls::character::Flavour::Tape,
            DelayFlavour::Digital => dsp_core::controls::character::Flavour::Digital,
        }
    }
}

#[derive(Enum, Debug, Clone, Copy, PartialEq, Eq)]
pub enum TempoDivision {
    #[name = "1/32"]
    ThirtySecond,
    #[name = "1/16 T"]
    SixteenthTriplet,
    #[name = "1/16"]
    Sixteenth,
    #[name = "1/16 D"]
    SixteenthDotted,
    #[name = "1/8 T"]
    EighthTriplet,
    #[name = "1/8"]
    Eighth,
    #[name = "1/8 D"]
    EighthDotted,
    #[name = "1/4 T"]
    QuarterTriplet,
    #[name = "1/4"]
    Quarter,
    #[name = "1/4 D"]
    QuarterDotted,
    #[name = "1/2"]
    Half,
    #[name = "1/2 D"]
    HalfDotted,
    #[name = "1/1"]
    Whole,
}

impl TempoDivision {
    /// Length in quarter notes, which is the unit the host reports tempo in.
    fn beats(self) -> f32 {
        match self {
            Self::ThirtySecond => 0.125,
            Self::SixteenthTriplet => 1.0 / 6.0,
            Self::Sixteenth => 0.25,
            Self::SixteenthDotted => 0.375,
            Self::EighthTriplet => 1.0 / 3.0,
            Self::Eighth => 0.5,
            Self::EighthDotted => 0.75,
            Self::QuarterTriplet => 2.0 / 3.0,
            Self::Quarter => 1.0,
            Self::QuarterDotted => 1.5,
            Self::Half => 2.0,
            Self::HalfDotted => 3.0,
            Self::Whole => 4.0,
        }
    }

    /// Length in milliseconds at the given tempo, clamped to what the delay can hold.
    ///
    /// Clamped against the delay's physical capacity rather than the Delay Range, on the
    /// reasoning that Range is only a curve for the manual knob: it decides how the
    /// knob's travel maps to time, and once a division is driving the time there is no
    /// knob to shape. Clamping to Range instead would make a synced 1/1 at 60 bpm depend
    /// on a control that is otherwise doing nothing.
    ///
    /// The clamp still bites at the extremes: 1/1 at 60 bpm is 4 s against a 2 s
    /// capacity, so slow tempos and long divisions land on the ceiling.
    fn time_ms(self, bpm: f32) -> f32 {
        let bpm = bpm.clamp(20.0, 999.0);
        (self.beats() * 60_000.0 / bpm).min(MAX_DELAY_SECS * 1000.0)
    }
}

/// Host-facing mirror of [`LfoShape`], so `dsp-core` stays free of plugin deps.
#[derive(Enum, Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModShape {
    #[name = "Sine"]
    Sine,
    #[name = "Triangle"]
    Triangle,
}

impl ModShape {
    fn from_core(shape: LfoShape) -> Self {
        match shape {
            LfoShape::Sine => Self::Sine,
            LfoShape::Triangle => Self::Triangle,
        }
    }

    pub(crate) fn to_core(self) -> LfoShape {
        match self {
            Self::Sine => LfoShape::Sine,
            Self::Triangle => LfoShape::Triangle,
        }
    }
}

/// Active delay-line count. 1, then even counts to 16: the matrix is built for any
/// of these, and even counts keep the line pairs balanced.
#[derive(Enum, Debug, Clone, Copy, PartialEq, Eq)]
pub enum LineCount {
    #[name = "1 line"]
    One,
    #[name = "2 lines"]
    Two,
    #[name = "4 lines"]
    Four,
    #[name = "8 lines"]
    Eight,
    #[name = "16 lines"]
    Sixteen,
}

impl LineCount {
    /// The menu entry for a count, rounded down to one that exists.
    ///
    /// Down rather than to the nearest, because the count is a ceiling the density spine
    /// works under: rounding up would let a preset be denser than it asked to be.
    fn from_count(lines: usize) -> Self {
        match lines {
            0..=1 => Self::One,
            2..=3 => Self::Two,
            4..=7 => Self::Four,
            8..=15 => Self::Eight,
            _ => Self::Sixteen,
        }
    }

    fn count(self) -> usize {
        match self {
            Self::One => 1,
            Self::Two => 2,
            Self::Four => 4,
            Self::Eight => 8,
            Self::Sixteen => 16,
        }
    }
}

/// Where the gate sits in the chain (the R18 item).
///
/// Two useful positions and they are different devices. Across the wet output it is the
/// gated-reverb sound: the tail is cut off rather than allowed to decay. Ahead of the
/// effects it is a dynamic feed, so quiet playing never enters the delay or the network
/// at all and the tail belongs to the notes that earned it.
/// Which application the editor is showing.
///
/// **Not a mode, and not a different effect.** Every application plays the same engine
/// with the same parameters, and nothing is switched off: Density still walks from a
/// delay to a wash wherever you are standing. What an application decides is which part
/// of the panel is on screen and which presets the menu offers, because the panel is one
/// instrument's worth of controls and the complaint it draws is that all of it is always
/// visible (D11, R70). ADR-0047.
///
/// It is persisted editor state rather than a parameter: a view is not a sound, a host
/// should not automate it, and a preset should not move the user's window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Application {
    /// Everything, which is what the plugin has always shown.
    Lab,
    Delay,
    Modulation,
    Reverb,
}

impl Application {
    pub const ALL: [Application; 4] = [Self::Lab, Self::Delay, Self::Modulation, Self::Reverb];

    pub fn label(self) -> &'static str {
        match self {
            Self::Lab => "Lab (everything)",
            Self::Delay => "Delay",
            Self::Modulation => "Modulation",
            Self::Reverb => "Reverb",
        }
    }

    /// Which of the editor's four columns this application draws.
    ///
    /// The column is the unit because the window's height model is per column and a test
    /// recounts it from the source: gating a column leaves that model exact, where gating
    /// a section inside one would make every count depend on which application is open.
    ///
    /// Which columns an application shows, now that each column is a set of modules
    /// rather than a kind of control. Early owns its own modulation, late owns Structure
    /// and its own, and what is left — tremolo, micropitch, dynamics — is in the third,
    /// which is why Modulation now asks for it and for Early both: chorus is a position
    /// of the delay, and the tremolo is not.
    pub fn columns(self) -> [bool; 4] {
        match self {
            // Early, late, the standalone modules, and the tail of the chain.
            Self::Lab => [true, true, true, true],
            Self::Delay => [true, false, false, true],
            Self::Modulation => [true, false, true, true],
            Self::Reverb => [false, true, true, true],
        }
    }

    /// Which presets the menu offers. The Lab offers all of them.
    pub fn shows(self, family: Family) -> bool {
        match self {
            Self::Lab => true,
            Self::Delay => matches!(family, Family::Delay),
            Self::Modulation => matches!(family, Family::Modulation),
            Self::Reverb => matches!(family, Family::Reverb),
        }
    }

    pub fn to_u32(self) -> u32 {
        match self {
            Self::Lab => 0,
            Self::Delay => 1,
            Self::Modulation => 2,
            Self::Reverb => 3,
        }
    }

    pub fn from_u32(value: u32) -> Self {
        match value {
            1 => Self::Delay,
            2 => Self::Modulation,
            3 => Self::Reverb,
            _ => Self::Lab,
        }
    }
}

#[derive(Enum, Debug, Clone, Copy, PartialEq, Eq)]
pub enum GatePosition {
    #[name = "Off"]
    Off,
    #[name = "Into Effects"]
    IntoEffects,
    #[name = "Wet Output"]
    WetOutput,
}

impl GatePosition {
    /// Where the engine should act. One enum for the menu, one for the chain, because
    /// the menu's names and order are not the chain's business.
    fn from_core(at: GateAt) -> Self {
        match at {
            GateAt::Off => Self::Off,
            GateAt::IntoEffects => Self::IntoEffects,
            GateAt::WetOutput => Self::WetOutput,
        }
    }

    fn to_core(self) -> GateAt {
        match self {
            Self::Off => GateAt::Off,
            Self::IntoEffects => GateAt::IntoEffects,
            Self::WetOutput => GateAt::WetOutput,
        }
    }
}

/// Host-facing mirror of [`Topology`].
#[derive(Enum, Debug, Clone, Copy, PartialEq, Eq)]
pub enum MixTopology {
    #[name = "Scatter (continuous)"]
    Scatter,
    #[name = "1 Ring (ping-pong)"]
    PingPong,
    #[name = "2 Rings"]
    TwoRings,
    #[name = "4 Rings"]
    FourRings,
    #[name = "8 Rings"]
    EightRings,
}

impl MixTopology {
    fn to_core(self) -> Topology {
        match self {
            Self::Scatter => Topology::Scatter,
            // One ring is exactly the old ping-pong, bit for bit.
            Self::PingPong => Topology::PingPong,
            // The group count must divide the line count, and the mixer takes the
            // nearest divisor downward, so asking for 8 rings on 4 lines gives 4.
            Self::TwoRings => Topology::Rings { groups: 2 },
            Self::FourRings => Topology::Rings { groups: 4 },
            Self::EightRings => Topology::Rings { groups: 8 },
        }
    }

    /// The menu entry for a topology. A ring count the menu does not offer takes the
    /// nearest entry below it, which is what the mixer would do with it anyway.
    fn from_core(topology: Topology) -> Self {
        match topology {
            Topology::Scatter => Self::Scatter,
            Topology::PingPong => Self::PingPong,
            Topology::Rings { groups } => match groups {
                0..=2 => Self::TwoRings,
                3..=4 => Self::FourRings,
                _ => Self::EightRings,
            },
        }
    }
}

/// Take the leading number out of a typed string such as `"12.5 ms"`.
fn parse_leading_f32(s: &str) -> Option<f32> {
    let t = s.trim();
    let end = t
        .find(|c: char| !(c.is_ascii_digit() || c == '.' || c == '-' || c == '+'))
        .unwrap_or(t.len());
    t[..end].parse().ok()
}

/// Format a delay time, keeping roughly three significant figures.
fn format_ms(ms: f32) -> String {
    if ms >= 100.0 {
        format!("{ms:.0} ms")
    } else if ms >= 10.0 {
        format!("{ms:.1} ms")
    } else {
        format!("{ms:.2} ms")
    }
}

/// Everything an engine-backed front end needs besides its parameters.
///
/// Split out of [`ReverbLab`] so that the resolve from parameters to `Settings`, and the
/// per-sample level writing that follows it, exist once for every front end that is a view
/// of `Engine` (ADR-0053). A front end is then its parameter groups, its panel and this.
pub(crate) struct EngineState {
    /// The current range, shared with the time parameters' formatters so they can print
    /// milliseconds. Updated from `render`; a host that is not processing will show a
    /// stale time until it resumes.
    pub range_state: Arc<AtomicU32>,
    pub sample_rate: f32,

    /// The chain itself, which lives in `dsp-core` so that what a preset does can be
    /// measured rather than assembled by hand from its components (R53). This crate's
    /// job is the parameters, the panel and the host contract; the order of the stages
    /// is not its business.
    pub engine: Engine,

    /// So the gate can be reset when it moves, rather than resuming with a stale
    /// envelope and whatever was left of its hold.
    pub gate_was: GatePosition,
    /// A mute as a smoothed gain rather than a branch. A `BoolParam` carries no
    /// smoother, and switching a level between 0 and 1 in one sample is a click on
    /// anything already sounding — which a tail always is, since that is when the button
    /// gets used. Same ramp as the levels, so a mute and a level drag sound alike.
    pub delay_gate: Smoother<f32>,
    pub late_gate: Smoother<f32>,
    /// Density as the engine currently has it, slew-limited towards the parameter.
    ///
    /// The one structural control that is not inaudible applied once a block, and the
    /// only one that needs its own limiter here. See [`DENSITY_SLEW_PER_SEC`].
    pub density_now: f32,
}

impl EngineState {
    pub(crate) fn new(range_state: Arc<AtomicU32>) -> Self {
        Self {
            range_state,
            sample_rate: 48_000.0,
            engine: Engine::new(
                48_000.0,
                DEFAULT_MAX_BLOCK,
                MAX_DELAY_SECS,
                MAX_PREDELAY_MS * 1e-3,
            ),
            gate_was: GatePosition::Off,
            delay_gate: Smoother::new(SmoothingStyle::Linear(GAIN_SMOOTH_MS)),
            late_gate: Smoother::new(SmoothingStyle::Linear(GAIN_SMOOTH_MS)),
            density_now: f32::NAN,
        }
    }

    /// The host owns the sample rate: 44.1, 48, 88.2, 96, 176.4 and 192 kHz all arrive
    /// here. Every coefficient is derived from it rather than hardcoded, and the delay
    /// buffers are reallocated for it.
    pub(crate) fn activate(&mut self, sample_rate: f32, max_block: usize) {
        self.sample_rate = sample_rate;
        self.engine.prepare(
            sample_rate,
            max_block,
            MAX_DELAY_SECS,
            MAX_PREDELAY_MS * 1e-3,
        );
    }

    /// Clears the tank and jumps every gate to wherever the buttons currently say, rather
    /// than ramping from the last session's value: there is nothing sounding to click.
    pub(crate) fn reset(&mut self, early_audible: bool, late_audible: bool) {
        self.engine.clear();
        self.delay_gate.reset(if early_audible { 1.0 } else { 0.0 });
        self.late_gate.reset(if late_audible { 1.0 } else { 0.0 });
        // Same argument for Density: with the tank cleared there is nothing for a glide
        // across the axis to be heard against, and arriving a second late would be worse
        // than arriving at once.
        self.density_now = f32::NAN;
    }

    /// Density, moved towards `target` by at most this block's share of
    /// [`DENSITY_SLEW_PER_SEC`], and returned.
    ///
    /// A non-finite stored value means "nothing to glide from" — the first block, and
    /// every `reset` — and snaps instead, so loading a session or starting the transport
    /// does not sweep the whole axis before the reverb is what the preset says. That also
    /// makes a zero sample rate safe, which is the state before `activate`: the step
    /// comes out infinite, the clamp is a no-op and the target is taken whole.
    fn density_towards(&mut self, target: f32, samples: usize) -> f32 {
        self.density_now = if self.density_now.is_finite() {
            let step = DENSITY_SLEW_PER_SEC * samples as f32 / self.sample_rate;
            self.density_now + (target - self.density_now).clamp(-step, step)
        } else {
            target
        };
        self.density_now
    }

    /// One block: resolve the parameters into `Settings`, apply them, write the level
    /// ramps per sample and run the chain.
    ///
    /// `bpm` is the host's tempo, taken as a number rather than read from the context
    /// here, because it is the one input that comes from the host rather than from a
    /// parameter. That is what keeps this free of the `ProcessContext<Self>` generic, and
    /// so shareable by every front end that is a view of `Engine`.
    pub(crate) fn render(
        &mut self,
        ep: &EngineParams,
        buffer: &mut Buffer,
        bpm: f32,
    ) -> ProcessStatus {
        let n = buffer.samples();
        // The shortest of the per-block buffers, not `dry_l`: three of them were once
        // sized at construction and never resized, so a block larger than
        // DEFAULT_MAX_BLOCK passed a guard that looked only at `dry_l` and then indexed
        // past the end. Asking the buffers their real length makes the next omission a
        // refused block rather than a panic on the audio thread.
        if n > self.engine.max_block() {
            return ProcessStatus::Error("block larger than the negotiated maximum");
        }

        // ---- block-rate structural parameters ----
        // Publish the range so the time parameters' formatters can print milliseconds.
        let range = ep.early.range.value();
        self.range_state.store(range.to_u32(), Ordering::Relaxed);

        // The mutes, retargeted per block and ramped per sample. Both act on what reaches
        // the output and neither touches the send, which is taken from the delay ahead of
        // its level and so is pre-fader already: muting the delay to listen to the tail
        // must not also stop feeding the tail.
        let (early_audible, late_audible) =
            audible_halves(ep.early.delay_mute.value(), ep.late.late_mute.value());
        let sr = self.sample_rate;
        self.delay_gate
            .set_target(sr, if early_audible { 1.0 } else { 0.0 });
        self.late_gate
            .set_target(sr, if late_audible { 1.0 } else { 0.0 });

        // Tempo sync. The host reports tempo in quarter notes per minute, and may report
        // none at all when the transport is stopped, so there is a fallback.
        let (time_l, time_r) = if ep.early.delay_sync.value() {
            let l = ep.early.delay_div_l.value().time_ms(bpm);
            let r = if ep.early.delay_link.value() {
                l
            } else {
                ep.early.delay_div_r.value().time_ms(bpm)
            };
            (l, r)
        } else {
            let l = range.time_ms(ep.early.delay_time_l.value());
            let r = if ep.early.delay_link.value() {
                l
            } else {
                range.time_ms(ep.early.delay_time_r.value())
            };
            (l, r)
        };
        // Per-line feedback, so two sides with different times can decay over the same
        // span: see StereoDelay::set_feedback_lr for the exponent rule.
        let fb_l = ep.early.delay_feedback.value();
        let fb_r = if ep.early.delay_fb_link.value() {
            fb_l
        } else {
            ep.early.delay_feedback_r.value()
        };

        // The gate's position is reset when it moves, rather than resuming with a stale
        // envelope and whatever was left of its hold.
        let gate_at = ep.gate.gate_position.value();
        if gate_at != self.gate_was {
            self.engine.gate_mut().reset();
            self.gate_was = gate_at;
        }

        // Everything the engine needs, resolved: normalised times become milliseconds,
        // divisions become milliseconds, links become two values, and the channel mode
        // becomes what it promises. Resolving here and applying there is what lets a
        // preset be measured through the path the plugin plays (ADR-0044) — there is one
        // implementation of "settings to components" and both callers use it.
        //
        // Offsets stay a percentage of whatever time is active, synced or not. That was
        // the open question for sync, and a percentage is the useful answer: at 100 %
        // sync with an offset the right side lands off the grid by a fixed proportion of
        // the beat, which is swing, where an absolute offset would drift against tempo.
        //
        // Density is the one setting here that is not read straight from its parameter:
        // see `density_towards` and DENSITY_SLEW_PER_SEC. It is limited on this side of
        // the spine because `DensitySpine` is a pure function of one number and should
        // stay one — a smoother in `dsp-core` would make what a preset means depend on
        // what was playing before it (R19).
        let density = self.density_towards(ep.continuum.late_density.value(), n);
        let settings = Settings {
            channels: ep.output.channel_mode.value().to_core(),
            delay_ms: (time_l, time_r),
            delay_offset: (
                ep.early.delay_offset_l.value(),
                ep.early.delay_offset_r.value(),
            ),
            feedback: (fb_l, fb_r),
            crossfeed: ep.early.delay_crossfeed.value(),
            delay_damping_hz: ep.early.delay_damping.value(),
            character: ep.early.delay_character.value(),
            flavour: ep.early.delay_flavour.value().to_core(),
            character_in_loop: ep.early.delay_char_in_loop.value(),
            delay_input_focus: ep.early.delay_input_focus.value(),
            taps: ep.early.delay_taps.value() as usize,
            tap_spacing: ep.early.delay_tap_spacing.value(),
            tap_decay_db: ep.early.delay_tap_decay.value(),
            tap_spread: ep.early.delay_tap_spread.value(),
            mod_depth_ms: ep.early.mod_depth.value() * range.max_mod_depth_ms(),
            mod_rate_hz: ep.early.mod_rate.value(),
            mod_shape: ep.early.mod_shape.value().to_core(),
            mod_skew: ep.early.mod_skew.value(),
            mod_stereo_phase_turns: ep.early.mod_stereo_phase.value() / 360.0,

            trem: dsp_core::TremSettings {
                rate_hz: ep.trem.trem_rate.value(),
                depth: ep.trem.trem_depth.value(),
                stereo_phase: ep.trem.trem_stereo_phase.value() / 360.0,
                shape: ep.trem.trem_shape.value().to_core(),
            },
            predelay_ms: ep.tail.late_predelay.value(),
            density,
            lines: ep.continuum.late_lines.value().count(),
            topology: ep.continuum.late_topology.value().to_core(),
            late_input_focus: ep.tail.late_input_focus.value(),
            decay_secs: ep.continuum.late_decay.value(),
            size: ep.continuum.late_size.value(),
            freeze: ep.late.late_freeze.value(),
            tone: ep.continuum.late_tone.value(),
            late_mod_depth: ep.tail.late_mod_depth.value(),
            late_mod_rate: ep.tail.late_mod_rate.value(),
            matrix_depth: ep.late.late_matrix_depth.value(),
            matrix_rate: ep.late.late_matrix_rate.value(),
            width: ep.late.late_width.value(),
            ring_amount: ep.late.late_ring_amount.value(),
            group_separation: ep.tail.late_group_separation.value(),
            micropitch_cents: ep.micro.micropitch_cents.value(),
            micropitch_mix: ep.micro.micropitch_mix.value(),
            post_hp_hz: ep.output.post_highpass.value(),
            post_lp_hz: ep.output.post_lowpass.value(),
            gate_at: gate_at.to_core(),
            gate: dsp_core::GateSettings {
                threshold_db: ep.gate.gate_threshold.value(),
                range_db: ep.gate.gate_range.value(),
                ratio: ep.gate.gate_ratio.value(),
                attack_ms: ep.gate.gate_attack.value(),
                hold_ms: ep.gate.gate_hold.value(),
                release_ms: ep.gate.gate_release.value(),
            },
            duck: dsp_core::DuckSettings {
                amount_db: ep.dynamics.duck_amount.value(),
                threshold_db: ep.dynamics.duck_threshold.value(),
                release_ms: ep.dynamics.duck_release.value(),
                swell: ep.dynamics.swell.value(),
            },
            ceiling_db: ep.output.output_ceiling.value(),
            // Placeholders: the levels this block actually uses are the ramps below, and
            // a host's smoothing is the whole reason they are ramps rather than numbers.
            levels: dsp_core::Levels::default(),
        };
        let routing = settings.apply_to(&mut self.engine);

        // The levels, written one per sample because the host smooths them its own way
        // and a block-linear approximation of that is audibly not the same on a moving
        // fader. The mutes ride on the two output levels: both act on what reaches the
        // output and neither touches the send, which is taken from the delay ahead of its
        // level and so is pre-fader already — muting the delay to listen to the tail must
        // not also stop feeding the tail.
        {
            let Self {
                engine,
                delay_gate,
                late_gate,
                ..
            } = self;
            let ramps = engine.levels_mut();
            for k in 0..n {
                ramps.input_to_delay[k] = ep.routing.input_to_delay.smoothed.next();
                ramps.input_to_reverb[k] = ep.routing.input_to_reverb.smoothed.next();
                ramps.send[k] = ep.early_mix.delay_send.smoothed.next();
                ramps.delay_level[k] = ep.early_mix.delay_level.smoothed.next() * delay_gate.next();
                ramps.late_level[k] = ep.continuum.late_level.smoothed.next() * late_gate.next();
                ramps.mix[k] = ep.output.mix.smoothed.next();
                ramps.output_gain[k] = ep.output.output_gain.smoothed.next();
                ramps.input_to_trem[k] = ep.routing.input_to_trem.smoothed.next();
                ramps.trem_to_delay[k] = ep.routing.trem_to_delay.smoothed.next();
                ramps.trem_to_reverb[k] = ep.routing.trem_to_reverb.smoothed.next();
                ramps.trem_level[k] = ep.trem.trem_level.smoothed.next();
                ramps.input_to_out[k] = ep.routing.input_to_out.smoothed.next();
            }
        }

        let channels = buffer.as_slice();
        let (left, right) = channels.split_at_mut(1);
        self.engine
            .process_in_place(&routing, &mut left[0][..n], &mut right[0][..n]);

        ProcessStatus::Normal
    }
}

pub struct ReverbLab {
    params: Arc<ReverbLabParams>,
    state: EngineState,
}

/// The detuner's two parameters, as a group a front end can own on its own.
///
/// The first of the groups ADR-0053 regroups `ReverbLabParams` into, so a front end composes
/// what it owns rather than inheriting all seventy-eight. Held with a plain `#[nested]`,
/// which inlines these fields without prefixing their IDs: `mpcents` and `mpmix` are what the
/// host was already promised and what it keeps being promised, which is the whole reason this
/// shape was chosen over a fresh struct per front end.
#[derive(Params)]
pub struct MicropitchGroup {
    #[id = "mpcents"]
    pub micropitch_cents: FloatParam,
    #[id = "mpmix"]
    pub micropitch_mix: FloatParam,
}

impl Default for MicropitchGroup {
    fn default() -> Self {
        Self {
            // Cheap where pitch shifting is not: the splice interval is
            // window / |1 - ratio|, so nine cents splices ~190x rarer than an octave.
            micropitch_cents: FloatParam::new(
                "Micropitch",
                9.0,
                FloatRange::Linear {
                    min: 0.0,
                    max: 50.0,
                },
            )
            .with_unit(" cents")
            .with_value_to_string(formatters::v2s_f32_rounded(1)),

            micropitch_mix: FloatParam::new(
                "Micropitch Mix",
                0.0,
                FloatRange::Linear { min: 0.0, max: 1.0 },
            )
            .with_unit(" %")
            .with_value_to_string(formatters::v2s_f32_percentage(1))
            .with_string_to_value(formatters::s2v_f32_percentage()),
        }
    }
}

/// The delay: the stereo delay in front of the network, with its taps, its character and
/// its modulation.
///
/// The one group that cannot be built with `Default`, because the two time parameters
/// format themselves against whichever range is selected and so close over the range's
/// atomic. That is why `range` belongs here rather than with the output: the formatter and
/// the control it reads have to be constructed together.
#[derive(Params)]
pub struct EarlyGroup {
    #[id = "range"]
    pub range: EnumParam<DelayRange>,
    #[id = "dtimel"]
    pub delay_time_l: FloatParam,
    #[id = "dtimer"]
    pub delay_time_r: FloatParam,
    #[id = "doffl"]
    pub delay_offset_l: FloatParam,
    #[id = "doffr"]
    pub delay_offset_r: FloatParam,
    #[id = "dsync"]
    pub delay_sync: BoolParam,
    #[id = "ddivl"]
    pub delay_div_l: EnumParam<TempoDivision>,
    #[id = "ddivr"]
    pub delay_div_r: EnumParam<TempoDivision>,
    #[id = "dlink"]
    pub delay_link: BoolParam,
    #[id = "dfbr"]
    pub delay_feedback_r: FloatParam,
    #[id = "dfblink"]
    pub delay_fb_link: BoolParam,
    #[id = "dfb"]
    pub delay_feedback: FloatParam,
    #[id = "dinfocus"]
    pub delay_input_focus: FloatParam,
    #[id = "dcross"]
    pub delay_crossfeed: FloatParam,
    #[id = "dtaps"]
    pub delay_taps: IntParam,
    #[id = "dtapsp"]
    pub delay_tap_spacing: FloatParam,
    #[id = "dtapdk"]
    pub delay_tap_decay: FloatParam,
    #[id = "dtapspr"]
    pub delay_tap_spread: FloatParam,
    #[id = "dchar"]
    pub delay_character: FloatParam,
    #[id = "dflav"]
    pub delay_flavour: EnumParam<DelayFlavour>,
    #[id = "dcloop"]
    pub delay_char_in_loop: BoolParam,
    #[id = "ddamp"]
    pub delay_damping: FloatParam,
    #[id = "dmute"]
    pub delay_mute: BoolParam,

    // ---- Delay modulation (chorus / flange) ----
    #[id = "moddepth"]
    pub mod_depth: FloatParam,
    #[id = "modrate"]
    pub mod_rate: FloatParam,
    #[id = "modskew"]
    pub mod_skew: FloatParam,
    #[id = "modshape"]
    pub mod_shape: EnumParam<ModShape>,
    #[id = "modphase"]
    pub mod_stereo_phase: FloatParam,
}

/// How much of the early stage is heard, and how much of it feeds the tail.
///
/// Split out of [`EarlyGroup`] so the Reverb front end can own these two without owning
/// the delay. They are not delay controls: they are the *amount* of a stage, and a panel
/// with no times, taps or feedback on it still has an opinion about how much early
/// reflection is in the sound and how hard it drives the tail.
///
/// Unlike the `TailGroup` split, no preset forced this one. The reverb presets were
/// checked first and every one of them leaves both at the base value — `Settings::default`
/// already has the early stage silent and the network up, "so a preset that writes nothing
/// about the halves still arrives as a reverb rather than as a delay". The boundary moved
/// for the control surface alone, which is the thinner reason of the two and is recorded
/// as such.
#[derive(Params)]
pub struct EarlyMixGroup {
    #[id = "dlevel"]
    pub delay_level: FloatParam,
    // Taken from the delay ahead of its level, so it is pre-fader: muting the delay to
    // listen to the tail must not also stop feeding the tail. It belongs to the delay
    // rather than to the feed matrix it was drawn beside, which is why it outlives the
    // matrix ADR-0053 deletes — a DAW chain can express the matrix, but not a send taken
    // from inside a stage.
    #[id = "dsend"]
    pub delay_send: FloatParam,
}

impl Default for EarlyMixGroup {
    fn default() -> Self {
        Self {
            delay_level: FloatParam::new(
                "Delay -> Out",
                0.0,
                FloatRange::Linear { min: 0.0, max: 1.0 },
            )
            .with_smoother(SmoothingStyle::Linear(GAIN_SMOOTH_MS))
            .with_unit(" %")
            .with_value_to_string(formatters::v2s_f32_percentage(1))
            .with_string_to_value(formatters::s2v_f32_percentage()),

            delay_send: FloatParam::new(
                "Delay -> Reverb Send",
                0.0,
                FloatRange::Linear { min: 0.0, max: 1.0 },
            )
            .with_smoother(SmoothingStyle::Linear(GAIN_SMOOTH_MS))
            .with_unit(" %")
            .with_value_to_string(formatters::v2s_f32_percentage(1))
            .with_string_to_value(formatters::s2v_f32_percentage()),
        }
    }
}

impl EarlyGroup {
    /// Builds the group against the shared delay range, which the two time parameters
    /// format and parse themselves against.
    pub fn new(range_state: Arc<AtomicU32>) -> Self {
        let (fmt_l, parse_l) = (Arc::clone(&range_state), Arc::clone(&range_state));
        let (fmt_r, parse_r) = (Arc::clone(&range_state), Arc::clone(&range_state));

        Self {
            range: EnumParam::new("Delay Range", DelayRange::Short),

            // Normalised, with the range doing the mapping; the formatter prints the
            // real time so the host still shows milliseconds.
            delay_time_l: FloatParam::new(
                "Delay Time L",
                0.5,
                FloatRange::Linear { min: 0.0, max: 1.0 },
            )
            .with_value_to_string(Arc::new(move |t| {
                format_ms(DelayRange::from_u32(fmt_l.load(Ordering::Relaxed)).time_ms(t))
            }))
            .with_string_to_value(Arc::new(move |s| {
                let range = DelayRange::from_u32(parse_l.load(Ordering::Relaxed));
                parse_leading_f32(s).map(|ms| range.norm_from_ms(ms))
            })),

            delay_time_r: FloatParam::new(
                "Delay Time R",
                0.65,
                FloatRange::Linear { min: 0.0, max: 1.0 },
            )
            .with_value_to_string(Arc::new(move |t| {
                format_ms(DelayRange::from_u32(fmt_r.load(Ordering::Relaxed)).time_ms(t))
            }))
            .with_string_to_value(Arc::new(move |s| {
                let range = DelayRange::from_u32(parse_r.load(Ordering::Relaxed));
                parse_leading_f32(s).map(|ms| range.norm_from_ms(ms))
            })),

            // Offsets are a fraction of that channel's own delay time, not a
            // time in ms, so 50 % interleaves the channels perfectly whatever
            // the delay time or tempo. The offset sits outside the feedback
            // loop, so the repeat spacing is unchanged: this is a ping-pong
            // pattern with no cross-feed.
            delay_offset_l: FloatParam::new(
                "Delay Offset L",
                0.0,
                FloatRange::Linear { min: 0.0, max: 1.0 },
            )
            .with_unit(" % of time")
            .with_value_to_string(formatters::v2s_f32_percentage(1))
            .with_string_to_value(formatters::s2v_f32_percentage()),

            delay_offset_r: FloatParam::new(
                "Delay Offset R",
                0.0,
                FloatRange::Linear { min: 0.0, max: 1.0 },
            )
            .with_unit(" % of time")
            .with_value_to_string(formatters::v2s_f32_percentage(1))
            .with_string_to_value(formatters::s2v_f32_percentage()),

            delay_link: BoolParam::new("Delay Link L/R", false),
            delay_sync: BoolParam::new("Delay Sync", false),
            delay_div_l: EnumParam::new("Delay Div L", TempoDivision::Eighth),
            delay_div_r: EnumParam::new("Delay Div R", TempoDivision::QuarterDotted),

            delay_feedback_r: FloatParam::new(
                "Delay Feedback R",
                0.35,
                FloatRange::Linear { min: 0.0, max: 1.5 },
            )
            .with_unit(" %")
            .with_value_to_string(formatters::v2s_f32_percentage(1))
            .with_string_to_value(formatters::s2v_f32_percentage()),

            // Defaults on, so every existing preset and session keeps one feedback.
            delay_fb_link: BoolParam::new("Feedback Link R to L", true),

            delay_feedback: FloatParam::new(
                "Delay Feedback",
                0.35,
                // Past unity, which is only safe while something in the loop is bounding
                // it. The engine holds anything above 0.995 back to it unless an in-loop
                // saturator is active, so this range is reachable with Character up and
                // Char In Loop on, and inert otherwise. At 1.5 a linear loop would reach
                // 1e7 over six seconds of 150 ms repeats; saturated it settles at 1.34.
                FloatRange::Linear { min: 0.0, max: 1.5 },
            )
            .with_unit(" %")
            .with_value_to_string(formatters::v2s_f32_percentage(1))
            .with_string_to_value(formatters::s2v_f32_percentage()),

            delay_crossfeed: FloatParam::new(
                "Delay Cross-feed",
                0.0,
                FloatRange::Linear { min: 0.0, max: 1.0 },
            )
            .with_unit(" %")
            .with_value_to_string(formatters::v2s_f32_percentage(1))
            .with_string_to_value(formatters::s2v_f32_percentage()),

            // The output pattern. One tap is the delay as it was before taps existed, so
            // the defaults here are what every existing patch already sounds like.
            delay_taps: IntParam::new("Taps", 1, IntRange::Linear { min: 1, max: 4 }),

            // Signed, and the sign is the whole point: forwards the pattern fills the
            // time after the first repeat, backwards it fills the time before it and the
            // lap becomes the figure (ADR-0046). Far enough backwards a tap would read
            // ahead of the input, which the line clamps rather than refuses — the usable
            // depth is a count of taps at a time.
            delay_tap_spacing: FloatParam::new(
                "Tap Spacing",
                1.0,
                FloatRange::Linear {
                    min: -1.0,
                    max: 2.0,
                },
            )
            .with_unit(" x")
            .with_value_to_string(formatters::v2s_f32_rounded(2)),

            delay_tap_decay: FloatParam::new(
                "Tap Decay",
                3.0,
                FloatRange::Linear {
                    min: 0.0,
                    max: 12.0,
                },
            )
            .with_unit(" dB")
            .with_value_to_string(formatters::v2s_f32_rounded(1)),

            delay_tap_spread: FloatParam::new(
                "Tap Spread",
                0.0,
                FloatRange::Linear { min: 0.0, max: 1.0 },
            )
            .with_unit(" %")
            .with_value_to_string(formatters::v2s_f32_percentage(1))
            .with_string_to_value(formatters::s2v_f32_percentage()),

            // One axis of degradation, per flavour. The flavour decides which blocks the
            // axis drives, because an eight-bit bucket brigade is not a thing.
            delay_character: FloatParam::new(
                "Delay Character",
                0.0,
                FloatRange::Linear { min: 0.0, max: 1.0 },
            )
            .with_unit(" %")
            .with_value_to_string(formatters::v2s_f32_percentage(1))
            .with_string_to_value(formatters::s2v_f32_percentage()),

            delay_flavour: EnumParam::new("Character Flavour", DelayFlavour::Tape),

            // In the loop each repeat passes through the blocks again, so grain and
            // distortion build as the echo dies; measured at +3.18 dB of accumulated
            // quantisation noise by repeat 6 against a post quantiser's +0.04 dB.
            delay_char_in_loop: BoolParam::new("Character In Loop", true),

            delay_damping: FloatParam::new(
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

            // Monitoring, not sound: both default off and neither is written by a
            // preset. See `audible_halves` for the rule, and `presets` for why the
            // preset exception is deliberate.
            delay_mute: BoolParam::new("Mute Delay", false),

            // ---- Delay modulation ----
            // Depth is a fraction of the range's own maximum, so one control stays
            // useful whether you are flanging at 1 ms or wobbling a 1 s delay.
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

            // One control over the shapes that exist rather than a longer list of them:
            // the analogue choruses worth copying are a sine that rises and falls at
            // different rates, which is not an entry in any table (R78, ADR-0029).
            mod_skew: FloatParam::new(
                "Mod Skew",
                0.0,
                FloatRange::Linear {
                    min: -1.0,
                    max: 1.0,
                },
            )
            .with_value_to_string(formatters::v2s_f32_rounded(2)),

            mod_shape: EnumParam::new("Mod Shape", ModShape::Sine),

            mod_stereo_phase: FloatParam::new(
                "Mod Stereo Phase",
                90.0,
                FloatRange::Linear {
                    min: 0.0,
                    max: 180.0,
                },
            )
            .with_unit(" deg")
            .with_value_to_string(formatters::v2s_f32_rounded(0)),

            delay_input_focus: FloatParam::new(
                "Delay Input",
                0.0,
                FloatRange::Linear { min: 0.0, max: 1.0 },
            )
            .with_unit(" %")
            .with_value_to_string(formatters::v2s_f32_percentage(1))
            .with_string_to_value(formatters::s2v_f32_percentage()),
        }
    }
}

/// What every front end ends with: the dry/wet blend, the level, the ceiling and the post
/// filters.
///
/// The one group no front end can do without, which is why it is a group rather than being
/// left in whichever struct happened to hold it. `Mix` is the master blend; the per-stage
/// levels live with their stages.
#[derive(Params)]
pub struct OutputGroup {
    #[id = "chanmode"]
    pub channel_mode: EnumParam<ChannelMode>,
    #[id = "mix"]
    pub mix: FloatParam,
    #[id = "outgain"]
    pub output_gain: FloatParam,
    #[id = "outceil"]
    pub output_ceiling: FloatParam,
    // Post tone, outside every feedback loop. NOT substitutes for the in-loop damping
    // controls: damping changes T60 per band, these change level per band and leave
    // every decay time alone.
    #[id = "posthp"]
    pub post_highpass: FloatParam,
    #[id = "postlp"]
    pub post_lowpass: FloatParam,
}

impl Default for OutputGroup {
    fn default() -> Self {
        Self {
            // Mono -> Stereo is both the commonest case for a reverb and exactly what the
            // plugin did before this existed, so it is the default.
            channel_mode: EnumParam::new("Channel Mode", ChannelMode::MonoToStereo),

            mix: FloatParam::new("Mix", 0.35, FloatRange::Linear { min: 0.0, max: 1.0 })
                .with_smoother(SmoothingStyle::Linear(GAIN_SMOOTH_MS))
                .with_unit(" %")
                .with_value_to_string(formatters::v2s_f32_percentage(1))
                .with_string_to_value(formatters::s2v_f32_percentage()),

            output_gain: FloatParam::new(
                "Output",
                nice_plug::util::db_to_gain(0.0),
                FloatRange::Skewed {
                    min: nice_plug::util::db_to_gain(-36.0),
                    max: nice_plug::util::db_to_gain(12.0),
                    factor: FloatRange::gain_skew_factor(-36.0, 12.0),
                },
            )
            .with_smoother(SmoothingStyle::Logarithmic(GAIN_SMOOTH_MS))
            .with_unit(" dB")
            .with_value_to_string(formatters::v2s_f32_gain_to_db(2))
            .with_string_to_value(formatters::s2v_f32_gain_to_db()),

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

            // ---- Delay ----
            // Post tone, outside every feedback loop. These are NOT substitutes for
            // the in-loop damping controls: damping changes T60 per band, these change
            // level per band and leave every decay time alone.
            post_highpass: FloatParam::new(
                "Post High-pass",
                POST_HP_MIN_HZ,
                FloatRange::Skewed {
                    min: POST_HP_MIN_HZ,
                    max: POST_HP_MAX_HZ,
                    factor: FloatRange::skew_factor(-1.0),
                },
            )
            .with_unit(" Hz")
            .with_value_to_string(formatters::v2s_f32_rounded(0)),

            post_lowpass: FloatParam::new(
                "Post Low-pass",
                POST_LP_MAX_HZ,
                FloatRange::Skewed {
                    min: POST_LP_MIN_HZ,
                    max: POST_LP_MAX_HZ,
                    factor: FloatRange::skew_factor(-1.0),
                },
            )
            .with_unit(" Hz")
            .with_value_to_string(formatters::v2s_f32_rounded(0)),
        }
    }
}

/// The feed matrix, which ADR-0053 deletes.
///
/// Grouped rather than left scattered precisely because it is going: play-testing rejected
/// the signal-path row, and a DAW chain expresses everything a triangular matrix can short
/// of one source feeding two destinations at independent gains, which is a bus. Keeping it
/// whole means the front ends that do not want it simply do not compose it, and when the
/// last one stops composing it the group goes in one piece.
#[derive(Params)]
pub struct RoutingGroup {
    // ---- Input feeds ----
    //
    // The two feeds that were hardcoded to unity. With these and the send, series,
    // parallel and the blend between them are positions on continuous controls rather
    // than a routing enum: there was never a structural obstruction here, only two
    // numbers nobody had exposed. ADR-0029 for the test a mode has to pass, R21.
    #[id = "infeedd"]
    pub input_to_delay: FloatParam,
    #[id = "infeedr"]
    pub input_to_reverb: FloatParam,
    // The tremolo's row of the same matrix: fed from the input, sending to the two
    // inserts after it, with a level of its own. Forward-only, which is what keeps the
    // three a DAG and so needs no stability argument.
    #[id = "infeedt"]
    pub input_to_trem: FloatParam,
    #[id = "tremdel"]
    pub trem_to_delay: FloatParam,
    #[id = "tremrev"]
    pub trem_to_reverb: FloatParam,
    #[id = "inout"]
    pub input_to_out: FloatParam,
}

impl Default for RoutingGroup {
    fn default() -> Self {
        Self {
            // Both default to unity, which is what they were before they were controls:
            // opening this version of the plugin sounds like the last one.
            //
            // These are *input* feeds. The `-> Out` levels remain output levels, and the
            // mutes act on the output side only, so the feeds, the levels and two
            // monitoring switches decide what reaches the ear. Turning a feed down
            // silences what a half is given; turning a level down silences what it
            // returns, and a tail already ringing hears the difference.
            input_to_delay: FloatParam::new(
                "Input -> Delay",
                1.0,
                FloatRange::Linear { min: 0.0, max: 1.0 },
            )
            .with_smoother(SmoothingStyle::Linear(GAIN_SMOOTH_MS))
            .with_unit(" %")
            .with_value_to_string(formatters::v2s_f32_percentage(1))
            .with_string_to_value(formatters::s2v_f32_percentage()),

            input_to_reverb: FloatParam::new(
                "Input -> Reverb",
                1.0,
                FloatRange::Linear { min: 0.0, max: 1.0 },
            )
            .with_smoother(SmoothingStyle::Linear(GAIN_SMOOTH_MS))
            .with_unit(" %")
            .with_value_to_string(formatters::v2s_f32_percentage(1))
            .with_string_to_value(formatters::s2v_f32_percentage()),

            // The tremolo's row of the feed matrix. Its input feed defaults to zero and
            // the rest with it, so the chain opens as the two-insert one it was before
            // the tremolo existed, and nothing a preset does not mention changes.
            input_to_trem: FloatParam::new(
                "Input -> Trem",
                0.0,
                FloatRange::Linear { min: 0.0, max: 1.0 },
            )
            .with_smoother(SmoothingStyle::Linear(GAIN_SMOOTH_MS))
            .with_unit(" %")
            .with_value_to_string(formatters::v2s_f32_percentage(1))
            .with_string_to_value(formatters::s2v_f32_percentage()),

            trem_to_delay: FloatParam::new(
                "Trem -> Delay",
                0.0,
                FloatRange::Linear { min: 0.0, max: 1.0 },
            )
            .with_smoother(SmoothingStyle::Linear(GAIN_SMOOTH_MS))
            .with_unit(" %")
            .with_value_to_string(formatters::v2s_f32_percentage(1))
            .with_string_to_value(formatters::s2v_f32_percentage()),

            trem_to_reverb: FloatParam::new(
                "Trem -> Reverb",
                0.0,
                FloatRange::Linear { min: 0.0, max: 1.0 },
            )
            .with_smoother(SmoothingStyle::Linear(GAIN_SMOOTH_MS))
            .with_unit(" %")
            .with_value_to_string(formatters::v2s_f32_percentage(1))
            .with_string_to_value(formatters::s2v_f32_percentage()),

            // The dry's own level, so every path out of the matrix has one. It scales
            // the dry before Mix blends it, which is two controls over one path: whether
            // that reads well is a play-testing question, not one the chain settles.
            input_to_out: FloatParam::new(
                "In -> Out",
                1.0,
                FloatRange::Linear { min: 0.0, max: 1.0 },
            )
            .with_smoother(SmoothingStyle::Linear(GAIN_SMOOTH_MS))
            .with_unit(" %")
            .with_value_to_string(formatters::v2s_f32_percentage(1))
            .with_string_to_value(formatters::s2v_f32_percentage()),
        }
    }
}

/// The tremolo, which the standalone Tremolo plugin does not use.
///
/// Its own front end is a chain over `dsp_core::Tremolo` with six parameters of its own
/// (ADR-0053), so this group exists for the engine-backed front ends that keep the tremolo
/// as an insert. `trem_level` travels with it rather than with the feed matrix, matching
/// `delay_level` and `late_level` sitting with their own stages.
#[derive(Params)]
pub struct TremGroup {
    // ---- Input modulation (tremolo) ----
    // Amplitude rather than delay time, so it belongs to the input and not to the delay
    // the block above modulates. Where it sits is not here: it is the feeds, with the
    // other two inserts' (S5, R90).
    #[id = "tremrate"]
    pub trem_rate: FloatParam,
    #[id = "tremdepth"]
    pub trem_depth: FloatParam,
    #[id = "tremshape"]
    pub trem_shape: EnumParam<ModShape>,
    #[id = "tremphase"]
    pub trem_stereo_phase: FloatParam,
    #[id = "tremlvl"]
    pub trem_level: FloatParam,
}

impl Default for TremGroup {
    fn default() -> Self {
        Self {
            trem_rate: FloatParam::new(
                "Trem Rate",
                4.0,
                FloatRange::Skewed {
                    min: 0.05,
                    max: dsp_core::effects::tremolo::MAX_RATE_HZ,
                    factor: FloatRange::skew_factor(-1.0),
                },
            )
            .with_unit(" Hz")
            .with_value_to_string(formatters::v2s_f32_rounded(2)),

            // Full depth reaches silence, so the top of this range is a gate with a sine
            // on it rather than a louder tremolo.
            trem_depth: FloatParam::new(
                "Trem Depth",
                0.6,
                FloatRange::Linear { min: 0.0, max: 1.0 },
            )
            .with_unit(" %")
            .with_value_to_string(formatters::v2s_f32_percentage(1)),

            trem_shape: EnumParam::new("Trem Shape", ModShape::Sine),

            // Half a turn is the two channels in opposition, which is an auto-pan and not
            // a tremolo at all — the same control reaching a different effect, so it is
            // one knob and not a mode (ADR-0029).
            trem_stereo_phase: FloatParam::new(
                "Trem Phase",
                0.0,
                FloatRange::Linear {
                    min: 0.0,
                    max: 360.0,
                },
            )
            .with_unit(" deg")
            .with_value_to_string(formatters::v2s_f32_rounded(0)),

            trem_level: FloatParam::new(
                "Trem -> Out",
                0.0,
                FloatRange::Linear { min: 0.0, max: 1.0 },
            )
            .with_smoother(SmoothingStyle::Linear(GAIN_SMOOTH_MS))
            .with_unit(" %")
            .with_value_to_string(formatters::v2s_f32_percentage(1))
            .with_string_to_value(formatters::s2v_f32_percentage()),
        }
    }
}

/// The seven controls that walk the one structure from a delay to a cloud, which every
/// engine-backed front end owns.
///
/// Split out of [`LateGroup`] because the Delay front end is owed these and not the rest.
/// ADR-0028 claims delay and reverb are one structure and Density is the control that
/// walks it, so a Delay plugin without Density would deny the thesis the project is built
/// on. Size, decay, tone and level come with it: Density chooses where on the axis you are,
/// and those four are what the position is heard as.
///
/// Line count and topology are here on narrower evidence. They are the network's own
/// structure rather than front-panel controls for a delay, but `Circulating Delay` is a
/// delay-family preset that runs entirely on the network at eight lines and a ping-pong
/// ring, and a preset that loads a ring the panel cannot move off is worse than a panel
/// with two controls more than it needs.
#[derive(Params)]
pub struct ContinuumGroup {
    #[id = "ldensity"]
    pub late_density: FloatParam,
    #[id = "llines"]
    pub late_lines: EnumParam<LineCount>,
    #[id = "ltopo"]
    pub late_topology: EnumParam<MixTopology>,
    #[id = "ldecay"]
    pub late_decay: FloatParam,
    #[id = "lsize"]
    pub late_size: FloatParam,
    #[id = "ltone"]
    pub late_tone: FloatParam,
    #[id = "llevel"]
    pub late_level: FloatParam,
}

impl ContinuumGroup {
    /// The group with the two defaults that differ between front ends supplied.
    ///
    /// Density and the reverb level are the only two: a Reverb opens as a cloud at full
    /// level, a Delay opens at the identity end of the same axis, and every other control
    /// here means the same thing wherever you are on it. The axis is shared (ADR-0028);
    /// where a front end starts on it is not.
    fn with_defaults(density: f32, level: f32) -> Self {
        Self {
            // See dsp_core::controls::density for why those six are not independent.
            late_density: FloatParam::new(
                "Density",
                density,
                FloatRange::Linear { min: 0.0, max: 1.0 },
            )
            .with_unit(" %")
            .with_value_to_string(formatters::v2s_f32_percentage(1))
            .with_string_to_value(formatters::s2v_f32_percentage()),

            // A CPU ceiling, not a sound-design control: the spine still walks the
            // whole journey, it just does so within this budget.
            late_lines: EnumParam::new("Lines (Max)", LineCount::Sixteen),

            late_topology: EnumParam::new("Mix Topology", MixTopology::Scatter),

            late_decay: FloatParam::new(
                "Decay (T60)",
                1.8,
                FloatRange::Skewed {
                    min: 0.05,
                    max: 20.0,
                    factor: FloatRange::skew_factor(-1.5),
                },
            )
            .with_unit(" s")
            .with_value_to_string(formatters::v2s_f32_rounded(2)),

            late_size: FloatParam::new(
                "Size",
                1.0,
                FloatRange::Linear {
                    min: LATE_SIZE_MIN,
                    max: LATE_SIZE_MAX,
                },
            )
            .with_value_to_string(formatters::v2s_f32_rounded(2)),

            // In-loop, and the only control that can make a band ring LONGER than
            // the calibrated decay. A damping low-pass can only ever shorten.
            late_tone: FloatParam::new("Tone", 0.5, FloatRange::Linear { min: 0.0, max: 1.0 })
                .with_unit(" %")
                .with_value_to_string(formatters::v2s_f32_percentage(1))
                .with_string_to_value(formatters::s2v_f32_percentage()),

            late_level: FloatParam::new(
                "Reverb -> Out",
                level,
                FloatRange::Linear { min: 0.0, max: 1.0 },
            )
            .with_smoother(SmoothingStyle::Linear(GAIN_SMOOTH_MS))
            .with_unit(" %")
            .with_value_to_string(formatters::v2s_f32_percentage(1))
            .with_string_to_value(formatters::s2v_f32_percentage()),
        }
    }

    /// Where a Delay front end opens: the identity end of the axis, with the network
    /// silent.
    ///
    /// An FDN whose mixing matrix is the identity is a bank of independent delay lines,
    /// so density at zero is not the reverb turned down — it is the delay (ADR-0028).
    /// The level is zero with it, because a delay that opened with a tail would be a
    /// reverb that happens to have a delay panel, which is the product confusion the
    /// suite exists to end. Both controls are on the panel, so walking to a cloud is one
    /// gesture away rather than hidden.
    pub fn for_delay() -> Self {
        Self::with_defaults(0.0, 0.0)
    }
}

impl Default for ContinuumGroup {
    /// Where the Lab and the Reverb open: a cloud at full level.
    fn default() -> Self {
        Self::with_defaults(1.0, 1.0)
    }
}

/// Where the tail starts, where it is fed, and whether it moves: the network controls a
/// delay turns out to need.
///
/// Split out of [`LateGroup`] on the presets, not on taste. Building the Delay front end
/// on the continuum alone failed its own check: `Circulating Delay` wants no pre-delay,
/// one injection point and no modulation, and `Dual Mono Delay` wants the rings fully
/// separated. Those are not the network interior — they are how a delay places and feeds
/// a tail, and a front end that could not reach them would load those presets quietly
/// wrong.
///
/// The modulation rate travels with its depth even though no preset asks for it,
/// because a depth control whose rate lives on another panel is half a control.
#[derive(Params)]
pub struct TailGroup {
    #[id = "lpre"]
    pub late_predelay: FloatParam,
    #[id = "linfocus"]
    pub late_input_focus: FloatParam,
    #[id = "lmoddep"]
    pub late_mod_depth: FloatParam,
    #[id = "lmodrate"]
    pub late_mod_rate: FloatParam,
    #[id = "lgsep"]
    pub late_group_separation: FloatParam,
}

impl Default for TailGroup {
    fn default() -> Self {
        Self {
            late_predelay: FloatParam::new(
                "Pre-delay",
                20.0,
                FloatRange::Skewed {
                    min: 0.0,
                    max: MAX_PREDELAY_MS,
                    factor: FloatRange::skew_factor(-1.5),
                },
            )
            .with_unit(" ms")
            .with_value_to_string(formatters::v2s_f32_rounded(1)),

            // Defaults to 0, so existing sessions are unchanged.
            late_input_focus: FloatParam::new(
                "Input Focus",
                0.0,
                FloatRange::Linear { min: 0.0, max: 1.0 },
            )
            .with_unit(" %")
            .with_value_to_string(formatters::v2s_f32_percentage(1))
            .with_string_to_value(formatters::s2v_f32_percentage()),

            // tail is heard as ringing even when it is spectrally smooth, and measurement
            // says the tail here *is* smooth: 29.9 % late-band peakiness against 29.6 %
            // for an ideally diffuse reference. So diffusion was never the lever;
            // modulation is, and its effect is temporal, which no spectral measure sees.
            // That makes it a judgement for ears, so it needs to be reachable.
            late_mod_depth: FloatParam::new(
                "Reverb Mod Depth",
                0.15,
                FloatRange::Skewed {
                    min: 0.0,
                    max: 3.0,
                    factor: FloatRange::skew_factor(-1.0),
                },
            )
            .with_unit(" ms")
            .with_value_to_string(formatters::v2s_f32_rounded(3)),

            // Movement without pitch movement. Delay modulation resamples, so it shifts
            // pitch — and in a feedback loop every pass shifts it again: 0.5 ms measured
            late_mod_rate: FloatParam::new(
                "Reverb Mod Rate",
                0.7,
                FloatRange::Skewed {
                    min: 0.05,
                    max: 5.0,
                    factor: FloatRange::skew_factor(-1.0),
                },
            )
            .with_unit(" Hz")
            .with_value_to_string(formatters::v2s_f32_rounded(2)),

            late_group_separation: FloatParam::new(
                "Ring Separation",
                0.0,
                FloatRange::Linear { min: 0.0, max: 1.0 },
            )
            .with_unit(" %")
            .with_value_to_string(formatters::v2s_f32_percentage(1))
            .with_string_to_value(formatters::s2v_f32_percentage()),
        }
    }
}

/// The network: everything behind the delay, which ADR-0053 gives to the Reverb front end
/// and, in part, to the Delay one.
///
/// The Delay front end needs `late_density`, `late_size`, `late_decay`, `late_tone` and
/// `late_level` whatever else it does without: Density is the control that walks a delay to
/// a cloud (ADR-0028), so a delay without it would deny the claim the project is built on,
/// and `Circulating Delay` is a delay-family preset that runs entirely on the network.
#[derive(Params)]
pub struct LateGroup {
    #[id = "lmtxdep"]
    pub late_matrix_depth: FloatParam,
    #[id = "lmtxrate"]
    pub late_matrix_rate: FloatParam,
    #[id = "lringamt"]
    pub late_ring_amount: FloatParam,
    #[id = "lwidth"]
    pub late_width: FloatParam,
    #[id = "lfreeze"]
    pub late_freeze: BoolParam,
    #[id = "lmute"]
    pub late_mute: BoolParam,
}

impl Default for LateGroup {
    fn default() -> Self {
        Self {
            // Promoted out of the macro, and the hardcoded 0.7 Hz rate with it. A static
            // 59.7 cents of spread in a three-second tail against the 3.8 cents a single
            // pass predicts. Rotating the mixing matrix resamples nothing, so the same
            // amount of movement costs 0.55 cents instead. Lossless at every setting,
            // measured to +0.08 dB at full depth.
            late_matrix_depth: FloatParam::new(
                "Matrix Mod Depth",
                0.25,
                FloatRange::Linear { min: 0.0, max: 1.0 },
            )
            .with_unit(" %")
            .with_value_to_string(formatters::v2s_f32_percentage(1))
            .with_string_to_value(formatters::s2v_f32_percentage()),

            late_matrix_rate: FloatParam::new(
                "Matrix Mod Rate",
                0.11,
                FloatRange::Skewed {
                    min: 0.01,
                    max: 4.0,
                    factor: FloatRange::skew_factor(-1.0),
                },
            )
            .with_unit(" Hz")
            .with_value_to_string(formatters::v2s_f32_rounded(2)),

            // Promoted out of the density macro. The spine widened the image as
            // density rose, which is reasonable for a reverb but wrong for a sparse
            // circulating delay, where wide pans are the whole point: at density
            // 0.10 the spine gave a spread of 0.300 and the taps nearly collapsed
            // to the centre. Density and stereo width are not the same axis.
            late_width: FloatParam::new("Width", 1.0, FloatRange::Linear { min: 0.0, max: 1.0 })
                .with_unit(" %")
                .with_value_to_string(formatters::v2s_f32_percentage(1))
                .with_string_to_value(formatters::s2v_f32_percentage()),

            late_ring_amount: FloatParam::new(
                "Ring Amount",
                1.0,
                FloatRange::Linear { min: 0.0, max: 1.0 },
            )
            .with_unit(" %")
            .with_value_to_string(formatters::v2s_f32_percentage(1))
            .with_string_to_value(formatters::s2v_f32_percentage()),

            // Infinite hold. Nearly free because the mixing matrix is orthogonal at
            // every setting, so unity gains preserve the state's energy exactly.
            late_freeze: BoolParam::new("Freeze", false),

            late_mute: BoolParam::new("Mute Reverb", false),
        }
    }
}

/// The gate and expander, which ADR-0053 gives to the Reverb front end alone, at the end.
///
/// One knob covers both: 1:1 is the bypass and 20:1 is indistinguishable from a hard gate,
/// so the mode switch the hardware needs is not reproduced here (ADR-0029).
#[derive(Params)]
pub struct GateGroup {
    #[id = "gatepos"]
    pub gate_position: EnumParam<GatePosition>,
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
            gate_position: EnumParam::new("Gate", GatePosition::Off),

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

            // 1:1 is the bypass and 20:1 is indistinguishable from a hard gate, so this
            // one knob covers both the gate and the expander the hardware splits into a
            // mode switch.
            gate_ratio: FloatParam::new(
                "Gate Ratio",
                20.0,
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
            .with_value_to_string(Arc::new(format_ms)),

            gate_hold: FloatParam::new(
                "Gate Hold",
                10.0,
                FloatRange::Skewed {
                    min: 0.0,
                    max: 500.0,
                    factor: FloatRange::skew_factor(-1.0),
                },
            )
            .with_value_to_string(Arc::new(format_ms)),

            gate_release: FloatParam::new(
                "Gate Release",
                100.0,
                FloatRange::Skewed {
                    min: 1.0,
                    max: 2_000.0,
                    factor: FloatRange::skew_factor(-1.0),
                },
            )
            .with_value_to_string(Arc::new(format_ms)),
        }
    }
}

/// Ducking and swell, which key on the input and act on the whole wet.
///
/// ADR-0053 gives this group to both the Delay and the Reverb front ends, because it has no
/// position in the chain to argue about: it is keyed on what comes in and applied to what
/// goes out, so either product can carry it without carrying the other's structure.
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
            .with_value_to_string(Arc::new(format_ms)),
        }
    }
}

#[derive(Params)]
pub struct ReverbLabParams {
    /// No longer persisted. The framework stopped saving window size with preset state,
    /// and `Arc<EguiEditorState>` is no longer a `PersistentField` — so a `#[persist]`
    /// here is not a lost nicety but a compile error.
    pub editor_state: std::sync::Arc<nice_plug_egui::EguiEditorState>,

    // ---- Output ----
    #[nested]
    pub output: OutputGroup,

    // ---- Post tone, outside every feedback loop ----
    #[nested]
    pub micro: MicropitchGroup,

    // ---- Delay section ----
    #[nested]
    pub early: EarlyGroup,
    #[nested]
    pub early_mix: EarlyMixGroup,

    /// Which application the editor shows. Persisted rather than automated: see
    /// [`Application`].
    #[persist = "application"]
    pub application: Arc<AtomicU32>,
    #[nested]
    pub routing: RoutingGroup,

    #[nested]
    pub trem: TremGroup,

    // ---- Late reflections (FDN) ----
    #[nested]
    pub continuum: ContinuumGroup,

    #[nested]
    pub tail: TailGroup,

    #[nested]
    pub late: LateGroup,

    // ---- Gate / expander ----
    #[nested]
    pub gate: GateGroup,

    #[nested]
    pub dynamics: DynamicsGroup,
}

impl Default for ReverbLab {
    fn default() -> Self {
        let range_state = Arc::new(AtomicU32::new(DelayRange::Short.to_u32()));
        Self {
            params: Arc::new(ReverbLabParams::new(Arc::clone(&range_state))),
            state: EngineState::new(range_state),
        }
    }
}

/// Gain controls are smoothed per sample; structural controls (delay times, decay,
/// size, filter cutoffs) are applied once per block, which is inaudible for them and
/// keeps transcendentals out of the inner loop.
const GAIN_SMOOTH_MS: f32 = 20.0;

/// How fast Density is allowed to travel, in fractions of its axis per second.
///
/// Density is the exception to the rule above: applied straight from `.value()` once a
/// block it steps audibly, because it moves six structural settings at once and the
/// per-line diffusion among them is read every sample. R19 and ADR-0049 removed the two
/// quantisations underneath it, which is what makes limiting the rate worth anything —
/// before that the step was the same height however slowly the control approached it.
///
/// A limit on the **rate**, not nice-plug's `SmoothingStyle::Linear`, which ramps over a
/// fixed *time* and so lets the per-block movement grow with the size of the jump. The
/// difference is the guarantee: this one holds however far the control is asked to
/// travel, where a fixed time also spends all of itself on the smallest nudge. `--bin
/// zipper` has the table it was chosen from, and ADR-0050 the rest of the reasoning.
///
/// What a rate limit cannot reach is a jump across a line-count boundary, which restarts
/// lines from zero state. That is R80, and it is an order of magnitude larger.
const DENSITY_SLEW_PER_SEC: f32 = 1.0;

/// Post filter bounds. The ends come from the engine, which is where the fact that a
/// filter at its end is bypassed outright rather than run near unity actually lives; the
/// inner bounds are this crate's own, because they are the parameter's useful range and
/// not a property of the chain.
use dsp_core::instrument::engine::{POST_HP_MIN_HZ, POST_LP_MAX_HZ};
const POST_HP_MAX_HZ: f32 = 1_000.0;
/// Size bounds. Named because the region reachability test sweeps them, and a test
/// carrying its own copy of a range is a test that stops meaning anything when the
/// range moves.
const LATE_SIZE_MIN: f32 = 0.25;
const LATE_SIZE_MAX: f32 = 2.0;
const POST_LP_MIN_HZ: f32 = 1_000.0;

/// Which halves the mutes leave audible, as `(early, late)`.
///
/// A free function because the rule is the whole feature and deserves to be testable
/// without a buffer.
///
/// Solo used to live here too, solo-in-place, with the desk's rule that mute wins over
/// solo on the same half. It was removed when the signal path became a feed matrix: a
/// mute on every send and every output says the same thing and more, since what solo was
/// for — hearing one path on its own — is any other path muted, and the matrix makes that
/// reachable without a second control that can contradict the first (R90).
fn audible_halves(early_mute: bool, late_mute: bool) -> (bool, bool) {
    (!early_mute, !late_mute)
}

impl Default for ReverbLabParams {
    fn default() -> Self {
        Self::new(Arc::new(AtomicU32::new(DelayRange::Short.to_u32())))
    }
}

impl ReverbLabParams {
    pub fn new(range_state: Arc<AtomicU32>) -> Self {
        Self {
            editor_state: crate::editor::default_state(),

            // The Lab: everything on screen, which is what the plugin showed before
            // applications existed, so an old session opens where it left off.
            application: Arc::new(AtomicU32::new(Application::Lab.to_u32())),

            output: OutputGroup::default(),

            micro: MicropitchGroup::default(),

            early: EarlyGroup::new(range_state),
            early_mix: EarlyMixGroup::default(),
            trem: TremGroup::default(),
            routing: RoutingGroup::default(),

            // ---- Late ----
            continuum: ContinuumGroup::default(),

            tail: TailGroup::default(),

            late: LateGroup::default(),

            gate: GateGroup::default(),

            dynamics: DynamicsGroup::default(),
        }
    }
}
/// The parameter groups an engine-backed front end resolves into [`Settings`].
///
/// A borrow of whatever groups a front end composes, rather than a struct that owns them,
/// so there is still exactly one resolve from parameters to `Settings` and every front end
/// reaches it. ADR-0053 splits the plugin into front ends that are views of `Engine` and
/// front ends that are chains over the core; this is what the first kind have in common.
///
/// A front end that does not put a group on its panel holds one at its defaults and lends
/// it here. That is not a special case: the feed matrix defaults to unity into both the
/// delay and the network with the tremolo rows silent, so a front end with no tremolo and
/// no routing row still plays through one chain, and what the network contributes is
/// decided by `late_level`, which is a continuum control and so always on the panel.
pub(crate) struct EngineParams<'a> {
    pub early: &'a EarlyGroup,
    pub early_mix: &'a EarlyMixGroup,
    pub continuum: &'a ContinuumGroup,
    pub tail: &'a TailGroup,
    pub late: &'a LateGroup,
    pub trem: &'a TremGroup,
    pub routing: &'a RoutingGroup,
    pub output: &'a OutputGroup,
    pub gate: &'a GateGroup,
    pub dynamics: &'a DynamicsGroup,
    pub micro: &'a MicropitchGroup,
}

impl ReverbLabParams {
    /// Every group, since the Lab is the front end that shows all of them.
    pub(crate) fn engine_params(&self) -> EngineParams<'_> {
        EngineParams {
            early: &self.early,
            early_mix: &self.early_mix,
            continuum: &self.continuum,
            tail: &self.tail,
            late: &self.late,
            trem: &self.trem,
            routing: &self.routing,
            output: &self.output,
            gate: &self.gate,
            dynamics: &self.dynamics,
            micro: &self.micro,
        }
    }
}

impl ReverbLab {
    /// `audible_halves` read from the live parameters.
    fn audible_halves_now(&self) -> (bool, bool) {
        let p = &self.params;
        audible_halves(p.early.delay_mute.value(), p.late.late_mute.value())
    }
}

impl Plugin for ReverbLab {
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

    type Editor = nice_plug_egui::EguiEditor<editor::ReverbLabApp>;
    type SysExMessage = ();
    type BackgroundTask = ();

    fn editor(&mut self, _async_executor: AsyncExecutor<Self>) -> Option<Self::Editor> {
        editor::create(self.params.clone())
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
        self.state.activate(
            buffer_config.sample_rate,
            (buffer_config.max_buffer_size as usize).max(1),
        );
        true
    }

    fn reset(&mut self) {
        let (early, late) = self.audible_halves_now();
        self.state.reset(early, late);
    }

    fn process(
        &mut self,
        buffer: &mut Buffer,
        _aux: &mut AuxiliaryBuffers,
        context: &mut impl ProcessContext<Self>,
    ) -> ProcessStatus {
        // Flush denormals for the duration of the callback and restore the host's
        // MXCSR on the way out. Without this the tail costs more than the signal.
        let _denormals = DenormalGuard::new();

        let p = Arc::clone(&self.params);
        let bpm = context.transport().tempo.unwrap_or(120.0) as f32;
        self.state.render(&p.engine_params(), buffer, bpm)
    }
}

impl ClapPlugin for ReverbLab {
    const CLAP_ID: &'static str = "dev.bitshop.lab";
    const CLAP_DESCRIPTION: Option<&'static str> =
        Some("Feedback delay network reverb with a full stereo delay front end");
    const CLAP_MANUAL_URL: Option<&'static str> = Some(Self::URL);
    const CLAP_SUPPORT_URL: Option<&'static str> = None;
    const CLAP_FEATURES: &'static [ClapFeature] = &[
        ClapFeature::AudioEffect,
        ClapFeature::Stereo,
        ClapFeature::Reverb,
        ClapFeature::Delay,
    ];
}

impl Vst3Plugin for ReverbLab {
    // Must be exactly 16 bytes and stable forever: it is how a host finds this plugin
    // inside saved projects.
    const VST3_CLASS_ID: [u8; 16] = *b"BitShopLab000001";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] = &[
        Vst3SubCategory::Fx,
        Vst3SubCategory::Reverb,
        Vst3SubCategory::Delay,
    ];
}

nice_export_clap!(
    ReverbLab,
    delay::ReverbLabDelay,
    tremolo::ReverbLabTremolo,
    micropitch::ReverbLabMicropitch,
    reverb::BitShopReverb
);
nice_export_vst3!(
    ReverbLab,
    delay::ReverbLabDelay,
    tremolo::ReverbLabTremolo,
    micropitch::ReverbLabMicropitch,
    reverb::BitShopReverb
);

#[cfg(test)]
mod tests {
    use super::*;
    use dsp_core::instrument::engine::{delay_input, reverb_input};

    /// The exact set of parameter IDs the host sees, pinned.
    ///
    /// An ID is a permanent promise: a project stores it, so changing, dropping or
    /// prefixing one silently loads a session with that control at its default. This list
    /// exists so the suite split can be proven not to touch them — the parameters are being
    /// regrouped into nested `Params` structs so each front end can own a subset, and plain
    /// `#[nested]` inlines fields without prefixing precisely so that this test keeps
    /// passing (ADR-0053).
    ///
    /// Deliberately the whole list rather than a count: a count cannot tell a rename from a
    /// reorder, and it was a count alone that let `Surface::for_name` go wrong.
    #[test]
    fn the_host_sees_exactly_these_parameter_ids() {
        const PINNED: [&str; 78] = [
            "chanmode",
            "dchar",
            "dcloop",
            "dcross",
            "ddamp",
            "ddivl",
            "ddivr",
            "dfb",
            "dfblink",
            "dfbr",
            "dflav",
            "dinfocus",
            "dlevel",
            "dlink",
            "dmute",
            "doffl",
            "doffr",
            "dsend",
            "dsync",
            "dtapdk",
            "dtaps",
            "dtapsp",
            "dtapspr",
            "dtimel",
            "dtimer",
            "duckamt",
            "duckrel",
            "duckthr",
            "gateatk",
            "gatehld",
            "gatepos",
            "gaterat",
            "gaterel",
            "gaterng",
            "gatethr",
            "infeedd",
            "infeedr",
            "infeedt",
            "inout",
            "ldecay",
            "ldensity",
            "lfreeze",
            "lgsep",
            "linfocus",
            "llevel",
            "llines",
            "lmoddep",
            "lmodrate",
            "lmtxdep",
            "lmtxrate",
            "lmute",
            "lpre",
            "lringamt",
            "lsize",
            "ltone",
            "ltopo",
            "lwidth",
            "mix",
            "moddepth",
            "modphase",
            "modrate",
            "modshape",
            "modskew",
            "mpcents",
            "mpmix",
            "outceil",
            "outgain",
            "posthp",
            "postlp",
            "range",
            "swell",
            "tremdel",
            "tremdepth",
            "tremlvl",
            "tremphase",
            "tremrate",
            "tremrev",
            "tremshape",
        ];

        let params = ReverbLabParams::default();
        let mut got: Vec<String> = params
            .param_map()
            .into_iter()
            .map(|(id, _, _)| id)
            .collect();
        got.sort_unstable();
        let got: Vec<&str> = got.iter().map(String::as_str).collect();

        let mut want: Vec<&str> = PINNED.to_vec();
        want.sort_unstable();
        assert_eq!(got, want, "the parameter IDs the host is promised");
    }

    /// No two plugins this crate exports may share an identity.
    ///
    /// Suite-wide, so it lives here rather than in any one front end's module: the claim is
    /// about the set, and a test owned by one member would have to be found and extended by
    /// whoever adds the next. **Every front end added to the suite belongs in the lists
    /// below**, and the count is asserted so that exporting one without listing it fails
    /// here rather than passing vacuously.
    ///
    /// A collision is the one part of a split a host will not forgive: a project saves the
    /// class ID, so the wrong plugin loads into a session that was mixed with the other.
    /// `nice_export_clap!` refuses duplicate CLAP IDs itself; nothing checks the class IDs.
    ///
    /// It asserts on `VST3_CLASS_ID` rather than the `PLATFORM_VST3_CLASS_ID` a host sees,
    /// which is sound because the platform form is the same bytes permuted within the
    /// GUID's fields, and a permutation is injective. Searching a built bundle for one of
    /// these as text finds nothing for that same reason, which is not a sign the plugin is
    /// missing — the factory carries the names.
    #[test]
    fn every_exported_plugin_has_an_identity_of_its_own() {
        use crate::delay::ReverbLabDelay;
        use crate::micropitch::ReverbLabMicropitch;
        use crate::reverb::BitShopReverb;
        use crate::tremolo::ReverbLabTremolo;

        let clap_ids = [
            <ReverbLab as ClapPlugin>::CLAP_ID,
            <ReverbLabDelay as ClapPlugin>::CLAP_ID,
            <ReverbLabTremolo as ClapPlugin>::CLAP_ID,
            <ReverbLabMicropitch as ClapPlugin>::CLAP_ID,
            <BitShopReverb as ClapPlugin>::CLAP_ID,
        ];
        let class_ids = [
            <ReverbLab as Vst3Plugin>::VST3_CLASS_ID,
            <ReverbLabDelay as Vst3Plugin>::VST3_CLASS_ID,
            <ReverbLabTremolo as Vst3Plugin>::VST3_CLASS_ID,
            <ReverbLabMicropitch as Vst3Plugin>::VST3_CLASS_ID,
            <BitShopReverb as Vst3Plugin>::VST3_CLASS_ID,
        ];
        let names = [
            <ReverbLab as Plugin>::NAME,
            <ReverbLabDelay as Plugin>::NAME,
            <ReverbLabTremolo as Plugin>::NAME,
            <ReverbLabMicropitch as Plugin>::NAME,
            <BitShopReverb as Plugin>::NAME,
        ];
        // Guards shrinkage only, and says so rather than reading as more than it is: the
        // length of a literal array is a compile-time fact, so this cannot notice a front
        // end added to `nice_export_clap!` and not to these three lists. Nothing here can
        // — the macro takes types and exposes no list to compare against. What it does
        // catch is an entry deleted from the lists, which would silently stop checking a
        // plugin that is still shipping.
        assert_eq!(clap_ids.len(), 5, "a front end stopped being checked here");

        for i in 0..clap_ids.len() {
            for j in (i + 1)..clap_ids.len() {
                assert_ne!(clap_ids[i], clap_ids[j], "two front ends share a CLAP id");
                assert_ne!(
                    class_ids[i], class_ids[j],
                    "{} and {} share a VST3 class id, so one loads in place of the other",
                    names[i], names[j]
                );
                assert_ne!(names[i], names[j], "two front ends share a name");
            }
        }
    }

    #[test]
    fn range_mapping_is_monotonic_and_hits_its_bounds() {
        for range in [
            DelayRange::Flange,
            DelayRange::Chorus,
            DelayRange::Short,
            DelayRange::Long,
        ] {
            let (lo, hi) = range.bounds_ms();
            assert!((range.time_ms(0.0) - lo).abs() < 1e-3, "{range:?} low end");
            assert!(
                (range.time_ms(1.0) - hi).abs() < hi * 1e-4,
                "{range:?} high end"
            );
            let mut prev = f32::NEG_INFINITY;
            for i in 0..=100 {
                let v = range.time_ms(i as f32 / 100.0);
                assert!(v > prev, "{range:?} not monotonic at {i}");
                prev = v;
            }
        }
    }

    #[test]
    fn range_mapping_round_trips() {
        for range in [
            DelayRange::Flange,
            DelayRange::Chorus,
            DelayRange::Short,
            DelayRange::Long,
        ] {
            for i in 0..=20 {
                let norm = i as f32 / 20.0;
                let back = range.norm_from_ms(range.time_ms(norm));
                assert!((back - norm).abs() < 1e-4, "{range:?} {norm} -> {back}");
            }
        }
    }

    #[test]
    fn range_index_round_trips() {
        for range in [
            DelayRange::Flange,
            DelayRange::Chorus,
            DelayRange::Short,
            DelayRange::Long,
        ] {
            assert_eq!(DelayRange::from_u32(range.to_u32()), range);
        }
    }

    /// The flange range must reach short enough times for a sharp comb, and the long
    /// range must not exceed what the delay lines were allocated for.
    #[test]
    fn ranges_are_musically_and_physically_sane() {
        assert!(DelayRange::Flange.bounds_ms().0 <= 0.5);
        assert!(DelayRange::Long.bounds_ms().1 <= MAX_DELAY_SECS * 1000.0);
        // Chorus and flange ranges must overlap so there is no unreachable gap.
        assert!(DelayRange::Flange.bounds_ms().1 >= DelayRange::Chorus.bounds_ms().0);
        assert!(DelayRange::Chorus.bounds_ms().1 >= DelayRange::Short.bounds_ms().0);
        assert!(DelayRange::Short.bounds_ms().1 >= DelayRange::Long.bounds_ms().0);
    }

    #[test]
    fn parses_typed_times() {
        assert_eq!(parse_leading_f32("12.5 ms"), Some(12.5));
        assert_eq!(parse_leading_f32("  250ms "), Some(250.0));
        assert_eq!(parse_leading_f32("0.75"), Some(0.75));
        assert_eq!(parse_leading_f32("nonsense"), None);
    }

    #[test]
    fn channel_modes_agree_on_what_they_promise() {
        use ChannelMode::*;
        // Mono modes collapse the input; stereo modes do not.
        assert!(!MonoToMono.to_core().stereo_in());
        assert!(!MonoToStereo.to_core().stereo_in());
        assert!(StereoToStereo.to_core().stereo_in());
        assert!(DualMono.to_core().stereo_in());
        // Only the fully mono mode collapses the output.
        assert!(MonoToMono.to_core().mono_out());
        assert!(!MonoToStereo.to_core().mono_out());
        assert!(!StereoToStereo.to_core().mono_out());
        assert!(!DualMono.to_core().mono_out());
        // Only Dual Mono forces the sides apart.
        assert!(DualMono.to_core().isolate_sides());
        assert!(!StereoToStereo.to_core().isolate_sides());
        assert!(!MonoToMono.to_core().isolate_sides());
    }

    #[test]
    fn every_channel_mode_has_a_readable_name() {
        // These strings are what the host and the editor show, so a missing or duplicated
        // one is a user-visible bug rather than a cosmetic one.
        let names = ChannelMode::variants();
        assert_eq!(names.len(), 4, "expected four modes, got {names:?}");
        for name in names {
            assert!(!name.is_empty());
            assert!(
                name.contains("Mono") || name.contains("Stereo"),
                "{name} does not say what it does"
            );
        }
        let mut sorted = names.to_vec();
        sorted.sort_unstable();
        sorted.dedup();
        assert_eq!(
            sorted.len(),
            names.len(),
            "duplicate mode name in {names:?}"
        );
        // And the index round-trip the editor's selector relies on.
        for (i, _) in names.iter().enumerate() {
            assert_eq!(ChannelMode::from_index(i).to_index(), i);
        }
    }

    #[test]
    fn every_menu_choice_survives_the_trip_through_the_core() {
        // The preset table is resolved settings and the menus are this crate's, so every
        // preset click goes core -> menu and every block goes menu -> core. A variant
        // that maps to the wrong one on the way back is silent: the preset loads, the
        // sound is someone else's.
        for mode in [
            ChannelMode::MonoToMono,
            ChannelMode::MonoToStereo,
            ChannelMode::StereoToStereo,
            ChannelMode::DualMono,
        ] {
            assert_eq!(ChannelMode::from_core(mode.to_core()), mode, "{mode:?}");
        }
        for flavour in [
            DelayFlavour::Analog,
            DelayFlavour::Tape,
            DelayFlavour::Digital,
        ] {
            assert_eq!(
                DelayFlavour::from_core(flavour.to_core()),
                flavour,
                "{flavour:?}"
            );
        }
        for shape in [ModShape::Sine, ModShape::Triangle] {
            assert_eq!(ModShape::from_core(shape.to_core()), shape, "{shape:?}");
        }
        for at in [
            GatePosition::Off,
            GatePosition::IntoEffects,
            GatePosition::WetOutput,
        ] {
            assert_eq!(GatePosition::from_core(at.to_core()), at, "{at:?}");
        }
        for topology in [
            MixTopology::Scatter,
            MixTopology::PingPong,
            MixTopology::TwoRings,
            MixTopology::FourRings,
            MixTopology::EightRings,
        ] {
            assert_eq!(
                MixTopology::from_core(topology.to_core()),
                topology,
                "{topology:?}"
            );
        }
        for lines in [
            LineCount::One,
            LineCount::Two,
            LineCount::Four,
            LineCount::Eight,
            LineCount::Sixteen,
        ] {
            assert_eq!(LineCount::from_count(lines.count()), lines, "{lines:?}");
        }
    }

    #[test]
    fn every_preset_can_be_written_back_into_the_controls() {
        // A resolved preset cannot be inverted, so the annex in `presets::Surface` says
        // which range and which divisions it was written in. What that cannot fix is a
        // setting the controls have no way to express: a line count between the menu's
        // steps, or a sweep deeper than the range allows. Either loads as a preset that
        // is quietly not the preset.
        for p in presets::all() {
            let n = p.name;
            let s = &p.settings;
            assert_eq!(
                LineCount::from_count(s.lines).count(),
                s.lines,
                "{n}: {} lines is between the menu's steps",
                s.lines
            );
            let depth = s.mod_depth_ms / p.surface.range.max_mod_depth_ms();
            assert!(
                (0.0..=1.0).contains(&depth),
                "{n}: {} ms of sweep is more than {:?} allows",
                s.mod_depth_ms,
                p.surface.range
            );
            assert_eq!(
                MixTopology::from_core(s.topology).to_core(),
                s.topology,
                "{n}: the topology menu cannot express {:?}",
                s.topology
            );
        }
    }

    #[test]
    fn every_application_is_a_panel_and_a_menu_that_exist() {
        // An application that showed no columns would be an empty window, and one whose
        // families have no presets would be a menu that opens on nothing. Both are the
        // kind of mistake that only shows up in a host.
        let presets = presets::all();
        for app in Application::ALL {
            assert!(
                app.columns().iter().any(|shown| *shown),
                "{} shows no columns",
                app.label()
            );
            assert!(
                presets.iter().any(|p| app.shows(p.family)),
                "{} offers no presets",
                app.label()
            );
            assert_eq!(
                Application::from_u32(app.to_u32()),
                app,
                "{} does not survive being saved",
                app.label()
            );
        }
        // Every column belongs to somebody: a column no application draws is a section
        // of the panel that has become unreachable without anyone noticing, which is the
        // failure R82 and the audit after it turned up twice in the DSP.
        for column in 0..4 {
            assert!(
                Application::ALL.iter().any(|app| app.columns()[column]),
                "column {column} is drawn by no application"
            );
        }
        // The Lab is the whole thing, which is what makes it the default and the
        // fallback: nothing can be reachable only from a narrower view.
        assert_eq!(Application::Lab.columns(), [true; 4]);
        assert!(
            presets.iter().all(|p| Application::Lab.shows(p.family)),
            "the Lab hides a preset"
        );
    }

    #[test]
    fn an_unknown_saved_application_opens_the_lab() {
        // Sessions outlive versions: one saved by a build that had more applications than
        // this one must open on everything rather than on an empty window.
        assert_eq!(Application::from_u32(99), Application::Lab);
    }

    /// One block of 64 at 48 kHz, which is what the tests below step by.
    fn one_block_step() -> f32 {
        DENSITY_SLEW_PER_SEC * 64.0 / 48_000.0
    }

    #[test]
    fn density_takes_the_first_block_whole_and_glides_after_it() {
        let mut plugin = ReverbLab::default();
        // Nothing has sounded yet, so the first block takes the parameter as it stands
        // however far that is from the default: a session opening on a dense preset must
        // be dense, not sweep up to it over a second.
        assert_eq!(plugin.state.density_towards(0.9, 64), 0.9);
        // After that it is limited, and limited from where it actually is rather than
        // from where the parameter was.
        let want = 0.9 - one_block_step();
        let got = plugin.state.density_towards(0.2, 64);
        assert!((got - want).abs() < 1e-6, "expected {want}, got {got}");
    }

    #[test]
    fn density_never_moves_faster_than_its_limit_however_far_it_is_asked_to() {
        let mut plugin = ReverbLab::default();
        plugin.state.density_towards(0.0, 64);
        let step = one_block_step();
        let mut previous = 0.0;
        // The whole axis asked for at once, which is what a preset recall does. The
        // guarantee is per block and does not depend on the size of the jump — which is
        // the reason this is a rate limit and not `SmoothingStyle::Linear`, whose step
        // grows with the distance.
        for block in 0..1_200 {
            let now = plugin.state.density_towards(1.0, 64);
            assert!(
                now - previous <= step + 1e-7,
                "block {block} moved {} against a limit of {step}",
                now - previous
            );
            previous = now;
        }
        // And it does arrive: a whole axis at one axis a second is 750 blocks of 64.
        assert!(
            (previous - 1.0).abs() < 1e-6,
            "stopped short, at {previous}"
        );
    }

    #[test]
    fn density_takes_a_block_whole_again_after_a_reset() {
        let mut plugin = ReverbLab::default();
        plugin.state.density_towards(0.0, 64);
        plugin.state.density_towards(1.0, 64);
        assert!(plugin.state.density_now < 1.0, "the glide never started");
        // `reset` means the tank is cleared, so there is nothing for a glide to be heard
        // against and arriving a second late would be the worse of the two.
        plugin.reset();
        assert_eq!(plugin.state.density_towards(1.0, 64), 1.0);
    }

    #[test]
    fn preset_names_are_unique_and_described() {
        let all = presets::all();
        assert!(all.len() >= 10, "only {} presets", all.len());
        let mut names: Vec<&str> = all.iter().map(|p| p.name).collect();
        for p in &all {
            assert!(!p.name.is_empty(), "a preset has no name");
            assert!(!p.note.is_empty(), "{} has no description", p.name);
        }
        names.sort_unstable();
        let before = names.len();
        names.dedup();
        assert_eq!(before, names.len(), "duplicate preset name");
    }

    #[test]
    fn every_preset_value_is_inside_its_parameter_range() {
        // A preset value outside its parameter's range does not fail loudly, it clamps,
        // and the preset then sounds like something nobody chose. Round-tripping each
        // value through the parameter's own normalisation catches that: the trip is
        // lossless for a legal value and lossy for one that had to be clamped.
        let params = ReverbLabParams::default();
        let check = |name: &str, label: &str, param: &FloatParam, value: f32| {
            let back = param.preview_plain(param.preview_normalized(value));
            let tolerance = (value.abs() * 1e-3).max(1e-4);
            assert!(
                (back - value).abs() <= tolerance,
                "{name}: {label} {value} is out of range (clamped to {back})"
            );
        };
        for p in presets::all() {
            let n = p.name;
            check(n, "mix", &params.output.mix, p.settings.levels.mix);
            check(
                n,
                "post_highpass",
                &params.output.post_highpass,
                p.settings.post_hp_hz,
            );
            check(
                n,
                "post_lowpass",
                &params.output.post_lowpass,
                p.settings.post_lp_hz,
            );
            check(
                n,
                "delay_offset_l",
                &params.early.delay_offset_l,
                p.settings.delay_offset.0,
            );
            check(
                n,
                "delay_offset_r",
                &params.early.delay_offset_r,
                p.settings.delay_offset.1,
            );
            check(
                n,
                "delay_feedback",
                &params.early.delay_feedback,
                p.settings.feedback.0,
            );
            check(
                n,
                "delay_crossfeed",
                &params.early.delay_crossfeed,
                p.settings.crossfeed,
            );
            check(
                n,
                "delay_damping",
                &params.early.delay_damping,
                p.settings.delay_damping_hz,
            );
            check(
                n,
                "delay_level",
                &params.early_mix.delay_level,
                p.settings.levels.delay_level,
            );
            check(
                n,
                "delay_send",
                &params.early_mix.delay_send,
                p.settings.levels.send,
            );
            check(
                n,
                "input_to_delay",
                &params.routing.input_to_delay,
                p.settings.levels.input_to_delay,
            );
            check(
                n,
                "input_to_reverb",
                &params.routing.input_to_reverb,
                p.settings.levels.input_to_reverb,
            );
            // Depth is a fraction of what the range allows, which is how it is stored and
            // what the write-back divides by.
            check(
                n,
                "mod_depth",
                &params.early.mod_depth,
                p.settings.mod_depth_ms / p.surface.range.max_mod_depth_ms(),
            );
            check(
                n,
                "mod_rate",
                &params.early.mod_rate,
                p.settings.mod_rate_hz,
            );
            check(
                n,
                "mod_stereo_phase",
                &params.early.mod_stereo_phase,
                p.settings.mod_stereo_phase_turns * 360.0,
            );
            check(
                n,
                "late_predelay",
                &params.tail.late_predelay,
                p.settings.predelay_ms,
            );
            check(
                n,
                "late_density",
                &params.continuum.late_density,
                p.settings.density,
            );
            check(
                n,
                "late_input_focus",
                &params.tail.late_input_focus,
                p.settings.late_input_focus,
            );
            check(
                n,
                "late_decay",
                &params.continuum.late_decay,
                p.settings.decay_secs,
            );
            check(n, "late_size", &params.continuum.late_size, p.settings.size);
            check(
                n,
                "late_level",
                &params.continuum.late_level,
                p.settings.levels.late_level,
            );

            // Delay times are given in milliseconds and must fall inside the range the
            // preset selects, or the normalised value clamps at an end stop.
            for (label, ms) in [
                ("delay_ms_l", p.settings.delay_ms.0),
                ("delay_ms_r", p.settings.delay_ms.1),
            ] {
                let norm = p.surface.range.norm_from_ms(ms);
                assert!(
                    (0.0..=1.0).contains(&norm),
                    "{n}: {label} {ms} ms is outside {:?} ({:.1}-{:.1} ms), norm {norm:.3}",
                    p.surface.range,
                    p.surface.range.time_ms(0.0),
                    p.surface.range.time_ms(1.0)
                );
            }
        }
    }

    #[test]
    fn the_delay_presets_and_the_reverb_presets_are_actually_different() {
        // A preset list where everything sounds alike is worse than none, because it
        // suggests the space has been explored when it has not.
        let all = presets::all();
        let by = |name: &str| all.iter().find(|p| p.name == name).unwrap().clone();
        let slapback = by("Slapback");
        let cathedral = by("Cathedral");
        // The delay presets lean on the delay; the reverb presets silence it.
        assert!(
            slapback.settings.levels.delay_level > 0.5
                && slapback.settings.levels.late_level < 0.01
        );
        assert!(
            cathedral.settings.levels.late_level > 0.5
                && cathedral.settings.levels.delay_level < 0.01
        );
        // And the two ends of the reverb landmarks differ on every axis that defines one.
        let ambience = by("Ambience");
        assert!(cathedral.settings.size > ambience.settings.size * 2.0);
        // Effective brightness, not in-loop damping alone. Cathedral now keeps
        // its in-loop damping mild and takes the darkness in the post filter,
        // because heavy in-loop damping narrows the band that is still decaying
        // and a narrowband tail throbs. Whichever filter is lower sets the top.
        // Brightness now lives entirely outside the loop: the tone macro keeps loop
        // damping in the safe band, so the post low-pass is what makes a preset dark.
        let brightness = |p: &crate::presets::Preset| p.settings.post_lp_hz;
        assert!(
            brightness(&cathedral) < brightness(&ambience) * 0.5,
            "Cathedral should be much darker overall: {} against {}",
            brightness(&cathedral),
            brightness(&ambience)
        );
        assert!(cathedral.settings.decay_secs > ambience.settings.decay_secs * 5.0);
        // Circulating Delay is the one that needs the ring and the focused input.
        let circ = by("Circulating Delay");
        assert_eq!(circ.settings.topology, Topology::PingPong);
        assert!(circ.settings.late_input_focus > 0.9);
        assert!(
            circ.settings.density < 0.3,
            "a circulating delay must stay sparse"
        );
    }

    /// The guard in `process` and the buffers it guards have to agree about the longest
    /// block, and once they did not: three buffers were sized at construction and never
    /// resized, while the guard measured only one of them, so a host negotiating a block
    /// larger than `DEFAULT_MAX_BLOCK` got past the guard and indexed off the end. The
    /// buffers now live in the engine, which sizes all of them together, so what is left
    /// to check here is that the guard asks the engine rather than remembering a number.
    #[test]
    fn the_block_guard_asks_the_engine_how_long_a_block_may_be() {
        let mut plugin = ReverbLab::default();
        assert_eq!(plugin.state.engine.max_block(), DEFAULT_MAX_BLOCK);
        for max_block in [1usize, 64, 512, DEFAULT_MAX_BLOCK, DEFAULT_MAX_BLOCK * 2] {
            plugin.state.engine.prepare(
                48_000.0,
                max_block,
                MAX_DELAY_SECS,
                MAX_PREDELAY_MS * 1e-3,
            );
            assert_eq!(
                plugin.state.engine.max_block(),
                max_block,
                "after preparing for {max_block} the engine reports {}",
                plugin.state.engine.max_block()
            );
        }
    }

    #[test]
    fn every_parameter_explains_itself() {
        // The failure mode this exists for is a parameter added with no hover text. That
        // cannot be caught at the call site, because a control helper that is given no
        // text still compiles and still draws its row. Here it is a failing test that
        // names the gap.
        let params = ReverbLabParams::new(Arc::new(AtomicU32::new(DelayRange::Short.to_u32())));
        let mut unexplained = Vec::new();
        for (_, ptr, _) in params.param_map() {
            // Safe: `params` outlives this loop, which is the whole of the requirement.
            let name = unsafe { ptr.name() };
            if crate::help::help(name).is_none() {
                unexplained.push(name.to_string());
            }
        }
        assert!(
            unexplained.is_empty(),
            "{} of {} parameters have no hover text: {}",
            unexplained.len(),
            params.param_map().len(),
            unexplained.join(", ")
        );
    }

    #[test]
    fn every_parameter_reaches_the_host() {
        // A field with no `#[id]` is silently skipped by derive(Params): it still
        // compiles, `value()` still returns the default, and the editor still shows it,
        // but the host never sees it and it is never saved. That happened to Ring
        // Separation and only a count caught it. Bump this number deliberately when
        // adding a parameter; a surprise drop of one means a missing `#[id]`.
        let params = ReverbLabParams::new(Arc::new(AtomicU32::new(DelayRange::Short.to_u32())));
        let exposed = params.param_map().len();
        assert_eq!(
            exposed, 78,
            "{exposed} parameters reach the host; if that is one fewer than expected, \
             look for a field whose #[id] went missing"
        );
    }

    /// The four routing positions R21 names, as a table.
    ///
    /// The point of the ticket is that series and parallel stop being a mode and become
    /// places you can stand on two continuous controls, so the thing worth pinning is
    /// that each of those places is actually reachable. Series is the one that was not:
    /// while Input -> Reverb was an implicit 1.0, the network heard the dry signal
    /// whatever the send was set to, and no setting put the two halves in a line.
    #[test]
    fn the_feeds_place_the_halves_in_series_or_parallel() {
        // Distinct values, so a swapped argument shows up as the wrong number rather
        // than as the right one by luck.
        let (input, repeats) = (1.0, 0.25);

        // (what it is called, in->delay, in->reverb, delay->reverb,
        //  what the delay hears, what the reverb hears)
        let cases = [
            (
                "parallel, which is what shipped",
                1.0,
                1.0,
                0.0,
                input,
                input,
            ),
            (
                "series: the reverb hears only the repeats",
                1.0,
                0.0,
                1.0,
                input,
                repeats,
            ),
            ("both at once", 1.0, 1.0, 1.0, input, input + repeats),
            ("the reverb alone", 0.0, 1.0, 0.0, 0.0, input),
            ("the delay alone", 1.0, 0.0, 0.0, input, 0.0),
            ("silence, without touching a level", 0.0, 0.0, 0.0, 0.0, 0.0),
        ];

        for (name, to_delay, to_reverb, send, delay_hears, reverb_hears) in cases {
            // Focus at zero, so the delay's own input routing is out of the way and this
            // is only about the feed.
            let (got_l, _) = delay_input(input, input, 0.0, to_delay);
            assert_eq!(got_l, delay_hears, "{name}: the delay was given {got_l}");

            let got = reverb_input(input, repeats, to_reverb, send);
            assert_eq!(got, reverb_hears, "{name}: the reverb was given {got}");
        }
    }

    /// Input -> Delay is a level on the delay's input, whatever the focus is doing.
    ///
    /// Two controls meet at the same sum and the risk is that one quietly rescales the
    /// other: a feed that interacted with focus would make the mono collapse change
    /// level as it swept, which is the bug `delay_input` exists to make impossible to
    /// write by accident.
    #[test]
    fn the_delay_feed_scales_the_focus_mix_without_disturbing_it() {
        for focus in [0.0, 0.25, 0.5, 0.75, 1.0] {
            let (full_l, full_r) = delay_input(0.8, -0.3, focus, 1.0);
            for feed in [0.0, 0.3, 1.0] {
                let (l, r) = delay_input(0.8, -0.3, focus, feed);
                assert!(
                    (l - feed * full_l).abs() < 1e-6 && (r - feed * full_r).abs() < 1e-6,
                    "at focus {focus} and feed {feed} the mix came out ({l}, {r}), not \
                     {feed} times ({full_l}, {full_r})"
                );
            }
        }
    }

    #[test]
    fn a_mute_silences_its_own_half_and_nothing_else() {
        //  early mute  late mute     early  late
        let cases = [
            (false, false, true, true),
            (true, false, false, true),
            (false, true, true, false),
            (true, true, false, false),
        ];
        for (em, lm, early, late) in cases {
            assert_eq!(audible_halves(em, lm), (early, late), "mutes {em}/{lm}");
        }
    }

    #[test]
    fn a_fresh_instance_has_both_halves_audible() {
        // The failure this exists for is a default of `true` on a mute, which would ship
        // a plugin that is silent on load and looks broken rather than muted.
        let params = ReverbLabParams::default();
        assert_eq!(
            audible_halves(
                params.early.delay_mute.value(),
                params.late.late_mute.value()
            ),
            (true, true)
        );
    }

    /// The gate has to ramp, not switch. A `BoolParam` carries no smoother, so the
    /// obvious implementation multiplies the level by 0 or 1 and clicks on a sounding
    /// tail — which is exactly when a mute gets pressed. This asserts the ramp exists
    /// and lasts about as long as the levels' own.
    #[test]
    fn a_mute_ramps_rather_than_steps() {
        let sr = 48_000.0;
        let gate: Smoother<f32> = Smoother::new(SmoothingStyle::Linear(GAIN_SMOOTH_MS));
        gate.reset(1.0);
        gate.set_target(sr, 0.0);
        assert!(
            gate.next() < 1.0 && gate.next() > 0.0,
            "the gate reached its target within two samples, so it is a step"
        );
        let expected = (GAIN_SMOOTH_MS * 1e-3 * sr) as usize;
        let mut steps = 2;
        while gate.next() > 0.0 && steps < expected * 4 {
            steps += 1;
        }
        assert!(
            steps >= expected / 2 && steps <= expected * 2,
            "the ramp took {steps} samples, not the {expected} that {GAIN_SMOOTH_MS} ms asks for"
        );
    }

    #[test]
    fn divisions_land_on_the_beat_at_known_tempos() {
        // 120 bpm makes a quarter note exactly 500 ms, so these are checkable by hand.
        let cases = [
            (TempoDivision::ThirtySecond, 62.5),
            (TempoDivision::SixteenthTriplet, 83.333),
            (TempoDivision::Sixteenth, 125.0),
            (TempoDivision::SixteenthDotted, 187.5),
            (TempoDivision::EighthTriplet, 166.667),
            (TempoDivision::Eighth, 250.0),
            (TempoDivision::EighthDotted, 375.0),
            (TempoDivision::QuarterTriplet, 333.333),
            (TempoDivision::Quarter, 500.0),
            (TempoDivision::QuarterDotted, 750.0),
            (TempoDivision::Half, 1000.0),
            (TempoDivision::HalfDotted, 1500.0),
            (TempoDivision::Whole, 2000.0),
        ];
        for (div, want) in cases {
            let got = div.time_ms(120.0);
            assert!(
                (got - want).abs() < 0.01,
                "{div:?} at 120 bpm: {got} ms, wanted {want}"
            );
        }
        // A dotted note is one and a half, a triplet two thirds. Checked as relations so
        // a wrong constant cannot pass by matching a wrong expectation above.
        for (plain, dotted, triplet) in [
            (
                TempoDivision::Sixteenth,
                TempoDivision::SixteenthDotted,
                TempoDivision::SixteenthTriplet,
            ),
            (
                TempoDivision::Eighth,
                TempoDivision::EighthDotted,
                TempoDivision::EighthTriplet,
            ),
            (
                TempoDivision::Quarter,
                TempoDivision::QuarterDotted,
                TempoDivision::QuarterTriplet,
            ),
        ] {
            let b = plain.beats();
            assert!(
                (dotted.beats() - b * 1.5).abs() < 1e-6,
                "{dotted:?} is not dotted"
            );
            assert!(
                (triplet.beats() - b * 2.0 / 3.0).abs() < 1e-6,
                "{triplet:?} is not a triplet"
            );
        }
    }

    #[test]
    fn sync_scales_with_tempo_and_clamps_at_the_delay_ceiling() {
        // Doubling the tempo halves the time, across the whole set.
        for div in TempoDivision::variants()
            .iter()
            .enumerate()
            .map(|(i, _)| <TempoDivision as Enum>::from_index(i))
        {
            let slow = div.time_ms(60.0);
            let fast = div.time_ms(120.0);
            let ceiling = MAX_DELAY_SECS * 1000.0;
            if slow < ceiling - 0.01 {
                assert!(
                    (slow - fast * 2.0).abs() < 0.01,
                    "{div:?}: {slow} at 60 bpm against {fast} at 120"
                );
            }
            assert!(
                slow <= ceiling + 0.01,
                "{div:?} exceeded the delay capacity"
            );
        }
        // 1/1 at 60 bpm is four seconds, which the delay cannot hold, so it sits on the
        // ceiling rather than wrapping or going silent.
        assert!(
            (TempoDivision::Whole.time_ms(60.0) - MAX_DELAY_SECS * 1000.0).abs() < 0.01,
            "a whole note at 60 bpm should clamp to the delay's capacity"
        );
    }

    #[test]
    fn every_division_has_a_readable_name() {
        for name in TempoDivision::variants() {
            assert!(!name.is_empty());
            assert!(
                name.starts_with("1/"),
                "{name} does not read as a note length"
            );
        }
    }
    /// Every landmark can actually be reached with the controls the editor offers.
    ///
    /// Seven of the nine could. Hall and Cathedral could not, and nothing noticed: their
    /// centres were fixed when damping was a raw parameter reaching down to 2.5 kHz,
    /// ADR-0006 then held in-loop damping at or above 7 kHz to stop the tail throbbing,
    /// and the region table was never moved on. So the region row and the map could name
    /// seven landmarks out of nine, and the Hall and Cathedral presets sat outside the
    /// regions they are named for. See ADR-0024.
    ///
    /// Reachability is the property that was missing. `--regions` already checks that the
    /// landmarks measure differently from each other, which says nothing about whether
    /// you can get to one.
    #[test]
    fn every_region_is_reachable_with_the_controls() {
        use dsp_core::instrument::regions::{Coord, REGIONS};

        // Coarse on purpose: the question is whether a landmark is inside the controls'
        // reach at all, and the half-widths are far wider than these steps.
        let (nd, ns, nt, np) = (20, 20, 10, 20);
        let closest = |r: &dsp_core::instrument::regions::Region| {
            let mut best = f32::INFINITY;
            for di in 0..=nd {
                for si in 0..=ns {
                    for ti in 0..=nt {
                        for pi in 0..=np {
                            let size = LATE_SIZE_MIN
                                + (LATE_SIZE_MAX - LATE_SIZE_MIN) * si as f32 / ns as f32;
                            // Geometric, because brightness is compared in octaves.
                            let post = POST_LP_MIN_HZ
                                * (POST_LP_MAX_HZ / POST_LP_MIN_HZ).powf(pi as f32 / np as f32);
                            let at = Coord::new(
                                di as f32 / nd as f32,
                                size,
                                dsp_core::Tone::new(ti as f32 / nt as f32).damping_hz(),
                                post,
                            );
                            best = best.min(r.distance(at));
                        }
                    }
                }
            }
            best
        };

        let out: Vec<String> = REGIONS
            .iter()
            .map(|r| (r.name, closest(r)))
            .filter(|(_, d)| *d > 1.0)
            .map(|(name, d)| format!("{name} (closest {d:.3})"))
            .collect();
        assert!(
            out.is_empty(),
            "these landmarks cannot be reached with density, size, tone and the post \
             low-pass, so nothing can ever be notated as being in one: {}",
            out.join(", ")
        );
    }
    /// A jump asks for a post low-pass the parameter can actually hold.
    ///
    /// The core test proves a jump lands dead centre, but it works in hertz and knows
    /// nothing about the control's range. If a landmark's brightness fell outside it the
    /// setter would clamp, the jump would quietly miss, and the region row would disagree
    /// with the button that had just been pressed.
    #[test]
    fn every_region_jump_fits_the_post_lowpass_range() {
        for region in dsp_core::instrument::regions::REGIONS {
            let hz = region.brightness_controls().post_lowpass_hz;
            assert!(
                (POST_LP_MIN_HZ..=POST_LP_MAX_HZ).contains(&hz),
                "{} wants a {hz:.0} Hz post low-pass, outside {POST_LP_MIN_HZ:.0}-{POST_LP_MAX_HZ:.0}",
                region.name
            );
        }
    }
    /// No preset note quotes a measured figure, because nothing checks one.
    ///
    /// Two of them did. Plate claimed it mixed in 72 ms and Hall in 412 ms, "5.7x slower
    /// than Plate"; the pair were consistent with each other and with no measurement that
    /// can be reproduced now — the landmark centres read 52 and 102 ms, and the settings
    /// rebuilt over `Fdn` and the density spine read 48 and 118. Neither is the chain a
    /// preset actually describes, which is assembled here in `ReverbLab` and so cannot be
    /// reached from `reverb-measure` at all. See R53.
    ///
    /// A figure in a note is user-visible, has no test behind it and ages silently, which
    /// is the whole argument for keeping it out. Relative claims are fine and the other
    /// seventeen notes are already written that way. Settings are fine too — "nine cents",
    /// "8-bit", "1/8D" are all checkable against the preset beside them, and none of them
    /// puts a unit after a digit.
    ///
    /// A bare "x" is forbidden because a ratio is a measurement: "5.7x slower" was half of
    /// what was wrong here, and checking for "x slower" alone let "2.5x denser" through.
    #[test]
    fn a_preset_note_quotes_only_figures_the_preset_is_set_to() {
        // This used to forbid figures outright, because a preset was a pile of parameters
        // and nothing could check one: two notes had quoted mixing times that reproduce
        // under no method available (R52). A preset is a config now (ADR-0045), so the
        // ban becomes a check — a note may say what the preset is set to, and may not say
        // anything else.
        //
        // Only figures carrying a unit are checked, because a bare number in prose is
        // usually a count rather than a claim: "three arrivals" is not a measurement.
        for p in presets::all() {
            let s = &p.settings;
            let pct = |v: f32| v * 100.0;
            let ms: Vec<f32> = vec![
                s.delay_ms.0,
                s.delay_ms.1,
                s.predelay_ms,
                s.mod_depth_ms,
                s.gate.attack_ms,
                s.gate.hold_ms,
                s.gate.release_ms,
                s.duck.release_ms,
            ];
            let hz: Vec<f32> = vec![
                s.delay_damping_hz,
                s.post_hp_hz,
                s.post_lp_hz,
                s.mod_rate_hz,
                s.late_mod_rate,
                s.matrix_rate,
            ];
            let percent: Vec<f32> = vec![
                s.feedback.0,
                s.feedback.1,
                s.crossfeed,
                s.levels.mix,
                s.levels.delay_level,
                s.levels.late_level,
                s.density,
                s.tone,
                s.width,
                s.ring_amount,
                s.group_separation,
                s.character,
                s.micropitch_mix,
                s.tap_spread,
            ]
            .into_iter()
            .map(pct)
            .collect();
            let times: Vec<f32> = vec![s.size, s.tap_spacing, s.delay_ms.1 / s.delay_ms.0];

            for (value, unit) in figures(p.note) {
                let against: Vec<f32> = match unit.as_str() {
                    "ms" => ms.clone(),
                    "Hz" => hz.clone(),
                    "kHz" => hz.iter().map(|v| v / 1000.0).collect(),
                    "%" => percent.clone(),
                    "x" => times.clone(),
                    // A unit nobody quotes settings in. Seconds are the decay, which a
                    // note is welcome to name, and cents are the micropitch.
                    _ => continue,
                };
                // Half a unit, so a note may round what it quotes and may not round it
                // into a different figure: 797.5 ms can be written 798, and 399 cannot.
                let near = |want: f32| (want - value).abs() <= 0.5f32.max(0.002 * value.abs());
                assert!(
                    against.iter().copied().any(near),
                    "{}'s note quotes {value} {unit}, which the preset is not set to: {:?}",
                    p.name,
                    p.note
                );
            }
        }
    }

    /// Every `<number> <unit>` in a sentence, as the pair.
    fn figures(note: &str) -> Vec<(f32, String)> {
        let chars: Vec<char> = note.chars().collect();
        let mut out = Vec::new();
        let mut i = 0;
        while i < chars.len() {
            if !chars[i].is_ascii_digit() {
                i += 1;
                continue;
            }
            let start = i;
            while i < chars.len() && (chars[i].is_ascii_digit() || chars[i] == '.') {
                i += 1;
            }
            let value: String = chars[start..i].iter().collect();
            let rest: String = chars[i..].iter().collect();
            let unit = rest.trim_start();
            for name in ["kHz", "ms", "Hz", "%", "x", "s"] {
                if unit.starts_with(name) {
                    if let Ok(parsed) = value.trim_end_matches('.').parse::<f32>() {
                        out.push((parsed, name.to_string()));
                    }
                    break;
                }
            }
        }
        out
    }
}
