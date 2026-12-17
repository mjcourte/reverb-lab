//! The building blocks, none of which knows what it is part of.
//!
//! A delay line, an allpass, a filter, an envelope follower, an LFO, a bank of taps.
//! Everything else in this crate is assembled from these, so a change here is felt in
//! every module above it. `README.md` has the forms; [`allpass`] and [`multitap`] carry
//! their own, being the two with design arguments rather than textbook ones.

pub mod allpass;
pub mod delay;
pub mod envelope;
pub mod filter;
pub mod lfo;
pub mod multitap;
