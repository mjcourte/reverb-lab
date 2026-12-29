//! Figures taken off a captured signal, and nothing above that.
//!
//! Every function here takes buffers and returns numbers. None of them knows what produced
//! the signal, which is what lets the same decay or density figure be quoted for a bare
//! delay line, for an assembled instrument, or for a WAV somebody else recorded.

pub mod align;
pub mod brightness;
pub mod decay;
pub mod density;
pub mod dispersion;
pub mod onset;
pub mod ringing;
pub mod spectrum;
pub mod stereo;
pub mod throb;
