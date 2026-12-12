//! Real-time reverb building blocks.
//!
//! Design rules for everything in this crate:
//!
//! * No allocation, locking, or panicking paths inside `process`. Allocation happens
//!   in [`Reverb::prepare`], which is called off the audio thread.
//! * Block-oriented APIs are the primary ones. Per-sample APIs exist for clarity and
//!   for reference implementations, not for the fast path.
//! * Denormals are the caller's responsibility at the boundary: install a
//!   [`denormal::DenormalGuard`] for the duration of the audio callback.

pub mod allpass;
pub mod character;
pub mod delay;
pub mod denormal;
pub mod density;
pub mod envelope;
pub mod fdn;
pub mod filter;
pub mod gate;
pub mod lfo;
#[cfg(test)]
pub mod macro_checks;
pub mod micropitch;
pub mod mixer;
pub mod regions;
pub mod stereo_delay;
pub mod tone;
pub mod util;

pub use allpass::Allpass;
pub use character::Character;
pub use delay::DelayLine;
pub use denormal::DenormalGuard;
pub use density::DensitySpine;
pub use envelope::Envelope;
pub use fdn::{Fdn, DIFFUSERS_PER_LINE};
pub use filter::{Biquad, DcBlocker, LowShelf, OnePoleLp};
pub use gate::Gate;
pub use lfo::{Lfo, LfoShape};
pub use micropitch::Micropitch;
pub use mixer::{Mixer, Topology, MAX_LINES};
pub use regions::{by_name, containing, nearest, notate, Coord, Extent, Region, REGIONS};
pub use stereo_delay::StereoDelay;
pub use tone::Tone;

/// A stereo reverb processor.
///
/// `process` is the real-time entry point and must not allocate. Buffers may alias
/// nothing: input and output slices are distinct and all four have equal length.
pub trait Reverb {
    /// Allocate for the given sample rate and maximum block size. Not real-time safe.
    fn prepare(&mut self, sample_rate: f32, max_block: usize);

    /// Clear all internal state without reallocating. Real-time safe.
    fn reset(&mut self);

    /// Process one block. All four slices must have the same length.
    fn process(&mut self, in_l: &[f32], in_r: &[f32], out_l: &mut [f32], out_r: &mut [f32]);
}
