//! The building blocks, none of which knows what it is part of.
//!
//! A delay line, three allpasses, the magnitude filters, an envelope follower, an LFO, a
//! bank of taps. Everything else in this crate is assembled from these, so a change here
//! is felt in every module above it. `README.md` has the forms; [`allpass`] and
//! [`multitap`] carry their own, being the two with design arguments rather than textbook
//! ones.
//!
//! [`magnitude`] and [`allpass`] split on what they do to a spectrum, not on what class of
//! filter they are: the four types in [`magnitude`] change magnitude, and an allpass by
//! definition does not.

pub mod allpass;
pub mod delay;
pub mod envelope;
pub mod lfo;
pub mod magnitude;
pub mod multitap;
