//! Offline measurement for reverb algorithms.
//!
//! The point of this crate is that "it sounds about right" is not a decay time. Capture
//! the impulse response, integrate it, and check the T60 you measure against the T60 you
//! asked for, per octave band. A reverb whose measured decay does not track its own
//! parameter has a bug, however nice it sounds.
//!
//! [`analysis`] takes buffers and returns figures, knowing nothing about what produced the
//! signal; [`instrument`] is the part that knows which instrument is being measured, and a
//! bin measuring a component reaches past it. See `../README.md`.

pub mod analysis;
pub mod instrument;
pub mod ir;

pub use analysis::brightness::{hf_share, post_lowpass};
pub use analysis::decay::{
    decay, decay_from_edc, octave_band, schroeder_edc, Decay, OCTAVE_CENTERS,
};
pub use analysis::density::{
    density_at, echo_density, mean_density, mixing_time_secs, EchoDensity,
};
pub use analysis::spectrum::{comb, levels, log_spectrum, Levels, LogSpectrum};
pub use analysis::stereo::width_db;
pub use instrument::{
    engine_for, preset, width_of, without_a_carrier, BLOCK, MAX_DELAY_SECS, MAX_PREDELAY_SECS,
};
pub use ir::{capture_ir, capture_noise, write_wav, Ir};

/// The sample rate every figure in this crate is taken at.
///
/// Measurements are compared against each other constantly and against the plugin almost
/// never, so what matters is that they share one rate rather than which rate it is. A bin
/// asking a question about sample rate is the one place to depart from this.
pub const SAMPLE_RATE: f32 = 48_000.0;
