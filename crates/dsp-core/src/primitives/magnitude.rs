//! The filters that change a magnitude: damping, DC removal, and analysis.
//!
//! [`OnePoleLp`] is the damping element in a feedback loop, [`DcBlocker`] keeps a standing
//! offset out of one, [`Biquad`] and [`LowShelf`] are the general forms. What they have in
//! common is the thing [`allpass`](super::allpass) does not do: each one has a magnitude
//! response that is not flat, and that response is the reason to reach for it.

use core::f32::consts::TAU;

/// The corner a [`Biquad`] is designed at. Past Nyquist the design equations put the poles
/// outside the unit circle, and the filter grows without bound.
fn below_nyquist(hz: f32, sample_rate: f32) -> f32 {
    hz.min(sample_rate * 0.49)
}

/// The Q to design a bell at so that its bandwidth comes out at `bandwidth_hz`.
///
/// The cookbook's Q describes the *analog* prototype, and the bilinear transform squeezes
/// that prototype as the centre climbs toward Nyquist, so a bell asked for `f / B` comes
/// out narrower than `B`: measured, 5 % narrow at a fifth of Nyquist, 17 % at a third,
/// 59 % at two thirds, and shapeless beyond. This is the cramping, and the usual answers
/// to it are oversampling or a matched transform, both of which are a great deal of
/// machinery for an error with a closed form.
///
/// The form. The transform maps the analog frequency to `tan(w/2)`, so a prototype whose
/// edges sit at `r` and `1/r` times its centre lands with digital edges at
/// `2 atan(t0 r)` and `2 atan(t0 / r)` for `t0 = tan(w0 / 2)`. Taking the tangent of the
/// difference of those two, the `r` that puts them `wB` apart satisfies
/// `sin(w0) / (2 Q) = tan(wB / 2)`, and the left side is the cookbook's own `alpha`. So
/// the correction is one tangent and costs nothing, and as `w0` falls it goes to `f / B`,
/// which is the uncorrected answer.
///
/// Floored rather than allowed to reach zero: a bell at Nyquist cannot be narrow at all,
/// and asking for one there should give the widest bell available instead of a degenerate
/// section.
pub fn bandwidth_q(centre_hz: f32, bandwidth_hz: f32, sample_rate: f32) -> f32 {
    let w0 = TAU * below_nyquist(centre_hz, sample_rate) / sample_rate;
    let edge = (core::f32::consts::PI * bandwidth_hz / sample_rate).clamp(1e-6, 1.5);
    (w0.sin() / (2.0 * edge.tan())).max(0.1)
}

/// One-pole lowpass, `y[n] = (1 - d) * x[n] + d * y[n-1]`.
///
/// This is the damping element in a feedback loop: unity gain at DC, so the per-line
/// feedback gain sets the low-frequency T60 and `d` shortens it as frequency rises.
#[derive(Clone, Copy, Debug, Default)]
pub struct OnePoleLp {
    d: f32,
    z: f32,
}

impl OnePoleLp {
    pub fn new(cutoff_hz: f32, sample_rate: f32) -> Self {
        let mut f = Self::default();
        f.set_cutoff(cutoff_hz, sample_rate);
        f
    }

    /// `d = exp(-2*pi*fc/fs)`. A cutoff at or above Nyquist makes this a pass-through.
    pub fn set_cutoff(&mut self, cutoff_hz: f32, sample_rate: f32) {
        let fc = cutoff_hz.clamp(1.0, sample_rate * 0.49);
        self.d = (-TAU * fc / sample_rate).exp();
    }

    pub fn reset(&mut self) {
        self.z = 0.0;
    }

    #[inline(always)]
    pub fn process(&mut self, x: f32) -> f32 {
        self.z = (1.0 - self.d) * x + self.d * self.z;
        self.z
    }

    /// The steady-state response at one frequency, as a complex gain `(re, im)`.
    ///
    /// `H = (1 - d) / (1 - d e^-jw)`, in double precision for the reason
    /// [`Biquad::magnitude_at`] gives. Complex rather than a magnitude because the low
    /// shelf is built from this one and adds it to unity, which needs the phase.
    pub fn response_at(&self, hz: f32, sample_rate: f32) -> (f64, f64) {
        let d = f64::from(self.d);
        let w = core::f64::consts::TAU * f64::from(hz) / f64::from(sample_rate);
        let (sin_w, cos_w) = w.sin_cos();
        // (1 - d) over (1 - d cos w) + j d sin w.
        let (re, im) = (1.0 - d * cos_w, d * sin_w);
        let scale = (1.0 - d) / (re * re + im * im);
        (re * scale, -im * scale)
    }

    /// The steady-state magnitude at one frequency.
    pub fn magnitude_at(&self, hz: f32, sample_rate: f32) -> f32 {
        let (re, im) = self.response_at(hz, sample_rate);
        re.hypot(im) as f32
    }
}

/// One-pole DC blocker, `y[n] = x[n] - x[n-1] + r * y[n-1]`.
///
/// Worth having on a reverb output: an asymmetric input diffusion network can accumulate
/// a DC offset that eats headroom without being audible.
#[derive(Clone, Copy, Debug)]
pub struct DcBlocker {
    r: f32,
    x1: f32,
    y1: f32,
}

/// Corner frequency the DC blocker targets, in hertz.
///
/// Previously a hardcoded r = 0.9995, which is a *coefficient* and therefore drifts with
/// sample rate: 3.82 Hz at 48 kHz but 0.95 Hz at 192 kHz. Specifying the frequency and
/// deriving the coefficient keeps it put.
pub const DC_BLOCKER_HZ: f32 = 3.8;

impl Default for DcBlocker {
    fn default() -> Self {
        Self::new(48_000.0)
    }
}

impl DcBlocker {
    /// A blocker whose corner sits at [`DC_BLOCKER_HZ`] for this sample rate.
    pub fn new(sample_rate: f32) -> Self {
        let mut f = Self {
            r: 0.0,
            x1: 0.0,
            y1: 0.0,
        };
        f.set_sample_rate(sample_rate);
        f
    }

    pub fn set_sample_rate(&mut self, sample_rate: f32) {
        // Corner of a one-pole DC blocker is approximately (1 - r) * fs / TAU.
        self.r = (1.0 - TAU * DC_BLOCKER_HZ / sample_rate.max(1.0)).clamp(0.9, 0.99999);
    }

    pub fn reset(&mut self) {
        self.x1 = 0.0;
        self.y1 = 0.0;
    }

    #[inline(always)]
    pub fn process(&mut self, x: f32) -> f32 {
        let y = x - self.x1 + self.r * self.y1;
        self.x1 = x;
        self.y1 = y;
        y
    }
}

/// Direct-form-I biquad. Used by the analysis code for octave-band filtering; not in the
/// reverb's own signal path.
#[derive(Clone, Copy, Debug, Default)]
pub struct Biquad {
    b0: f32,
    b1: f32,
    b2: f32,
    a1: f32,
    a2: f32,
    x1: f32,
    x2: f32,
    y1: f32,
    y2: f32,
}

impl Biquad {
    /// RBJ second-order high-pass, 12 dB per octave. `q = FRAC_1_SQRT_2` is
    /// Butterworth: maximally flat, -3 dB at the corner.
    ///
    /// This is the post low-cut. Low-end build-up is the commonest problem with
    /// reverb in a mix, and a one-pole at 6 dB per octave is too gentle to fix it.
    pub fn highpass(cutoff_hz: f32, q: f32, sample_rate: f32) -> Self {
        let w0 = TAU * below_nyquist(cutoff_hz, sample_rate) / sample_rate;
        let (sin_w0, cos_w0) = w0.sin_cos();
        let alpha = sin_w0 / (2.0 * q);
        let a0 = 1.0 + alpha;
        let shared = (1.0 + cos_w0) * 0.5;
        Self {
            b0: shared / a0,
            b1: -2.0 * shared / a0,
            b2: shared / a0,
            a1: -2.0 * cos_w0 / a0,
            a2: (1.0 - alpha) / a0,
            ..Default::default()
        }
    }

    /// RBJ second-order low-pass, 12 dB per octave.
    ///
    /// Distinct from the in-loop damping low-pass and not a substitute for it: this
    /// darkens everything uniformly, including the first arrival, without changing
    /// how long any band rings. Damping changes T60 per band; this does not.
    pub fn lowpass(cutoff_hz: f32, q: f32, sample_rate: f32) -> Self {
        let w0 = TAU * below_nyquist(cutoff_hz, sample_rate) / sample_rate;
        let (sin_w0, cos_w0) = w0.sin_cos();
        let alpha = sin_w0 / (2.0 * q);
        let a0 = 1.0 + alpha;
        let shared = (1.0 - cos_w0) * 0.5;
        Self {
            b0: shared / a0,
            b1: 2.0 * shared / a0,
            b2: shared / a0,
            a1: -2.0 * cos_w0 / a0,
            a2: (1.0 - alpha) / a0,
            ..Default::default()
        }
    }

    /// RBJ constant-skirt bandpass with unity peak gain.
    pub fn bandpass(center_hz: f32, q: f32, sample_rate: f32) -> Self {
        let w0 = TAU * below_nyquist(center_hz, sample_rate) / sample_rate;
        let (sin_w0, cos_w0) = w0.sin_cos();
        let alpha = sin_w0 / (2.0 * q);
        let a0 = 1.0 + alpha;
        Self {
            b0: alpha / a0,
            b1: 0.0,
            b2: -alpha / a0,
            a1: -2.0 * cos_w0 / a0,
            a2: (1.0 - alpha) / a0,
            ..Default::default()
        }
    }

    /// RBJ peaking equaliser: a bell of `gain_db` at `centre_hz`, flat elsewhere.
    ///
    /// `q` is the cookbook's, set at the half-gain points rather than at -3 dB, so a
    /// bell's width is `centre_hz / q` whatever its height. At a gain of zero the
    /// numerator and the denominator are equal term for term and the section is a
    /// pass-through, which is what lets a bank of these sit in a signal path doing
    /// nothing.
    pub fn peaking(centre_hz: f32, q: f32, gain_db: f32, sample_rate: f32) -> Self {
        // Amplitude at the peak is the square root of the gain, because the cookbook
        // splits it between numerator and denominator.
        let a = 10f32.powf(gain_db / 40.0);
        let w0 = TAU * below_nyquist(centre_hz, sample_rate) / sample_rate;
        let (sin_w0, cos_w0) = w0.sin_cos();
        let alpha = sin_w0 / (2.0 * q.max(1e-3));
        let a0 = 1.0 + alpha / a;
        Self {
            b0: (1.0 + alpha * a) / a0,
            b1: -2.0 * cos_w0 / a0,
            b2: (1.0 - alpha * a) / a0,
            a1: -2.0 * cos_w0 / a0,
            a2: (1.0 - alpha / a) / a0,
            ..Default::default()
        }
    }

    /// Redesign as a bell, keeping the filter state.
    ///
    /// The one a dynamic equaliser calls, every block, while audio is running through the
    /// section. Assigning a fresh `Biquad` would zero the state and click on every step.
    pub fn set_peaking(&mut self, centre_hz: f32, q: f32, gain_db: f32, sample_rate: f32) {
        let d = Self::peaking(centre_hz, q, gain_db, sample_rate);
        self.copy_coefficients(&d);
    }

    /// Redesign as a unity-peak bandpass, keeping the filter state.
    pub fn set_bandpass(&mut self, center_hz: f32, q: f32, sample_rate: f32) {
        let d = Self::bandpass(center_hz, q, sample_rate);
        self.copy_coefficients(&d);
    }

    /// Redesign as a high-pass, keeping the filter state.
    ///
    /// Assigning a freshly constructed `Biquad` would zero `x1..y2` and click on
    /// every automation step. Only the coefficients change here.
    pub fn set_highpass(&mut self, cutoff_hz: f32, q: f32, sample_rate: f32) {
        let d = Self::highpass(cutoff_hz, q, sample_rate);
        self.copy_coefficients(&d);
    }

    /// Redesign as a low-pass, keeping the filter state.
    pub fn set_lowpass(&mut self, cutoff_hz: f32, q: f32, sample_rate: f32) {
        let d = Self::lowpass(cutoff_hz, q, sample_rate);
        self.copy_coefficients(&d);
    }

    fn copy_coefficients(&mut self, from: &Self) {
        self.b0 = from.b0;
        self.b1 = from.b1;
        self.b2 = from.b2;
        self.a1 = from.a1;
        self.a2 = from.a2;
    }

    pub fn reset(&mut self) {
        self.x1 = 0.0;
        self.x2 = 0.0;
        self.y1 = 0.0;
        self.y2 = 0.0;
    }

    #[inline(always)]
    pub fn process(&mut self, x: f32) -> f32 {
        let y = self.b0 * x + self.b1 * self.x1 + self.b2 * self.x2
            - self.a1 * self.y1
            - self.a2 * self.y2;
        self.x2 = self.x1;
        self.x1 = x;
        self.y2 = self.y1;
        self.y1 = y;
        y
    }

    /// The centre, as `tan(w0 / 2)`, and the Q that this section's stored coefficients
    /// realise, read back as a cookbook bandpass.
    ///
    /// What the section is, which near DC is not quite what it was asked to be: with `a1`
    /// near -2, rounding it to single precision moves the centre by a part in a thousand at
    /// 60 Hz, which is a cent and a half.
    pub(crate) fn realised_bandpass(&self) -> (f64, f64) {
        let (a1, a2) = (f64::from(self.a1), f64::from(self.a2));
        let alpha = (1.0 - a2) / (1.0 + a2);
        let w0 = (-0.5 * a1 * (1.0 + alpha)).clamp(-1.0, 1.0).acos();
        (
            (0.5 * w0).tan(),
            w0.sin() / (2.0 * alpha.max(f64::MIN_POSITIVE)),
        )
    }

    /// Steady-state magnitude at one frequency, evaluated on the unit circle.
    ///
    /// `|H(e^jw)| = |b0 + b1 z + b2 z^2| / |1 + a1 z + a2 z^2|` at `z = e^(-jw)`. Read off
    /// the coefficients rather than measured by driving a sine through the filter, so a
    /// cascade that has to come to a stated gain at a stated frequency, as
    /// [`loudness::AWeighting`](super::loudness::AWeighting) does, can work out what to
    /// divide by while it is being built.
    pub fn magnitude_at(&self, hz: f32, sample_rate: f32) -> f32 {
        let (re, im) = self.response_at(hz, sample_rate);
        re.hypot(im) as f32
    }

    /// Steady-state response at one frequency, as a complex gain `(re, im)`.
    ///
    /// For a section summed with something else rather than cascaded, where the phase
    /// decides what the sum comes to.
    pub fn response_at(&self, hz: f32, sample_rate: f32) -> (f64, f64) {
        // In double precision, the coefficients included. A section with a corner far
        // below Nyquist has `a1` near -2 and `a2` near 1, so the denominator is the
        // difference of numbers that nearly cancel, and in single precision what survives
        // at the bottom of the band is mostly rounding. The filter itself is single
        // precision and this says what that filter does; only the arithmetic is wider.
        let w = f64::from(TAU) * f64::from(hz) / f64::from(sample_rate);
        let (sin_w, cos_w) = w.sin_cos();
        let (sin_2w, cos_2w) = (2.0 * w).sin_cos();
        let (b0, b1, b2) = (f64::from(self.b0), f64::from(self.b1), f64::from(self.b2));
        let (a1, a2) = (f64::from(self.a1), f64::from(self.a2));
        // Both at z = e^(-jw), so the imaginary parts carry a minus sign.
        let (nr, ni) = (b0 + b1 * cos_w + b2 * cos_2w, -(b1 * sin_w + b2 * sin_2w));
        let (dr, di) = (1.0 + a1 * cos_w + a2 * cos_2w, -(a1 * sin_w + a2 * sin_2w));
        let den = (dr * dr + di * di).max(1e-60);
        ((nr * dr + ni * di) / den, (ni * dr - nr * di) / den)
    }
}

#[cfg(test)]
mod tests {
    use std::f32::consts::SQRT_2;

    use super::*;

    /// A host may run at a rate whose Nyquist is under a control's top, and the corner is
    /// then asked for where no filter can have one.
    #[test]
    fn a_biquad_asked_for_a_corner_past_nyquist_still_decays() {
        let fs = 32_000.0;
        for design in [Biquad::highpass, Biquad::lowpass, Biquad::bandpass] {
            let mut f = design(20_000.0, SQRT_2, fs);
            f.process(1.0);
            let tail = (0..4_800).map(|_| f.process(0.0)).last();
            assert!(tail.is_some_and(|y| y.abs() < 1e-3), "rang on at {tail:?}");
        }
    }

    #[test]
    fn one_pole_settles_to_dc() {
        let mut f = OnePoleLp::new(1000.0, 48_000.0);
        let mut y = 0.0;
        for _ in 0..20_000 {
            y = f.process(1.0);
        }
        assert!((y - 1.0).abs() < 1e-4, "dc gain {y}");
    }

    #[test]
    fn bandpass_passes_center_rejects_dc() {
        let (fs, fc) = (48_000.0, 1_000.0);
        let mut at_center = Biquad::bandpass(fc, SQRT_2, fs);
        let mut at_dc = at_center;
        let mut peak = 0.0f32;
        for i in 0..4_800 {
            let t = i as f32 / fs;
            peak = peak.max(at_center.process((TAU * fc * t).sin()).abs());
        }
        let mut dc_out = 0.0;
        for _ in 0..4_800 {
            dc_out = at_dc.process(1.0f32);
        }
        assert!(peak > 0.9, "center gain {peak}");
        assert!(dc_out.abs() < 1e-3, "dc leakage {dc_out}");
    }

    /// A bell at zero decibels is flat, but it is not silent: it leaves a rounding floor,
    /// worst at the bottom of the spectrum and stationary.
    ///
    /// Its coefficients are equal term for term, `b0 = 1` and `b1 = a1` and `b2 = a2`, so
    /// the response really is exactly flat. The difference equation sums those terms in
    /// order and the intermediates round, and a direct form whose poles crowd DC rounds
    /// hardest: against a half-scale signal the residue is -74 dB at 40 Hz, -101 dB at
    /// 1 kHz and -126 dB at 12 kHz. It does not accumulate, which is what the ten
    /// one-second segments here check.
    ///
    /// The exact residue depends on the last bit of the input sine, and so on the platform's
    /// `sin`. The floors leave room for that.
    ///
    /// So a cascade of these cannot be made **silent** at rest by flattening every bell,
    /// only by not running them, which is why
    /// [`Suppressor`](crate::dynamics::resonance::Suppressor) bypasses its cascade
    /// outright. Thirty-odd flat bells in series would otherwise put a rounding floor
    /// under a plugin that is doing nothing.
    #[test]
    fn a_flat_bell_leaves_a_rounding_floor_that_does_not_grow() {
        let fs = 48_000.0;
        for &(hz, q, floor) in &[
            (40.0f32, 1.6f32, 5e-4f32),
            (1_000.0, 30.0, 2e-5),
            (12_000.0, 90.0, 1e-6),
        ] {
            let mut f = Biquad::peaking(hz, q, 0.0, fs);
            let mut worst = [0.0f32; 10];
            for (s, seg) in worst.iter_mut().enumerate() {
                for k in 0..fs as usize {
                    let n = s * fs as usize + k;
                    let x = (TAU * 437.0 * n as f32 / fs).sin() * 0.5;
                    *seg = seg.max((f.process(x) - x).abs());
                }
            }
            let first = worst[0];
            let last = worst.iter().copied().fold(0.0f32, f32::max);
            assert!(last < floor, "a flat bell at {hz} Hz rounds by {last}");
            assert!(
                last < first * 2.0,
                "the rounding at {hz} Hz grew from {first} to {last}"
            );
        }
    }

    /// A bell designed through [`bandwidth_q`] is the width it was asked for, where one
    /// designed at `f / B` is not.
    ///
    /// The cramping, and the whole case for the correction. A bell is driven here as the
    /// suppressor drives one, at an auditory bandwidth, and measured by bisecting for its
    /// half-gain points, which is where the cookbook's Q puts its edges.
    #[test]
    fn a_bell_is_the_bandwidth_it_asked_for_right_up_to_two_thirds_of_nyquist() {
        /// The distance between a bell's half-gain points, in hertz.
        fn width(f: f32, q: f32, gain: f32, fs: f32) -> f32 {
            let b = Biquad::peaking(f, q, gain, fs);
            let db = |hz: f32| 20.0 * b.magnitude_at(hz, fs).log10();
            let half = gain * 0.5;
            let edge = |mut lo: f32, mut hi: f32, rising: bool| {
                for _ in 0..60 {
                    let m = 0.5 * (lo + hi);
                    if (db(m) < half) == rising {
                        lo = m;
                    } else {
                        hi = m;
                    }
                }
                0.5 * (lo + hi)
            };
            edge(f, fs * 0.4999, true) - edge(1.0, f, false)
        }

        let fs = 44_100.0f32;
        for &(hz, naive_err) in &[(4_000.0f32, 0.054f32), (8_000.0, 0.204), (16_000.0, 0.667)] {
            let want = super::super::bank::erb_hz(hz);
            let naive = width(hz, hz / want, -12.0, fs);
            assert!(
                (1.0 - naive / want - naive_err).abs() < 0.03,
                "a bell at {hz} Hz asked for f/B came out {naive} Hz against {want}"
            );
            let fixed = width(hz, bandwidth_q(hz, want, fs), -12.0, fs);
            assert!(
                (fixed / want - 1.0).abs() < 0.01,
                "a bell at {hz} Hz asked for {want} Hz came out {fixed} Hz"
            );
        }
    }

    /// A bell reaches the gain it was asked for at its centre, is half of it in decibels
    /// at its own edges, and is flat far away.
    ///
    /// The cookbook defines a peaking Q at the half-gain points rather than at -3 dB, so
    /// the edges are where the response should read `gain / 2` and not where it is 3 dB
    /// down. Read off the coefficients, which is what a display of the composite curve
    /// will do.
    #[test]
    fn a_bell_is_its_stated_depth_at_the_centre_and_half_of_it_at_its_edges() {
        let fs = 48_000.0;
        for &gain in &[-18.0f32, -6.0, 6.0] {
            let (hz, q) = (1_000.0f32, 20.0f32);
            let f = Biquad::peaking(hz, q, gain, fs);
            let db = |at: f32| 20.0 * f.magnitude_at(at, fs).log10();
            assert!((db(hz) - gain).abs() < 0.05, "centre read {}", db(hz));
            // The analog edges, warped by the bilinear transform the cookbook designs
            // through, as `bank.rs` warps its bandpass edges.
            let h = 1.0 / (2.0 * q);
            let ratio = h + (h * h + 1.0).sqrt();
            let w0 = TAU * hz / fs;
            let upper = 2.0 * ((w0 * 0.5).tan() * ratio).atan() * fs / TAU;
            assert!(
                (db(upper) - gain * 0.5).abs() < 0.3,
                "the {gain} dB bell read {} dB at its upper edge",
                db(upper)
            );
            for &far in &[hz / 8.0, hz * 8.0] {
                assert!(db(far).abs() < 0.2, "not flat at {far} Hz: {}", db(far));
            }
        }
    }

    /// The centre and Q read back from a bandpass's coefficients describe the filter those
    /// coefficients are, to a thousandth of a decibel, where the values it was designed
    /// from do not.
    ///
    /// Near DC `a1` sits near -2 and single precision rounds it to a slightly different
    /// filter. Anything inverting the response, as the bank's sinusoid reading does, has to
    /// invert the filter that ran. Both descriptions are taken relative to their own value
    /// at the centre, so a gain error from rounding `b0` is not mistaken for agreement.
    #[test]
    fn a_bandpass_read_back_from_its_coefficients_is_the_filter_that_runs() {
        let fs = 48_000.0;
        let shape = |t0: f64, q: f64, hz: f32| {
            let t = (core::f64::consts::PI * f64::from(hz) / f64::from(fs)).tan();
            let u = q * (t / t0 - t0 / t);
            -10.0 * (1.0 + u * u).log10()
        };
        let mut design_off = 0.0f64;
        for centre in [40.0f32, 63.0, 100.0, 1_000.0, 10_000.0] {
            for q in [2.0f32, 4.0, 8.0] {
                let f = Biquad::bandpass(centre, q, fs);
                let (t0, q_read) = f.realised_bandpass();
                let t_design = (core::f64::consts::PI * f64::from(centre) / f64::from(fs)).tan();
                let at_centre = 20.0 * f64::from(f.magnitude_at(centre, fs)).log10();
                for ratio in [0.7f32, 0.9, 1.1, 1.4] {
                    let hz = centre * ratio;
                    let truth = 20.0 * f64::from(f.magnitude_at(hz, fs)).log10() - at_centre;
                    let read = shape(t0, q_read, hz) - shape(t0, q_read, centre);
                    assert!(
                        (read - truth).abs() < 1e-3,
                        "{centre} Hz, Q {q}, at {hz} Hz: read back {read:.5} dB, runs {truth:.5}"
                    );
                    let design =
                        shape(t_design, f64::from(q), hz) - shape(t_design, f64::from(q), centre);
                    design_off = design_off.max((design - truth).abs());
                }
            }
        }
        assert!(
            design_off > 1e-3,
            "the design values were as good, {design_off:.5} dB"
        );
    }
}

/// First-order low shelf: gain `g` at DC, unity well above the crossover.
///
/// Built from a one-pole low-pass rather than a biquad, because the identity
/// `x + (g - 1) * lp(x)` gives exactly gain `g` at DC and exactly unity at Nyquist for
/// any `g`, with no design equations and no possibility of an unstable coefficient. At
/// `g == 1.0` it is bit-exact pass-through, which matters: this sits inside a feedback
/// loop, so "off" has to mean off.
///
/// Used for bass multiply. Real halls ring *longer* at the low end, and a plain damping
/// low-pass can only ever make a band decay faster than the calibrated target, never
/// slower. This is the piece that makes the other direction reachable.
#[derive(Clone, Debug, Default)]
pub struct LowShelf {
    lp: OnePoleLp,
    gain: f32,
}

impl LowShelf {
    pub fn new(crossover_hz: f32, gain: f32, sample_rate: f32) -> Self {
        let mut f = Self {
            lp: OnePoleLp::default(),
            gain: 1.0,
        };
        f.set_crossover(crossover_hz, sample_rate);
        f.set_gain(gain);
        f
    }

    pub fn set_crossover(&mut self, crossover_hz: f32, sample_rate: f32) {
        self.lp.set_cutoff(crossover_hz, sample_rate);
    }

    pub fn set_gain(&mut self, gain: f32) {
        self.gain = gain.max(0.0);
    }

    pub fn gain(&self) -> f32 {
        self.gain
    }

    pub fn reset(&mut self) {
        self.lp.reset();
    }

    #[inline(always)]
    pub fn process(&mut self, x: f32) -> f32 {
        // Branchless, and exactly x when gain is 1.0.
        x + (self.gain - 1.0) * self.lp.process(x)
    }

    /// The steady-state magnitude at one frequency: `|1 + (g - 1) H_lp|`.
    pub fn magnitude_at(&self, hz: f32, sample_rate: f32) -> f32 {
        let (re, im) = self.lp.response_at(hz, sample_rate);
        let g = f64::from(self.gain) - 1.0;
        (1.0 + g * re).hypot(g * im) as f32
    }
}

#[cfg(test)]
mod shelf_and_post_tests {
    use super::*;

    /// Steady-state magnitude response at one frequency, by driving a sine.
    ///
    /// Measured as an **RMS ratio**, not a peak. At 8 kHz against a 48 kHz sample rate
    /// there are only six samples per cycle, so the sample grid may never land on the
    /// peak and a peak measurement reads up to `sin(60 deg) = 0.866` of the true value.
    /// That is enough to make a correct shelf look wrong at the top of the band. RMS over
    /// many cycles does not care where the grid falls.
    fn magnitude_at(process: &mut dyn FnMut(f32) -> f32, freq: f32, sample_rate: f32) -> f32 {
        let cycles = 64.0;
        let n = (sample_rate / freq * cycles) as usize;
        for k in 0..n {
            let t = k as f32 / sample_rate;
            process((TAU * freq * t).sin());
        }
        let (mut out_sq, mut in_sq) = (0.0f64, 0.0f64);
        for k in 0..n {
            let t = (n + k) as f32 / sample_rate;
            let x = (TAU * freq * t).sin();
            let y = process(x);
            out_sq += (y as f64) * (y as f64);
            in_sq += (x as f64) * (x as f64);
        }
        (out_sq / in_sq.max(1e-30)).sqrt() as f32
    }

    #[test]
    fn unity_shelf_is_bit_exact_passthrough() {
        let mut shelf = LowShelf::new(400.0, 1.0, 48_000.0);
        for k in 0..512 {
            let x = ((k as f32) * 0.37).sin();
            assert_eq!(shelf.process(x), x, "sample {k}");
        }
    }

    #[test]
    fn the_shelf_lifts_dc_and_leaves_the_top_alone() {
        let mut shelf = LowShelf::new(400.0, 2.0, 48_000.0);
        let low = magnitude_at(&mut |x| shelf.process(x), 20.0, 48_000.0);
        shelf.reset();
        let high = magnitude_at(&mut |x| shelf.process(x), 8_000.0, 48_000.0);
        println!("shelf gain 2.0: 20 Hz {low:.3}, 8 kHz {high:.3}");
        assert!((low - 2.0).abs() < 0.06, "20 Hz should be ~2.0, got {low}");
        assert!(
            (high - 1.0).abs() < 0.06,
            "8 kHz should be ~1.0, got {high}"
        );
    }

    #[test]
    fn the_shelf_can_cut_as_well_as_boost() {
        let mut shelf = LowShelf::new(400.0, 0.5, 48_000.0);
        let low = magnitude_at(&mut |x| shelf.process(x), 20.0, 48_000.0);
        assert!((low - 0.5).abs() < 0.06, "20 Hz should be ~0.5, got {low}");
    }

    #[test]
    fn post_filters_pass_their_passband_and_reject_their_stopband() {
        let mut hp = Biquad::highpass(200.0, core::f32::consts::FRAC_1_SQRT_2, 48_000.0);
        let pass = magnitude_at(&mut |x| hp.process(x), 4_000.0, 48_000.0);
        hp.reset();
        let stop = magnitude_at(&mut |x| hp.process(x), 25.0, 48_000.0);
        println!("highpass at 200 Hz: 4 kHz {pass:.3}, 25 Hz {stop:.4}");
        assert!((pass - 1.0).abs() < 0.02, "passband not flat: {pass}");
        assert!(stop < 0.05, "stopband not rejected: {stop}");

        let mut lp = Biquad::lowpass(2_000.0, core::f32::consts::FRAC_1_SQRT_2, 48_000.0);
        let pass = magnitude_at(&mut |x| lp.process(x), 100.0, 48_000.0);
        lp.reset();
        let stop = magnitude_at(&mut |x| lp.process(x), 16_000.0, 48_000.0);
        println!("lowpass at 2 kHz: 100 Hz {pass:.3}, 16 kHz {stop:.4}");
        assert!((pass - 1.0).abs() < 0.02, "passband not flat: {pass}");
        assert!(stop < 0.05, "stopband not rejected: {stop}");
    }

    #[test]
    fn butterworth_is_minus_three_db_at_its_corner() {
        let mut hp = Biquad::highpass(1_000.0, core::f32::consts::FRAC_1_SQRT_2, 48_000.0);
        let at_corner = magnitude_at(&mut |x| hp.process(x), 1_000.0, 48_000.0);
        let db = 20.0 * at_corner.log10();
        println!("highpass corner gain {at_corner:.4} = {db:.2} dB");
        assert!((db + 3.01).abs() < 0.25, "expected -3 dB, got {db}");
    }

    /// The closed form and a sine driven through the biquad are the same number.
    ///
    /// Two ways of asking what a filter does at a frequency, and the weighting cascade
    /// normalises itself with the cheap one, so the two have to agree or the curve is
    /// calibrated against arithmetic nobody checked. The sweep is the referee because it
    /// measures the code that runs.
    #[test]
    fn the_closed_form_agrees_with_a_sine_through_the_filter() {
        let fs = 48_000.0;
        for hz in [31.5, 125.0, 1_000.0, 4_000.0, 12_000.0] {
            let mut hp = Biquad::highpass(300.0, 0.5, fs);
            let swept = magnitude_at(&mut |x| hp.process(x), hz, fs);
            let stated = Biquad::highpass(300.0, 0.5, fs).magnitude_at(hz, fs);
            assert!(
                (swept - stated).abs() < 0.01 * stated.max(0.01),
                "biquad at {hz} Hz: swept {swept}, stated {stated}"
            );

            let mut lp = Biquad::lowpass(900.0, 0.3, fs);
            let swept = magnitude_at(&mut |x| lp.process(x), hz, fs);
            let stated = Biquad::lowpass(900.0, 0.3, fs).magnitude_at(hz, fs);
            assert!(
                (swept - stated).abs() < 0.01 * stated.max(0.01),
                "lowpass at {hz} Hz: swept {swept}, stated {stated}"
            );
        }
    }
}
