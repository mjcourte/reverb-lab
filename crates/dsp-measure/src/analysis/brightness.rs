//! Brightness: the post filter a dark landmark needs, and the figure taken after it.
//!
//! Neither of these is a cutoff and neither should be read as one. They compare two tails
//! of similar structure and say which is darker, which is the only job they are given.

/// One-pole low-pass, standing in for the plugin's post filter.
///
/// A region carries an *effective* brightness and the loop can only hold the part of it
/// above [`DAMPING_WARM_HZ`](dsp_core::controls::tone::DAMPING_WARM_HZ), so measuring a dark
/// landmark means applying the rest here. Without it the dark landmarks measure as
/// though they were bright, which is how they came to be unreachable in the first place.
/// See `dsp-core/src/controls/README.md`.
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
/// The regions check needs it because brightness became an axis of the space
/// (`dsp-core/src/controls/README.md`).
/// Echo density and mixing time are both blind to a post filter, so without this two
/// landmarks that differ only in brightness read as one region with two names.
///
/// **It is not monotonic in the filter cutoff, and must not be read as a cutoff.** A
/// tail's spectrum comes from the network as much as from the filters, so this sees
/// both: measured across the landmarks, Slapback at 8 kHz reads 0.619 against Plex at
/// 6 kHz reading 0.689, because a bare delay and a diffuse cloud do not fill the
/// spectrum alike. It compares two tails of similar structure, which is the only job
/// the regions check gives it, the pairs it has to separate on brightness are already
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

#[cfg(test)]
mod tests {
    use super::*;

    const SR: f32 = 48_000.0;

    fn tone(hz: f32) -> Vec<f32> {
        (0..SR as usize)
            .map(|k| (std::f32::consts::TAU * hz * k as f32 / SR).sin())
            .collect()
    }

    /// A one-pole reaches `1 - 1/e` of a step one time constant in, `sr / (2 pi hz)`.
    #[test]
    fn the_post_filter_settles_at_the_rate_its_cutoff_sets() {
        let hz = 100.0;
        let y = post_lowpass(&vec![1.0; SR as usize], SR, hz);
        let time_constant = (SR / (std::f32::consts::TAU * hz)).round() as usize;
        let want = 1.0 - (-1.0f32).exp();
        assert!(
            (y[time_constant - 1] - want).abs() < 0.01,
            "{} one time constant in, against {want}",
            y[time_constant - 1]
        );
        assert!((y.last().unwrap() - 1.0).abs() < 1e-3);
    }

    #[test]
    fn the_share_runs_from_a_low_tone_to_a_high_one() {
        assert_eq!(hf_share(&[0.0; 64], SR), 0.0);
        assert!(hf_share(&tone(50.0), SR) < 0.01);
        assert!(hf_share(&tone(15_000.0), SR) > 0.7);
        // At the corner the two halves of a one-pole split are near equal in energy.
        let corner = hf_share(&tone(1_000.0), SR);
        assert!((0.4..0.5).contains(&corner), "{corner} at the corner");
    }

    /// To a thousandth, which is finer than it is quoted: the sums are `f32` over a whole
    /// capture, and their rounding moves with the level where the share does not.
    #[test]
    fn the_share_does_not_depend_on_level() {
        let loud = tone(3_000.0);
        let quiet: Vec<f32> = loud.iter().map(|x| x * 0.01).collect();
        assert!((hf_share(&loud, SR) - hf_share(&quiet, SR)).abs() < 1e-3);
    }
}
