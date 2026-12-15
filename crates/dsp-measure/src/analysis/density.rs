//! Echo density: how far a response has stopped sounding like separate arrivals.
//!
//! The statistic is scale-invariant, comparing a window against its own standard
//! deviation, so a window holding nothing but a settling artefact still reports a density.
//! That is what the validity floor on [`EchoDensity`] exists to catch, and why
//! [`mean_density`] is the figure to act on rather than [`density_at`].

/// Fraction of a Gaussian signal's samples lying more than one standard deviation from
/// the mean: `erfc(1/sqrt(2))`.
///
/// This is the normalising constant for [`echo_density`], and it is specifically a
/// *Gaussian* figure. Uniform noise sits at about 1.33 on the same scale, not 1.0.
const GAUSSIAN_OUTLIER_FRACTION: f32 = 0.317_310_5;

/// A point on the echo-density profile.
#[derive(Clone, Copy, Debug)]
pub struct EchoDensity {
    /// Centre of the analysis window, in seconds from the impulse.
    pub time_secs: f32,
    /// Normalised echo density. Near 0 for sparse, isolated echoes; 1.0 when the
    /// response is indistinguishable from Gaussian noise, i.e. fully diffuse.
    pub normalised: f32,
    /// False when the window holds too little energy for the statistic to mean anything.
    ///
    /// This matters more than it looks. The measure is **scale-invariant**: it compares a
    /// window's samples against that same window's own standard deviation. So a window
    /// containing nothing but a DC blocker's -66 dB settling tail still reports a
    /// density — the shape of the artifact, not of any reverb. Measured on a single
    /// delay line, that read as 0.955, i.e. "fully diffuse", which is nonsense. Windows
    /// below the floor are marked here and skipped by the summary functions.
    pub valid: bool,
}

/// How far below the impulse response peak a window may sit before its density is
/// meaningless.
const VALID_FLOOR_DB: f32 = -50.0;

/// deviation, then divide by the fraction a Gaussian signal would give. A sparse set of
/// echoes has most samples near zero and a few large ones, so the fraction is small; a
/// diffuse wash looks Gaussian, so the ratio approaches 1.
///
/// This is the metric the density spine is tuned against. "Lusher" is not a quantity,
/// but this is, and it is the only way to tell whether a macro control progresses
/// smoothly or collapses somewhere in the middle.
pub fn echo_density(ir: &[f32], sample_rate: f32, window_ms: f32, hop_ms: f32) -> Vec<EchoDensity> {
    let window = ((window_ms * 1e-3 * sample_rate) as usize).max(16);
    let hop = ((hop_ms * 1e-3 * sample_rate) as usize).max(1);
    if ir.len() < window {
        return Vec::new();
    }

    // First pass: the window standard deviations, which double as the level reference.
    let mut sigmas = Vec::with_capacity((ir.len() - window) / hop + 1);
    let mut start = 0;
    while start + window <= ir.len() {
        let slice = &ir[start..start + window];
        let mean_square: f64 =
            slice.iter().map(|&x| (x as f64) * (x as f64)).sum::<f64>() / window as f64;
        sigmas.push(mean_square.sqrt() as f32);
        start += hop;
    }
    // The floor is referenced to the impulse response's PEAK, not to the loudest
    // window's RMS. A window RMS reference is too lenient: a DC blocker with
    // r = 0.9995 leaves a 42 ms exponential after every echo, and although that sits
    // around -66 dB it is smooth, so a window containing only that tail reports a
    // high density. Measured on a single delay line that read 0.63 at 150 ms, which
    // is meaningless: the window simply held no echo.
    let peak = ir.iter().fold(0.0f32, |m, &x| m.max(x.abs()));
    let floor = peak * 10f32.powf(VALID_FLOOR_DB / 20.0);

    // Second pass: the statistic itself.
    let mut profile = Vec::with_capacity(sigmas.len());
    for (w, &sigma) in sigmas.iter().enumerate() {
        let from = w * hop;
        let slice = &ir[from..from + window];
        let normalised = if sigma <= 0.0 {
            0.0
        } else {
            let outliers = slice.iter().filter(|&&x| x.abs() > sigma).count();
            (outliers as f32 / window as f32) / GAUSSIAN_OUTLIER_FRACTION
        };
        profile.push(EchoDensity {
            time_secs: (from + window / 2) as f32 / sample_rate,
            normalised,
            valid: sigma > floor,
        });
    }
    profile
}

/// Time at which the response first becomes statistically indistinguishable from noise,
/// i.e. the echo density first reaches 1.0. `None` if it never does.
///
/// This is the single most useful scalar for the spine: it says how long the ear waits
/// before the tail stops sounding like separate echoes.
pub fn mixing_time_secs(profile: &[EchoDensity]) -> Option<f32> {
    profile
        .iter()
        .find(|p| p.valid && p.normalised >= 1.0)
        .map(|p| p.time_secs)
}

/// Echo density at a given time, by nearest window.
pub fn density_at(profile: &[EchoDensity], time_secs: f32) -> Option<f32> {
    profile
        .iter()
        .filter(|p| p.valid)
        .min_by(|a, b| {
            (a.time_secs - time_secs)
                .abs()
                .partial_cmp(&(b.time_secs - time_secs).abs())
                .unwrap()
        })
        .map(|p| p.normalised)
}

/// Mean echo density over a time range, ignoring windows below the validity floor.
///
/// Prefer this to [`density_at`] for anything you intend to act on. A single window is
/// 25 ms wide and a sparse response may or may not happen to have an echo in it, so
/// point samples of a sparse tail swing wildly: measured along the density spine, point
/// samples at 150 ms read 0.305, 0.194, 0.286, 0.118 at four adjacent settings, which
/// looks like a broken curve rather than the sampling artefact it is.
pub fn mean_density(profile: &[EchoDensity], from_secs: f32, to_secs: f32) -> Option<f32> {
    let considered: Vec<f32> = profile
        .iter()
        .filter(|p| p.valid && p.time_secs >= from_secs && p.time_secs <= to_secs)
        .map(|p| p.normalised)
        .collect();
    if considered.is_empty() {
        return None;
    }
    Some(considered.iter().sum::<f32>() / considered.len() as f32)
}

#[cfg(test)]
mod density_tests {
    use super::*;

    /// Approximately Gaussian noise by the central limit theorem. The metric is
    /// calibrated for Gaussian specifically, so a uniform generator would read ~1.33.
    fn gaussian_noise(len: usize, seed: u32) -> Vec<f32> {
        let mut seed = seed;
        (0..len)
            .map(|_| {
                let mut sum = 0.0f32;
                for _ in 0..12 {
                    seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                    sum += (seed >> 8) as f32 / 16_777_216.0;
                }
                // Irwin-Hall(12) has mean 6 and variance 1.
                sum - 6.0
            })
            .collect()
    }

    #[test]
    fn gaussian_noise_reads_as_fully_diffuse() {
        let noise = gaussian_noise(48_000, 0x1234_5678);
        let profile = echo_density(&noise, 48_000.0, 30.0, 10.0);
        let mean: f32 = profile.iter().map(|p| p.normalised).sum::<f32>() / profile.len() as f32;
        println!("gaussian noise: mean normalised density {mean:.4}");
        assert!((mean - 1.0).abs() < 0.08, "expected ~1.0, got {mean}");
    }

    #[test]
    fn a_lone_impulse_is_maximally_sparse() {
        let mut ir = vec![0.0f32; 48_000];
        ir[0] = 1.0;
        let profile = echo_density(&ir, 48_000.0, 30.0, 10.0);
        assert!(
            profile[0].normalised < 0.05,
            "got {}",
            profile[0].normalised
        );
    }

    #[test]
    fn a_sparse_echo_train_is_less_dense_than_noise() {
        let mut sparse = vec![0.0f32; 48_000];
        for k in 0..200 {
            sparse[k * 240] = 0.98f32.powi(k as i32);
        }
        let sparse_profile = echo_density(&sparse, 48_000.0, 30.0, 10.0);
        let noise_profile = echo_density(&gaussian_noise(48_000, 99), 48_000.0, 30.0, 10.0);
        let mean = |p: &[EchoDensity]| p.iter().map(|d| d.normalised).sum::<f32>() / p.len() as f32;
        let (sparse_mean, noise_mean) = (mean(&sparse_profile), mean(&noise_profile));
        println!("sparse train {sparse_mean:.4} vs noise {noise_mean:.4}");
        assert!(
            sparse_mean < noise_mean * 0.5,
            "{sparse_mean} vs {noise_mean}"
        );
    }

    #[test]
    fn mixing_time_is_found_for_noise_and_not_for_an_impulse() {
        let noise = gaussian_noise(48_000, 7);
        let profile = echo_density(&noise, 48_000.0, 30.0, 5.0);
        assert!(mixing_time_secs(&profile).is_some());

        let mut ir = vec![0.0f32; 4_800];
        ir[0] = 1.0;
        let sparse = echo_density(&ir, 48_000.0, 30.0, 5.0);
        assert!(mixing_time_secs(&sparse).is_none());
    }
}
