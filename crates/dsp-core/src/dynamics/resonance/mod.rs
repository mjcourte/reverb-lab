//! Finding the bands that ring, and pulling them down.
//!
//! A suppressor is two halves, and this folder holds both. [`ResonanceDetector`] names
//! the bands standing above their neighbours and moves no gain; [`Suppressor`] is a
//! cascade of bells over those bands and is the only part a signal passes through. They
//! are separate types because the decision is worth having on its own: an analyser costs
//! what it costs to look, and something that only wants to look should not be paying for
//! filters in its signal path. [`Partials`] is another reader of the deciding half,
//! which names the tonal partials among what it flagged and follows them.
//!
//! The question the deciding half answers is not "what is loud here" but "what is loud
//! here *for here*", which is why every figure it gives out is a prominence and not a
//! level. A spectrum's broad shape is a mix decision; a narrow peak standing proud of
//! that shape, and holding there while the music moves, is a resonance.
//!
//! `README.md` is the reasoning: the Q law, the dials and what each one trades on the
//! deciding side, and the bell grid, the time law and the Amount macro on the acting
//! side. `DEAD-ENDS.md` is what was argued and closed, the two rejected gain paths
//! among it.

pub mod detector;
pub mod partials;
pub mod suppressor;

#[cfg(test)]
mod tests;

pub use detector::{Analysis, ResonanceDetector, Sensitivity, HYSTERESIS_DB, MAX_SPAN};
pub use partials::{Partial, Partials, MAX_PARTIALS};
pub use suppressor::{Suppressor, DEPTH_MAX_DB, KNEE_DB, SPEED_RANGE, SUSTAINED_DEPTH};
