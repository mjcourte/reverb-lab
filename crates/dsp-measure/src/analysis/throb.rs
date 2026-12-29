//! Throb: how much a tail's level wobbles over time.
//!
//! Short-window RMS, the exponential decay removed by a running median in the log domain,
//! then the spread of what is left. A diffuse tail is a random field and fluctuates on its
//! own, so a figure means something only beside [`diffuse_tail`]'s: without the reference
//! there is no telling an excessive wobble from the irreducible one.

const WINDOW_MS: f32 = 20.0;
/// Median window, in envelope frames: wide enough to be the decay trend, not the wobble.
const TREND_FRAMES: usize = 25;

/// How much the level wobbles about its own decay between two times, as a percentage.
///
/// NaN where the range is too short to hold the trend it is measured against. The trend is
/// one-sided at the ends of the range, so a steady decay reads a few per cent rather than
/// none, and a fast fall hides part of a real swing: read it against a reference of the
/// same decay.
pub fn throb(signal: &[f32], sr: f32, from_s: f32, to_s: f32) -> f32 {
    let win = (WINDOW_MS * 1e-3 * sr) as usize;
    let (a, b) = (
        (from_s * sr) as usize,
        ((to_s * sr) as usize).min(signal.len()),
    );
    let mut env = Vec::new();
    let mut k = a;
    while k + win <= b {
        let e: f32 = signal[k..k + win].iter().map(|x| x * x).sum();
        // Log domain, so removing an exponential decay is removing a straight line.
        env.push((e / win as f32).max(1e-20).ln());
        k += win;
    }
    if env.len() < TREND_FRAMES * 2 {
        return f32::NAN;
    }
    // Running median as the trend, so a few loud frames cannot drag it.
    let mut residual = Vec::with_capacity(env.len());
    for i in 0..env.len() {
        let lo = i.saturating_sub(TREND_FRAMES / 2);
        let hi = (i + TREND_FRAMES / 2 + 1).min(env.len());
        let mut w: Vec<f32> = env[lo..hi].to_vec();
        w.sort_by(|x, y| x.partial_cmp(y).unwrap());
        residual.push(env[i] - w[w.len() / 2]);
    }
    // Spread of the log residual, converted to a percentage of level.
    let mean = residual.iter().sum::<f32>() / residual.len() as f32;
    let var = residual
        .iter()
        .map(|r| (r - mean) * (r - mean))
        .sum::<f32>()
        / residual.len() as f32;
    // Half the log-energy spread is the amplitude spread.
    (var.sqrt() * 0.5).exp_m1() * 100.0
}

/// An ideally diffuse tail: Gaussian noise with the same exponential decay.
pub fn diffuse_tail(sr: f32, secs: f32, t60: f32) -> Vec<f32> {
    let n = (sr * secs) as usize;
    let mut state = 0x5eed_1234u32;
    let mut out = Vec::with_capacity(n);
    for k in 0..n {
        // Irwin-Hall: twelve uniforms sum to very nearly Gaussian.
        let mut s = 0.0f32;
        for _ in 0..12 {
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            s += (state >> 8) as f32 / 16_777_216.0 - 0.5;
        }
        let t = k as f32 / sr;
        out.push(s * 10f32.powf(-3.0 * t / t60));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const SR: f32 = 48_000.0;

    /// A 1 kHz tone with a T60 of 60 s, its level swinging by `depth` at 2 Hz.
    fn swinging(depth: f32) -> Vec<f32> {
        (0..(SR * 6.0) as usize)
            .map(|k| {
                let t = k as f32 / SR;
                let level = 1.0 + depth * (std::f32::consts::TAU * 2.0 * t).sin();
                level * 10f32.powf(-t / 20.0) * (std::f32::consts::TAU * 1_000.0 * t).sin()
            })
            .collect()
    }

    /// A sine swing of depth `d` has an RMS of `d / sqrt(2)`, and a steady decay has none.
    #[test]
    fn a_swing_reads_as_its_own_depth_and_a_plain_decay_as_little() {
        let still = throb(&swinging(0.0), SR, 1.0, 5.0);
        assert!(still < 1.0, "a plain decay read {still} %");
        let read = throb(&swinging(0.2), SR, 1.0, 5.0);
        assert!((read - 14.1).abs() < 2.0, "a 20 % swing read {read} %");
    }

    #[test]
    fn a_range_too_short_to_detrend_is_no_reading() {
        assert!(throb(&swinging(0.2), SR, 1.0, 1.5).is_nan());
    }

    #[test]
    fn the_reference_decays_at_the_rate_asked_for() {
        let edc = crate::schroeder_edc(&diffuse_tail(SR, 4.0, 2.0));
        let t60 = crate::decay(&edc, SR).unwrap().t60;
        assert!((t60 - 2.0).abs() < 0.05, "{t60} s");
    }
}
