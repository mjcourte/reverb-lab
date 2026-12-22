//! Real-time audio components, and one instrument assembled from them.
//!
//! Design rules for everything in this crate:
//!
//! * No allocation, locking, or panicking paths inside `process`. Allocation happens
//!   in [`StereoProcessor::prepare`], which is called off the audio thread.
//! * A component knows nothing about the signal chain, with one exception:
//!   [`instrument::engine`] is the chain. It is here rather than in the plugin so that
//!   what a preset does can be measured through the path it describes rather than
//!   inferred from its parts (`instrument/README.md`). Nothing outside [`instrument`]
//!   may refer to the order of the stages.
//! * The layout is that distinction made visible. [`primitives`] knows nothing above it,
//!   [`effects`], [`dynamics`] and [`fdn`] are whole processors built from primitives,
//!   [`controls`] drives many settings from one axis, and [`instrument`] is the only tier
//!   that names a particular instrument. A dependency pointing down the list is expected;
//!   one pointing up wants an ADR. See `../README.md`.
//! * Block-oriented APIs are the primary ones. Per-sample APIs exist for clarity and
//!   for reference implementations, not for the fast path.
//! * Denormals are the caller's responsibility at the boundary: install a
//!   [`denormal::DenormalGuard`] for the duration of the audio callback.

// Slice indexing panics too and no lint here covers it: the delay lines are built on it.
#![cfg_attr(
    not(test),
    deny(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        clippy::unreachable,
        clippy::todo,
        clippy::unimplemented
    )
)]

pub mod controls;
pub mod denormal;
pub mod dynamics;
pub mod effects;
pub mod fdn;
pub mod instrument;
pub mod primitives;
pub mod processor;
pub mod util;

pub use controls::character::{Character, ValveKind};
pub use controls::density::DensitySpine;
pub use controls::tail_loop::{LengthenSetting, TailLoop};
pub use controls::tone::Tone;
pub use controls::voices::{PartialVoices, VoicesSetting, STRIDE as VOICE_STRIDE};
pub use denormal::DenormalGuard;
pub use dynamics::compressor::{Compressor, FLUTTER_OCTAVES};
pub use dynamics::follower::Dynamics;
pub use dynamics::gate::Gate;
pub use dynamics::limiter::Limiter;
pub use dynamics::resonance::{
    Analysis, Partial, Partials, ResonanceDetector, Sensitivity, Suppressor, DEPTH_MAX_DB,
    MAX_PARTIALS, SPEED_RANGE, SUSTAINED_DEPTH,
};
pub use effects::lineage::{Lineage, KIN_CENTS};
pub use effects::micropitch::{Micropitch, PitchSetting};
pub use effects::phaser::{swept_break_hz, Phaser, MAX_STAGES as MAX_PHASER_STAGES};
pub use effects::resynth::{shape_weights, Resynth, Voiced, HARMONICS, MAX_INTERVALS, MAX_VOICES};
pub use effects::ringmod::{
    region as ring_region, Region as RingRegion, RingMod, MAX_CARRIER_HZ, PITCH_FLOOR_HZ,
    SIGN_CHANGE_DEPTH,
};
pub use effects::spring::{Dispersion, Profile, Spring, MAX_SECTIONS};
pub use effects::stereo_delay::{DelayPair, StereoDelay};
pub use effects::tremolo::{Tremolo, TremoloSetting};
pub use fdn::mixer::{Mixer, Topology, MAX_LINES};
pub use fdn::network::{
    Fdn, Resonance, DIFFUSERS_PER_LINE, INPUT_DIFFUSERS, INPUT_DIFFUSER_MS, MAX_BELLS,
    MAX_LENGTHENING,
};
pub use instrument::engine::{Engine, Levels, Routing, Stage};
pub use instrument::regions::{
    by_name, containing, nearest, notate, Coord, Extent, Region, REGIONS,
};
pub use instrument::settings::{Channels, DuckSettings, GateSettings, Settings};
pub use instrument::spring_tank::{SpringTank, SIZE_RANGE as SPRING_SIZE_RANGE, SPRINGS};
pub use instrument::tank::TankAmps;
pub use primitives::allpass::{LatticeAllpass, SchroederAllpass};
pub use primitives::bank::{erb_hz, BinBank};
pub use primitives::delay::{swept_position, DelayLine, ModMapping};
pub use primitives::envelope::Envelope;
pub use primitives::lfo::{Lfo, LfoShape};
pub use primitives::loudness::{AWeighting, Loudness, A_WEIGHT_REFERENCE_HZ};
pub use primitives::magnitude::{Biquad, DcBlocker, LowShelf, OnePoleLp};
pub use primitives::multitap::{Tap, TapSpine, MAX_TAPS};
pub use processor::StereoProcessor;
