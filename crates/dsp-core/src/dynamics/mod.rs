//! Gain moved by an envelope follower: the gate, the output limiter, duck and swell.
//!
//! All three ask [`primitives::envelope`](crate::primitives::envelope) the same question
//! and differ in what they do with the answer, which is why they sit together rather than
//! beside the stage each one acts on.

pub mod compressor;
pub mod follower;
pub mod gate;
pub mod limiter;
