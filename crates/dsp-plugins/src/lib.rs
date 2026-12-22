//! The BitShop plugins: thirteen VST3/CLAP front ends over one `dsp-core`.
//!
//! One crate exports several plugins, because `nice_export_clap!` and `nice_export_vst3!`
//! each take one or more plugin types: the suite is one bundle and one build rather than a
//! fork per product (ADR-0053). What they share is below [`front`] and not between the front
//! ends themselves:
//!
//! | tier | what it holds |
//! |---|---|
//! | [`units`] | the host-facing choices, and how a typed value reads back |
//! | [`params`] | the parameter groups a front end composes, and the Lab's whole set |
//! | [`engine`] | the one resolve from parameters to [`dsp_core::Settings`], and the render |
//! | [`front`] | one module per exported plugin |
//!
//! `editor`, `assets`, `background`, `help` and `raster` are the panel's own, and `headless`
//! draws any of it without a host. A `use` pointing down that table is expected; one pointing
//! up wants a reason (ADR-0054, ADR-0055). The root re-exports the public types flat, so the
//! tiers are a reading order for this crate and not a tax on the crates above it.
//!
//! Every parameter is exposed through the plain plugin API as a named, ranged, formattable
//! value, so a host such as REAPER builds a working generic panel even though `editor`
//! provides a custom one. That is a constraint rather than a leftover: a control that cannot
//! be expressed that way does not belong in a plugin here.
//!
//! # Signal flow
//!
//! The chain itself is [`dsp_core::Engine`], whose header carries the diagram and the
//! table of what the feeds reach. It lives there rather than here so that a preset can be
//! measured through the path it describes (ADR-0053); this crate decides what the parameters
//! are, what the panel shows, and how a host's smoothed values become the engine's level
//! ramps.
//!
//! Five controls decide what you hear: the two input feeds, the send between the halves,
//! and the two output levels. Series and parallel are positions on them rather than a
//! routing mode (ADR-0029), and the positions worth knowing are in the engine's
//! header.
//!
//! A feed and a level are not the same control seen twice: a feed decides what a half is
//! given, a level decides what it returns, and a tail already ringing hears which one you
//! moved.

// The editor is held to it too, since a panic there reaches the same host.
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

mod containment;
pub mod editor;
pub mod engine;
pub mod front;
pub mod headless;
mod help;
pub mod meters;
pub mod params;
mod presets;
pub(crate) mod raster;
pub mod suite;
pub mod units;
pub mod userpresets;

pub(crate) use crate::engine::EngineState;
pub use crate::front::lab::{BitShopLab, TITLE};
pub use crate::params::{
    ContinuumGroup, DynamicsGroup, EarlyGroup, EarlyMixGroup, GateGroup, LabParams, LateGroup,
    LateMixGroup, LimiterGroup, MonitorGroup, NetworkShapeGroup, OutputGroup, OutputMode,
    RoutingGroup, TailGroup, TapCross, TapEngine, TapMedium, TapSweep,
};
pub use crate::units::{InputMode, LineCount, MixTopology, TempoDivision};

pub(crate) use crate::engine::EngineParams;
pub(crate) use crate::params::audible_halves;
pub(crate) use crate::suite::{MAX_DELAY_SECS, MAX_PREDELAY_MS};
pub use crate::suite::{SUPPORT_URL, VENDOR_NAME};

use nice_plug::prelude::*;

nice_export_clap!(
    front::lab::BitShopLab,
    front::delay::BitShopDelay,
    front::flutter::BitShopFlutter,
    front::tremolo::BitShopTremolo,
    front::micropitch::BitShopMicropitch,
    front::mega::BitShopMega,
    front::mono::BitShopMono,
    front::multitap::BitShopMultitap,
    front::reverb::BitShopReverb,
    front::modulation::BitShopModulation,
    front::phaser::BitShopPhaser,
    front::spring::BitShopSpring,
    front::ring::BitShopRing,
    front::settle::BitShopSettle,
    front::voicing::BitShopVoicing,
    front::cascade::BitShopCascade,
    front::character::BitShopCharacter
);
nice_export_vst3!(
    front::lab::BitShopLab,
    front::delay::BitShopDelay,
    front::flutter::BitShopFlutter,
    front::tremolo::BitShopTremolo,
    front::micropitch::BitShopMicropitch,
    front::mega::BitShopMega,
    front::mono::BitShopMono,
    front::multitap::BitShopMultitap,
    front::reverb::BitShopReverb,
    front::modulation::BitShopModulation,
    front::phaser::BitShopPhaser,
    front::spring::BitShopSpring,
    front::ring::BitShopRing,
    front::settle::BitShopSettle,
    front::voicing::BitShopVoicing,
    front::cascade::BitShopCascade,
    front::character::BitShopCharacter
);

#[cfg(test)]
mod alloc_guard;
#[cfg(test)]
mod tests;
