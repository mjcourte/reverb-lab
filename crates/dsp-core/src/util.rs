//! Small helpers for reverb design math.

/// Feedback gain giving a -60 dB decay in `t60` seconds for a loop of `delay_samples`.
///
/// `g = 10^(-3 * L / (T60 * fs))`, i.e. the per-pass gain such that after
/// `T60 * fs / L` passes the amplitude has fallen by 60 dB.
#[inline]
pub fn feedback_gain(delay_samples: f32, t60_secs: f32, sample_rate: f32) -> f32 {
    if t60_secs <= 0.0 {
        return 0.0;
    }
    let exponent = -3.0 * delay_samples / (t60_secs * sample_rate);
    10f32.powf(exponent)
}

/// Jot's mode-density criterion: the total delay in an FDN, in seconds, should be at
/// least ~0.15 * T60 or the tail sounds like discrete modes rather than a diffuse wash.
#[inline]
pub fn min_total_delay_secs(t60_secs: f32) -> f32 {
    0.15 * t60_secs
}

/// True if `n` is prime. Trial division; only used at prepare time.
pub fn is_prime(n: usize) -> bool {
    if n < 2 {
        return false;
    }
    if n.is_multiple_of(2) {
        return n == 2;
    }
    let mut d = 3;
    while d * d <= n {
        if n.is_multiple_of(d) {
            return false;
        }
        d += 2;
    }
    true
}

/// Nearest prime to `n`, searching outward. Delay lengths are kept mutually coprime so
/// the network's modes do not pile up on common multiples (which rings metallically).
pub fn nearest_prime(n: usize) -> usize {
    if n <= 2 {
        return 2;
    }
    let mut offset = 0;
    loop {
        if is_prime(n + offset) {
            return n + offset;
        }
        if offset < n && is_prime(n - offset) {
            return n - offset;
        }
        offset += 1;
    }
}

/// Smallest prime strictly greater than `n`. Used to break ties when two
/// generated delay lengths round to the same prime.
pub fn next_prime_above(n: usize) -> usize {
    let mut candidate = n + 1;
    while !is_prime(candidate) {
        candidate += 1;
    }
    candidate
}

/// Nearest prime to `target` that is not already in `taken`, walking upward on a clash.
///
/// Three places generate delay lengths from independent formulas and then round each to
/// a prime, which is not the same thing as generating distinct lengths: two targets a few
/// samples apart round to the same prime, and two allpasses of exactly equal length are
/// one filter with its effect squared rather than two decorrelated ones. The line delays
/// had this guard written inline; the input chain called [`nearest_prime`] four times
/// with no guard at all, so at a low enough sample rate two of its four could coincide.
///
/// Upward rather than outward, because walking down can land on a prime that an earlier
/// target has yet to claim, and the caller would then have to re-check what it already
/// settled.
pub fn prime_avoiding(target: usize, taken: &[usize]) -> usize {
    let mut prime = nearest_prime(target);
    while taken.contains(&prime) {
        prime = next_prime_above(prime);
    }
    prime
}

/// Orthonormal 4-point Hadamard mix: 8 add/sub plus a scale, no multiplies in the
/// butterflies. `H4 / 2` is unitary, so the surrounding loop is lossless and all decay
/// comes from the explicit per-line gain and damping.
#[inline(always)]
pub fn hadamard4(x: [f32; 4]) -> [f32; 4] {
    let a = x[0] + x[1];
    let b = x[2] + x[3];
    let c = x[0] - x[1];
    let d = x[2] - x[3];
    [(a + b) * 0.5, (c + d) * 0.5, (a - b) * 0.5, (c - d) * 0.5]
}

/// Linear-to-decibel, floored so silence does not produce -inf.
#[inline]
pub fn lin_to_db(x: f32) -> f32 {
    20.0 * x.abs().max(1e-30).log10()
}

/// Decibel-to-linear, the inverse of [`lin_to_db`].
#[inline]
pub fn db_to_lin(db: f32) -> f32 {
    10.0f32.powf(db / 20.0)
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn primes() {
        assert_eq!(nearest_prime(1000), 997);
        assert!(is_prime(997));
        assert!(!is_prime(1000));
    }

    #[test]
    fn hadamard_is_orthonormal() {
        // Columns of the matrix are unit length and mutually orthogonal, so the
        // transform preserves energy for any input.
        let basis = [
            hadamard4([1.0, 0.0, 0.0, 0.0]),
            hadamard4([0.0, 1.0, 0.0, 0.0]),
            hadamard4([0.0, 0.0, 1.0, 0.0]),
            hadamard4([0.0, 0.0, 0.0, 1.0]),
        ];
        for (i, bi) in basis.iter().enumerate() {
            for (j, bj) in basis.iter().enumerate() {
                let dot: f32 = (0..4).map(|k| bi[k] * bj[k]).sum();
                let want = if i == j { 1.0 } else { 0.0 };
                assert!((dot - want).abs() < 1e-6, "dot[{i}][{j}] = {dot}");
            }
        }
    }

    #[test]
    fn feedback_gain_hits_target() {
        let (fs, t60, len) = (48_000.0, 2.0, 1_511.0f32);
        let g = feedback_gain(len, t60, fs);
        let passes = (t60 * fs / len).round() as i32;
        let remaining = g.powi(passes);
        assert!((lin_to_db(remaining) + 60.0).abs() < 0.5);
    }
}
