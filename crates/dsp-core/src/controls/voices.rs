//! Voices at intervals of the partials a signal holds, found as it plays.
//!
//! A detector hears the signal, [`Partials`] follows what it finds from one stride to the
//! next, and a [`Resynth`] sounds each partial at up to four intervals. Forward only: the
//! voices are never heard by the detector, so there is no loop here to keep stable. Nothing
//! here is a room either. Where the voices are heard is the caller's, the Voicing's two
//! rooms or the late network the engine plays them into.
//!
//! **Heard as it comes, judged once a stride.** Samples go into the stride as the caller
//! hands them over and the detector judges them at [`PartialVoices::commit`], so a caller
//! that cuts a stride into pieces gets the same judgements, on the same samples, as one
//! that hands it over whole, so long as it commits on the same samples.

use crate::dynamics::resonance::{Analysis, Partials, ResonanceDetector, Sensitivity};
use crate::effects::resynth::{Resynth, Voiced, MAX_INTERVALS};

/// How often the voices are told where the partials are, in samples.
///
/// A host block of 2048 would hold every voice at one frequency for 43 ms and a glide would
/// arrive as a staircase. At 64 the steps are a millisecond and a third apart at 48 kHz,
/// under the glide the voices smooth each one over.
pub const STRIDE: usize = 64;

/// A detector, the partials it follows, and the voices sounding them.
#[derive(Clone, Debug)]
pub struct PartialVoices {
    detector: ResonanceDetector,
    partials: Partials,
    resynth: Resynth,
    /// The stride so far, both sides, as the detector will hear it at the commit.
    heard: [[f32; STRIDE]; 2],
    filled: usize,
    /// Some interval has a gain above zero.
    up: bool,
}

impl PartialVoices {
    /// Allocates the detector's bins, so this is `prepare` and not `process`.
    pub fn new(sample_rate: f32) -> Self {
        let resynth = Resynth::new(sample_rate);
        Self {
            detector: ResonanceDetector::new(
                Analysis::default(),
                Sensitivity::default(),
                sample_rate,
            ),
            partials: Partials::new(sample_rate),
            resynth,
            heard: [[0.0; STRIDE]; 2],
            filled: 0,
            up: false,
        }
    }

    /// Rebuilt for a new rate, since the bin count follows it. Allocates.
    pub fn prepare(&mut self, sample_rate: f32) {
        self.detector =
            ResonanceDetector::new(Analysis::default(), Sensitivity::default(), sample_rate);
        self.partials = Partials::new(sample_rate);
        self.resynth.prepare(sample_rate);
        self.filled = 0;
    }

    /// Nothing heard, nothing followed and nothing sounding.
    pub fn reset(&mut self) {
        self.detector.reset();
        self.partials.reset();
        self.resynth.reset();
        self.filled = 0;
    }

    /// The intervals each partial is sounded at, as (semitones, linear gain), as
    /// [`Resynth::set_intervals`] takes them.
    pub fn set_intervals(&mut self, intervals: &[(f32, f32)]) {
        self.up = intervals.iter().any(|&(_, gain)| gain > 0.0);
        self.resynth.set_intervals(intervals);
    }

    /// Each interval's pan, as [`Resynth::set_pans`] takes them.
    pub fn set_pans(&mut self, pans: &[f32]) {
        self.resynth.set_pans(pans);
    }

    /// Every voice's place on the shape axis, as [`Resynth::set_shape`] takes it.
    pub fn set_shape(&mut self, position: f32) {
        self.resynth.set_shape(position);
    }

    /// Whether there is anything to run: an interval up, or a voice still fading out of
    /// one that was. Off, a caller can skip the detector and the voices outright.
    pub fn engaged(&self) -> bool {
        self.up || self.sounding()
    }

    /// How many more samples this stride will take before it has to be committed.
    pub fn room(&self) -> usize {
        STRIDE - self.filled
    }

    /// Add samples to this stride, as many as [`PartialVoices::room`] allows, and say how
    /// many were taken.
    pub fn hear(&mut self, left: &[f32], right: &[f32]) -> usize {
        let n = left.len().min(right.len()).min(self.room());
        let at = self.filled;
        self.heard[0][at..at + n].copy_from_slice(&left[..n]);
        self.heard[1][at..at + n].copy_from_slice(&right[..n]);
        self.filled += n;
        n
    }

    /// Judge the stride heard so far and tell the voices what it holds.
    ///
    /// A stride shorter than [`STRIDE`] is judged as it is, which is what a plugin that
    /// cuts its host's block into strides does with the last of it.
    pub fn commit(&mut self) {
        let n = self.filled;
        if n == 0 {
            return;
        }
        let [l, r] = &self.heard;
        self.detector.process(&l[..n], &r[..n]);
        self.partials.update(&self.detector, n);
        self.resynth
            .set_tones(self.partials.partials().iter().map(|q| Voiced {
                id: q.id,
                hz: q.hz,
                level_db: q.level_db,
            }));
        self.filled = 0;
    }

    /// Read where each partial sits in the two sides it was heard from, for
    /// [`PartialVoices::play_stereo`] to place its voices there.
    pub fn place(&mut self, left: &[f32], right: &[f32]) {
        self.resynth.listen(left, right);
    }

    /// The voices, summed to one side and every interval at its gain.
    pub fn play(&mut self, out: &mut [f32]) {
        self.resynth.process(out);
    }

    /// The voices in stereo, each interval at its pan, from where its partial sits if
    /// `placed` and from the centre if not.
    pub fn play_stereo(&mut self, placed: bool, left: &mut [f32], right: &mut [f32]) {
        self.resynth.process_stereo(placed, left, right);
    }

    /// Whether any voice is sounding or fading.
    pub fn sounding(&self) -> bool {
        self.resynth.voices() > 0
    }
}

/// The voices as the chain sets them: up to four intervals, each (semitones, linear gain),
/// and one shape. Every gain zero by default, so a preset that writes nothing here has no
/// voices at all; the intervals are the Voicing's, somewhere useful to be raised from.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VoicesSetting {
    pub intervals: [(f32, f32); MAX_INTERVALS],
    /// On the LFO's axis: triangle at -1, sine at 0, square at 1.
    pub shape: f32,
}

impl Default for VoicesSetting {
    fn default() -> Self {
        Self {
            intervals: [(12.0, 0.0), (19.0, 0.0), (0.0, 0.0), (-12.0, 0.0)],
            shape: 0.0,
        }
    }
}

impl VoicesSetting {
    /// All four every time, the silent ones included: the voices glide a gain to zero,
    /// and dropping a row would cut it instead.
    pub fn apply_to(&self, voices: &mut PartialVoices) {
        voices.set_intervals(&self.intervals);
        voices.set_shape(self.shape);
    }
}
