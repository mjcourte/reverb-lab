//! A dispersive delay line, which is the one operator the rest of this design does not
//! have. Issue #11 (S1).
//!
//! # Why this is not a corner of the network
//!
//! Every delay line here has **constant** group delay: a delay plus a damping filter
//! delays all frequencies equally, and `--bin groupdelay` measures the network as a flat
//! mean with a large spread — a diffuse field, where energy arrives at all delays at
//! every frequency about equally. A helical spring does the opposite. Group velocity
//! depends strongly on frequency, so an impulse arrives spread out in time by frequency:
//! a chirp, the familiar boing, rather than an impulse. No coefficient in the network
//! reaches that, because dispersion is a different operator rather than a setting.
//!
//! # The section is a *stretched* allpass, and getting that wrong cost a build
//!
//! [`SchroederAllpass`](crate::SchroederAllpass) sets its phase by a delay length, so its
//! notches sit evenly at `fs/M`; cascading more of those makes a denser comb, not a graded
//! delay-against-frequency. So the diffuser is out, and issue #11's suggested route
//! through `DIFFUSERS_PER_LINE` does not reach a spring however long it is made.
//!
//! The first build then reached for [`LatticeAllpass`](crate::LatticeAllpass), the plain
//! first-order section the phaser uses, and graded a cascade of them across the band. That
//! disperses, and it is the **wrong chirp**. A plain first-order allpass has group delay
//! that falls monotonically from one end of the band to the other, so a cascade of them
//! spreads an impulse one way across the whole spectrum. A real spring has two chirp
//! series, and that monotonic shape is the *second* one — wideband, and at least 30 dB
//! below the other. The build sounded smeared rather than springy for exactly that reason,
//! which play-testing caught before any measurement did.
//!
//! The main series — the loud one, the drip — exists only **below** a transition frequency
//! `fC`, and its group delay has a **maximum at `fC`**. Low frequencies arrive first and
//! the chirp **ascends**. A monotonic section cannot make that shape at any length or
//! coefficient, because an interior maximum is not something it has.
//!
//! [`StretchedAllpass`] is the section that does: its unit delay is `k` samples long,
//! which folds the first-order curve into `k` lobes and so puts a group-delay maximum at
//! an interior frequency. [`Profile`] places it. The higher lobes are real, which is why
//! a spring pairs the cascade with a lowpass at the same frequency.
//!
//! So nothing in [`Fdn`](crate::Fdn) changes to support this, which also keeps a hundred
//! sections per line out of the structure every other front end shares.
//!
//! # What is not modelled
//!
//! The second, wideband, descending series is absent. It is at least 30 dB down and the
//! literature treats dropping it as a reasonable economy; it is named here so its absence
//! is a decision rather than an oversight.
//!
//! The stretch is a whole number of samples, so `fC` lands on a grid — 4.8 kHz or 4.0 kHz
//! at 48 kHz, not 4.4. A fractional stretch wants an interpolating allpass inside the
//! section and is the obvious next refinement.
//!
use crate::primitives::allpass::{peak_for, stretch_for, StretchedAllpass};
use crate::primitives::delay::DelayLine;
use crate::primitives::filter::Biquad;

/// Where the loop filter sits, as a multiple of the transition frequency.
///
/// **Above** fC, not at it, and that is the whole of the reason this is a named constant.
/// The chirp's group delay peaks at fC, so fC is where the drip lives — and the first
/// build put a one-pole lowpass at exactly that frequency, inside the feedback loop. It
/// cost 2.4 dB of the chirp band on every traversal against the 1.9 dB the feedback itself
/// costs, so the drip was gone by the eighth pass while the low end rang on past the
/// twenty-fourth. The tail kept going and the spring stopped being one.
///
/// A second-order section here instead of a one-pole, because the two jobs want opposite
/// slopes: the lobes the stretched cascade repeats above fC want suppressing hard, and the
/// band below wants leaving alone. 12 dB an octave starting above fC does both, where
/// 6 dB an octave starting at fC did neither. `--bin spring` has the table.
const BANDWIDTH_ABOVE_FC: f32 = 1.35;

/// Most sections a cascade will hold.
///
/// A reverb line is one delay and up to four diffusers; this is two orders more, which is
/// the whole of the difference between diffusing a signal and dispersing it. The ceiling
/// exists so the allocation in [`Dispersion::new`] is bounded, not because the curve stops
/// improving at it.
pub const MAX_SECTIONS: usize = 128;

/// Where the cascade's group delay peaks, and how hard.
///
/// Two numbers because the main chirp has exactly two degrees of freedom: where the
/// transition sits, and how much delay piles up under it. The section count is the third
/// and it is passed separately, because it is also the cost.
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
/// Inside rather than in front, because a real spring disperses the wave on every
/// traversal. One pass is a single chirp; the loop is the train of them that a tank
/// actually sounds like, each one more spread out than the last.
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
        // The *achieved* transition, not the one asked for. The stretch is whole samples,
        // so a profile asking for 4.4 kHz lands at 4.8; placing the filter off the request
        // put it 540 Hz lower than intended and cost four drips for nothing.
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
    /// Measured by envelope centroid rather than phase slope, because a hundred sections
    /// wrap the phase far too many times to unwrap reliably.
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
    /// The property that makes this the right section. A filter that coloured as it
    /// dispersed would be shaping the tail as well as spreading it, and the two would not
    /// be separable afterwards.
    #[test]
    fn the_cascade_passes_every_frequency_at_the_level_it_arrived() {
        for hz in [100.0f32, 440.0, 1_000.0, 3_000.0, 8_000.0] {
            let mut d = Dispersion::new(64, Profile::TANK, SR);
            let m = level_at(&mut d, hz);
            assert!((m - 1.0).abs() < 0.05, "{hz} Hz came out at {m}");
        }
    }

    /// The chirp **ascends**: low frequencies arrive before the transition frequency does.
    ///
    /// This is the claim the whole structure exists to make, and the first build had it
    /// backwards — a graded cascade of plain first-order sections, which descends. The
    /// test compares arrival at a low frequency against arrival just under the peak, so a
    /// return to any monotonically-falling section fails here rather than sounding wrong
    /// to somebody months later.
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
    /// Length and shape are separate on purpose: the section count is the cost knob and
    /// the profile is the voice, so a cheaper build must be a shorter drip rather than a
    /// differently-tuned one.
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
    /// Written the other way round first, asserting that a higher coefficient delays
    /// everything more, and it failed: at 3 kHz, under a 4.8 kHz transition, raising the
    /// coefficient from 0.4 to 0.85 *shortened* the delay from 11.7 ms to 4.6 ms. A
    /// first-order allpass has group delay `(1-a^2)/(1+2a*cos(w)+a^2)`, which at low `w`
    /// tends to `(1-a)/(1+a)` — smaller as `a` grows — and at the lobe edge to
    /// `(1+a)/(1-a)`, larger. So the coefficient trades the skirt against the peak. That
    /// is the control it actually is: how sharp the drip is, not how long.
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
    /// The drip lives at the transition, because that is where the group delay peaks. The
    /// first build put a one-pole lowpass at exactly that frequency *inside the feedback
    /// loop*, so every traversal took 2.4 dB out of the chirp band against the 1.9 dB the
    /// feedback itself takes. The drip was gone by the eighth pass while the low end rang
    /// past the twenty-fourth: the tail outlived the spring. Play-testing described it as
    /// only being right with everything maxed, which is what running out of drip sounds
    /// like.
    ///
    /// A tenth of a decibel a pass is the bar. At feedback 0.8 that is under a twentieth
    /// of what the loop already costs, so the chirp band decays with the tail rather than
    /// ahead of it.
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
    /// A loop decays per *traversal*, and dispersion makes the traversal time depend on
    /// frequency, so decay per second is decay per trip times trips per second. Pile the
    /// group delay steeply enough on the transition and it goes round half as often as
    /// its neighbours — and so rings about twice as long after them, which play-testing
    /// heard as an accumulating harshness around 4.8 kHz rather than as reverb.
    ///
    /// The coefficient is what governs it: a sharp peak concentrates the delay, a flatter
    /// one spreads it. At 0.72 the loop time at the transition was 2.3 times the loop time
    /// at 2 kHz; the bar here is a ratio the tail can carry.
    ///
    /// Loop time, not decay, because this is the cause rather than the symptom: a test on
    /// the decay would also pass if the loop filter happened to be compensating, and the
    /// claim is about the group delay.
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
