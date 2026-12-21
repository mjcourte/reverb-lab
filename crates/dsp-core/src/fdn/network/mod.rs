//! Feedback delay network with a variable line count, per-line allpass diffusion and
//! per-line pan.
//!
//! ```text
//!   in -> input diffusers -> b -> [ delay_i -> allpass xD -> damp -> bells -> gain_i ] -> A -+
//!                                      ^                                 |                  |
//!                                      +--------------------------------- A ----------------+
//!                                                |
//!                                   per-line pan -> L / R
//! ```
//!
//! D is [`DIFFUSERS_PER_LINE`]; A is the mixing matrix. The per-line pan sums the
//! line's own output and [`INTERIOR_TAPS_PER_LINE`] taps read part way along the same
//! delay, which are heard and never returned to the loop.
//! `../../primitives/multitap/README.md` is the rule a tap follows.
//!
//! The diffusers sit inside the loop, so each pass smears again and echo density grows
//! multiplicatively per pass rather than additively. Their delays count into the loop
//! length the decay gain is solved from, and that solution is exact on the geometric
//! mean of the loop's poles alone: the allpasses open a spread of decay rates around
//! the mean, so a correctly calibrated line still measures long.
//!
//! | file | what |
//! | --- | --- |
//! | `fdn` | the network: its lines, every setting it takes, and what it does to a block |
//! | `lengthen` | the bells that make chosen resonances ring longer, and their ceiling |
//! | `pan` | where each line sits in the stereo image |
//!
//! `../README.md` carries the derivation, the references and the figures.

mod fdn;
mod lengthen;
mod pan;
#[cfg(test)]
mod tests;

pub use fdn::{
    mod_phase_turns, Fdn, DIFFUSERS_PER_LINE, INPUT_DIFFUSERS, INPUT_DIFFUSER_MS,
    INTERIOR_TAPS_PER_LINE,
};
pub use lengthen::{Resonance, MAX_BELLS, MAX_LENGTHENING};
