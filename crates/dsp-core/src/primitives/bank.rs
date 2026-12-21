//! A bank of bandpass bins with a frequency-dependent Q, and a level for each.
//!
//! One searchlight per bin: a cascade of [`Biquad::bandpass`] sections at one centre, and
//! a one-pole window on the squared output. What comes out is a level curve across
//! frequency, sampled finely enough that a narrow peak cannot fall between two bins.
//!
//! The Q law is the part worth reading. A bin's Q fixes its bandwidth, `f / Q`, and its
//! ring time, about `Q / (pi f)`, at once, so one Q for the whole spectrum is two wrong
//! answers: at 10 kHz a Q of 30 is a 333 Hz skirt, wider than any resonance worth naming,
//! and at 100 Hz the same Q rings for 95 ms. The ear's own bandwidth does not behave that
//! way either. [`erb_hz`] is near-constant in hertz below 500 Hz and proportional above
//! it, so a bin held at a fixed share of it has a Q that climbs through the bottom octaves
//! and flattens out. `../../dynamics/resonance/README.md` records why that is the law a
//! resonance detector wants, being the module it was chosen for.
//!
//! Centre spacing is derived from the bandwidth and is not a caller's to set. Resolution
//! comes from the filter's bandwidth, never from how finely the centres are stepped
//! (`dsp-measure/DEAD-ENDS.md`), so a bank cannot be asked for fine centres through wide
//! filters, which reads as detail and is none.

use super::envelope::coefficient;
use super::magnitude::Biquad;
use crate::util::lin_to_db;

/// The most bins a bank will build, whatever it is asked for.
///
/// Every bin is `order` biquads and a multiply-add per sample, so the bin count is the
/// cost. [`BinBank::new`] lowers the sharpness to come in under this rather than cutting
/// the span short, because half a spectrum analysed finely is worse than all of it
/// analysed coarsely.
pub const MAX_BINS: usize = 256;

/// The most sections one bin may cascade.
pub const MAX_ORDER: usize = 4;

/// How far apart neighbouring centres sit, as a share of a bin's own bandwidth.
///
/// One, so the centres step by the thing that sets the resolution, and a peak falling
/// midway between two of them still reads within 3 dB of its height in both. Smaller buys
/// no resolution, only bins.
const CENTRE_SPACING: f32 = 1.0;

/// How many periods of its own centre a bin's window spans, at the least.
///
/// A squared narrowband signal carries a component at twice the centre frequency, so a
/// window shorter than a few periods follows that ripple rather than the level, and a
/// level following a waveform is not a level. This is the argument `MIN_RELEASE_MS` makes
/// for the dynamics detectors (`../../dynamics/README.md`) made per bin, and it is what
/// gives the bank a time resolution varying with frequency without anyone setting one.
const MIN_WINDOW_PERIODS: f32 = 3.0;

/// How many of its own ring times a bin's window spans, at the least.
///
/// The binding floor, and it is physics rather than a choice. A bin's impulse response
/// lasts about `Q / (pi f)`, which is `1 / (pi B)` for a bandwidth `B`, so a window
/// shorter than that is reading the filter settling and not the signal's level. Put the
/// other way, a level estimate over a window `T` has about `2 B T` independent samples in
/// it, and below one the figure is mostly variance.
///
/// So **sharpening the bank slows it down**, by the ratio the sharpening was asked for. A
/// narrow searchlight and a quick one are the same request made twice and the second one
/// cannot be granted. `../../dynamics/resonance/README.md` is where that trade is set out.
const MIN_WINDOW_RING_TIMES: f32 = 2.0;

/// The equivalent rectangular bandwidth of the auditory filter at `hz`, in hertz.
///
/// Glasberg and Moore, 1990. Near-constant at 25 Hz below 500 Hz and proportional to
/// frequency above it, which is the shape a resonance detector wants: what counts as
/// narrow is narrow in hertz down low and narrow in cents up high.
#[inline]
pub fn erb_hz(hz: f32) -> f32 {
    24.7 * (1.0 + 0.004_37 * hz.max(0.0))
}

/// How much wider each of `n` cascaded sections is than the cascade they make, as a factor
/// on Q.
///
/// A cascade reaches -3 dB where each section is -3/n dB. For the bandpass prototype
/// `|H|^2 = 1 / (1 + u^2)` with `u = Q (1/w - w)`, the cascade's edges sit at
/// `u = +/- sqrt(2^(1/n) - 1)`, so sections at this share of the target Q come to exactly
/// the target bandwidth: 0.64 of it for two, 0.44 for four.
///
/// What the cascade buys is therefore not a narrower nose but a **steeper skirt**. Beyond
/// the edge each section is falling at 6 dB an octave, so `n` of them fall at `6n`, and a
/// searchlight's job is rejecting its neighbours rather than the width of its own peak.
#[inline]
pub fn section_q_share(order: usize) -> f32 {
    (2f32.powf(1.0 / order.max(1) as f32) - 1.0).sqrt()
}

/// A bank of bandpass bins over one span, each with a windowed level.
///
/// Built in `prepare`: the span and the sharpness decide how many bins there are, so
/// neither is a setting that can move while audio runs. What can move is downstream of
/// here (`../../dynamics/resonance/README.md`).
#[derive(Clone, Debug)]
pub struct BinBank {
    centres: Vec<f32>,
    q: Vec<f32>,
    /// `order` sections per bin, bin `k`'s being the `k`th chunk.
    sections: Vec<Biquad>,
    order: usize,
    /// One-pole coefficient per bin, floored by [`MIN_WINDOW_PERIODS`].
    window: Vec<f32>,
    /// Windowed mean square per bin.
    power: Vec<f32>,
    levels_db: Vec<f32>,
    /// Each bin's centre on the bilinear transform's warped axis, `tan(pi f / fs)`, and its
    /// sections' Q, both as the stored coefficients realise them rather than as asked. What
    /// [`BinBank::sinusoid_hz`] inverts the response through, so it has to be the response
    /// the levels came from.
    warped: Vec<f64>,
    section_q: Vec<f64>,
    sample_rate: f32,
}

impl BinBank {
    /// A bank spanning `span_hz`, each bin a `1 / sharpness` share of the auditory
    /// bandwidth wide.
    ///
    /// `sharpness` is the dial: one puts a bin's bandwidth at one [`erb_hz`], and higher
    /// narrows every searchlight together and adds bins in proportion. `order` sections
    /// cascade per bin, which steepens the skirts at no cost in bins or in bandwidth.
    /// `window_secs` is the level's integration time, floored per bin at two of that
    /// bin's own ring times, so a sharp bank is a slow one whatever is asked for.
    ///
    /// Allocates, the bin count being `sharpness` times the span's width in auditory
    /// bandwidths, so this is called from `prepare` and never from `process`. Sharpness is
    /// lowered as far as it must be to come in under [`MAX_BINS`].
    pub fn new(
        span_hz: (f32, f32),
        sharpness: f32,
        order: usize,
        window_secs: f32,
        sample_rate: f32,
    ) -> Self {
        let order = order.clamp(1, MAX_ORDER);
        let share = section_q_share(order);
        let ceiling = sample_rate.max(2.0) * 0.45;
        let low = span_hz.0.clamp(1.0, ceiling);
        let high = span_hz.1.clamp(low, ceiling);

        // The span's width in auditory bandwidths, which is what the bin count is
        // proportional to: `d(count) = sharpness df / erb(f)`, integrated.
        let per_erb = 24.7 * 0.004_37;
        let bandwidths = ((1.0 + 0.004_37 * high).ln() - (1.0 + 0.004_37 * low).ln()) / per_erb;
        let asked = sharpness.max(0.1);
        let wanted = asked * bandwidths / CENTRE_SPACING;
        let sharpness = if wanted > MAX_BINS as f32 {
            asked * MAX_BINS as f32 / wanted
        } else {
            asked
        };

        let mut centres = Vec::new();
        let mut f = low;
        while f <= high && centres.len() < MAX_BINS {
            centres.push(f);
            // Step by the bandwidth of the bin just placed, so the walk cannot outrun the
            // resolution it is sampling.
            f *= 1.0 + CENTRE_SPACING * erb_hz(f) / (sharpness * f);
        }

        // The effective Q of the cascade, which is what the law states and what the
        // spacing above was stepped by.
        let q: Vec<f32> = centres.iter().map(|&f| sharpness * f / erb_hz(f)).collect();
        let mut sections = Vec::with_capacity(centres.len() * order);
        for (&f, &q) in centres.iter().zip(&q) {
            for _ in 0..order {
                sections.push(Biquad::bandpass(f, q * share, sample_rate));
            }
        }
        let window = centres
            .iter()
            .zip(&q)
            .map(|(&f, &q)| {
                let ring = MIN_WINDOW_RING_TIMES * q / (core::f32::consts::PI * f);
                coefficient(
                    window_secs.max(MIN_WINDOW_PERIODS / f).max(ring),
                    sample_rate,
                )
            })
            .collect();

        let n = centres.len();
        let (warped, section_q) = sections
            .chunks(order)
            .map(|bin| bin[0].realised_bandpass())
            .unzip();
        Self {
            centres,
            q,
            sections,
            order,
            window,
            power: vec![0.0; n],
            levels_db: vec![f32::NEG_INFINITY; n],
            warped,
            section_q,
            sample_rate,
        }
    }

    /// The centre frequency of each bin, in hertz, rising.
    pub fn centres(&self) -> &[f32] {
        &self.centres
    }

    /// The effective Q of each bin: the cascade's, not one section's.
    pub fn q(&self) -> &[f32] {
        &self.q
    }

    /// How many sections each bin cascades.
    pub fn order(&self) -> usize {
        self.order
    }

    pub fn len(&self) -> usize {
        self.centres.len()
    }

    pub fn is_empty(&self) -> bool {
        self.centres.is_empty()
    }

    /// Feed one sample to every bin.
    ///
    /// Public because a caller holding a stereo pair can sum into it without a scratch
    /// buffer of its own, which is what keeps the detector above free of a block bound.
    /// It leaves [`BinBank::levels_db`] stale; [`BinBank::refresh_levels`] is what reads
    /// the curve off, once a block has been through.
    #[inline]
    pub fn push(&mut self, x: f32) {
        let chunks = self.sections.chunks_mut(self.order.max(1));
        for ((power, &c), sections) in self.power.iter_mut().zip(&self.window).zip(chunks) {
            let mut y = x;
            for s in sections {
                y = s.process(y);
            }
            *power += (y * y - *power) * c;
        }
    }

    /// Feed a block to every bin and bring [`BinBank::levels_db`] up to date.
    pub fn process(&mut self, block: &[f32]) {
        for &x in block {
            self.push(x);
        }
        self.refresh_levels();
    }

    /// Read the windowed levels off the power.
    ///
    /// One logarithm a bin, which is why it is separate from [`BinBank::push`]: the
    /// filters and the window are the per-sample work, and the level curve is a per-block
    /// reading of them.
    pub fn refresh_levels(&mut self) {
        for (db, &p) in self.levels_db.iter_mut().zip(&self.power) {
            *db = lin_to_db(p.max(0.0).sqrt());
        }
    }

    /// The level of each bin in decibels, root mean square over its window.
    pub fn levels_db(&self) -> &[f32] {
        &self.levels_db
    }

    /// The frequency of the one sinusoid that would make bin `k` and its louder neighbour
    /// read the levels they read, in hertz.
    ///
    /// Each section is the cookbook bandpass, the bilinear image of an analog prototype
    /// whose centre was prewarped, so a bin's power response is exactly
    ///
    /// ```text
    ///     |H_k|^2 = (1 + Q^2 (t / t_k - t_k / t)^2)^-n,      t = tan(pi f / fs)
    /// ```
    ///
    /// for `n` sections of Q `Q`. Two bins' level difference fixes the ratio of two such
    /// terms, and clearing the denominators leaves a quadratic in `t^2`, so there is no
    /// search. The sinusoid lies between `k` and its louder neighbour, which picks the root.
    /// The quieter neighbour is not used: it is the one the next partial up or down lifts,
    /// and `../dynamics/resonance/DEAD-ENDS.md` has what blending it in cost.
    ///
    /// Two partials closer than a few bins read as one sinusoid between them, and the
    /// levels cannot say otherwise (`../dynamics/resonance/README.md`).
    ///
    /// `None` at either end of the bank, where `k` has one neighbour, and before a level
    /// has been read.
    pub fn sinusoid_hz(&self, k: usize) -> Option<f32> {
        let below = k.checked_sub(1)?;
        let above = k + 1;
        let levels = &self.levels_db;
        let (l_k, l_lo, l_hi) = (*levels.get(k)?, levels[below], *levels.get(above)?);
        if !(l_k.is_finite() && l_lo.is_finite() && l_hi.is_finite()) {
            return None;
        }
        let near = if l_lo > l_hi { below } else { above };
        let (lo, hi) = ordered(self.warped[k], self.warped[near]);
        let t = nearer(self.roots(k, near), 0.5 * (lo + hi)).clamp(lo, hi);
        Some((t.atan() * f64::from(self.sample_rate) / core::f64::consts::PI) as f32)
    }

    /// The level a sinusoid at `hz` stands at for bin `k` to read what it reads, in
    /// decibels root mean square.
    ///
    /// A bin reads a sinusoid off its centre lower by its own response there, so this is
    /// the bin's level with that response taken back out. At `hz` from
    /// [`BinBank::sinusoid_hz`] it is the partial's own level.
    pub fn sinusoid_level_db(&self, k: usize, hz: f32) -> f32 {
        let Some(&level) = self.levels_db.get(k) else {
            return f32::NEG_INFINITY;
        };
        let t = warp(hz, self.sample_rate);
        let u = self.section_q[k] * (t / self.warped[k] - self.warped[k] / t);
        level + (10.0 * self.order as f64 * (1.0 + u * u).log10()) as f32
    }

    /// The two candidate `t` at which one sinusoid gives bins `k` and `j` the level
    /// difference they read, from `(1 + u_j^2) = r (1 + u_k^2)` in `s = t^2`.
    fn roots(&self, k: usize, j: usize) -> [f64; 2] {
        let (tk, tj) = (self.warped[k], self.warped[j]);
        let (qk, qj) = (self.section_q[k], self.section_q[j]);
        let difference = f64::from(self.levels_db[k] - self.levels_db[j]);
        let r = 10f64.powf(difference / (10.0 * self.order as f64));
        let a = qj * qj / (tj * tj) - r * qk * qk / (tk * tk);
        let b = 1.0 - 2.0 * qj * qj - r + 2.0 * r * qk * qk;
        let c = qj * qj * tj * tj - r * qk * qk * tk * tk;
        let disc = (b * b - 4.0 * a * c).max(0.0).sqrt();
        [(-b + disc) / (2.0 * a), (-b - disc) / (2.0 * a)].map(|s| s.max(0.0).sqrt())
    }

    pub fn reset(&mut self) {
        for s in &mut self.sections {
            s.reset();
        }
        self.power.fill(0.0);
        self.levels_db.fill(f32::NEG_INFINITY);
    }
}

/// A frequency on the bilinear transform's warped axis.
fn warp(hz: f32, sample_rate: f32) -> f64 {
    (core::f64::consts::PI * f64::from(hz) / f64::from(sample_rate.max(1.0))).tan()
}

fn ordered(a: f64, b: f64) -> (f64, f64) {
    (a.min(b), a.max(b))
}

/// Whichever of two candidates is nearer `to`.
fn nearer(candidates: [f64; 2], to: f64) -> f64 {
    if (candidates[0] - to).abs() <= (candidates[1] - to).abs() {
        candidates[0]
    } else {
        candidates[1]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::f32::consts::TAU;

    const SR: f32 = 48_000.0;
    /// Decibels a unit sine's root mean square stands at.
    const UNIT_SINE_RMS_DB: f32 = -3.010_3;

    fn tone(hz: f32, n: usize) -> Vec<f32> {
        (0..n).map(|k| (TAU * hz * k as f32 / SR).sin()).collect()
    }

    /// The level a bin settles at for a steady tone, in decibels.
    fn settled(bank: &mut BinBank, hz: f32, bin: usize) -> f32 {
        bank.reset();
        bank.process(&tone(hz, SR as usize / 2));
        bank.levels_db()[bin]
    }

    fn nearest_bin(bank: &BinBank, hz: f32) -> usize {
        let mut best = (0usize, f32::MAX);
        for (k, &c) in bank.centres().iter().enumerate() {
            let d = (c / hz).ln().abs();
            if d < best.1 {
                best = (k, d);
            }
        }
        best.0
    }

    /// The digital -3 dB edge above `centre` for a cascade of effective Q `q`.
    ///
    /// The analog prototype's upper edge is `w0 (h + sqrt(h^2 + 1))` with `h = 1/(2Q)`,
    /// and the bilinear transform the cookbook designs through warps that by `tan(w/2)`.
    /// Four hertz at 4 kHz, which is a measurable share of a 100 Hz bandwidth, so the
    /// warping is carried rather than ignored.
    fn upper_edge_hz(centre: f32, q: f32) -> f32 {
        let h = 1.0 / (2.0 * q);
        let ratio = h + (h * h + 1.0).sqrt();
        let w0 = TAU * centre / SR;
        2.0 * ((w0 * 0.5).tan() * ratio).atan() * SR / TAU
    }

    /// A tone at a bin's centre reads its own level, which is what makes the curve a level
    /// curve and not an arbitrary score.
    #[test]
    fn a_tone_at_a_bins_centre_reads_its_own_root_mean_square() {
        let mut bank = BinBank::new((200.0, 6_000.0), 6.0, 2, 0.05, SR);
        for &probe in &[300.0f32, 1_000.0, 4_000.0] {
            let bin = nearest_bin(&bank, probe);
            let centre = bank.centres()[bin];
            let db = settled(&mut bank, centre, bin);
            assert!(
                (db - UNIT_SINE_RMS_DB).abs() < 0.2,
                "a unit tone at {centre} Hz read as {db} dB, not {UNIT_SINE_RMS_DB}"
            );
        }
    }

    /// A bin is as wide as the Q it was built from says it is.
    ///
    /// The calibration, and the only reason to believe the law or the share a cascade's
    /// sections take of it. Driven with tones at the analytic edge, which should read
    /// 3 dB down whatever the order.
    #[test]
    fn a_bins_measured_bandwidth_matches_the_q_it_was_built_from() {
        for order in 1..=3 {
            let mut bank = BinBank::new((200.0, 6_000.0), 6.0, order, 0.05, SR);
            for &probe in &[300.0f32, 1_000.0, 4_000.0] {
                let bin = nearest_bin(&bank, probe);
                let (centre, q) = (bank.centres()[bin], bank.q()[bin]);
                let at_centre = settled(&mut bank, centre, bin);
                let at_edge = settled(&mut bank, upper_edge_hz(centre, q), bin);
                assert!(
                    (at_centre - at_edge - 3.0).abs() < 0.5,
                    "order {order}, bin at {centre} Hz, Q {q}: {} dB down at its own \
                     -3 dB edge",
                    at_centre - at_edge
                );
            }
        }
    }

    /// Cascading sections steepens the skirt and leaves the nose where it was.
    ///
    /// What [`section_q_share`] claims, and the reason `order` is a setting at all. If
    /// this failed, the cascade would be buying bandwidth that the spacing and the median
    /// span above both assume it is not.
    #[test]
    fn cascading_sections_steepens_the_skirt_and_leaves_the_bandwidth_alone() {
        let probe = 1_000.0f32;
        let mut far = Vec::new();
        for order in 1..=3 {
            let mut bank = BinBank::new((500.0, 2_000.0), 6.0, order, 0.05, SR);
            let bin = nearest_bin(&bank, probe);
            let (centre, q) = (bank.centres()[bin], bank.q()[bin]);
            let at_centre = settled(&mut bank, centre, bin);
            // Four bandwidths out, which is skirt for every order.
            let out = centre * (1.0 + 4.0 / q);
            far.push(at_centre - settled(&mut bank, out, bin));
        }
        assert!(
            far[0] < far[1] && far[1] < far[2],
            "adding sections did not steepen the skirt: {far:?} dB down four bandwidths out"
        );
    }

    /// The centres cover the span asked for, rising, and step by exactly the bandwidth
    /// that sets the resolution.
    ///
    /// Two-sided on purpose. Stepping wider than the bandwidth drops peaks between bins,
    /// and stepping finer than it is the idea `dsp-measure/DEAD-ENDS.md` closes: adjacent
    /// readings become almost the same signal, which reads as detail and is none.
    #[test]
    fn the_centres_step_by_their_own_bandwidth_across_the_whole_span() {
        let bank = BinBank::new((40.0, 16_000.0), 2.0, 2, 0.05, SR);
        let c = bank.centres();
        assert!(!c.is_empty());
        assert!((c[0] - 40.0).abs() < 0.1, "the span starts at {}", c[0]);
        let last = c.last().copied().unwrap_or(0.0);
        assert!(last > 16_000.0 / 1.1, "the span stops short at {last} Hz");
        for (k, pair) in c.windows(2).enumerate() {
            assert!(pair[1] > pair[0], "the centres are not rising at bin {k}");
            let bandwidth = pair[0] / bank.q()[k];
            let steps = (pair[1] - pair[0]) / bandwidth;
            assert!(
                (steps - CENTRE_SPACING).abs() < 0.01,
                "bin {k} at {} Hz steps {steps} of its own {bandwidth} Hz bandwidth",
                pair[0]
            );
        }
    }

    /// Sharpness buys bins in proportion, and the bound holds whatever it is set to.
    #[test]
    fn sharpness_sets_the_bin_count_and_the_bound_is_never_passed() {
        let bins = |s| BinBank::new((40.0, 16_000.0), s, 1, 0.05, SR).len();
        let (one, two) = (bins(1.0), bins(2.0));
        assert!(
            (two as f32 / one as f32 - 2.0).abs() < 0.1,
            "doubling sharpness went from {one} bins to {two}"
        );
        for s in [0.0f32, 1.0, 50.0, 1e6] {
            assert!(bins(s) <= MAX_BINS, "sharpness {s} built {} bins", bins(s));
        }
    }

    /// A bin's level does not ripple at twice its own centre, however short a window it
    /// was asked for.
    ///
    /// The floor is what makes the bank's time resolution frequency dependent: asked for
    /// a tenth of a millisecond, it holds the bottom of the span to three of its own
    /// periods and leaves the top at what was asked.
    #[test]
    fn a_bins_level_does_not_ripple_at_twice_its_own_centre() {
        let mut bank = BinBank::new((50.0, 4_000.0), 3.0, 1, 0.000_1, SR);
        for &probe in &[60.0f32, 500.0, 3_000.0] {
            let bin = nearest_bin(&bank, probe);
            let centre = bank.centres()[bin];
            // One continuous tone, read in slices, so no slice starts on a phase step.
            let signal = tone(centre, SR as usize);
            bank.reset();
            let settle = SR as usize / 2;
            bank.process(&signal[..settle]);
            let step = (SR / (2.0 * centre)).max(1.0) as usize / 8 + 1;
            let mut seen = Vec::new();
            for chunk in signal[settle..].chunks(step).take(24) {
                bank.process(chunk);
                seen.push(bank.levels_db()[bin]);
            }
            let spread = seen.iter().copied().fold(f32::MIN, f32::max)
                - seen.iter().copied().fold(f32::MAX, f32::min);
            assert!(
                spread < 0.5,
                "the level of the {centre} Hz bin swings {spread} dB over its own period"
            );
        }
    }

    /// Silence reads as silence rather than holding the last level.
    #[test]
    fn a_reset_bank_reads_silent_in_every_bin() {
        let mut bank = BinBank::new((100.0, 8_000.0), 2.0, 2, 0.05, SR);
        bank.process(&tone(1_000.0, 4_800));
        bank.reset();
        bank.refresh_levels();
        for (k, &db) in bank.levels_db().iter().enumerate() {
            assert!(db < -200.0, "bin {k} reads {db} dB after a reset");
        }
    }

    /// The detector's own analysis, which is the bank the readings below were measured on.
    fn detector_bank() -> BinBank {
        BinBank::new((40.0, 16_000.0), 3.0, 2, 0.02, SR)
    }

    /// The loudest bin, away from the ends.
    fn peak(bank: &BinBank) -> usize {
        let levels = bank.levels_db();
        (1..levels.len() - 1)
            .max_by(|&a, &b| levels[a].total_cmp(&levels[b]))
            .unwrap_or(1)
    }

    /// A sinusoid between two bins is read at its own frequency, to well inside a cent.
    ///
    /// The point of the reading. A bin's centre is up to half a bin from the tone, which is
    /// tens of cents; the closed form inverts the known responses and does not care where
    /// between the centres the tone lands. Placed in eighths of an octave so every
    /// position against the grid is visited.
    #[test]
    fn a_sinusoid_between_two_bins_is_read_at_its_own_frequency() {
        let mut bank = detector_bank();
        for octave in [125.0f32, 500.0, 2_000.0, 8_000.0] {
            for p in 0..8 {
                let hz = octave * 2f32.powf(p as f32 / 8.0);
                bank.reset();
                bank.process(&tone(hz, SR as usize));
                let k = peak(&bank);
                let found = bank.sinusoid_hz(k).expect("a peak away from the ends");
                let cents = 1_200.0 * (found / hz).log2();
                let centre = 1_200.0 * (bank.centres()[k] / hz).log2();
                assert!(
                    cents.abs() < 1.5,
                    "a tone at {hz} Hz read at {found} Hz, {cents:+.2} cents \
                     (the bin's own centre was {centre:+.1})"
                );
            }
        }
    }

    /// A sinusoid off a bin's centre reads its own level once that bin's response at its
    /// frequency is taken back out.
    #[test]
    fn a_sinusoid_off_centre_reads_its_own_level() {
        let mut bank = detector_bank();
        for hz in [180.0f32, 733.0, 3_100.0, 9_400.0] {
            bank.reset();
            bank.process(&tone(hz, SR as usize));
            let k = peak(&bank);
            let raw = bank.levels_db()[k];
            let found = bank.sinusoid_hz(k).expect("a peak away from the ends");
            let level = bank.sinusoid_level_db(k, found);
            assert!(
                (level - UNIT_SINE_RMS_DB).abs() < 0.2,
                "a unit tone at {hz} Hz read {level} dB, not {UNIT_SINE_RMS_DB} (raw {raw})"
            );
        }
    }

    /// A bin with one neighbour cannot be read, and neither can a bank that has heard
    /// nothing.
    #[test]
    fn a_reading_needs_two_neighbours_and_a_level() {
        let mut bank = detector_bank();
        assert_eq!(bank.sinusoid_hz(5), None, "nothing heard yet");
        bank.process(&tone(1_000.0, SR as usize / 4));
        assert_eq!(bank.sinusoid_hz(0), None, "the lowest bin");
        assert_eq!(bank.sinusoid_hz(bank.len() - 1), None, "the highest bin");
        assert_eq!(bank.sinusoid_hz(bank.len()), None, "past the end");
    }

    /// The partials of a harmonic tone are each read at their own frequency, as far up as
    /// the bank resolves them.
    ///
    /// The case the reading is for, and the one a careless reading gets wrong: each
    /// partial's neighbours are lit by the partials either side, so a bin pair that is not
    /// the partial's own picks up the next harmonic. At 220 Hz and 440 Hz the first eight
    /// harmonics are at least three bins apart, which is what the bank can tell apart.
    #[test]
    fn a_harmonic_tones_resolved_partials_are_each_read_at_their_own_frequency() {
        let mut bank = detector_bank();
        let n = SR as usize;
        for f0 in [220.0f32, 440.0] {
            for p in 0..8 {
                let f = f0 * 2f32.powf(p as f32 / 96.0);
                let mut signal = vec![0.0f32; n];
                for h in 1..=20 {
                    for (s, t) in signal.iter_mut().zip(tone(f * h as f32, n)) {
                        *s += 0.3 * t / h as f32;
                    }
                }
                bank.reset();
                bank.process(&signal);
                let levels = bank.levels_db();
                for h in 1..=8 {
                    let hz = f * h as f32;
                    let k = (1..levels.len() - 1)
                        .filter(|&k| (bank.centres()[k] / hz).log2().abs() < 1.0 / 12.0)
                        .max_by(|&a, &b| levels[a].total_cmp(&levels[b]))
                        .expect("a bin near the harmonic");
                    let found = bank.sinusoid_hz(k).expect("a peak away from the ends");
                    let cents = 1_200.0 * (found / hz).log2();
                    assert!(
                        cents.abs() < 3.0,
                        "harmonic {h} of {f} Hz read at {found} Hz, {cents:+.2} cents"
                    );
                }
            }
        }
    }
}
