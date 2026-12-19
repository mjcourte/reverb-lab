//! Finding the bands that ring, which is the half of a resonance suppressor that decides.
//!
//! A suppressor is two halves: an analyser naming the bands standing above their
//! neighbours, and a dynamic equaliser pulling those bands down. This is the first. It
//! moves no gain and nothing plays through it, so what it costs is what it costs to look.
//!
//! The question it answers is not "what is loud here" but "what is loud here *for here*",
//! which is why every figure it gives out is a prominence and not a level. A spectrum's
//! broad shape is a mix decision; a narrow peak standing proud of that shape, and holding
//! there while the music moves, is a resonance.
//!
//! `README.md` is the reasoning, including the Q law, the three dials and what each one
//! trades. `DEAD-ENDS.md` is what was argued and closed.

pub mod detector;

#[cfg(test)]
mod tests;

pub use detector::{Analysis, ResonanceDetector, Sensitivity, HYSTERESIS_DB, MAX_SPAN};
