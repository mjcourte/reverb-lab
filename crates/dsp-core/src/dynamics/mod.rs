//! Gain moved by an envelope follower: the gate, the output limiter, the compressor, and
//! duck and swell.
//!
//! All of them ask [`primitives::envelope`](crate::primitives::envelope) the same question
//! and differ in what they do with the answer, which is why they sit together rather than
//! beside the stage each one acts on. `README.md` is the folder's reasoning, including
//! why a time knob here reads 2.2x smaller than a data sheet's.

pub mod compressor;
pub mod follower;
pub mod gate;
pub mod limiter;
