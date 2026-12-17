//! Whole effects, each one usable without the network in front of it.
//!
//! [`stereo_delay::StereoDelay`] is a complete stereo delay, and the three modulators are
//! complete on their own terms: turning the late level to zero still leaves an instrument
//! here. Built from [`primitives`](crate::primitives), and still blind to the chain.
//! `README.md` is the folder's reasoning, including what the network could not reach.

pub mod micropitch;
pub mod phaser;
pub mod ringmod;
pub mod spring;
pub mod stereo_delay;
pub mod tremolo;
