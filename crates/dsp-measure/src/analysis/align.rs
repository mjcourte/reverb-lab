//! Alignment: whether two captures are one signal, apart from a delay and a gain.
//!
//! What is left after the best delay and gain are taken out is the answer to two questions
//! about a box that cannot be opened: whether the path to it is clean, and whether two of
//! its settings are the same processor.

use crate::ir::Ir;
use realfft::RealFftPlanner;

/// How one capture lies against another.
#[derive(Clone, Copy, Debug)]
pub struct Alignment {
    /// How many samples later the take is than the reference. Negative is earlier.
    pub lag: isize,
    /// What the reference is multiplied by to match the take. Negative is inverted.
    pub gain: f32,
    /// What is left after subtracting the matched reference, against the take, in dB.
    pub residual_db: f32,
}

/// Finds the whole-sample delay and the gain that best map `reference` onto `take`.
///
/// Both channels share one of each, so a channel swapped or missing shows in the residual.
/// `None` when either is silent, or when nothing in one lies over anything in the other.
pub fn align(reference: &Ir, take: &Ir) -> Option<Alignment> {
    let size = (reference.len() + take.len()).next_power_of_two();
    let mut planner = RealFftPlanner::<f32>::new();
    let forward = planner.plan_fft_forward(size);
    let inverse = planner.plan_fft_inverse(size);

    let mut cross = forward.make_output_vec();
    for (a, b) in [
        (&reference.left, &take.left),
        (&reference.right, &take.right),
    ] {
        let spectrum = |x: &[f32]| {
            let mut input = x.to_vec();
            input.resize(size, 0.0);
            let mut out = forward.make_output_vec();
            forward.process(&mut input, &mut out).expect("fft");
            out
        };
        for ((sum, a), b) in cross.iter_mut().zip(spectrum(a)).zip(spectrum(b)) {
            *sum += a.conj() * b;
        }
    }
    let mut correlation = inverse.make_output_vec();
    inverse
        .process(&mut cross, &mut correlation)
        .expect("inverse fft");
    let at = (0..size).max_by(|&a, &b| correlation[a].abs().total_cmp(&correlation[b].abs()))?;
    // The upper half of a circular correlation is the negative lags.
    let lag = if at < size / 2 {
        at as isize
    } else {
        at as isize - size as isize
    };

    let pairs = || {
        let from = lag.max(0) as usize;
        let to = (reference.len() as isize + lag).clamp(0, take.len() as isize) as usize;
        (from..to).flat_map(move |k| {
            let r = (k as isize - lag) as usize;
            [
                (reference.left[r] as f64, take.left[k] as f64),
                (reference.right[r] as f64, take.right[k] as f64),
            ]
        })
    };
    let (mut rr, mut rt, mut tt) = (0.0f64, 0.0f64, 0.0f64);
    for (r, t) in pairs() {
        rr += r * r;
        rt += r * t;
        tt += t * t;
    }
    if rr <= 0.0 || tt <= 0.0 {
        return None;
    }
    let gain = rt / rr;
    let left: f64 = pairs().map(|(r, t)| (t - gain * r).powi(2)).sum();
    Some(Alignment {
        lag,
        gain: gain as f32,
        residual_db: (10.0 * (left / tt + 1e-20).log10()) as f32,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::noise_burst;

    const SR: f32 = 48_000.0;

    fn capture(left: Vec<f32>, right: Vec<f32>) -> Ir {
        Ir {
            left,
            right,
            sample_rate: SR,
        }
    }

    /// `signal` moved later by `lag` samples and scaled, at its own length.
    fn moved(signal: &[f32], lag: isize, gain: f32) -> Vec<f32> {
        (0..signal.len() as isize)
            .map(|k| {
                usize::try_from(k - lag)
                    .ok()
                    .and_then(|i| signal.get(i))
                    .map_or(0.0, |x| x * gain)
            })
            .collect()
    }

    #[test]
    fn a_delay_and_a_gain_are_found_and_leave_nothing() {
        let left = noise_burst(SR, 0.5);
        let right = moved(&left, 777, 0.6);
        let reference = capture(left.clone(), right.clone());
        for (lag, gain) in [(0, 1.0), (1_234, 0.5), (-321, -0.25)] {
            let take = capture(moved(&left, lag, gain), moved(&right, lag, gain));
            let read = align(&reference, &take).unwrap();
            assert_eq!(read.lag, lag);
            assert!((read.gain - gain).abs() < 1e-3, "{read:?}");
            assert!(read.residual_db < -100.0, "{read:?}");
        }
    }

    /// Something added a tenth as loud as the signal leaves a residual 20 dB down.
    #[test]
    fn what_was_added_is_what_is_left() {
        let clean = noise_burst(SR, 1.0);
        let dirty: Vec<f32> = clean
            .iter()
            .zip(moved(&clean, 5_000, 0.1))
            .map(|(a, b)| a + b)
            .collect();
        let read = align(
            &capture(clean.clone(), clean.clone()),
            &capture(dirty.clone(), dirty),
        )
        .unwrap();
        assert_eq!(read.lag, 0);
        assert!((read.residual_db + 20.0).abs() < 1.0, "{read:?}");
    }

    #[test]
    fn swapped_channels_do_not_null() {
        let (a, b) = (noise_burst(SR, 0.2), vec![0.0; (SR * 0.2) as usize]);
        let read = align(
            &capture(a.clone(), b.clone()),
            &capture(b.clone(), a.clone()),
        );
        assert!(read.is_none_or(|r| r.residual_db > -1.0), "{read:?}");
        assert!(align(&capture(a.clone(), a), &capture(b.clone(), b)).is_none());
    }
}
