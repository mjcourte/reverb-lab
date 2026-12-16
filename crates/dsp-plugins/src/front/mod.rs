//! One module per plugin the suite exports.
//!
//! A front end is a parameter set, a panel and an identity. Two kinds sit here and the
//! difference is which of `dsp-core` they stand on: Lab and Reverb are views of `Engine`, so
//! they resolve through [`crate::engine`]; Delay, Multitap, Tremolo, Micropitch, Modulation,
//! Phaser and Spring are chains over core components, so they assemble what they need and
//! carry no network at all (ADR-0053). Each was placed by measurement rather than by taste,
//! and the record says which measurement.
//!
//! The Delay was a view until ADR-0062. It owned an FDN for one preset, and that preset
//! turned out to be reachable on a single line — so what it needed was never a network, it
//! was a control surface for the taps it already had.
//!
//! Then it split (ADR-0063). The surface it needed was two: `delay` holds two times and
//! `multitap` holds the grid, because a tap reads per channel while its image does not, so
//! a grid over two different times is heard twice from one point. The two plugins are the
//! one place that decision is made, rather than every patch.
//!
//! Nothing here is shared. The parameter groups, the resolve and the panel widgets are a
//! tier below, and a front end that wants a control another one has reaches down for the
//! group rather than across for the front end.

pub mod delay;
pub mod flutter;
pub mod lab;
pub mod mega;
pub mod micropitch;
pub mod modulation;
pub mod mono;
pub mod multitap;
pub mod phaser;
pub mod reverb;
pub mod ring;
pub mod spring;
pub mod tremolo;
