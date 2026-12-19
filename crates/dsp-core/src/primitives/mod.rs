//! The building blocks, none of which knows what it is part of.
//!
//! A delay line, three allpasses, the magnitude filters, an envelope follower, an LFO, a
//! weighted level, a bank of taps, and a bank of analysis bins. Everything else in this
//! crate is assembled from these, so a change here is felt in every module above it.
//! `README.md` has the forms; [`allpass`] and [`multitap`] carry their own, being the two
//! with design arguments rather than textbook ones.
//!
//! [`magnitude`] and [`allpass`] split on what they do to a spectrum, not on what class of
//! filter they are: the four types in [`magnitude`] change magnitude, and an allpass by
//! definition does not. [`loudness`] is a cascade of the first kind and a window over what
//! comes out of it, which is a measurement rather than a stage anything plays through.

pub mod allpass;
pub mod bank;
pub mod delay;
pub mod envelope;
pub mod lfo;
pub mod loudness;
pub mod magnitude;
pub mod multitap;
