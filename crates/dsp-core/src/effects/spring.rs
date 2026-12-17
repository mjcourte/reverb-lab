//! A dispersive delay line, the one operator the rest of this design does not have.
//!
//! A helical spring's group velocity depends on frequency, so an impulse arrives as a
//! chirp. Every delay line here has constant group delay, so no coefficient of the
//! network reaches that: `README.md` is the obstruction and `DEAD-ENDS.md` the two
//! sections that cannot produce the shape.
//!
//! [`StretchedAllpass`] can. Its unit delay is `k` samples long, which folds the
//! first-order curve into `k` lobes and puts a group-delay maximum at an interior
//! frequency; [`Profile`] places it. The higher lobes are real, which is why the cascade
//! is paired with a lowpass.
//!
//! What is not modelled: the second, wideband, descending chirp series, at least 30 dB
//! down, which the literature treats dropping as a reasonable economy. And the stretch is
//! a whole number of samples, so `fC` lands on a grid, 4.8 kHz or 4.0 kHz at 48 kHz and
//! not 4.4. A fractional stretch wants an interpolating allpass inside the section.
//!
use crate::primitives::allpass::{peak_for, stretch_for, StretchedAllpass};
use crate::primitives::delay::DelayLine;
use crate::primitives::magnitude::Biquad;

/// Where the loop filter sits, as a multiple of the transition frequency.
///
/// Above `fC` and not at it, which is the whole reason this is a named constant: the
/// chirp's group delay peaks at `fC`, so a filter there is a filter on the drip. Second
/// order rather than one pole, because the lobes above want suppressing hard and the band
/// below wants leaving alone. `README.md`; `--bin spring` has the table.
const BANDWIDTH_ABOVE_FC: f32 = 1.35;

/// Most sections a cascade will hold.
///
/// A reverb line is one delay and up to four diffusers; this is two orders more, which is
/// the difference between diffusing and dispersing. The ceiling bounds the allocation in
/// [`Dispersion::new`] rather than marking where the curve stops improving.
pub const MAX_SECTIONS: usize = 128;

/// Where the cascade's group delay peaks, and how hard.
///
/// Two numbers because the main chirp has two degrees of freedom. The section count is
/// the third and is passed separately, because it is also the cost.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Profile {
    /// The transition frequency `fC`. Real tanks rarely sit above 5 kHz.
    pub peak_hz: f32,
    /// The allpass coefficient, `0..1`. Higher piles more delay under the peak and makes
    /// the chirp longer; it does not move the peak.
    pub coefficient: f32,
}

impl Profile {
    /// The tank this was tuned against.
    pub const TANK: Self = Self {
        peak_hz: 4_400.0,
        coefficient: 0.55,
    };
}

/// A cascade of stretched allpasses: all phase, no magnitude, and a group delay that
/// peaks at the transition frequency.
#[derive(Clone, Debug)]
pub struct Dispersion {
    sections: Vec<StretchedAllpass>,
    profile: Profile,
    sample_rate: f32,
}

impl Dispersion {
    /// Allocates, so it belongs off the audio thread. `process` after this does not.
    pub fn new(sections: usize, profile: Profile, sample_rate: f32) -> Self {
        let mut d = Self {
            sections: Vec::with_capacity(MAX_SECTIONS),
            profile,
            sample_rate,
        };
        d.set_sections(sections);
        d
    }

    fn rebuild(&mut self) {
        let k = stretch_for(self.profile.peak_hz, self.sample_rate);
        let a = self.profile.coefficient.clamp(0.0, 0.95);
        for s in &mut self.sections {
            s.set_stretch(k);
            s.set_coefficient(a);
        }
    }

    pub fn set_profile(&mut self, profile: Profile) {
        self.profile = profile;
        self.rebuild();
    }

    pub fn profile(&self) -> Profile {
        self.profile
    }

    /// Where the cascade's group delay actually peaks, which is not quite
    /// [`Profile::peak_hz`] because the stretch is a whole number of samples.
    pub fn peak_hz(&self) -> f32 {
        peak_for(
            stretch_for(self.profile.peak_hz, self.sample_rate),
            self.sample_rate,
        )
    }

    /// Allocates when it grows, so it is not for the audio thread.
    pub fn set_sections(&mut self, sections: usize) {
        let n = sections.min(MAX_SECTIONS);
        let k = stretch_for(self.profile.peak_hz, self.sample_rate);
        let a = self.profile.coefficient.clamp(0.0, 0.95);
        self.sections.resize_with(n, || StretchedAllpass::new(a, k));
        self.rebuild();
    }

    pub fn sections(&self) -> usize {
        self.sections.len()
    }

    pub fn reset(&mut self) {
        for s in &mut self.sections {
            s.reset();
        }
    }

    #[inline]
    pub fn process(&mut self, x: f32) -> f32 {
        let mut y = x;
        for s in &mut self.sections {
            y = s.process(y);
        }
        y
    }
}

/// One spring: a delay loop with the dispersion inside it.
///
/// Inside rather than in front, because a real spring disperses on every traversal. One
/// pass is a single chirp; the loop is the train, each one more spread than the last.
#[derive(Clone, Debug)]
pub struct Spring {
    line: DelayLine,
    dispersion: Dispersion,
    damping: Biquad,
    delay_samples: f32,
    max_delay_samples: f32,
    feedback: f32,
}

impl Spring {
    /// `max_delay_ms` sizes the line, and the length is set within it afterwards. Sized
    /// for the longest tank rather than the current one, so that moving the size control
    /// is a tap moving and not an allocation on the audio thread.
    pub fn new(max_delay_ms: f32, sections: usize, profile: Profile, sample_rate: f32) -> Self {
        let capacity = (max_delay_ms * 1e-3 * sample_rate) as usize + 8;
        let delay_samples = max_delay_ms * 1e-3 * sample_rate;
        let dispersion = Dispersion::new(sections, profile, sample_rate);
        // The achieved transition, not the one asked for: the stretch is whole samples,
        // so a profile asking for 4.4 kHz lands at 4.8 (`README.md`).
        let corner = dispersion.peak_hz() * BANDWIDTH_ABOVE_FC;
        Self {
            line: DelayLine::new(capacity),
            max_delay_samples: delay_samples,
            dispersion,
            damping: Biquad::lowpass(corner, 0.707, sample_rate),
            delay_samples,
            feedback: 0.8,
        }
    }

    /// The spring's length. Clamped to what the line was built to hold.
    pub fn set_delay_ms(&mut self, delay_ms: f32, sample_rate: f32) {
        let want = delay_ms * 1e-3 * sample_rate;
        self.delay_samples = want.clamp(2.0, self.max_delay_samples);
    }

    pub fn delay_samples(&self) -> f32 {
        self.delay_samples
    }

    pub fn set_feedback(&mut self, feedback: f32) {
        self.feedback = feedback.clamp(0.0, 0.999);
    }

    pub fn set_damping(&mut self, cutoff_hz: f32, sample_rate: f32) {
        self.damping.set_lowpass(cutoff_hz, 0.707, sample_rate);
    }

    pub fn dispersion_mut(&mut self) -> &mut Dispersion {
        &mut self.dispersion
    }

    pub fn reset(&mut self) {
        self.line.clear();
        self.dispersion.reset();
        self.damping.reset();
    }

    #[inline]
    pub fn process(&mut self, x: f32) -> f32 {
        let delayed = self.line.tap_cubic(self.delay_samples);
        let y = self.dispersion.process(delayed);
        let y = self.damping.process(y);
        self.line.write(x + self.feedback * y);
        y
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SR: f32 = 48_000.0;

    fn rms(x: &[f32]) -> f32 {
        (x.iter().map(|v| v * v).sum::<f32>() / x.len() as f32).sqrt()
    }

    /// Steady-state RMS of the cascade's output at one frequency, over whole cycles.
    fn level_at(d: &mut Dispersion, hz: f32) -> f32 {
        let step = std::f32::consts::TAU * hz / SR;
        for k in 0..20_000 {
            d.process((k as f32 * step).sin());
        }
        let tail: Vec<f32> = (20_000..40_000)
            .map(|k| d.process((k as f32 * step).sin()))
            .collect();
        rms(&tail) / std::f32::consts::FRAC_1_SQRT_2
    }

    /// Group delay of the cascade in milliseconds, from the arrival of an impulse's
    /// energy in a narrow band around `hz`.
    ///
    /// By envelope centroid rather than phase slope: a hundred sections wrap the phase
    /// far too many times to unwrap reliably.
    fn arrival_ms(sections: usize, profile: Profile, hz: f32) -> f32 {
        let mut d = Dispersion::new(sections, profile, SR);
        let n = 1 << 15;
        let mut h = Vec::with_capacity(n);
        h.push(d.process(1.0));
        for _ in 1..n {
            h.push(d.process(0.0));
        }
        // Narrowband: beat the response against the probe and lowpass hard, so what is
        // left is the energy near `hz` and its arrival can be timed.
        let step = std::f32::consts::TAU * hz / SR;
        let mut lp = (0.0f32, 0.0f32);
        let b = (-std::f32::consts::TAU * 60.0 / SR).exp();
        let (mut num, mut den) = (0.0f64, 0.0f64);
        for (k, &v) in h.iter().enumerate() {
            let t = k as f32 * step;
            lp.0 = (1.0 - b) * (v * t.cos()) + b * lp.0;
            lp.1 = (1.0 - b) * (v * t.sin()) + b * lp.1;
            let e = (lp.0 * lp.0 + lp.1 * lp.1) as f64;
            num += e * k as f64;
            den += e;
        }
        (num / den) as f32 * 1e3 / SR
    }

    /// A cascade is all phase: it moves energy in time and takes none away.
    ///
    /// A section that coloured as it dispersed would shape the tail as well as spread it,
    /// and the two would not be separable afterwards.
    #[test]
    fn the_cascade_passes_every_frequency_at_the_level_it_arrived() {
        for hz in [100.0f32, 440.0, 1_000.0, 3_000.0, 8_000.0] {
            let mut d = Dispersion::new(64, Profile::TANK, SR);
            let m = level_at(&mut d, hz);
            assert!((m - 1.0).abs() < 0.05, "{hz} Hz came out at {m}");
        }
    }

    /// The chirp ascends: low frequencies arrive before the transition frequency does.
    ///
    /// The claim the whole structure exists to make. Arrival at a low frequency against
    /// arrival just under the peak, so a return to any monotonically falling section
    /// fails here rather than sounding wrong to somebody months later (`DEAD-ENDS.md`).
    #[test]
    fn the_main_chirp_ascends_because_the_peak_is_inside_the_band() {
        let p = Profile::TANK;
        let peak = Dispersion::new(1, p, SR).peak_hz();

        let low = arrival_ms(100, p, 300.0);
        let under = arrival_ms(100, p, peak * 0.9);

        assert!(
            under > low * 1.5,
            "the chirp does not ascend: 300 Hz arrives at {low} ms, {} Hz at {under} ms",
            peak * 0.9
        );
    }

    /// More sections make a longer chirp without moving the transition.
    ///
    /// The section count is the cost and the profile is the voice, so a cheaper build is
    /// a shorter drip rather than a differently tuned one.
    #[test]
    fn more_sections_lengthen_the_chirp_without_moving_the_peak() {
        let p = Profile::TANK;
        let short = arrival_ms(25, p, 3_000.0);
        let long = arrival_ms(100, p, 3_000.0);
        assert!(
            long > short * 2.0,
            "25 sections {short} ms, 100 sections {long} ms"
        );

        assert_eq!(
            Dispersion::new(25, p, SR).peak_hz(),
            Dispersion::new(100, p, SR).peak_hz(),
            "the section count moved the transition frequency"
        );
    }

    /// The coefficient concentrates the chirp at the transition rather than deepening it.
    ///
    /// A higher coefficient *shortens* the delay away from the transition, which is the
    /// opposite of the obvious reading: the group delay tends to `(1-a)/(1+a)` at low `w`
    /// and `(1+a)/(1-a)` at the lobe edge, so it trades the skirt against the peak. How
    /// sharp the drip is, not how long (`README.md`).
    #[test]
    fn the_coefficient_concentrates_the_chirp_at_the_transition() {
        let peak_hz = Profile::TANK.peak_hz;
        let shallow = Profile {
            peak_hz,
            coefficient: 0.4,
        };
        let sharp = Profile {
            peak_hz,
            coefficient: 0.85,
        };
        let peak = Dispersion::new(1, shallow, SR).peak_hz();

        let skirt = (
            arrival_ms(100, shallow, 3_000.0),
            arrival_ms(100, sharp, 3_000.0),
        );
        let crest = (
            arrival_ms(100, shallow, peak * 0.97),
            arrival_ms(100, sharp, peak * 0.97),
        );

        assert!(
            skirt.1 < skirt.0,
            "the skirt did not thin: 0.4 gives {} ms, 0.85 gives {} ms",
            skirt.0,
            skirt.1
        );
        assert!(
            crest.1 > crest.0,
            "the crest did not sharpen: 0.4 gives {} ms, 0.85 gives {} ms",
            crest.0,
            crest.1
        );

        assert_eq!(
            Dispersion::new(100, shallow, SR).peak_hz(),
            Dispersion::new(100, sharp, SR).peak_hz(),
            "the coefficient moved the transition frequency"
        );
    }

    /// The loop filter does not sit on the band that chirps.
    ///
    /// A tenth of a decibel a pass is the bar, under a twentieth of what the loop already
    /// costs at feedback 0.8, so the chirp band decays with the tail rather than ahead of
    /// it. What a filter on the transition cost instead is in `README.md`.
    #[test]
    fn the_loop_filter_leaves_the_chirp_band_alone() {
        let mut s = Spring::new(60.0, 100, Profile::TANK, SR);
        s.set_feedback(0.0);
        s.set_delay_ms(10.0, SR);
        let peak = Dispersion::new(1, Profile::TANK, SR).peak_hz();

        // Straight through the loop filter, which `set_feedback(0)` leaves as the only
        // thing in the path besides the cascade — and the cascade is allpass.
        let step = std::f32::consts::TAU * (peak * 0.9) / SR;
        for k in 0..20_000 {
            s.process((k as f32 * step).sin());
        }
        let mut peak_out = 0.0f32;
        for k in 20_000..40_000 {
            peak_out = peak_out.max(s.process((k as f32 * step).sin()).abs());
        }
        let db = 20.0 * peak_out.max(1e-9).log10();
        assert!(
            db > -1.0,
            "the loop filter takes {db} dB a pass out of the chirp band"
        );
    }

    /// The bands either side of the transition go round at comparable rates.
    ///
    /// A loop decays per traversal, so a group delay piled steeply on the transition
    /// makes that band ring on after its neighbours (`README.md`). Loop time and not
    /// decay, because this is the cause rather than the symptom: a test on the decay
    /// would also pass if the loop filter happened to be compensating.
    #[test]
    fn no_band_goes_round_far_slower_than_its_neighbours() {
        let p = Profile::TANK;
        let peak = Dispersion::new(1, p, SR).peak_hz();
        let spring_ms = 37.0;

        let loop_ms = |hz: f32| spring_ms + arrival_ms(100, p, hz);
        let slowest = loop_ms(peak * 0.95);
        let quickest = loop_ms(2_000.0);

        let ratio = slowest / quickest;
        assert!(
            ratio < 1.9,
            "the transition takes {ratio:.2} times as long to go round as 2 kHz, so it \
             rings that much longer than the rest of the tail"
        );
    }

    /// A cascade of no sections is a wire.
    #[test]
    fn a_cascade_of_no_sections_is_a_wire() {
        let mut d = Dispersion::new(0, Profile::TANK, SR);
        assert_eq!(d.sections(), 0);
        for k in 0..64 {
            let x = (k as f32 * 0.3).sin();
            assert_eq!(d.process(x), x);
        }
    }

    /// The tank profile puts the transition where real tanks have it.
    ///
    /// The stretch is whole samples, so the landing spot is a grid: this checks the grid
    /// point chosen is the right one, not that the arithmetic rounds.
    #[test]
    fn the_tank_profile_lands_near_the_transition_real_tanks_have() {
        let got = Dispersion::new(1, Profile::TANK, SR).peak_hz();
        assert!(
            (3_500.0..5_000.0).contains(&got),
            "the transition landed at {got} Hz"
        );
    }

    /// The spring rings, and a longer one rings later.
    #[test]
    fn the_delay_a_cascade_adds_grows_with_its_length() {
        let a = arrival_ms(16, Profile::TANK, 2_000.0);
        let b = arrival_ms(64, Profile::TANK, 2_000.0);
        assert!(b > a, "16 sections {a} ms, 64 sections {b} ms");
    }
}
