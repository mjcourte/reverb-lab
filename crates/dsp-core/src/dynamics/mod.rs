//! Gain moved by an envelope follower, and the judgement that will move one: the gate,
//! the output limiter, the compressor, duck and swell, and the resonance detector.
//!
//! All of them ask [`primitives::envelope`](crate::primitives::envelope) the same question
//! and differ in what they do with the answer, which is why they sit together rather than
//! beside the stage each one acts on. [`resonance`] asks it of a whole spectrum at once
//! and moves no gain yet, being the half of a resonance suppressor that decides. `README.md` is the folder's reasoning, including
//! why a time knob here reads 2.2x smaller than a data sheet's.

pub mod compressor;
pub mod follower;
pub mod gate;
pub mod limiter;
pub mod resonance;
