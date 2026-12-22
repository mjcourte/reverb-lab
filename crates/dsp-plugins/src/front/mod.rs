//! One module per plugin the suite exports.
//!
//! A front end is a parameter set, a panel and an identity. Two kinds sit here and the
//! difference is which of `dsp-core` they stand on: Lab and Reverb are views of `Engine`, so
//! they resolve through [`crate::engine`]; the rest are chains over core components, so they
//! assemble what they need and carry no network at all (ADR-0053). Each was placed
//! by measurement rather than by taste, and `README.md` says which measurement, plus why
//! two times and a tap grid are two plugins and not one.
//!
//! Nothing here is shared. The parameter groups, the resolve and the panel widgets are a
//! tier below, and a front end that wants a control another one has reaches down for the
//! group rather than across for the front end.

pub mod cascade;
pub mod character;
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
pub mod settle;
pub mod spring;
pub mod tremolo;
pub mod voicing;
