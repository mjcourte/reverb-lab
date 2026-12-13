//! VST3 / CLAP wrapper around the reverb-lab DSP.
//!
//! Every parameter is exposed through the plain plugin API as a named, ranged,
//! formattable value, so a host such as REAPER builds a working generic panel even
//! though `editor` provides a custom one. That is a constraint rather than a leftover:
//! a control that cannot be expressed that way does not belong in the plugin.
//!
//! # Signal flow
//!
//! ```text
//!                             ┌──────────────┐
//!   in ───┬── × In→Delay ────►│ stereo delay │──┬──► × Delay Level ──┐
//!         │                   │ fb/cross/damp│  │                    │
//!         │                   └──────────────┘  │                    ├─► wet ─┐
//!         │                                     × Send               │        │
//!         │                                     │                    │        ▼
//!         ├── × In→Reverb ──────────────────────┴─► predelay ─► FDN ─┘      Mix ──► × Out ──► out
//!         │                                                     × Late Level        ▲
//!         └──────────────────────────────────────────────────── dry ────────────────┘
//! ```
//!
//! Five controls decide what you hear: the two input feeds, the send between the halves,
//! and the two output levels. The feeds are taken after the gate, so a gate set Into
//! Effects applies to both halves. Together they make the chain collapse cleanly, and
//! series and parallel are positions on them rather than a routing mode (ADR-0029, R21):
//!
//! * **In→Reverb at 0, Send up** — the network hears only the repeats, so the two halves
//!   are in **series**. Not reachable before R21: this sum was an implicit 1.0, and the
//!   network was fed the dry signal whatever the send was set to.
//! * **Both feeds up, Send at 0** — **parallel**, which is what the plugin always was.
//! * **In→Delay at 0** — the reverb alone, without pulling an output level.
//! * **Late Level at 0** — a pure stereo delay, with the full delay control set live.
//! * **Delay Level at 0, Send at 1** — reverb fed through the delay, i.e. rhythmic
//!   pre-delay with repeats feeding the tail.
//! * **Delay Level at 0, Send at 0** — plain reverb; the delay is bypassed in all but
//!   CPU cost.
//!
//! A feed and a level are not the same control seen twice: a feed decides what a half is
//! given, a level decides what it returns, and a tail already ringing hears which one you
//! moved.

mod assets;
mod editor;
pub mod headless;
mod help;
mod presets;
pub(crate) mod raster;

/// The size the editor opens at, which is the size of its background artwork.
///
/// Public because `cargo xtask render` draws at this size by default, and a build tool
/// guessing the editor size is a build tool that goes stale.
pub const DEFAULT_EDITOR_SIZE: (u32, u32) = (assets::SIZE.0, assets::SIZE.1);

use nice_plug::prelude::*;
use reverb_core::{
    Biquad, DelayLine, DenormalGuard, DensitySpine, Fdn, LfoShape, Reverb, StereoDelay, Topology,
};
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
    /// Whether the input keeps its stereo information.
    fn stereo_in(self) -> bool {
        matches!(self, Self::StereoToStereo | Self::DualMono)
    }

    /// Whether the output is collapsed so both channels carry the same signal.
    fn mono_out(self) -> bool {
        matches!(self, Self::MonoToMono)
    }

    /// Whether the two sides must stay independent.
    ///
    /// Forces the delay's cross-feed off, and forces the late network's ring separation
    /// fully on so each ring collapses onto its own side of the field. With a ring
    /// topology selected that genuinely is two reverbs: measured bleed between the sides
    /// is below -120 dB, and because the rings are strided rather than contiguous they
    /// share out the delay lengths and come out matched in level to within 5 %.
    ///
    /// The remaining caveat is honest and narrow: under Scatter there is one group by
    /// definition, so separation has nothing to act on and the sides still share a
    /// mixing matrix. Dual Mono wants a ring topology to mean what it says.
    fn isolate_sides(self) -> bool {
        matches!(self, Self::DualMono)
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
/// `reverb_core::character::Flavour`.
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
    fn to_core(self) -> reverb_core::character::Flavour {
        match self {
            DelayFlavour::Analog => reverb_core::character::Flavour::Analog,
            DelayFlavour::Tape => reverb_core::character::Flavour::Tape,
            DelayFlavour::Digital => reverb_core::character::Flavour::Digital,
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

/// Host-facing mirror of [`LfoShape`], so `reverb-core` stays free of plugin deps.
#[derive(Enum, Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModShape {
    #[name = "Sine"]
    Sine,
    #[name = "Triangle"]
    Triangle,
}

impl ModShape {
    fn to_core(self) -> LfoShape {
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
#[derive(Enum, Debug, Clone, Copy, PartialEq, Eq)]
pub enum GatePosition {
    #[name = "Off"]
    Off,
    #[name = "Into Effects"]
    IntoEffects,
    #[name = "Wet Output"]
    WetOutput,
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

pub struct ReverbLab {
    params: Arc<ReverbLabParams>,
    /// The current range, shared with the time parameters' formatters so they can print
    /// milliseconds. Updated from `process`; a host that is not processing will show a
    /// stale time until it resumes.
    range_state: Arc<AtomicU32>,
    sample_rate: f32,

    delay: StereoDelay,
    predelay: DelayLine,
    predelay_r: DelayLine,
    late: Fdn,

    // Post tone. Outside the loops, so these cannot affect stability or decay.
    post_hp: [Biquad; 2],
    post_lp: [Biquad; 2],
    post_hp_hz: f32,
    post_lp_hz: f32,

    // Scratch buffers, sized in `initialize`. `process` never allocates.
    dry_l: Vec<f32>,
    dry_r: Vec<f32>,
    del_l: Vec<f32>,
    del_r: Vec<f32>,
    send: Vec<f32>,
    send_r: Vec<f32>,
    din_l: Vec<f32>,
    din_r: Vec<f32>,
    /// The dry signal as the effects hear it, which is the gated copy when the gate is
    /// ahead of them. Separate from `dry_*` because gating what the delay is fed must
    /// not gate what the listener hears underneath it.
    fed_l: Vec<f32>,
    fed_r: Vec<f32>,
    wet_l: Vec<f32>,
    wet_r: Vec<f32>,
    micropitch: reverb_core::Micropitch,
    gate: reverb_core::Gate,
    limiter: reverb_core::limiter::Limiter,
    dynamics: reverb_core::dynamics::Dynamics,
    /// So the gate can be reset when it moves, rather than resuming with a stale
    /// envelope and whatever was left of its hold.
    gate_was: GatePosition,
    /// Mute and solo as a smoothed gain rather than a branch. A `BoolParam` carries no
    /// smoother, and switching a level between 0 and 1 in one sample is a click on
    /// anything already sounding — which a tail always is, since that is when the button
    /// gets used. Same ramp as the levels, so a mute and a level drag sound alike.
    delay_gate: Smoother<f32>,
    late_gate: Smoother<f32>,
}

#[derive(Params)]
pub struct ReverbLabParams {
    /// No longer persisted. The framework stopped saving window size with preset state,
    /// and `Arc<EguiEditorState>` is no longer a `PersistentField` — so a `#[persist]`
    /// here is not a lost nicety but a compile error.
    pub editor_state: std::sync::Arc<nice_plug_egui::EguiEditorState>,

    // ---- Output ----
    #[id = "chanmode"]
    pub channel_mode: EnumParam<ChannelMode>,
    #[id = "mix"]
    pub mix: FloatParam,
    #[id = "outgain"]
    pub output_gain: FloatParam,
    #[id = "outceil"]
    pub output_ceiling: FloatParam,

    // ---- Post tone, outside every feedback loop ----
    #[id = "mpcents"]
    pub micropitch_cents: FloatParam,
    #[id = "mpmix"]
    pub micropitch_mix: FloatParam,
    #[id = "posthp"]
    pub post_highpass: FloatParam,
    #[id = "postlp"]
    pub post_lowpass: FloatParam,

    // ---- Delay section ----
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
    #[id = "dchar"]
    pub delay_character: FloatParam,
    #[id = "dflav"]
    pub delay_flavour: EnumParam<DelayFlavour>,
    #[id = "dcloop"]
    pub delay_char_in_loop: BoolParam,
    #[id = "ddamp"]
    pub delay_damping: FloatParam,
    #[id = "dlevel"]
    pub delay_level: FloatParam,
    #[id = "dmute"]
    pub delay_mute: BoolParam,
    #[id = "dsolo"]
    pub delay_solo: BoolParam,
    #[id = "dsend"]
    pub delay_send: FloatParam,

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

    // ---- Delay modulation (chorus / flange) ----
    #[id = "moddepth"]
    pub mod_depth: FloatParam,
    #[id = "modrate"]
    pub mod_rate: FloatParam,
    #[id = "modshape"]
    pub mod_shape: EnumParam<ModShape>,
    #[id = "modphase"]
    pub mod_stereo_phase: FloatParam,

    // ---- Late reflections (FDN) ----
    #[id = "lpre"]
    pub late_predelay: FloatParam,
    #[id = "ldensity"]
    pub late_density: FloatParam,
    #[id = "llines"]
    pub late_lines: EnumParam<LineCount>,
    #[id = "ltopo"]
    pub late_topology: EnumParam<MixTopology>,
    #[id = "linfocus"]
    pub late_input_focus: FloatParam,
    #[id = "ldecay"]
    pub late_decay: FloatParam,
    #[id = "lsize"]
    pub late_size: FloatParam,
    #[id = "ltone"]
    pub late_tone: FloatParam,
    #[id = "lmoddep"]
    pub late_mod_depth: FloatParam,
    #[id = "lmtxdep"]
    pub late_matrix_depth: FloatParam,
    #[id = "lmtxrate"]
    pub late_matrix_rate: FloatParam,
    #[id = "lmodrate"]
    pub late_mod_rate: FloatParam,
    #[id = "lringamt"]
    pub late_ring_amount: FloatParam,
    #[id = "lgsep"]
    pub late_group_separation: FloatParam,
    #[id = "lwidth"]
    pub late_width: FloatParam,
    #[id = "lfreeze"]
    pub late_freeze: BoolParam,
    #[id = "llevel"]
    pub late_level: FloatParam,
    #[id = "lmute"]
    pub late_mute: BoolParam,
    #[id = "lsolo"]
    pub late_solo: BoolParam,

    // ---- Gate / expander ----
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

    #[id = "duckamt"]
    pub duck_amount: FloatParam,
    #[id = "duckthr"]
    pub duck_threshold: FloatParam,
    #[id = "duckrel"]
    pub duck_release: FloatParam,
    #[id = "swell"]
    pub swell: FloatParam,
}

impl Default for ReverbLab {
    fn default() -> Self {
        let range_state = Arc::new(AtomicU32::new(DelayRange::Short.to_u32()));
        Self {
            params: Arc::new(ReverbLabParams::new(Arc::clone(&range_state))),
            range_state,
            sample_rate: 48_000.0,
            delay: StereoDelay::new(48_000.0, MAX_DELAY_SECS),
            predelay: DelayLine::new((MAX_PREDELAY_MS * 1e-3 * 48_000.0) as usize + 8),
            predelay_r: DelayLine::new((MAX_PREDELAY_MS * 1e-3 * 48_000.0) as usize + 8),
            late: Fdn::new(48_000.0),
            post_hp: [Biquad::highpass(POST_HP_MIN_HZ, BUTTERWORTH_Q, 48_000.0); 2],
            post_lp: [Biquad::lowpass(POST_LP_MAX_HZ, BUTTERWORTH_Q, 48_000.0); 2],
            post_hp_hz: POST_HP_MIN_HZ,
            post_lp_hz: POST_LP_MAX_HZ,
            dry_l: vec![0.0; DEFAULT_MAX_BLOCK],
            dry_r: vec![0.0; DEFAULT_MAX_BLOCK],
            del_l: vec![0.0; DEFAULT_MAX_BLOCK],
            del_r: vec![0.0; DEFAULT_MAX_BLOCK],
            send: vec![0.0; DEFAULT_MAX_BLOCK],
            send_r: vec![0.0; DEFAULT_MAX_BLOCK],
            din_l: vec![0.0; DEFAULT_MAX_BLOCK],
            din_r: vec![0.0; DEFAULT_MAX_BLOCK],
            fed_l: vec![0.0; DEFAULT_MAX_BLOCK],
            fed_r: vec![0.0; DEFAULT_MAX_BLOCK],
            wet_l: vec![0.0; DEFAULT_MAX_BLOCK],
            wet_r: vec![0.0; DEFAULT_MAX_BLOCK],
            micropitch: reverb_core::Micropitch::new(44_100.0),
            gate: reverb_core::Gate::new(44_100.0),
            limiter: reverb_core::limiter::Limiter::new(44_100.0),
            dynamics: reverb_core::dynamics::Dynamics::new(44_100.0),
            gate_was: GatePosition::Off,
            delay_gate: Smoother::new(SmoothingStyle::Linear(GAIN_SMOOTH_MS)),
            late_gate: Smoother::new(SmoothingStyle::Linear(GAIN_SMOOTH_MS)),
        }
    }
}

/// Gain controls are smoothed per sample; structural controls (delay times, decay,
/// size, filter cutoffs) are applied once per block, which is inaudible for them and
/// keeps transcendentals out of the inner loop.
const GAIN_SMOOTH_MS: f32 = 20.0;

/// Post filter bounds. At these values the filters are bypassed outright rather than
/// run with a near-unity response, so "off" costs nothing and colours nothing.
const POST_HP_MIN_HZ: f32 = 20.0;
const POST_HP_MAX_HZ: f32 = 1_000.0;
/// Size bounds. Named because the region reachability test sweeps them, and a test
/// carrying its own copy of a range is a test that stops meaning anything when the
/// range moves.
const LATE_SIZE_MIN: f32 = 0.25;
const LATE_SIZE_MAX: f32 = 2.0;
const POST_LP_MIN_HZ: f32 = 1_000.0;
const POST_LP_MAX_HZ: f32 = 20_000.0;

/// Butterworth: maximally flat passband, -3 dB at the corner.
const BUTTERWORTH_Q: f32 = core::f32::consts::FRAC_1_SQRT_2;

/// Which halves a mute/solo pair leaves audible, as `(early, late)`.
///
/// A free function because the rule is the whole feature and deserves to be testable
/// without a buffer: there are sixteen combinations and the interesting ones are where
/// the two controls disagree.
///
/// Solo is solo-in-place — it silences the *other* half rather than routing anywhere —
/// and the rules are the ones a mixing desk has:
///
/// * A solo anywhere makes every un-soloed half silent.
/// * Both soloed is therefore the same as neither soloed, which is what stops the pair
///   becoming a mode you can get stuck in.
/// * **Mute wins over solo on the same half**, as it does in Pro Tools and Reaper. The
///   alternative, solo overriding a mute, makes a soloed-and-muted half audible, so the
///   mute button would appear to do nothing while lit.
fn audible_halves(
    early_mute: bool,
    early_solo: bool,
    late_mute: bool,
    late_solo: bool,
) -> (bool, bool) {
    let any_solo = early_solo || late_solo;
    (
        !early_mute && (!any_solo || early_solo),
        !late_mute && (!any_solo || late_solo),
    )
}

/// What the delay is given, from what the gate let through.
///
/// `focus` collapses the pair toward mono on the left while holding the left level
/// constant; `feed` is R21's Input -> Delay. Applying the feed to the mix rather than to
/// each side first is presentation, not behaviour — the mix is linear in both inputs, so
/// the two orders are arithmetically identical. It reads as a level on the delay's input,
/// which is what it is.
fn delay_input(fed_l: f32, fed_r: f32, focus: f32, feed: f32) -> (f32, f32) {
    let mono = 0.5 * (fed_l + fed_r);
    (
        feed * ((1.0 - focus) * fed_l + focus * mono),
        feed * ((1.0 - focus) * fed_r),
    )
}

/// What the reverb is given, before its pre-delay.
///
/// The two feeds that decide where the halves sit relative to each other: `feed` is
/// Input -> Reverb and `send` is Delay -> Reverb. A free function so the routing
/// positions in `the_feeds_place_the_halves_in_series_or_parallel` can be stated as a
/// table rather than inferred from the process loop. R21.
fn reverb_input(fed: f32, delayed: f32, feed: f32, send: f32) -> f32 {
    fed * feed + delayed * send
}

impl Default for ReverbLabParams {
    fn default() -> Self {
        Self::new(Arc::new(AtomicU32::new(DelayRange::Short.to_u32())))
    }
}

impl ReverbLabParams {
    pub fn new(range_state: Arc<AtomicU32>) -> Self {
        let (fmt_l, parse_l) = (Arc::clone(&range_state), Arc::clone(&range_state));
        let (fmt_r, parse_r) = (Arc::clone(&range_state), Arc::clone(&range_state));

        Self {
            editor_state: crate::editor::default_state(),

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
                    max: reverb_core::limiter::MAX_CEILING_DB,
                },
            )
            .with_unit(" dB")
            .with_value_to_string(Arc::new(|db| format!("{db:.1}")))
            .with_string_to_value(Arc::new(parse_leading_f32)),

            // ---- Delay ----
            // Post tone, outside every feedback loop. These are NOT substitutes for
            // the in-loop damping controls: damping changes T60 per band, these change
            // level per band and leave every decay time alone.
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

            delay_level: FloatParam::new(
                "Delay Level",
                0.0,
                FloatRange::Linear { min: 0.0, max: 1.0 },
            )
            .with_smoother(SmoothingStyle::Linear(GAIN_SMOOTH_MS))
            .with_unit(" %")
            .with_value_to_string(formatters::v2s_f32_percentage(1))
            .with_string_to_value(formatters::s2v_f32_percentage()),

            // Monitoring, not sound: both default off and neither is written by a
            // preset. See `audible_halves` for what a solo does, and `presets` for why
            // the preset exception is deliberate.
            delay_mute: BoolParam::new("Mute Delay", false),
            delay_solo: BoolParam::new("Solo Delay", false),

            delay_send: FloatParam::new(
                "Delay -> Reverb Send",
                0.0,
                FloatRange::Linear { min: 0.0, max: 1.0 },
            )
            .with_smoother(SmoothingStyle::Linear(GAIN_SMOOTH_MS))
            .with_unit(" %")
            .with_value_to_string(formatters::v2s_f32_percentage(1))
            .with_string_to_value(formatters::s2v_f32_percentage()),

            // Both default to unity, which is what they were before they were controls:
            // opening this version of the plugin sounds like the last one.
            //
            // These are *input* feeds. Delay Level and Late Level remain output levels,
            // and the mutes and solos act on the output side only, so five controls and
            // two monitoring switches decide what reaches the ear. Turning a feed down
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

            // ---- Late ----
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

            // See reverb_core::density for why those six are not independent.
            late_density: FloatParam::new(
                "Density",
                1.0,
                FloatRange::Linear { min: 0.0, max: 1.0 },
            )
            .with_unit(" %")
            .with_value_to_string(formatters::v2s_f32_percentage(1))
            .with_string_to_value(formatters::s2v_f32_percentage()),

            // A CPU ceiling, not a sound-design control: the spine still walks the
            // whole journey, it just does so within this budget.
            late_lines: EnumParam::new("Lines (Max)", LineCount::Sixteen),

            late_topology: EnumParam::new("Mix Topology", MixTopology::Scatter),

            // Defaults to 0, so existing sessions are unchanged.
            late_input_focus: FloatParam::new(
                "Input Focus",
                0.0,
                FloatRange::Linear { min: 0.0, max: 1.0 },
            )
            .with_unit(" %")
            .with_value_to_string(formatters::v2s_f32_percentage(1))
            .with_string_to_value(formatters::s2v_f32_percentage()),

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

            delay_input_focus: FloatParam::new(
                "Delay Input",
                0.0,
                FloatRange::Linear { min: 0.0, max: 1.0 },
            )
            .with_unit(" %")
            .with_value_to_string(formatters::v2s_f32_percentage(1))
            .with_string_to_value(formatters::s2v_f32_percentage()),

            // Promoted out of the macro, and the hardcoded 0.7 Hz rate with it. A static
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

            late_group_separation: FloatParam::new(
                "Ring Separation",
                0.0,
                FloatRange::Linear { min: 0.0, max: 1.0 },
            )
            .with_unit(" %")
            .with_value_to_string(formatters::v2s_f32_percentage(1))
            .with_string_to_value(formatters::s2v_f32_percentage()),

            // Infinite hold. Nearly free because the mixing matrix is orthogonal at
            // every setting, so unity gains preserve the state's energy exactly.
            late_freeze: BoolParam::new("Freeze", false),

            late_level: FloatParam::new(
                "Late Level",
                1.0,
                FloatRange::Linear { min: 0.0, max: 1.0 },
            )
            .with_smoother(SmoothingStyle::Linear(GAIN_SMOOTH_MS))
            .with_unit(" %")
            .with_value_to_string(formatters::v2s_f32_percentage(1))
            .with_string_to_value(formatters::s2v_f32_percentage()),

            late_mute: BoolParam::new("Mute Reverb", false),
            late_solo: BoolParam::new("Solo Reverb", false),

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

            duck_amount: FloatParam::new(
                "Duck",
                reverb_core::dynamics::BYPASS_AMOUNT_DB,
                FloatRange::Linear {
                    min: reverb_core::dynamics::BYPASS_AMOUNT_DB,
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
                    min: reverb_core::dynamics::MIN_RELEASE_MS,
                    max: 2_000.0,
                    factor: FloatRange::skew_factor(-1.0),
                },
            )
            .with_value_to_string(Arc::new(format_ms)),
        }
    }
}
impl ReverbLab {
    /// `audible_halves` read from the live parameters.
    fn audible_halves_now(&self) -> (bool, bool) {
        let p = &self.params;
        audible_halves(
            p.delay_mute.value(),
            p.delay_solo.value(),
            p.late_mute.value(),
            p.late_solo.value(),
        )
    }

    /// Give every per-block buffer room for a whole block.
    ///
    /// Its own method so the invariant can be tested: `activate` needs a host context,
    /// which a test has no way to supply, and that is how three buffers stayed out of
    /// this list unnoticed.
    fn size_block_buffers(&mut self, max_block: usize) {
        for buf in [
            &mut self.dry_l,
            &mut self.dry_r,
            &mut self.del_l,
            &mut self.del_r,
            &mut self.send,
            &mut self.send_r,
            &mut self.din_l,
            &mut self.din_r,
            &mut self.fed_l,
            &mut self.fed_r,
            &mut self.wet_l,
            &mut self.wet_r,
        ] {
            buf.clear();
            buf.resize(max_block, 0.0);
        }
    }

    /// The longest block `process` can accept: the shortest of the per-block buffers.
    ///
    /// Computed rather than remembered. A stored figure would be whatever `activate` was
    /// told, which is exactly the number that was already wrong.
    fn min_block_len(&self) -> usize {
        [
            self.dry_l.len(),
            self.dry_r.len(),
            self.del_l.len(),
            self.del_r.len(),
            self.send.len(),
            self.send_r.len(),
            self.din_l.len(),
            self.din_r.len(),
            self.fed_l.len(),
            self.fed_r.len(),
            self.wet_l.len(),
            self.wet_r.len(),
        ]
        .into_iter()
        .min()
        .unwrap_or(0)
    }
}

impl Plugin for ReverbLab {
    const NAME: &'static str = "Reverb Lab FDN";
    const VENDOR: &'static str = "Reverb Lab";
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
        let sr = buffer_config.sample_rate;
        let max_block = (buffer_config.max_buffer_size as usize).max(1);
        self.sample_rate = sr;

        // The host owns the sample rate: 44.1, 48, 88.2, 96, 176.4 and 192 kHz all
        // arrive here. Every coefficient below is derived from it rather than
        // hardcoded, and the delay buffers are reallocated for it in prepare().
        self.post_hp_hz = self.params.post_highpass.value();
        self.post_lp_hz = self.params.post_lowpass.value();
        for f in &mut self.post_hp {
            f.set_highpass(self.post_hp_hz, BUTTERWORTH_Q, sr);
            f.reset();
        }
        for f in &mut self.post_lp {
            f.set_lowpass(self.post_lp_hz, BUTTERWORTH_Q, sr);
            f.reset();
        }

        self.late.prepare(sr, max_block);
        self.delay.set_sample_rate(sr, MAX_DELAY_SECS);
        self.micropitch.prepare(sr);
        self.gate.prepare(sr);
        self.limiter.prepare(sr);
        self.dynamics.prepare(sr);
        self.predelay = DelayLine::new((MAX_PREDELAY_MS * 1e-3 * sr) as usize + 8);
        self.predelay_r = DelayLine::new((MAX_PREDELAY_MS * 1e-3 * sr) as usize + 8);

        self.size_block_buffers(max_block);
        true
    }

    fn reset(&mut self) {
        self.late.reset();
        self.gate.reset();
        self.limiter.reset();
        self.dynamics.reset();
        self.delay.clear();
        self.predelay.clear();
        self.predelay_r.clear();
        // Jump to wherever the buttons currently say rather than ramping from the last
        // session's value: there is nothing sounding to click.
        let (early, late) = self.audible_halves_now();
        self.delay_gate.reset(if early { 1.0 } else { 0.0 });
        self.late_gate.reset(if late { 1.0 } else { 0.0 });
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

        let n = buffer.samples();
        // The shortest of the per-block buffers, not `dry_l`: three of them were once
        // sized at construction and never resized, so a block larger than
        // DEFAULT_MAX_BLOCK passed a guard that looked only at `dry_l` and then indexed
        // past the end. Asking the buffers their real length makes the next omission a
        // refused block rather than a panic on the audio thread.
        if n > self.min_block_len() {
            return ProcessStatus::Error("block larger than the negotiated maximum");
        }
        let p = Arc::clone(&self.params);

        // ---- block-rate structural parameters ----
        // Publish the range so the time parameters' formatters can print milliseconds.
        let range = p.range.value();
        self.range_state.store(range.to_u32(), Ordering::Relaxed);

        // Mute and solo, retargeted per block and ramped per sample. Both act on what
        // reaches the output and neither touches the send, which is taken from the delay
        // ahead of its level and so is pre-fader already: muting the delay to listen to
        // the tail must not also stop feeding the tail.
        let (early_audible, late_audible) = self.audible_halves_now();
        let sr = self.sample_rate;
        self.delay_gate
            .set_target(sr, if early_audible { 1.0 } else { 0.0 });
        self.late_gate
            .set_target(sr, if late_audible { 1.0 } else { 0.0 });

        // Tempo sync. The host reports tempo in quarter notes per minute, and may report
        // none at all when the transport is stopped, so there is a fallback.
        let (time_l, time_r) = if p.delay_sync.value() {
            let bpm = context.transport().tempo.unwrap_or(120.0) as f32;
            let l = p.delay_div_l.value().time_ms(bpm);
            let r = if p.delay_link.value() {
                l
            } else {
                p.delay_div_r.value().time_ms(bpm)
            };
            (l, r)
        } else {
            let l = range.time_ms(p.delay_time_l.value());
            let r = if p.delay_link.value() {
                l
            } else {
                range.time_ms(p.delay_time_r.value())
            };
            (l, r)
        };
        self.delay.set_times_ms(time_l, time_r);
        // Offsets stay a percentage of whatever time is active, synced or not.
        // That was the open question for sync, and a percentage is the useful
        // answer: at 100 % sync with an offset the right side lands off the grid
        // by a fixed proportion of the beat, which is swing. Making offsets
        // absolute would instead drift against the tempo, which nothing wants.
        self.delay.set_offsets_ms(
            time_l * p.delay_offset_l.value(),
            time_r * p.delay_offset_r.value(),
        );
        // Per-line feedback, so two sides with different times can decay over the
        // same span: see StereoDelay::set_feedback_lr for the exponent rule.
        let fb_l = p.delay_feedback.value();
        let fb_r = if p.delay_fb_link.value() {
            fb_l
        } else {
            p.delay_feedback_r.value()
        };
        self.delay.set_feedback_lr(fb_l, fb_r);
        // Dual Mono means the two sides must not talk to each other, so the cross-feed is
        // forced off rather than merely defaulted off.
        let mode = p.channel_mode.value();
        let crossfeed = if mode.isolate_sides() {
            0.0
        } else {
            p.delay_crossfeed.value()
        };
        self.delay.set_crossfeed(crossfeed);
        // Mono modes sum before the network, so the mid/side placement is switched off.
        self.late
            .set_input_stereo(if mode.stereo_in() { 1.0 } else { 0.0 });
        // Dual Mono forces full separation, for the same reason it forces the
        // delay cross-feed off: the mode is a promise about independence.
        let separation = if mode.isolate_sides() {
            1.0
        } else {
            p.late_group_separation.value()
        };
        // Character: one axis of degradation, with the flavour deciding which blocks it
        // drives. Placement is a real choice and not a refinement — in the loop every
        // repeat passes through the blocks again, which is what makes a tail grainy
        // rather than merely a filtered copy.
        let character = reverb_core::character::CharacterSpine::new(
            p.delay_flavour.value().to_core(),
            p.delay_character.value(),
        );
        self.delay.set_placement(if p.delay_char_in_loop.value() {
            reverb_core::stereo_delay::Placement::InLoop
        } else {
            reverb_core::stereo_delay::Placement::Post
        });
        // Damping goes through the character, which scales it rather than replacing it, and
        // folds in the bucket-brigade clock coupling where the flavour has one.
        character.apply_to(&mut self.delay, p.delay_damping.value());
        // Wow and flutter add to the user's own modulation instead of overriding it; the
        // character does not set modulation itself because the shape and stereo phase are
        // not its business.
        self.delay.set_modulation(
            p.mod_depth.value() * range.max_mod_depth_ms() + character.settings().mod_depth_ms,
            p.mod_rate.value(),
            p.mod_shape.value().to_core(),
            p.mod_stereo_phase.value() / 360.0,
        );

        // Scaled by the block's swell, which is 1.0 unless the source is playing. Set
        // here rather than per sample because `set_t60` recomputes every line's gain,
        // and a swell is far slower than a block.
        self.late
            .set_t60(p.late_decay.value() * self.dynamics.decay_scale());
        self.late.set_size(p.late_size.value());
        // Decay colour as one axis. Loop damping stays in the band that does not throb;
        // plain brightness is the post low-pass, which is a different thing.
        reverb_core::Tone::new(p.late_tone.value()).apply_to(&mut self.late);
        self.late.set_freeze(p.late_freeze.value());
        // Everything the spine touches is applied either once per pass through an
        // orthogonal matrix or outside the feedback loop entirely, so no position on it
        // can destabilise the network or shift its decay time. Measured across the whole
        // sweep, T60 stays within 1.64-1.74 s of a 2.0 s request.
        let mut density_spine = DensitySpine::new(p.late_density.value());
        density_spine.set_max_lines(p.late_lines.value().count());
        density_spine.apply_to(&mut self.late);
        // After the density spine, so it overrides the macro: stereo width is not a function of
        // density, whatever the density spine assumes.
        self.late.set_pan_spread(p.late_width.value());
        self.late.set_ring_amount(p.late_ring_amount.value());
        self.late.set_group_separation(separation);
        self.late
            .set_modulation(p.late_mod_depth.value(), p.late_mod_rate.value());
        self.late
            .set_matrix_modulation(p.late_matrix_depth.value(), p.late_matrix_rate.value());
        let topology = p.late_topology.value().to_core();
        self.late.set_topology(topology);
        // Under a ring, the line count is the number of stops energy visits before it
        // comes back round. That is a structural choice, not a density — so here Lines
        // (Max) is the count and not a ceiling, which is the only way to get a
        // circulating delay with stops in the middle rather than a two-line ping-pong.
        // The density spine still sets diffusion, scatter and modulation.
        if !matches!(topology, reverb_core::Topology::Scatter) {
            self.late.set_lines(p.late_lines.value().count());
        }
        // Applied after the spine deliberately: the density macro does not touch input
        // focus, because where the signal enters is a routing choice and not a point on
        // the delay-to-cloud journey.
        self.late.set_input_focus(p.late_input_focus.value());

        // Redesign the post filters only when their cutoff actually moves, and keep
        // their state so automation does not click.
        let hp_hz = p.post_highpass.value();
        let lp_hz = p.post_lowpass.value();
        self.micropitch.set_detune_cents(p.micropitch_cents.value());
        self.micropitch.set_mix(p.micropitch_mix.value());

        let gate_at = p.gate_position.value();
        if gate_at != self.gate_was {
            self.gate.reset();
            self.gate_was = gate_at;
        }
        self.limiter.set_ceiling_db(p.output_ceiling.value());
        self.dynamics.set_amount_db(p.duck_amount.value());
        self.dynamics.set_threshold_db(p.duck_threshold.value());
        self.dynamics.set_release_ms(p.duck_release.value(), sr);
        self.dynamics.set_swell(p.swell.value());
        self.gate.set_threshold_db(p.gate_threshold.value());
        self.gate.set_range_db(p.gate_range.value());
        self.gate.set_ratio(p.gate_ratio.value());
        self.gate.set_attack_ms(p.gate_attack.value());
        self.gate.set_hold_ms(p.gate_hold.value());
        self.gate.set_release_ms(p.gate_release.value());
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
        // At the extremes the filters are bypassed outright, so "off" is truly off.
        let hp_active = hp_hz > POST_HP_MIN_HZ * 1.001;
        let lp_active = lp_hz < POST_LP_MAX_HZ * 0.999;
        if !hp_active {
            for f in &mut self.post_hp {
                f.reset();
            }
        }
        if !lp_active {
            for f in &mut self.post_lp {
                f.reset();
            }
        }

        let predelay_samples = ((p.late_predelay.value() * 1e-3 * self.sample_rate) as usize)
            .clamp(1, self.predelay.max_delay() - 1);

        // ---- capture the dry signal ----
        {
            let channels = buffer.as_slice();
            self.dry_l[..n].copy_from_slice(&channels[0][..n]);
            self.dry_r[..n].copy_from_slice(&channels[1][..n]);
        }

        // A mono source on a stereo track arrives as two identical channels, but the host
        // cannot say so. In the mono modes we collapse here, before the delay or the late
        // network see anything, so every stage downstream works from one signal.
        if !mode.stereo_in() {
            for k in 0..n {
                let m = 0.5 * (self.dry_l[k] + self.dry_r[k]);
                self.dry_l[k] = m;
                self.dry_r[k] = m;
            }
        }

        // ---- gate, ahead of the effects ----
        //
        // Keyed on the signal it is attenuating, which is what makes this a dynamic feed:
        // quiet playing never reaches the delay or the network. `fed_*` and not `dry_*`
        // so the dry path the listener hears underneath is untouched.
        {
            let gating = gate_at == GatePosition::IntoEffects;
            for k in 0..n {
                if gating {
                    let (l, r) = self.gate.process_sample(
                        self.dry_l[k],
                        self.dry_r[k],
                        self.dry_l[k],
                        self.dry_r[k],
                    );
                    self.fed_l[k] = l;
                    self.fed_r[k] = r;
                } else {
                    self.fed_l[k] = self.dry_l[k];
                    self.fed_r[k] = self.dry_r[k];
                }
            }
        }

        // ---- delay input routing ----
        //
        // The left level is held constant across the sweep, so turning this up does not
        // change how loud the first repeat is.
        //
        // Taken from `fed` rather than `dry`, so a gate set Into Effects still applies to
        // what the delay is given (R21). See `delay_input` for the feed.
        {
            let focus = p.delay_input_focus.value();
            for k in 0..n {
                let feed = p.input_to_delay.smoothed.next();
                let (l, r) = delay_input(self.fed_l[k], self.fed_r[k], focus, feed);
                self.din_l[k] = l;
                self.din_r[k] = r;
            }
        }

        // ---- delay stage ----
        self.delay.process(
            &self.din_l[..n],
            &self.din_r[..n],
            &mut self.del_l[..n],
            &mut self.del_r[..n],
        );

        // ---- reverb send: dry plus a share of the delay output, then pre-delay ----
        //
        // Two pre-delay lines rather than one. In the mono modes both sides carry the
        // same dry signal and the network sums them, so this is arithmetically identical
        // to the single mono pre-delay it replaces: the pre-delay is linear and both
        // sides use the same delay, so summing after it equals summing before. In the
        // stereo modes it is what lets left and right reach the network as themselves.
        //
        // Input -> Reverb is the other feed R21 exposed, and it is the one that makes
        // series routing reachable: with it at zero and the send up, the network hears
        // only the repeats, which the plugin could not do at any setting while this sum
        // was an implicit 1.0.
        for k in 0..n {
            let send_amount = p.delay_send.smoothed.next();
            let feed = p.input_to_reverb.smoothed.next();
            self.predelay.write(reverb_input(
                self.fed_l[k],
                self.del_l[k],
                feed,
                send_amount,
            ));
            self.predelay_r.write(reverb_input(
                self.fed_r[k],
                self.del_r[k],
                feed,
                send_amount,
            ));
            self.send[k] = self.predelay.tap(predelay_samples);
            self.send_r[k] = self.predelay_r.tap(predelay_samples);
        }

        // The network sums its two inputs unless input stereo is turned up, in which case
        // it places them across the lines by pan. Either way it is given both sides.
        let (send, send_r) = (&self.send, &self.send_r);
        let (wet_l, wet_r) = (&mut self.wet_l, &mut self.wet_r);
        self.late
            .process(&send[..n], &send_r[..n], &mut wet_l[..n], &mut wet_r[..n]);

        // ---- level, width, mix, output gain ----
        let channels = buffer.as_slice();
        // Indexed rather than iterated: the body reads six per-sample buffers and writes
        // two channels, and `channels` is a slice of slices rather than an interleaved
        // frame, so a zip over all of them is less legible than the index.
        #[allow(clippy::needless_range_loop)]
        for k in 0..n {
            let mix = p.mix.smoothed.next();
            let delay_level = p.delay_level.smoothed.next() * self.delay_gate.next();
            let late_level = p.late_level.smoothed.next() * self.late_gate.next();
            let gain = p.output_gain.smoothed.next();

            let mut wet_left = self.del_l[k] * delay_level + self.wet_l[k] * late_level;
            let mut wet_right = self.del_r[k] * delay_level + self.wet_r[k] * late_level;

            // Keyed on the dry signal rather than on the tail it is cutting. Self-keying
            // would follow the tail's own smooth decay and only shorten it; keyed on the
            // dry, the tail is chopped when the source stops, which is the gated-reverb
            // sound this position exists for.
            if gate_at == GatePosition::WetOutput {
                let (l, r) =
                    self.gate
                        .process_sample(wet_left, wet_right, self.dry_l[k], self.dry_r[k]);
                wet_left = l;
                wet_right = r;
            }
            // On the summed wet path, so it widens delay and reverb together, and ahead
            // of the post filters so the detuned copy stays inside the same band.
            let detuned = self.micropitch.process_sample(wet_left, wet_right);
            wet_left = detuned.0;
            wet_right = detuned.1;

            // Post tone on the wet path only. Filtering the dry as well would make
            // this an EQ on the whole track rather than a reverb tone control.
            if hp_active {
                wet_left = self.post_hp[0].process(wet_left);
                wet_right = self.post_hp[1].process(wet_right);
            }
            if lp_active {
                wet_left = self.post_lp[0].process(wet_left);
                wet_right = self.post_lp[1].process(wet_right);
            }

            // Last thing on the wet, so what steps back is the whole of it — delay,
            // reverb and post tone together — and keyed on the input, as the wet gate
            // is, for the reason `ducker`'s header gives.
            let ducked =
                self.dynamics
                    .process_sample(wet_left, wet_right, self.dry_l[k], self.dry_r[k]);
            wet_left = ducked.0;
            wet_right = ducked.1;

            let mut left = (self.dry_l[k] * (1.0 - mix) + wet_left * mix) * gain;
            let mut right = (self.dry_r[k] * (1.0 - mix) + wet_right * mix) * gain;

            // Mono -> Mono collapses at the very end, after the wet path has been allowed
            // to develop its stereo field. Summing earlier would waste the work; summing
            // here is what the mode promises.
            if mode.mono_out() {
                let m = 0.5 * (left + right);
                left = m;
                right = m;
            }

            // Last of all, after the mix, the output gain and the mono collapse: it
            // bounds what actually leaves the plugin, and anything placed after a
            // limiter is a way to exceed its ceiling.
            let (left, right) = self.limiter.process_sample(left, right);

            channels[0][k] = left;
            channels[1][k] = right;
        }

        ProcessStatus::Normal
    }
}

impl ClapPlugin for ReverbLab {
    const CLAP_ID: &'static str = "dev.reverb-lab.fdn-delay";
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
    const VST3_CLASS_ID: [u8; 16] = *b"RvbLabFdn4Delay1";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] = &[
        Vst3SubCategory::Fx,
        Vst3SubCategory::Reverb,
        Vst3SubCategory::Delay,
    ];
}

nice_export_clap!(ReverbLab);
nice_export_vst3!(ReverbLab);

#[cfg(test)]
mod tests {
    use super::*;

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
        assert!(!MonoToMono.stereo_in());
        assert!(!MonoToStereo.stereo_in());
        assert!(StereoToStereo.stereo_in());
        assert!(DualMono.stereo_in());
        // Only the fully mono mode collapses the output.
        assert!(MonoToMono.mono_out());
        assert!(!MonoToStereo.mono_out());
        assert!(!StereoToStereo.mono_out());
        assert!(!DualMono.mono_out());
        // Only Dual Mono forces the sides apart.
        assert!(DualMono.isolate_sides());
        assert!(!StereoToStereo.isolate_sides());
        assert!(!MonoToMono.isolate_sides());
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
            check(n, "mix", &params.mix, p.mix);
            check(n, "post_highpass", &params.post_highpass, p.post_highpass);
            check(n, "post_lowpass", &params.post_lowpass, p.post_lowpass);
            check(
                n,
                "delay_offset_l",
                &params.delay_offset_l,
                p.delay_offset_l,
            );
            check(
                n,
                "delay_offset_r",
                &params.delay_offset_r,
                p.delay_offset_r,
            );
            check(
                n,
                "delay_feedback",
                &params.delay_feedback,
                p.delay_feedback,
            );
            check(
                n,
                "delay_crossfeed",
                &params.delay_crossfeed,
                p.delay_crossfeed,
            );
            check(n, "delay_damping", &params.delay_damping, p.delay_damping);
            check(n, "delay_level", &params.delay_level, p.delay_level);
            check(n, "delay_send", &params.delay_send, p.delay_send);
            check(
                n,
                "input_to_delay",
                &params.input_to_delay,
                p.input_to_delay,
            );
            check(
                n,
                "input_to_reverb",
                &params.input_to_reverb,
                p.input_to_reverb,
            );
            check(n, "mod_depth", &params.mod_depth, p.mod_depth);
            check(n, "mod_rate", &params.mod_rate, p.mod_rate);
            check(
                n,
                "mod_stereo_phase",
                &params.mod_stereo_phase,
                p.mod_stereo_phase,
            );
            check(n, "late_predelay", &params.late_predelay, p.late_predelay);
            check(n, "late_density", &params.late_density, p.late_density);
            check(
                n,
                "late_input_focus",
                &params.late_input_focus,
                p.late_input_focus,
            );
            check(n, "late_decay", &params.late_decay, p.late_decay);
            check(n, "late_size", &params.late_size, p.late_size);
            check(n, "late_level", &params.late_level, p.late_level);

            // Delay times are given in milliseconds and must fall inside the range the
            // preset selects, or the normalised value clamps at an end stop.
            for (label, ms) in [("delay_ms_l", p.delay_ms_l), ("delay_ms_r", p.delay_ms_r)] {
                let norm = p.range.norm_from_ms(ms);
                assert!(
                    (0.0..=1.0).contains(&norm),
                    "{n}: {label} {ms} ms is outside {:?} ({:.1}-{:.1} ms), norm {norm:.3}",
                    p.range,
                    p.range.time_ms(0.0),
                    p.range.time_ms(1.0)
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
        assert!(slapback.delay_level > 0.5 && slapback.late_level < 0.01);
        assert!(cathedral.late_level > 0.5 && cathedral.delay_level < 0.01);
        // And the two ends of the reverb landmarks differ on every axis that defines one.
        let ambience = by("Ambience");
        assert!(cathedral.late_size > ambience.late_size * 2.0);
        // Effective brightness, not in-loop damping alone. Cathedral now keeps
        // its in-loop damping mild and takes the darkness in the post filter,
        // because heavy in-loop damping narrows the band that is still decaying
        // and a narrowband tail throbs. Whichever filter is lower sets the top.
        // Brightness now lives entirely outside the loop: the tone macro keeps loop
        // damping in the safe band, so the post low-pass is what makes a preset dark.
        let brightness = |p: &crate::presets::Preset| p.post_lowpass;
        assert!(
            brightness(&cathedral) < brightness(&ambience) * 0.5,
            "Cathedral should be much darker overall: {} against {}",
            brightness(&cathedral),
            brightness(&ambience)
        );
        assert!(cathedral.late_decay > ambience.late_decay * 5.0);
        // Circulating Delay is the one that needs the ring and the focused input.
        let circ = by("Circulating Delay");
        assert_eq!(circ.late_topology, MixTopology::PingPong);
        assert!(circ.late_input_focus > 0.9);
        assert!(
            circ.late_density < 0.3,
            "a circulating delay must stay sparse"
        );
    }

    #[test]
    fn every_block_buffer_is_sized_for_the_whole_block() {
        // `send_r`, `din_l` and `din_r` were sized once at construction and never
        // resized, while the guard in `process` only measured `dry_l`. A host that
        // negotiated a block larger than DEFAULT_MAX_BLOCK therefore got past the guard
        // and indexed off the end of `din_l`.
        //
        // The two lists this crosses — the one that resizes and the one that measures —
        // have to agree, and that is what is actually being checked here.
        let mut plugin = ReverbLab::default();
        assert_eq!(
            plugin.min_block_len(),
            DEFAULT_MAX_BLOCK,
            "a freshly built plugin has buffers of unequal length"
        );
        for max_block in [1usize, 64, 512, DEFAULT_MAX_BLOCK, DEFAULT_MAX_BLOCK * 2] {
            plugin.size_block_buffers(max_block);
            assert_eq!(
                plugin.min_block_len(),
                max_block,
                "after sizing for {max_block} the shortest buffer is {}",
                plugin.min_block_len()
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
            exposed, 66,
            "{exposed} parameters reach the host; if that is one fewer than expected, \
             look for a field whose #[id] went missing"
        );
    }

    /// All sixteen combinations, written out rather than generated, because the table
    /// *is* the specification and a generator would only restate `audible_halves` in
    /// other words and then agree with itself.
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
    fn mute_and_solo_follow_the_desk_rules() {
        //  em     es     lm     ls        early  late
        let cases = [
            (false, false, false, false, true, true),
            // A mute silences its own half and nothing else.
            (true, false, false, false, false, true),
            (false, false, true, false, true, false),
            (true, false, true, false, false, false),
            // A solo silences the other half.
            (false, true, false, false, true, false),
            (false, false, false, true, false, true),
            // Both soloed is the same as neither soloed. Without this the pair is a
            // mode you can get stuck in: two solos and nothing audible.
            (false, true, false, true, true, true),
            // Mute wins over solo on the same half, so a lit mute always means silence.
            (true, true, false, false, false, false),
            (false, false, true, true, false, false),
            (true, true, true, true, false, false),
            // Mute on one half, solo on the other: the solo already silences the muted
            // half, so the mute is redundant rather than contradictory.
            (true, false, false, true, false, true),
            (false, true, true, false, true, false),
            // Three or four buttons at once. Nothing new happens: each half still asks
            // only its own mute and whether a solo anywhere excludes it. Worth writing
            // out because the muted-and-soloed half is where an implementation that let
            // solo override mute would disagree.
            (true, true, false, true, false, true),
            (false, true, true, true, true, false),
            (true, false, true, true, false, false),
            (true, true, true, false, false, false),
        ];
        for (em, es, lm, ls, early, late) in cases {
            assert_eq!(
                audible_halves(em, es, lm, ls),
                (early, late),
                "mute/solo early {em}/{es}, late {lm}/{ls}"
            );
        }
    }

    #[test]
    fn a_fresh_instance_has_both_halves_audible() {
        // The failure this exists for is a default of `true` on a mute, which would ship
        // a plugin that is silent on load and looks broken rather than muted.
        let params = ReverbLabParams::default();
        assert_eq!(
            audible_halves(
                params.delay_mute.value(),
                params.delay_solo.value(),
                params.late_mute.value(),
                params.late_solo.value(),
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
        use reverb_core::regions::{Coord, REGIONS};

        // Coarse on purpose: the question is whether a landmark is inside the controls'
        // reach at all, and the half-widths are far wider than these steps.
        let (nd, ns, nt, np) = (20, 20, 10, 20);
        let closest = |r: &reverb_core::regions::Region| {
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
                                reverb_core::Tone::new(ti as f32 / nt as f32).damping_hz(),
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
        for region in reverb_core::regions::REGIONS {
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
    fn no_preset_note_quotes_a_measurement() {
        for p in presets::all() {
            let note = p.note;
            let chars: Vec<char> = note.chars().collect();
            for (i, c) in chars.iter().enumerate() {
                if !c.is_ascii_digit() {
                    continue;
                }
                let rest: String = chars[i + 1..].iter().collect();
                let tail = rest.trim_start_matches(|c: char| c.is_ascii_digit() || c == '.');
                let unit = tail.trim_start();
                for bad in ["ms", "Hz", "kHz", "x", "%"] {
                    assert!(
                        !unit.starts_with(bad),
                        "{}'s note quotes a measurement: {note:?}",
                        p.name
                    );
                }
            }
        }
    }
}
