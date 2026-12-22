//! A network's own tail, listened to and handed back to it.
//!
//! Two loops from one reading. A detector hears what the network has just played and
//! [`Partials`] follows what it finds. Those partials become bells in every line's loop,
//! so the frequencies still ringing ring `factor` times longer and are let go when they
//! fall under the detector's floor: a loop in the control, which the network's own ceiling
//! keeps stable whatever is asked (`../fdn/README.md`). And, with feedback up, they are
//! voiced at an interval and played into the network on the next stride: a loop in the
//! audio, which [`Lineage`] bounds so every chain of generations dies away
//! (`../effects/README.md`).
//!
//! The voices stay sines. A shaped voice's harmonics would come back from the network as
//! partials of their own and be voiced in turn, which is a second chain the lineage does
//! not know is related to the first.
//!
//! Heard as it comes and judged once a stride, as [`PartialVoices`](super::voices) is, and
//! for the same reason: a caller that cuts a stride into pieces gets the same bells and
//! voices as one that hands it over whole, so long as it commits on the same samples.

use super::voices::STRIDE;
use crate::dynamics::resonance::{
    Analysis, Partials, ResonanceDetector, Sensitivity, MAX_PARTIALS,
};
use crate::effects::lineage::Lineage;
use crate::effects::resynth::{Resynth, Voiced};
use crate::fdn::network::{Fdn, Resonance};
use crate::primitives::bank::erb_hz;

/// A bell's width against the ERB at its partial: a third, which is the detector's own bin
/// spacing and what `--bin lengthen` measured.
pub const BELL_ERBS: f32 = 1.0 / 3.0;

/// How long the voices go on being run once feedback reaches zero, so they glide out
/// rather than stop. Ten times the voices' own glide.
pub const RELEASE_SECS: f32 = 0.3;

/// The detector, the bells it asks for and the voices it feeds back.
#[derive(Clone, Debug)]
pub struct TailLoop {
    detector: ResonanceDetector,
    partials: Partials,
    /// The partials as the network is told them, loudest first, so a crowded or full set
    /// of bells loses the quietest.
    wanted: [Resonance; MAX_PARTIALS],
    resynth: Resynth,
    lineage: Lineage,
    tones: [Voiced; MAX_PARTIALS],
    /// This stride's voices, both sides.
    voices: [[f32; STRIDE]; 2],
    /// The network's output so far this stride, as the detector will hear it.
    heard: [[f32; STRIDE]; 2],
    filled: usize,
    /// Whether this stride's voices are being run, decided as it starts.
    voicing: bool,
    /// Strides left to run the voices for: held full while feedback is up, and counting
    /// down from there, so at zero the voices cost nothing.
    release: usize,
    release_strides: usize,
    factor: f32,
    feedback: f32,
    ratio: f32,
}

fn release_strides(sample_rate: f32) -> usize {
    (RELEASE_SECS * sample_rate / STRIDE as f32).ceil() as usize
}

impl TailLoop {
    /// Allocates the detector's bins, so this is `prepare` and not `process`. Off: nothing
    /// lengthened and nothing fed back.
    pub fn new(sample_rate: f32) -> Self {
        Self {
            detector: ResonanceDetector::new(
                Analysis::default(),
                Sensitivity::default(),
                sample_rate,
            ),
            partials: Partials::new(sample_rate),
            wanted: [Resonance {
                id: 0,
                hz: 0.0,
                bandwidth_hz: 0.0,
                factor: 1.0,
            }; MAX_PARTIALS],
            resynth: Resynth::new(sample_rate),
            lineage: Lineage::new(),
            tones: [Voiced {
                id: 0,
                hz: 0.0,
                level_db: f32::NEG_INFINITY,
            }; MAX_PARTIALS],
            voices: [[0.0; STRIDE]; 2],
            heard: [[0.0; STRIDE]; 2],
            filled: 0,
            voicing: false,
            release: 0,
            release_strides: release_strides(sample_rate),
            factor: 1.0,
            feedback: 0.0,
            ratio: 1.0,
        }
    }

    /// Rebuilt for a new rate, since the bin count follows it. Allocates.
    pub fn prepare(&mut self, sample_rate: f32) {
        self.detector =
            ResonanceDetector::new(Analysis::default(), Sensitivity::default(), sample_rate);
        self.partials = Partials::new(sample_rate);
        self.resynth.prepare(sample_rate);
        self.release_strides = release_strides(sample_rate);
        self.silence_voices();
        self.filled = 0;
    }

    /// Nothing heard, nothing followed, and no voices or lineage left.
    pub fn reset(&mut self) {
        self.detector.reset();
        self.partials.reset();
        self.silence_voices();
        self.filled = 0;
    }

    fn silence_voices(&mut self) {
        self.resynth.reset();
        self.lineage.reset();
        self.voices = [[0.0; STRIDE]; 2];
        self.release = 0;
    }

    /// How many times longer the tail's resonances ring, and the voices fed back: each at
    /// `feedback` against its partial, `semitones` from it.
    pub fn set(&mut self, factor: f32, feedback: f32, semitones: f32) {
        self.factor = factor;
        self.feedback = feedback;
        self.ratio = (semitones / 12.0).exp2();
        // One interval, at the feedback as its gain; the voices glide it when it moves.
        self.resynth.set_intervals(&[(semitones, feedback)]);
    }

    /// Whether anything here is doing anything: lengthening, feeding back, letting voices
    /// out, or leaving bells in `network` that have still to glide back to unity.
    pub fn engaged(&self, network: &Fdn) -> bool {
        self.factor > 1.0
            || self.feedback > 0.0
            || self.release > 0
            || network.resonances_live() > 0
    }

    /// How many more samples this stride will take before it has to be committed.
    pub fn room(&self) -> usize {
        STRIDE - self.filled
    }

    /// Add this piece's voices to what the network is about to be fed, in place.
    ///
    /// Up to [`TailLoop::room`] samples. Whether the voices run is decided as a stride
    /// starts and holds for the whole of it, so the first piece of a stride decides.
    pub fn voice(&mut self, left: &mut [f32], right: &mut [f32]) {
        if self.filled == 0 {
            if self.feedback > 0.0 {
                self.release = self.release_strides;
            }
            self.voicing = self.release > 0;
        }
        if !self.voicing {
            return;
        }
        let n = left.len().min(right.len()).min(self.room());
        let [vl, vr] = &mut self.voices;
        let (vl, vr) = (&mut vl[..n], &mut vr[..n]);
        // Each placed where its partial sits in the tail.
        self.resynth.process_stereo(true, vl, vr);
        for k in 0..n {
            left[k] += vl[k];
            right[k] += vr[k];
        }
    }

    /// Add what the network has just played to this stride, as many samples as
    /// [`TailLoop::room`] allows, and say how many were taken.
    pub fn listen(&mut self, left: &[f32], right: &[f32]) -> usize {
        let n = left.len().min(right.len()).min(self.room());
        let at = self.filled;
        self.heard[0][at..at + n].copy_from_slice(&left[..n]);
        self.heard[1][at..at + n].copy_from_slice(&right[..n]);
        self.filled += n;
        n
    }

    /// Judge the stride heard so far, put the bells it asks for into `network`, and tell
    /// the voices what to sound next stride.
    pub fn commit(&mut self, network: &mut Fdn) {
        let m = self.filled;
        if m == 0 {
            return;
        }
        self.filled = 0;
        let [wet_l, wet_r] = &self.heard;
        let (wet_l, wet_r) = (&wet_l[..m], &wet_r[..m]);

        // What still rings. The bells it asks for take hold on the next stride.
        self.detector.process(wet_l, wet_r);
        self.partials.update(&self.detector, m);
        let found = self.partials.partials();
        for (slot, q) in self.wanted.iter_mut().zip(found) {
            *slot = Resonance {
                id: q.id,
                hz: q.hz,
                bandwidth_hz: erb_hz(q.hz) * BELL_ERBS,
                factor: self.factor,
            };
        }
        let count = found.len();
        let levels: [f32; MAX_PARTIALS] =
            core::array::from_fn(|k| found.get(k).map_or(f32::NEG_INFINITY, |q| q.level_db));
        let mut order: [usize; MAX_PARTIALS] = core::array::from_fn(|k| k);
        order[..count].sort_unstable_by(|&a, &b| levels[b].total_cmp(&levels[a]));
        network.set_resonances(order[..count].iter().map(|&k| self.wanted[k]));

        if self.voicing {
            // The same partials, loudest first, are what the voices sound next stride,
            // each bounded by what its parent sent if it is a child of one.
            self.resynth.listen(wet_l, wet_r);
            for (slot, &k) in self.tones.iter_mut().zip(&order[..count]) {
                *slot = Voiced {
                    id: found[k].id,
                    hz: found[k].hz,
                    level_db: found[k].level_db,
                };
            }
            let tones = &mut self.tones[..count];
            self.lineage.bound(tones, self.ratio, self.feedback);
            self.resynth.set_tones(tones.iter().copied());
            if self.feedback <= 0.0 {
                self.release -= 1;
                if self.release == 0 {
                    self.silence_voices();
                }
            }
        }
    }
}

/// The loop as the chain sets it: how much longer the tail rings, and how much of it is
/// fed back at what interval. Off by default, so a preset that writes nothing here has no
/// loop at all.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LengthenSetting {
    /// How many times longer the resonances ring. One is off.
    pub factor: f32,
    /// The voices fed back, against their partial. Zero is off.
    pub feedback: f32,
    /// How far from its partial each fed-back voice sounds.
    pub semitones: f32,
}

impl Default for LengthenSetting {
    fn default() -> Self {
        Self {
            factor: 1.0,
            feedback: 0.0,
            semitones: 12.0,
        }
    }
}

impl LengthenSetting {
    pub fn apply_to(&self, tail: &mut TailLoop) {
        tail.set(self.factor, self.feedback, self.semitones);
    }
}
