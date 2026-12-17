//! Real-time audio components, and one instrument assembled from them.
//!
//! Design rules for everything in this crate:
//!
//! * No allocation, locking, or panicking paths inside `process`. Allocation happens
//!   in [`Reverb::prepare`], which is called off the audio thread.
//! * A component knows nothing about the signal chain, with one exception:
//!   [`instrument::engine`] is the chain. It is here rather than in the plugin so that
//!   what a preset does can be measured through the path it describes rather than
//!   inferred from its parts (`instrument/README.md`, R53). Nothing outside [`instrument`]
//!   may refer
//!   to the order of the stages.
//! * The layout is that distinction made visible. [`primitives`] knows nothing above it,
//!   [`effects`], [`dynamics`] and [`fdn`] are whole processors built from primitives,
//!   [`controls`] drives many settings from one axis, and [`instrument`] is the only tier
//!   that names a particular instrument. A dependency pointing down the list is expected;
//!   one pointing up wants an ADR. See `../README.md`.
//! * Block-oriented APIs are the primary ones. Per-sample APIs exist for clarity and
//!   for reference implementations, not for the fast path.
//! * Denormals are the caller's responsibility at the boundary: install a
//!   [`denormal::DenormalGuard`] for the duration of the audio callback.
//! * Comments carry only what the code cannot. Nothing checks prose, so a stale comment
//!   misleads where stale code merely fails to build, and every line of it is read far
//!   more often than it is written. Say what is true and unobvious — a fact about the
//!   world, a mistake that would otherwise recur, a reason the obvious alternative is
//!   wrong — and leave the rest to the code and the test names.
//!
//!   Three things earn their space in a header and should not be trimmed: **diagrams**,
//!   because a signal path is quicker to see than to read; **equations**, because they
//!   are the compressed form of what the code spells out; and **citations**, because the
//!   code cannot contain its own source. Write all three so they cannot rot — name the
//!   constant rather than its value, and the identity rather than the number it produces.
//!
//!   Measured figures are the opposite case: they belong in `dsp-measure` and the
//!   README, which regenerate them. A table pasted into a doc comment is a number with
//!   nothing keeping it honest. Trimmed reasoning goes to the folder's own `README.md`,
//!   so a comment that would have been a paragraph becomes a sentence and a path. Only a
//!   decision governing more than one crate is an ADR. See ADR-0011.

pub mod controls;
pub mod denormal;
pub mod dynamics;
pub mod effects;
pub mod fdn;
pub mod instrument;
pub mod primitives;
pub mod util;

pub use controls::character::{Character, ValveKind};
pub use controls::density::DensitySpine;
pub use controls::tone::Tone;
pub use denormal::DenormalGuard;
pub use dynamics::compressor::{Compressor, FLUTTER_OCTAVES};
pub use dynamics::follower::Dynamics;
pub use dynamics::gate::Gate;
pub use dynamics::limiter::Limiter;
pub use effects::micropitch::Micropitch;
pub use effects::phaser::{swept_break_hz, Phaser, MAX_STAGES as MAX_PHASER_STAGES};
pub use effects::ringmod::{
    region as ring_region, Region as RingRegion, RingMod, MAX_CARRIER_HZ, PITCH_FLOOR_HZ,
    SIGN_CHANGE_DEPTH,
};
pub use effects::spring::{Dispersion, Profile, Spring, MAX_SECTIONS};
pub use effects::stereo_delay::StereoDelay;
pub use effects::tremolo::Tremolo;
pub use fdn::mixer::{Mixer, Topology, MAX_LINES};
pub use fdn::network::{Fdn, DIFFUSERS_PER_LINE, INPUT_DIFFUSERS, INPUT_DIFFUSER_MS};
pub use instrument::engine::{Engine, GateAt, Levels, Routing};
pub use instrument::presets::Family;
pub use instrument::regions::{
    by_name, containing, nearest, notate, Coord, Extent, Region, REGIONS,
};
pub use instrument::settings::{Channels, DuckSettings, GateSettings, Settings, TremSettings};
pub use instrument::spring_tank::{SpringTank, SIZE_RANGE as SPRING_SIZE_RANGE, SPRINGS};
pub use instrument::tank::TankAmps;
pub use primitives::allpass::{LatticeAllpass, SchroederAllpass};
pub use primitives::delay::{swept_position, DelayLine, ModMapping};
pub use primitives::envelope::Envelope;
pub use primitives::filter::{Biquad, DcBlocker, LowShelf, OnePoleLp};
pub use primitives::lfo::{Lfo, LfoShape};
pub use primitives::multitap::{Tap, TapSpine, MAX_TAPS};

/// A stereo reverb processor.
///
/// `process` is the real-time entry point and must not allocate. Buffers may alias
/// nothing: input and output slices are distinct and all four have equal length.
pub trait Reverb {
    /// Allocate for the given sample rate and maximum block size. Not real-time safe.
    fn prepare(&mut self, sample_rate: f32, max_block: usize);

    /// Clear all internal state without reallocating. Real-time safe.
    fn reset(&mut self);

    /// Process one block. All four slices must have the same length.
    fn process(&mut self, in_l: &[f32], in_r: &[f32], out_l: &mut [f32], out_r: &mut [f32]);
}
