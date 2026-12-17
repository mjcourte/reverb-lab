//! Character: the nonlinear and lo-fi stages that separate analog, tape, digital, valve
//! and transistor from a clean path.
//!
//! A discrete [`Flavour`] and a continuous amount. The amount is the spine, the flavour
//! decides what the spine drives, and at amount 0 every flavour is clean, which is the one
//! point they all genuinely share.
//!
//! | file | what |
//! | --- | --- |
//! | [`spine`] | the flavour, the amount, and what one setting of them resolves to |
//! | [`block`] | the chain and the order of it, and the plain drive stage |
//! | [`bbd`] | clock-coupled brightness, and the compander round the register |
//! | [`digital`] | word length, rounding, dither, decimation and its filters |
//! | [`tape`] | magnetic hysteresis, as a Prandtl-Ishlinskii superposition |
//! | [`amp`] | the drive stage both amplifiers share, and the knee |
//! | [`tube`] | a single-ended triode: second order, and it blocks |
//! | [`solid_state`] | a push-pull transistor stage: third order, and it does not |
//!
//! `README.md` is why a single axis through the media cannot work, and why the blocks sit
//! inside the feedback loop.

pub mod amp;
pub mod bbd;
pub mod block;
pub mod digital;
mod rng;
pub mod solid_state;
pub mod spine;
pub mod tape;
pub mod tube;

pub use amp::ValveKind;
pub use bbd::bbd_cutoff_hz;
pub use block::Character;
pub use digital::{MAX_BITS, MAX_DOWNSAMPLE, MIN_BITS};
pub use spine::{CharacterSettings, CharacterSpine, Flavour, NEUTRAL};
