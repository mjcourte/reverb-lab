//! Offline measurement for reverb algorithms.
//!
//! The point of this crate is that "it sounds about right" is not a decay time. Capture
//! the impulse response, integrate it, and check the T60 you measure against the T60 you
//! asked for, per octave band. A reverb whose measured decay does not track its own
//! parameter has a bug, however nice it sounds.

pub mod analysis;
pub mod ir;

pub use analysis::{
    decay, decay_from_edc, density_at, echo_density, mean_density, mixing_time_secs, octave_band,
    schroeder_edc, Decay, EchoDensity, OCTAVE_CENTERS,
};
pub use ir::{capture_ir, write_wav, Ir};

/// One-pole low-pass, standing in for the plugin's post filter.
///
/// A region carries an *effective* brightness and the loop can only hold the part of it
/// above [`DAMPING_WARM_HZ`](reverb_core::tone::DAMPING_WARM_HZ), so measuring a dark
/// landmark means applying the rest here. Without it the dark landmarks measure as
/// though they were bright, which is how they came to be unreachable in the first place.
/// See ADR-0024.
pub fn post_lowpass(signal: &[f32], sr: f32, hz: f32) -> Vec<f32> {
    let a = (-2.0 * std::f32::consts::PI * hz / sr).exp();
    let mut y = 0.0f32;
    signal
        .iter()
        .map(|&x| {
            y = x * (1.0 - a) + y * a;
            y
        })
        .collect()
}

/// Share of tail energy above 1 kHz: how bright a tail is, between 0 and 1.
///
/// Not a spectral centroid, though it was called one while it lived in the `throb` bin.
/// It is one subtraction and two sums, which is enough to say whether two tails are
/// equally dark, and that is all it is ever asked.
///
/// The regions check needs it because brightness became an axis of the space (ADR-0024).
/// Echo density and mixing time are both blind to a post filter, so without this two
/// landmarks that differ only in brightness read as one region with two names.
///
/// **It is not monotonic in the filter cutoff, and must not be read as a cutoff.** A
/// tail's spectrum comes from the network as much as from the filters, so this sees
/// both: measured across the landmarks, Slapback at 8 kHz reads 0.619 against Plex at
/// 6 kHz reading 0.689, because a bare delay and a diffuse cloud do not fill the
/// spectrum alike. It compares two tails of similar structure, which is the only job
/// the regions check gives it — the pairs it has to separate on brightness are already
/// alike in density and timing, and any pair that is not gets separated by those.
pub fn hf_share(signal: &[f32], sr: f32) -> f32 {
    let total: f32 = signal.iter().map(|x| x * x).sum();
    if total <= 0.0 {
        return 0.0;
    }
    let high: f32 = signal
        .iter()
        .zip(post_lowpass(signal, sr, 1_000.0))
        .map(|(x, low)| (x - low) * (x - low))
        .sum();
    high / total
}
