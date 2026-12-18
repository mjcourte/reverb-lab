//! Stereo feedback delay.
//!
//! A full delay effect in its own right, not a pre-delay. It sits in front of the reverb
//! so the chain degrades gracefully: turn the late level to zero and what is left is a
//! usable stereo delay with feedback, cross-feed and damping.
//!
//! ```text
//!   in -> [ line_i ] -> taps -> pan -> L / R
//!            ^  |
//!            |  +-> diffusers xD -> damp -> character -> gain_i -> cross-feed -+
//!            +----------------------------------------------------------------+
//! ```
//!
//! D is [`DIFFUSERS_PER_LINE`]. Each row of the cross-feed matrix sums to one, so each
//! side's written gain is its own feedback and the loop is stable whenever
//! `feedback < 1` at any pair of settings. The taps are read from the line and never
//! from the loop, which is a tap's rule in `../../primitives/multitap/README.md` and what lets the
//! diffusers be corrected for without moving them
//! ([`StereoDelay::feedback_lead`]).
//!
//! The order of the loop's four stages is read off what each one stands for: the
//! diffusers are the geometry of the medium, damping the loss coming off it, the
//! character blocks the electronics after it, the gain the level going back on.
//!
//! `delay` is the effect, and `pair` is two of it trading a share of their feedback.
//! `README.md` carries the mathematics and the references.

pub mod delay;
pub mod pair;
#[cfg(test)]
mod tests;

pub use delay::{Placement, StereoDelay, DIFFUSERS_PER_LINE, DIFFUSER_MS};
pub use pair::DelayPair;
