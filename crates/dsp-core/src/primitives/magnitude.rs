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

    /// Steady-state magnitude at one frequency, evaluated on the unit circle.
    ///
    /// `|H(e^jw)| = |b0 + b1 z + b2 z^2| / |1 + a1 z + a2 z^2|` at `z = e^(-jw)`. Read off
    /// the coefficients rather than measured by driving a sine through the filter, so a
    /// cascade that has to come to a stated gain at a stated frequency, as
    /// [`loudness::AWeighting`](super::loudness::AWeighting) does, can work out what to
    /// divide by while it is being built.
    pub fn magnitude_at(&self, hz: f32, sample_rate: f32) -> f32 {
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
        let num = (b0 + b1 * cos_w + b2 * cos_2w).hypot(b1 * sin_w + b2 * sin_2w);
        let den = (1.0 + a1 * cos_w + a2 * cos_2w).hypot(a1 * sin_w + a2 * sin_2w);
        (num / den.max(1e-30)) as f32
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
