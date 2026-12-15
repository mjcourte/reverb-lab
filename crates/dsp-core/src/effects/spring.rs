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
//! # The section is the lattice, not the diffuser
//!
//! The obvious reading is that the per-line diffuser is the building block and only its
//! count has to grow. It is not. [`SchroederAllpass`](crate::SchroederAllpass) sets its
//! phase by a delay length, so its notches sit evenly at `fs/M` and there are hundreds of
//! them; cascading more of those makes a denser comb, not a graded delay-against-
//! frequency. [`LatticeAllpass`] is the first-order section whose single quarter-turn
//! crossing is placed by a coefficient, and a cascade of those is the standard dispersive
//! delay line. It arrived here for the phaser, which sweeps a short cascade; this is the
//! same section, in quantity and standing still.
//!
//! So nothing in [`Fdn`](crate::Fdn) changes to support this, which also keeps a hundred
//! sections per line out of the structure every other front end shares.
//!
//! # Direction
//!
//! A section placed **below** `fs/4` delays low frequencies more than high ones, so the
//! high end of an impulse arrives first and the chirp descends. Placed above, it is the
//! other way about. The profile below places sections low, so the cascade descends; the
//! sign is one change and `--bin spring` reports it as a measured slope rather than
//! leaving it to be believed.

use crate::primitives::allpass::LatticeAllpass;
use crate::primitives::delay::DelayLine;
use crate::primitives::filter::OnePoleLp;

/// Most sections a cascade will hold.
///
/// A reverb line is one delay and up to four diffusers; this is two orders more, which is
/// the whole of the difference between diffusing a signal and dispersing it. The ceiling
/// exists so the allocation in [`Dispersion::new`] is bounded, not because the curve stops
/// improving at it.
pub const MAX_SECTIONS: usize = 128;

/// How the cascade's sections are placed across frequency.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Profile {
    /// Every section at one break frequency.
    ///
    /// The group delay of the cascade is then one section's shape multiplied by the
    /// count: steeper with more sections, but the same shape, so the transition stays as
    /// soft as a single first-order section's. This is what a short cascade does, and
    /// getting the direction right while getting the steepness wrong is the usual
    /// complaint about digital springs.
    Uniform { break_hz: f32 },
    /// Sections spread logarithmically between two break frequencies.
    ///
    /// Each section contributes its own bend, and overlapping them builds a transition
    /// sharper than any one of them. This is the part issue #11 calls the real design
    /// work; a log spread is the first thing to measure, not the answer.
    Graded { lo_hz: f32, hi_hz: f32 },
}

/// A cascade of first-order allpasses: all phase, no magnitude, and a group delay that
/// depends on frequency.
#[derive(Clone, Debug)]
pub struct Dispersion {
    sections: Vec<LatticeAllpass>,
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
        d.rebuild(sections);
        d
    }

    fn rebuild(&mut self, sections: usize) {
        let n = sections.min(MAX_SECTIONS);
        self.sections.clear();
        for i in 0..n {
            self.sections
                .push(LatticeAllpass::new(self.break_for(i, n), self.sample_rate));
        }
    }

    /// Where section `i` of `n` sits.
    ///
    /// Nyquist is the ceiling the coefficient formula needs, not a taste: `tan` runs away
    /// at `fs/2` and the section stops being a filter.
    fn break_for(&self, i: usize, n: usize) -> f32 {
        let ceiling = 0.49 * self.sample_rate;
        match self.profile {
            Profile::Uniform { break_hz } => break_hz.clamp(1.0, ceiling),
            Profile::Graded { lo_hz, hi_hz } => {
                let (lo, hi) = (lo_hz.clamp(1.0, ceiling), hi_hz.clamp(1.0, ceiling));
                if n <= 1 {
                    return lo;
                }
                // Logarithmic, because a decade matters as much low as high and a linear
                // spread would put nearly every section in the top octave.
                let t = i as f32 / (n - 1) as f32;
                lo * (hi / lo).powf(t)
            }
        }
    }

    pub fn set_profile(&mut self, profile: Profile) {
        self.profile = profile;
        let n = self.sections.len();
        for i in 0..n {
            let hz = self.break_for(i, n);
            self.sections[i].set_break(hz, self.sample_rate);
        }
    }

    /// Changes the section count, which allocates when it grows.
    pub fn set_sections(&mut self, sections: usize) {
        self.rebuild(sections);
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
    damping: OnePoleLp,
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
        Self {
            line: DelayLine::new(capacity),
            max_delay_samples: delay_samples,
            dispersion: Dispersion::new(sections, profile, sample_rate),
            // Springs are bandwidth limited well below Nyquist, which is most of why they
            // sound wiry: there is nothing up there to be metallic with.
            damping: OnePoleLp::new(4_500.0, sample_rate),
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
        self.damping.set_cutoff(cutoff_hz, sample_rate);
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

    /// A cascade is all phase: it moves energy in time and takes none away.
    ///
    /// The property that makes this the right section. A filter that coloured as it
    /// dispersed would be shaping the tail as well as spreading it, and the two would not
    /// be separable afterwards.
    #[test]
    fn the_cascade_passes_every_frequency_at_the_level_it_arrived() {
        for hz in [100.0f32, 440.0, 1_000.0, 3_000.0, 8_000.0] {
            let mut d = Dispersion::new(64, Profile::Uniform { break_hz: 3_500.0 }, SR);
            let n = 48_000;
            let step = std::f32::consts::TAU * hz / SR;
            let mut out = Vec::with_capacity(n);
            for k in 0..n {
                out.push(d.process((step * k as f32).sin()));
            }
            // RMS rather than peak. Near Nyquist a sine is only a handful of samples a
            // cycle and the sampled peak never lands on the real one — 8 kHz at this rate
            // is six samples, whose largest is sin(60 degrees) — so a peak measurement
            // reads a loss that is not there. RMS does not care where the samples fall.
            let rms = |v: &[f32]| (v.iter().map(|x| x * x).sum::<f32>() / v.len() as f32).sqrt();
            let tail = &out[24_000..];
            let gain = rms(tail) / std::f32::consts::FRAC_1_SQRT_2;
            assert!(
                (gain - 1.0).abs() < 0.02,
                "{hz} Hz came out at {gain} of the level it went in at"
            );
        }
    }

    /// More sections is more delay, in proportion.
    ///
    /// The quantity claim issue #11 rests on: a short cascade gets the direction right and
    /// the steepness wrong, and steepness is what the count buys.
    #[test]
    fn the_delay_a_cascade_adds_grows_with_its_length() {
        let centroid = |sections: usize| {
            let mut d = Dispersion::new(sections, Profile::Uniform { break_hz: 2_000.0 }, SR);
            let n = 16_384;
            let mut h = Vec::with_capacity(n);
            h.push(d.process(1.0));
            for _ in 1..n {
                h.push(d.process(0.0));
            }
            // Where the energy sits in time, which is the one number an impulse response
            // reduces to for this purpose.
            let energy: f32 = h.iter().map(|v| v * v).sum();
            h.iter()
                .enumerate()
                .map(|(k, v)| k as f32 * v * v)
                .sum::<f32>()
                / energy
        };
        let (short, long) = (centroid(8), centroid(64));
        println!("  8 sections {short:.1} samples, 64 sections {long:.1}");
        assert!(
            long > 4.0 * short,
            "64 sections should spread far further than 8: {long} against {short}"
        );
    }

    /// A graded profile is a spread, not a uniform one at some other frequency.
    ///
    /// The first version of this compared the graded cascade against a uniform one at
    /// 3.5 kHz and asked only that they differ. They do — but so would a graded profile
    /// that had collapsed to a single frequency, which is exactly the bug the test was
    /// meant to catch, and a mutation that collapsed it passed. Differing from one
    /// uniform cascade says nothing; differing from a uniform cascade at *every* frequency
    /// the profile spans is the claim.
    #[test]
    fn grading_the_sections_is_a_spread_and_not_one_frequency() {
        const LO: f32 = 300.0;
        const HI: f32 = 6_000.0;
        let response = |profile: Profile| {
            let mut d = Dispersion::new(64, profile, SR);
            let n = 8_192;
            let mut h = Vec::with_capacity(n);
            h.push(d.process(1.0));
            for _ in 1..n {
                h.push(d.process(0.0));
            }
            h
        };
        let graded = response(Profile::Graded {
            lo_hz: LO,
            hi_hz: HI,
        });

        // The ends, and the geometric middle: the one a collapsed spread would most
        // plausibly land on.
        for break_hz in [LO, (LO * HI).sqrt(), HI] {
            let uniform = response(Profile::Uniform { break_hz });
            let worst = graded
                .iter()
                .zip(&uniform)
                .fold(0.0f32, |m, (x, y)| m.max((x - y).abs()));
            assert!(
                worst > 1e-3,
                "the graded cascade is a uniform one at {break_hz} Hz: worst {worst}"
            );
        }
    }

    /// Zero sections is a wire, so a cascade that is turned off costs nothing and changes
    /// nothing.
    #[test]
    fn a_cascade_of_no_sections_is_a_wire() {
        let mut d = Dispersion::new(0, Profile::Uniform { break_hz: 1_000.0 }, SR);
        for x in [0.0f32, 1.0, -0.5, 0.25] {
            assert_eq!(d.process(x), x);
        }
    }
}
