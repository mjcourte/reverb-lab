//! Offline measurement for reverb algorithms.
//!
//! The point of this crate is that "it sounds about right" is not a decay time. Capture
//! the impulse response, integrate it, and check the T60 you measure against the T60 you
//! asked for, per octave band. A reverb whose measured decay does not track its own
//! parameter has a bug, however nice it sounds.
//!
//! [`analysis`] takes buffers and returns figures, knowing nothing about what produced the
//! signal; [`instrument`] is the part that knows which instrument is being measured, and a
//! bin measuring a component reaches past it. [`plot`] turns a figure into a picture, for
//! the questions a column of numbers answers badly. [`reference`](mod@reference) holds the engine settings
//! measured against that no panel ships. See `../README.md`.

pub mod analysis;
pub mod instrument;
pub mod ir;
pub mod plot;
pub mod reference;

pub use analysis::align::{align, Alignment};
pub use analysis::brightness::{hf_share, post_lowpass};
pub use analysis::decay::{
    decay, decay_from_edc, octave_band, schroeder_edc, Decay, OCTAVE_CENTERS,
};
pub use analysis::density::{
    density_at, echo_density, mean_density, mixing_time_secs, EchoDensity,
};
pub use analysis::onset::{onset, Onset};
pub use analysis::ringing::peakiness;
pub use analysis::spectrum::{comb, levels, log_spectrum, pitch_spread, Levels, LogSpectrum};
pub use analysis::stereo::width_db;
pub use analysis::throb::{diffuse_tail, throb};
pub use instrument::{
    balance_db, engine_for, preset, width_of, BALANCE_WINDOW_SECS, BLOCK, MAX_DELAY_SECS,
    MAX_PREDELAY_SECS, SAMPLE_RATE,
};
pub use ir::{capture_ir, capture_noise, noise_burst, read_wav, write_wav, Ir, Rng};
pub use plot::{Axes, Plot};
