//! Offline measurement for reverb algorithms.
//!
//! The point of this crate is that "it sounds about right" is not a decay time. Capture
//! the impulse response, integrate it, and check the T60 you measure against the T60 you
//! asked for, per octave band. A reverb whose measured decay does not track its own
//! parameter has a bug, however nice it sounds.

pub mod analysis;
pub mod ir;

pub use analysis::{
    decay, decay_from_edc, density_at, echo_density, mean_density, mixing_time_secs,
    octave_band,
    schroeder_edc, Decay,
    EchoDensity, OCTAVE_CENTERS,
};
pub use ir::{capture_ir, write_wav, Ir};
