//! Digital: a converter chain, in the order a converter has it.
//!
//! Two stages, and three decisions inside them that the word length and the hold factor do
//! not cover on their own.
//!
//! **How the quantiser rounds.** Truncation and rounding are not a detail, they are the
//! difference between a converter with a deadband and one with a limit cycle. `README.md`
//! records the limit cycle: one step fed back at any gain above 0.5 rounds straight back
//! to a whole step and circulates for ever. The deadband truncation gives instead costs a
//! gate — at 4 bits it is at −18 dBFS, so quiet material stops. [`Quantiser`] walks
//! continuously between the two rather than switching, because `floor(|v|/step + bias)`
//! *is* truncation at `bias = 0` and rounding at `bias = 0.5` and something sensible at
//! every point between, so the choice costs no tear in the parameter space (ADR-0029).
//!
//! **Whether it dithers.** Undithered quantisation error is correlated with the signal, so
//! it arrives as harmonics; dithered error is not, so it arrives as hiss. That is the whole
//! of the difference and it is measurable as such. Dither also removes the deadband, which
//! is why the two walk together: the amount axis ends at the cheap converter, truncating
//! and undithered, and starts at the considered one.
//!
//! **Whether it filters.** Aliasing is the characteristic artefact of decimation and a
//! fourth-order Butterworth removes it. A device that filtered that well would not sound
//! like the thing anyone means by "digital character", so the filter's *presence* is on
//! the axis: see [`Decimator::set_antialias`]. The reconstruction filter after the hold is
//! not, and never will be — `README.md`, and the whistle it was added to kill.

use super::rng::Rng;
use crate::primitives::magnitude::Biquad;

/// Full resolution. Above this a quantiser's step is below a 32-bit float's own noise.
pub const MAX_BITS: f32 = 24.0;
pub const MIN_BITS: f32 = 2.0;
pub const MAX_DOWNSAMPLE: f32 = 64.0;

/// Word length, rounding and dither.
#[derive(Clone, Debug)]
pub struct Quantiser {
    bits: f32,
    /// What is added before the floor, in steps: 0 truncates, 0.5 rounds.
    bias: f32,
    /// Dither amplitude in steps. TPDF, so 1.0 means a triangular distribution one step
    /// wide, which is the textbook figure and the one that whitens the error.
    dither: f32,
    rng: [Rng; 2],
}

impl Default for Quantiser {
    fn default() -> Self {
        Self::new()
    }
}

impl Quantiser {
    pub fn new() -> Self {
        Self {
            bits: MAX_BITS,
            // Truncation, which is both what the era's fixed-point hardware did and the
            // only setting with a deadband. A caller that wants rounding asks for it.
            bias: 0.0,
            dither: 0.0,
            rng: [Rng::new(0xc2b2_ae35), Rng::new(0x27d4_eb2f)],
        }
    }

    /// Effective word length. [`MAX_BITS`] is bypass.
    pub fn set_bits(&mut self, bits: f32) {
        self.bits = bits.clamp(MIN_BITS, MAX_BITS);
    }

    pub fn bits(&self) -> f32 {
        self.bits
    }

    /// `0` truncates toward zero, `1` rounds away from it, and the axis between is the
    /// offset added before the floor.
    pub fn set_rounding(&mut self, rounding: f32) {
        self.bias = 0.5 * rounding.clamp(0.0, 1.0);
    }

    pub fn rounding(&self) -> f32 {
        self.bias * 2.0
    }

    /// Dither depth in steps; `1` is one-step TPDF, `0` is none.
    pub fn set_dither(&mut self, depth: f32) {
        self.dither = depth.clamp(0.0, 2.0);
    }

    pub fn dither(&self) -> f32 {
        self.dither
    }

    pub fn is_bypassed(&self) -> bool {
        self.bits >= MAX_BITS
    }

    #[inline]
    pub fn process(&mut self, ch: usize, x: f32) -> f32 {
        if self.bits >= MAX_BITS {
            return x;
        }
        // Step for a signal nominally in -1..=1.
        let step = 2.0f32.powf(1.0 - self.bits);
        let mut v = x;
        if self.dither > 0.0 {
            // TPDF is the sum of two independent uniforms: a single uniform leaves the
            // error's *variance* modulated by the signal even once its mean is not, which
            // is audible as the noise floor breathing with the programme.
            let d = self.rng[ch].bipolar() + self.rng[ch].bipolar();
            v += d * 0.5 * self.dither * step;
        }
        // Symmetric about zero, so the two halves of a waveform are quantised alike. The
        // asymmetric `floor` of fixed-point hardware adds a half-step of DC, and a DC
        // offset inside a feedback loop is a headroom leak rather than a character.
        let mag = (v.abs() / step + self.bias).floor() * step;
        v.signum() * mag
    }
}

/// Sample-and-hold, with the filters a converter has on either side of it.
#[derive(Clone, Debug)]
pub struct Decimator {
    factor: f32,
    /// How much of the input filter is actually in circuit. See
    /// [`Decimator::set_antialias`].
    antialias: f32,
    hold: [f32; 2],
    /// The filtered input one sample back, so a latch between two samples can read the
    /// signal at the instant it falls on rather than at the sample after.
    prev: [f32; 2],
    /// The latch before `hold`, the other end of the line the output is drawn along.
    older: [f32; 2],
    /// Two cascaded biquads per channel: a 4th-order Butterworth anti-alias filter.
    ///
    /// Designed normalised, as the rest of this block is — a biquad depends only on
    /// `cutoff / sample_rate`, so a corner of `0.5 / factor` against a notional rate of
    /// 1.0 needs no sample rate here.
    ///
    /// It has to be this steep because the decimator feeds back: a one-pole left 4-6 dB
    /// of alias suppression and the remainder recirculated. The `lofi` measurement bin has
    /// the figures.
    aa: [[Biquad; 2]; 2],
    /// The matching **reconstruction** filter, after the hold.
    ///
    /// A zero-order hold puts images of the signal at every multiple of the hold rate,
    /// and the first of them sits at `fs / factor` — measured at 15.4 kHz for the Lo-Fi
    /// preset's 3.03, which is what the reported tail whistle turned out to be. The
    /// filter before the hold cannot touch them: they are created by the hold itself.
    ///
    /// A real sampler or BBD reconstructs on the way out for exactly this reason. In a
    /// feedback loop it matters more than in a real device, because without it each pass
    /// adds another set of images to the ones already circulating.
    recon: [[Biquad; 2]; 2],
    phase: [f32; 2],
}

impl Default for Decimator {
    fn default() -> Self {
        Self::new()
    }
}

impl Decimator {
    pub fn new() -> Self {
        Self {
            factor: 1.0,
            antialias: 1.0,
            hold: [0.0; 2],
            prev: [0.0; 2],
            older: [0.0; 2],
            aa: [[Biquad::lowpass(0.25, 0.5412, 1.0); 2]; 2],
            recon: [[Biquad::lowpass(0.25, 0.5412, 1.0); 2]; 2],
            phase: [0.0; 2],
        }
    }

    /// Sample-and-hold factor. `1.0` is bypass; `4.0` keeps one sample in four.
    /// Fractional factors are allowed: each latch is read at its own instant and the
    /// output is drawn as a line between latches, because a step there folds its images
    /// back into the audible band (`README.md`).
    pub fn set_factor(&mut self, factor: f32) {
        let factor = factor.clamp(1.0, MAX_DOWNSAMPLE);
        if factor == self.factor {
            return;
        }
        self.factor = factor;
        // Butterworth Qs for a 4th-order cascade: 1/(2cos(pi/8)) and 1/(2cos(3pi/8)).
        let fc = 0.5 / factor;
        for ch in 0..2 {
            self.aa[ch][0] = Biquad::lowpass(fc, 0.5412, 1.0);
            self.aa[ch][1] = Biquad::lowpass(fc, 1.3066, 1.0);
            self.recon[ch][0] = Biquad::lowpass(fc, 0.5412, 1.0);
            self.recon[ch][1] = Biquad::lowpass(fc, 1.3066, 1.0);
        }
    }

    pub fn factor(&self) -> f32 {
        self.factor
    }

    /// How much of the converter's input filter is in circuit: `1` the full fourth-order
    /// Butterworth, `0` none of it.
    ///
    /// **Aliasing is the point of this stage and a good filter removes it.** A sampler
    /// with a textbook anti-alias filter in front sounds like a quieter version of the
    /// signal, not like an early rack; what people mean by digital character is largely
    /// the fold-back of a device that could not afford the filter. So the filter is a
    /// setting rather than a fixture, and the amount axis walks it out of circuit as the
    /// word length falls, which is the pair of economies a cheap converter actually made.
    ///
    /// Blended rather than switched, and the filter runs whatever the setting, so its
    /// state stays coherent and the control cannot click. The reconstruction filter after
    /// the hold is deliberately not on this axis: its images do not exist in the input at
    /// all, so removing it is a defect rather than a character (`README.md`).
    pub fn set_antialias(&mut self, amount: f32) {
        self.antialias = amount.clamp(0.0, 1.0);
    }

    pub fn antialias(&self) -> f32 {
        self.antialias
    }

    pub fn is_bypassed(&self) -> bool {
        self.factor <= 1.0
    }

    pub fn reset(&mut self) {
        self.hold = [0.0; 2];
        self.prev = [0.0; 2];
        self.older = [0.0; 2];
        for ch in 0..2 {
            for stage in 0..2 {
                self.aa[ch][stage].reset();
                self.recon[ch][stage].reset();
            }
        }
        self.phase = [0.0; 2];
    }

    #[inline]
    pub fn process(&mut self, ch: usize, x: f32) -> f32 {
        if self.factor <= 1.0 {
            return x;
        }
        // Anti-alias before the hold, which a real converter has and this did not.
        // Without it, everything above the reduced Nyquist folds back as broadband
        // noise — and in a feedback loop that folded noise is read back and folded
        // again, so it accumulates into the bursts of hiss heard on the decaying
        // repeats of the Lo-Fi Digital preset. The cutoff is half the reduced rate,
        // which in normalised terms is 1/(2*factor), so no sample rate is needed.
        let stage0 = self.aa[ch][0].process(x);
        let filtered = self.aa[ch][1].process(stage0);
        let v = x + (filtered - x) * self.antialias;
        // `phase` is how far ahead the next latch is, in samples. Counting down and
        // latching at zero, so the very first sample is latched rather than the initial
        // hold value being emitted ahead of it.
        //
        // Each latch reads the signal at its own instant, `d` samples back, since a
        // converter at `fs / factor` samples at exact instants and at a fractional factor
        // most of them fall between two of ours.
        if self.phase[ch] <= 0.0 {
            let d = -self.phase[ch];
            self.older[ch] = self.hold[ch];
            self.hold[ch] = v - d * (v - self.prev[ch]);
            self.phase[ch] += self.factor;
        }
        self.prev[ch] = v;
        // A line between the last two latches, one reduced sample behind, and not a step
        // at the last. A step's images sit at every multiple of `fs / factor` weighted by
        // sinc, and at a fractional factor they fold back past our own Nyquist into the
        // audible band, some below the reconstruction filter's corner: the second image at
        // a factor of 1.62 lands near 11 kHz, under a corner at 14.8. That was the hiss,
        // -48 dB under a held note. A line weights the same images by sinc squared, nulled
        // at the image centres, which leaves next to nothing of a note's sidebands there.
        // At a whole factor the images fold onto each other above the corner, which is why
        // 2 and 4 were always clean.
        let since = self.factor - self.phase[ch];
        let v = self.older[ch] + (self.hold[ch] - self.older[ch]) * (since / self.factor);
        self.phase[ch] -= 1.0;
        // Reconstruction: removes the images the hold just created. Without it the
        // first image sits at the hold rate and, in a feedback loop, accumulates.
        let recon0 = self.recon[ch][0].process(v);
        self.recon[ch][1].process(recon0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One bin of a DFT, normalised by the block length so two blocks of different
    /// lengths are comparable.
    fn goertzel(x: &[f32], normalised_hz: f32) -> f32 {
        let w = std::f32::consts::TAU * normalised_hz;
        let coeff = 2.0 * w.cos();
        let (mut s1, mut s2) = (0.0f32, 0.0f32);
        for &v in x {
            let s0 = v + coeff * s1 - s2;
            s2 = s1;
            s1 = s0;
        }
        (s1 * s1 + s2 * s2 - coeff * s1 * s2).max(0.0) / (x.len() * x.len()) as f32
    }

    #[test]
    fn the_quantiser_has_a_deadband_so_a_loop_cannot_sustain() {
        // The reason for truncating rather than rounding. Under rounding, one step fed
        // back at any gain >= 0.5 rounds straight back to one step and circulates
        // forever; a deadband a full step wide is what stops that.
        let mut q = Quantiser::new();
        q.set_bits(4.0);
        let step = 2.0f32.powf(1.0 - 4.0);
        assert_eq!(q.process(0, 0.0), 0.0);
        for frac in [0.1f32, 0.4, 0.6, 0.9, 0.999] {
            assert_eq!(
                q.process(0, step * frac),
                0.0,
                "{frac} of a step survived, which is a limit cycle waiting to happen"
            );
        }
        assert_eq!(q.process(0, step), step);
        assert_eq!(q.process(0, -step), -step);
        // And the specific case that failed: one step attenuated must not come back.
        for fb in [0.5f32, 0.7, 0.9, 0.99] {
            assert_eq!(
                q.process(0, step * fb),
                0.0,
                "one step at feedback {fb} returned a whole step"
            );
        }
    }

    #[test]
    fn rounding_is_a_walk_from_the_deadband_to_the_limit_cycle_and_not_a_switch() {
        // The reason the mode is a number. A tear here would be a parameter the host
        // cannot automate through, which ADR-0029 is about; and the two ends have to be
        // exactly truncation and exactly rounding or the axis is not between them.
        let step = 2.0f32.powf(1.0 - 6.0);
        let mut widths = Vec::new();
        for k in 0..=10 {
            let r = k as f32 / 10.0;
            let mut q = Quantiser::new();
            q.set_bits(6.0);
            q.set_rounding(r);
            // Where the deadband ends: the smallest input that survives.
            let mut edge = 1.0f32;
            for j in 1..=200 {
                let x = step * j as f32 / 100.0;
                if q.process(0, x) != 0.0 {
                    edge = x / step;
                    break;
                }
            }
            widths.push(edge);
        }
        assert!(
            (widths[0] - 1.0).abs() < 0.02,
            "truncation should hold a full step, got {:.3}",
            widths[0]
        );
        assert!(
            (widths[10] - 0.5).abs() < 0.02,
            "rounding should hold half a step, got {:.3}",
            widths[10]
        );
        for pair in widths.windows(2) {
            assert!(
                pair[1] <= pair[0] + 1e-3,
                "the deadband widened as rounding was dialled in: {pair:?}"
            );
        }
    }

    #[test]
    fn only_a_rounding_quantiser_can_be_dithered_into_submission() {
        // The claim dither makes, and the finding that it is not free-standing.
        //
        // Dither is supposed to decorrelate the error, so what was a harmonic becomes
        // hiss. Measured on a truncating quantiser it does nothing at all, and the
        // reason is structural rather than a bug: truncation's deadband is two steps
        // wide, so a dither one step either side cannot carry a zero crossing across it,
        // and the crossover distortion that leaves is odd-order and survives. Dither
        // needs the mid-tread quantiser rounding gives it.
        //
        // That is why the digital axis spends rounding and dither together: the pair is
        // the considered converter, and either one alone is neither.
        // Level in steps, and the two claims are read at different levels because each
        // only exists at one of them. A quantiser fed a signal tens of steps tall, at a
        // tone with no simple relationship to the sample rate, already has an error
        // sequence that is near enough random: rounding alone measured −78.8 dBc there
        // and there was nothing left for dither to take. Correlated error needs a signal
        // of a *few* steps, which is where the textbook demonstration has always been.
        let third = |rounding: f32, dither: f32, steps: f32| -> f32 {
            let mut q = Quantiser::new();
            q.set_bits(8.0);
            q.set_rounding(rounding);
            q.set_dither(dither);
            let level = steps * 2.0f32.powf(1.0 - 8.0);
            let tone = 0.021_73f32;
            let n = 1 << 15;
            let out: Vec<f32> = (0..n)
                .map(|k| q.process(0, level * (std::f32::consts::TAU * tone * k as f32).sin()))
                .collect();
            let fund = goertzel(&out, tone);
            let h3 = goertzel(&out, tone * 3.0);
            10.0 * ((h3 + 1e-30) / (fund + 1e-30)).log10()
        };
        // Claim one: at 51 steps, where truncation's crossover is the only correlated
        // error left, dither cannot reach it.
        let truncating = third(0.0, 0.0, 51.2);
        let truncating_dithered = third(0.0, 1.0, 51.2);
        println!(
            "  51 steps, truncating: {truncating:6.1} dBc dry, {truncating_dithered:6.1} \
             dBc dithered"
        );
        assert!(
            (truncating_dithered - truncating).abs() < 3.0,
            "dither moved a truncating quantiser's third harmonic from {truncating:.1} \
             to {truncating_dithered:.1} dBc, so the deadband argument is wrong"
        );
        // Claim two: at 1.5 steps, where a rounding quantiser is a three-level staircase
        // and its error is as correlated as it gets, dither takes the harmonic away.
        let rounding = third(1.0, 0.0, 1.5);
        let considered = third(1.0, 1.0, 1.5);
        println!("  1.5 steps, rounding:  {rounding:6.1} dBc dry, {considered:6.1} dBc dithered");
        assert!(
            rounding > -25.0,
            "a three-level staircase measured only {rounding:.1} dBc of third harmonic, \
             so the signal is not as small as it is meant to be"
        );
        assert!(
            considered < rounding - 15.0,
            "dither moved a rounding quantiser's third harmonic only from {rounding:.1} \
             to {considered:.1} dBc, which is not the decorrelation it exists for"
        );
    }

    #[test]
    fn the_quantiser_uses_the_word_length_it_claims() {
        for bits in [4.0f32, 8.0, 12.0] {
            let mut q = Quantiser::new();
            q.set_bits(bits);
            let step = 2.0f32.powf(1.0 - bits);
            // Enough points to resolve the level count being asserted: a sweep shorter
            // than the number of levels can only ever report its own length.
            let expected = 2.0f32.powf(bits) as usize;
            let points = expected * 4;
            let mut seen = std::collections::BTreeSet::new();
            for k in 0..points {
                let x = -1.0 + 2.0 * k as f32 / (points - 1) as f32;
                let qv = q.process(0, x);
                assert!(
                    (qv / step - (qv / step).round()).abs() < 1e-3,
                    "{qv} is not a multiple of {step}"
                );
                seen.insert((qv / step).round() as i64);
            }
            // A b-bit word over -1..=1 has about 2^b levels.
            assert!(
                seen.len() <= expected + 2 && seen.len() >= expected / 2,
                "{bits} bits produced {} levels, expected about {expected}",
                seen.len()
            );
        }
    }

    /// The hold's rate, measured where it is observable.
    ///
    /// Counting runs of equal samples at the output cannot see it: the reconstruction
    /// filter smooths the staircase on the way out, exactly as it is in a real sampler.
    ///
    /// What is observable, and matters more, is the consequence: the image a hold
    /// at `fs / factor` puts at that frequency must be gone. That image is what the
    /// reported tail whistle was.
    #[test]
    fn the_hold_rate_image_is_reconstructed_away() {
        // Normalised: `1.0` is the notional sample rate, so the hold rate is 1/factor.
        // At every antialias setting, because reconstruction is not on that axis.
        for antialias in [0.0f32, 1.0] {
            for factor in [2.0f32, 4.0, 8.0] {
                let mut d = Decimator::new();
                d.set_factor(factor);
                d.set_antialias(antialias);
                // A tone well inside the decimated band, so the hold has something to
                // image.
                let tone = 0.5 / factor / 6.0;
                let n = 8192;
                let mut out = Vec::with_capacity(n);
                for k in 0..n {
                    let v = (std::f32::consts::TAU * tone * k as f32).sin();
                    out.push(d.process(0, v));
                }
                let settled = &out[1024..];
                let signal = goertzel(settled, tone);
                let image = goertzel(settled, 1.0 / factor);
                let db = 10.0 * ((image + 1e-30) / (signal + 1e-30)).log10();
                println!(
                    "  antialias {antialias}, factor {factor}: hold-rate image {db:.1} dB \
                     below signal"
                );
                assert!(
                    db < -40.0,
                    "factor {factor} left the hold-rate image only {db:.1} dB down"
                );
            }
        }
    }

    /// At a factor that is not a whole number the hold's images fold back past the
    /// output's own Nyquist into the audible band, where reconstruction cannot reach
    /// them, and that was the hiss on the Digital medium at most of its amounts.
    ///
    /// The second image at a factor of 1.62 is the one that landed lowest: a hold rate of
    /// `1/1.62`, twice over, less the sample rate, is 0.2346, under the reconstruction
    /// corner at 0.309. A note's sidebands there must be far under the note.
    #[test]
    fn a_fractional_factor_folds_no_image_into_the_audible_band() {
        let factor = 1.62f32;
        let mut d = Decimator::new();
        d.set_factor(factor);
        let tone = 440.0 / 48_000.0;
        let n = 32_768;
        let out: Vec<f32> = (0..n)
            .map(|k| {
                let phase = (tone as f64 * k as f64).fract();
                d.process(0, (std::f64::consts::TAU * phase).sin() as f32 * 0.5)
            })
            .collect();
        let settled = &out[4096..];
        let signal = goertzel(settled, tone);
        let folded = 2.0 / factor - 1.0;
        for side in [folded - tone, folded + tone] {
            let db = 10.0 * ((goertzel(settled, side) + 1e-30) / signal).log10();
            println!("  folded image at {:.0} Hz: {db:.1} dB", side * 48_000.0);
            assert!(
                db < -70.0,
                "the folded image at {side} is {db:.1} dB under the note"
            );
        }
    }

    #[test]
    fn taking_the_input_filter_out_is_what_lets_the_decimator_alias() {
        // The deliberate artefact. A tone above the fold point reappears at
        // |1/factor - f|, which nothing else in this signal can produce, so the reading
        // is aliasing and not a filter's colour.
        for factor in [3.0f32, 4.0] {
            let fold = 1.0 / factor;
            // 2.6 times the filter's own corner, which is where a fourth-order
            // Butterworth has about 33 dB to give. At 1.44 times the corner it has 17,
            // and a test placed there reads the filter's skirt rather than its stopband:
            // the measurement was moved, not the assertion loosened.
            let tone = 1.3 / factor;
            let folded = (fold - tone).abs();
            let level = |antialias: f32| -> f32 {
                let mut d = Decimator::new();
                d.set_factor(factor);
                d.set_antialias(antialias);
                let n = 1 << 14;
                let out: Vec<f32> = (0..n)
                    .map(|k| d.process(0, (std::f32::consts::TAU * tone * k as f32).sin()))
                    .collect();
                let settled = &out[2048..];
                10.0 * (goertzel(settled, folded) + 1e-30).log10()
            };
            let filtered = level(1.0);
            let raw = level(0.0);
            println!("  factor {factor}: alias {filtered:.1} dB filtered, {raw:.1} dB raw");
            assert!(
                raw > filtered + 20.0,
                "factor {factor}: removing the filter moved the fold-back from \
                 {filtered:.1} to only {raw:.1} dB, so the filter was not what was \
                 suppressing it"
            );
        }
    }

    #[test]
    fn neither_stage_touches_anything_at_its_neutral_setting() {
        let mut q = Quantiser::new();
        let mut d = Decimator::new();
        assert!(q.is_bypassed() && d.is_bypassed());
        for x in [-0.9f32, -0.317, 0.0, 1e-7, 0.5, 0.999] {
            assert_eq!(q.process(0, x), x, "the quantiser altered {x}");
            assert_eq!(d.process(0, x), x, "the decimator altered {x}");
        }
    }
}
