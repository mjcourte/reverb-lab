//! The host-facing vocabulary: the choices a parameter can hold, and how a typed value
//! reads back.
//!
//! Every one of these is a menu in a generic host panel, so each mirrors a `dsp-core` type
//! rather than being one. The core's enums carry what the DSP needs; these carry a name, an
//! order and a formatter, and `from_core`/`to_core` is the seam. One enum for the menu, one
//! for the chain, because the menu's names and order are not the chain's business.

use crate::MAX_DELAY_SECS;
use dsp_core::controls::character::{CharacterSpine, Flavour};
use dsp_core::primitives::delay::ModMapping;
use dsp_core::{Channels, Topology};
use std::sync::atomic::{AtomicU32, Ordering};

/// Half a cycle, in the units a phase-offset control is written in.
///
/// A control reads in degrees because that is what a player means by "the other side of
/// the cycle"; the components take turns, and each front end's own `*_setting` is the one
/// place the two meet. Half a turn rather than a whole one is the whole travel, because
/// beyond it the two channels simply swap: 270 degrees is 90 with the sides exchanged.
pub(crate) const HALF_TURN_DEGREES: f32 = 180.0;
use nice_plug::prelude::*;

/// What the plugin should assume arrives from the host.
///
/// REAPER has no mono tracks, so a mono source arrives as two identical channels and the
/// plugin cannot tell that from genuinely stereo material. This says which it is, and that
/// is **all** it says. The output's width is the patch's business, pans, spread, two
/// times, a cross-feed, rather than a fourth entry in a menu (`front/README.md`).
#[derive(Enum, Debug, Clone, Copy, PartialEq, Eq)]
pub enum InputMode {
    /// Sum the two channels and feed one signal in. The usual choice for a mono source,
    /// and the default.
    #[name = "Mono"]
    Mono,
    /// Keep left and right separate all the way through.
    #[name = "Stereo"]
    Stereo,
}

impl InputMode {
    /// The same choice as the engine understands it.
    ///
    /// The engine's [`Channels`] answers three questions, whether to sum the input, whether
    /// to sum the output and whether to keep the sides apart, because `dsp-measure` reaches
    /// all four combinations and a measurement of one is not a measurement of another. What
    /// a *panel* offers is narrower, which is this crate's business.
    pub(crate) fn from_core(channels: Channels) -> Self {
        if channels.stereo_in() {
            Self::Stereo
        } else {
            Self::Mono
        }
    }

    pub(crate) fn to_core(self) -> Channels {
        match self {
            Self::Mono => Channels::MonoToStereo,
            Self::Stereo => Channels::StereoToStereo,
        }
    }
}

/// Which machine a swept delay is pretending to be.
///
/// Clean is the absence of a medium rather than a medium of its own, which is why it has no
/// core flavour to map onto: a panel that draws the medium as a row of buttons needs a
/// button for no medium at all. Shared by Modulation, the delays and the Lab, which is why
/// it is here and not in one of their modules.
#[derive(Enum, Debug, PartialEq, Eq, Clone, Copy)]
pub enum Medium {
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

/// Every medium, in the order a panel shows them. Here rather than in the panel
/// because the tests walk the same list, as the tremolo's `MEDIA` is.
pub const MEDIA: [Medium; 6] = [
    Medium::Clean,
    Medium::Bbd,
    Medium::Dig,
    Medium::Tape,
    Medium::Tube,
    Medium::Solid,
];

impl Medium {
    /// The medium that stands for a core flavour. Every flavour has one, so this is total;
    /// Clean is reached through an amount of zero and never named by the core.
    pub fn from_core(flavour: Flavour) -> Self {
        match flavour {
            Flavour::Analog => Medium::Bbd,
            Flavour::Digital => Medium::Dig,
            Flavour::Tape => Medium::Tape,
            Flavour::Tube => Medium::Tube,
            Flavour::SolidState => Medium::Solid,
        }
    }

    /// The core flavour this stands for, and `None` for the one that stands for nothing.
    pub fn to_core(self) -> Option<Flavour> {
        match self {
            Medium::Clean => None,
            Medium::Bbd => Some(Flavour::Analog),
            Medium::Dig => Some(Flavour::Digital),
            Medium::Tape => Some(Flavour::Tape),
            Medium::Tube => Some(Flavour::Tube),
            Medium::Solid => Some(Flavour::SolidState),
        }
    }

    /// How the sweep lands on the delay time.
    ///
    /// Clock space for the bucket brigade and nothing else. A BBD has a clock where the
    /// others have a read pointer, and modulating a clock is a reciprocal on the time: the
    /// sweep reaches further out than in. Part of what the machine is, not a taste.
    pub fn mapping(self) -> ModMapping {
        match self {
            Medium::Bbd => ModMapping::Clock,
            _ => ModMapping::Linear,
        }
    }

    /// The character this flavour asks of the core, with Clean reaching a clean path
    /// through an amount of zero rather than through a fourth set of blocks.
    pub fn spine(self, amount: f32) -> CharacterSpine {
        match self.to_core() {
            Some(core) => CharacterSpine::new(core, amount),
            None => CharacterSpine::new(Flavour::Digital, 0.0),
        }
    }
}

/// Musical note lengths, as multiples of a quarter note.
///
/// `D` is dotted (one and a half) and `T` is a triplet (two thirds).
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
    pub(crate) fn beats(self) -> f32 {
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
    pub(crate) fn time_ms(self, bpm: f32) -> f32 {
        let bpm = bpm.clamp(20.0, 999.0);
        (self.beats() * 60_000.0 / bpm).min(MAX_DELAY_SECS * 1000.0)
    }

    /// How often this division comes round, in hertz, at the given tempo.
    ///
    /// The reciprocal of [`Self::time_ms`] without its clamp, because what a sweep does
    /// with a division is not what a delay does with one. A delay has a buffer and a
    /// division longer than it has nowhere to go; an oscillator has no such wall, and the
    /// only ceiling on its rate is whatever its own Rate control already states.
    ///
    /// So the clamp is the caller's, and it has to be: the three sweeps do not share a
    /// range, a 1/32 at 200 bpm is 26.7 Hz, past the top of all of them. Clamping here
    /// to any one of their ranges would quietly impose it on the others.
    ///
    /// The tempo is clamped, as it is there, because a host that reports zero would
    /// otherwise divide by it.
    pub(crate) fn rate_hz(self, bpm: f32) -> f32 {
        let bpm = bpm.clamp(20.0, 999.0);
        bpm / 60.0 / self.beats()
    }
}

/// How fast a sweep runs: its own Rate knob, or the host's tempo through a division.
///
/// Shared by the three sweeps because all three ask it the same way, and because each
/// one's panel asks it too, the scope draws whatever this returns, so a synced sweep is
/// drawn synced and the picture cannot disagree with what is played.
///
/// The range is the caller's to pass. [`TempoDivision::rate_hz`] does not clamp, and the
/// three do not share a range; a 1/32 at 200 bpm is 26.7 Hz and lands on whichever
/// ceiling the caller has. That is the honest outcome, the division is faster than that
/// effect goes, and it is why the clamp cannot live one level down.
pub(crate) fn swept_rate_hz(
    free_hz: f32,
    div: TempoDivision,
    sync: bool,
    bpm: f32,
    range: (f32, f32),
) -> f32 {
    if !sync {
        return free_hz;
    }
    div.rate_hz(bpm).clamp(range.0, range.1)
}
/// What to assume when the host reports no tempo at all.
///
/// A stopped transport reports none, and several hosts report none until the first play.
pub(crate) const DEFAULT_TEMPO: f32 = 120.0;

/// The last tempo the host reported, shared between `process` and the editor.
///
/// An `f32` in an `AtomicU32` because the editor has nothing but `Arc<Params>` to read
/// through, and a panel drawing a synced sweep has to know the tempo or draw a different
/// sweep from the one being played. One derivation for both is the whole point of each
/// front end's `*_setting`, and this is what keeps it one.
///
/// `#[persist]` is the only way a non-parameter field rides in a `Params`, so a stale
/// tempo does reach the saved state. It costs nothing: `process` overwrites it on the
/// first block, and until then last session's tempo is a better guess than a constant.
pub(crate) fn host_tempo(cell: &AtomicU32) -> f32 {
    f32::from_bits(cell.load(Ordering::Relaxed))
}

/// Store the tempo `process` was handed.
pub(crate) fn set_host_tempo(cell: &AtomicU32, bpm: f32) {
    cell.store(bpm.to_bits(), Ordering::Relaxed);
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
    pub(crate) fn from_count(lines: usize) -> Self {
        match lines {
            0..=1 => Self::One,
            2..=3 => Self::Two,
            4..=7 => Self::Four,
            8..=15 => Self::Eight,
            _ => Self::Sixteen,
        }
    }

    pub(crate) fn count(self) -> usize {
        match self {
            Self::One => 1,
            Self::Two => 2,
            Self::Four => 4,
            Self::Eight => 8,
            Self::Sixteen => 16,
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
    pub(crate) fn to_core(self) -> Topology {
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
    pub(crate) fn from_core(topology: Topology) -> Self {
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
pub(crate) fn parse_leading_f32(s: &str) -> Option<f32> {
    let t = s.trim();
    let end = t
        .find(|c: char| !(c.is_ascii_digit() || c == '.' || c == '-' || c == '+'))
        .unwrap_or(t.len());
    t[..end].parse().ok()
}

/// Take a position on the shape axis out of what a shape control shows.
///
/// A number wherever there is one, so `"Triangle -0.98"` is the position and not the
/// landmark it is near, and otherwise a landmark's name.
pub(crate) fn parse_shape(s: &str) -> Option<f32> {
    use dsp_core::LfoShape;

    let last = s.split_whitespace().last()?;
    last.parse().ok().or_else(|| {
        [LfoShape::Triangle, LfoShape::Sine, LfoShape::Square]
            .into_iter()
            .find(|shape| format!("{shape:?}").eq_ignore_ascii_case(last))
            .map(LfoShape::position)
    })
}

/// Format a delay time, keeping roughly three significant figures.
pub(crate) fn format_ms(ms: f32) -> String {
    if ms >= 100.0 {
        format!("{ms:.0} ms")
    } else if ms >= 10.0 {
        format!("{ms:.1} ms")
    } else {
        format!("{ms:.2} ms")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_typed_times() {
        assert_eq!(parse_leading_f32("12.5 ms"), Some(12.5));
        assert_eq!(parse_leading_f32("  250ms "), Some(250.0));
        assert_eq!(parse_leading_f32("0.75"), Some(0.75));
        assert_eq!(parse_leading_f32("nonsense"), None);
    }

    #[test]
    fn a_typed_shape_is_a_name_or_a_position() {
        assert_eq!(parse_shape("Triangle"), Some(-1.0));
        assert_eq!(parse_shape(" sine "), Some(0.0));
        assert_eq!(parse_shape("Triangle -0.98"), Some(-0.98));
        assert_eq!(parse_shape("+0.40"), Some(0.4));
        assert_eq!(parse_shape("sawtooth"), None);
        assert_eq!(parse_shape(""), None);
    }

    #[test]
    fn the_input_mode_decides_the_input_and_nothing_else() {
        use InputMode::*;
        assert!(!Mono.to_core().stereo_in());
        assert!(Stereo.to_core().stereo_in());
        // Neither touches the output. Width is the patch's business: pans, spread, two
        // times and a cross-feed, so a menu that also decided it would be a second place to
        // set the same thing. See `front/README.md`.
        assert!(!Mono.to_core().mono_out());
        assert!(!Stereo.to_core().mono_out());
        assert!(!Mono.to_core().isolate_sides());
        assert!(!Stereo.to_core().isolate_sides());
        // And the trip through the engine's own vocabulary comes back unchanged.
        for mode in [Mono, Stereo] {
            assert_eq!(InputMode::from_core(mode.to_core()), mode);
        }
    }

    #[test]
    fn every_input_mode_has_a_readable_name() {
        // These strings are what the host and the editor show, so a missing or duplicated
        // one is a user-visible bug rather than a cosmetic one.
        let names = InputMode::variants();
        assert_eq!(names.len(), 2, "expected two modes, got {names:?}");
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
            assert_eq!(InputMode::from_index(i).to_index(), i);
        }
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
}
