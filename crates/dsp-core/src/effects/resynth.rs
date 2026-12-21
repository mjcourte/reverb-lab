//! Sines at intervals of the partials a signal holds.
//!
//! One voice a partial, keyed by the identity the caller follows it by, sounding that
//! partial at each of a few intervals. The caller says once a block which partials there
//! are, where and how loud; a voice whose partial has gone fades out and is freed, and a
//! new partial claims a free voice and fades in from nothing. What finds the partials is
//! not this module's business, so it takes plain figures rather than a detector's type.
//!
//! Each oscillator is a rotation, `z <- z w` with `w = exp(i 2 pi f / fs)`, read as the
//! imaginary part. Four multiplies a sample, no table and no `sin`, and a new frequency is
//! a new `w` at the block edge with the phase carried straight through it, so a glide has
//! no seam. Rounding walks `|z|` off one by a part in a million a block at most, and
//! renormalising once a block keeps it there.

use core::f32::consts::{SQRT_2, TAU};

use crate::primitives::envelope::coefficient;

/// The most partials sounded at once. Matches what a follower holds.
pub const MAX_VOICES: usize = 32;

/// The most intervals each partial is sounded at.
pub const MAX_INTERVALS: usize = 4;

/// How long a voice takes to move to a new level, in seconds.
///
/// A partial's level is a reading once a block and jitters with it, and a partial read off
/// a reverb tail wanders and drops out (`../dynamics/resonance/README.md`). A voice that
/// followed every reading would be heard doing it. Thirty milliseconds is longer than a bin
/// looks at every frequency above 250 Hz and short enough that a note still starts as one.
pub const GLIDE_SECS: f32 = 0.03;

/// No interval sounds above this share of the sample rate, so nothing folds back.
const CEILING: f32 = 0.45;

/// A level below which a releasing voice is silent and may be reused, linear.
const SILENT: f32 = 1e-5;

/// One partial, as the caller hands it over for a block.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Voiced {
    /// The same number for as long as the caller follows the partial.
    pub id: u32,
    pub hz: f32,
    /// The partial's own level, decibels root mean square.
    pub level_db: f32,
}

#[derive(Clone, Copy, Debug, Default)]
struct Voice {
    id: u32,
    /// Holds a partial, or is fading out of one.
    busy: bool,
    /// Its partial was handed over this block.
    held: bool,
    hz: f32,
    /// Peak amplitude, now and wanted.
    amp: f32,
    target: f32,
    /// Oscillator state and step per interval, as (cos, sin), and each interval's gain, now
    /// and wanted. The gain glides like the amplitude does, so an interval crossing the
    /// ceiling fades out rather than stopping.
    z: [(f32, f32); MAX_INTERVALS],
    w: [(f32, f32); MAX_INTERVALS],
    gain: [f32; MAX_INTERVALS],
    wanted: [f32; MAX_INTERVALS],
}

/// A bank of sine voices, one per partial, each at the same set of intervals.
#[derive(Clone, Debug)]
pub struct Resynth {
    sample_rate: f32,
    voices: [Voice; MAX_VOICES],
    ratios: [f32; MAX_INTERVALS],
    gains: [f32; MAX_INTERVALS],
    intervals: usize,
    glide: f32,
}

impl Resynth {
    /// Sounds each partial at unison and nothing else until told otherwise.
    pub fn new(sample_rate: f32) -> Self {
        let mut r = Self {
            sample_rate,
            voices: [Voice::default(); MAX_VOICES],
            ratios: [1.0; MAX_INTERVALS],
            gains: [0.0; MAX_INTERVALS],
            intervals: 0,
            glide: 0.0,
        };
        r.set_intervals(&[(0.0, 1.0)]);
        r.prepare(sample_rate);
        r
    }

    pub fn prepare(&mut self, sample_rate: f32) {
        self.sample_rate = sample_rate.max(1.0);
        self.glide = coefficient(GLIDE_SECS, self.sample_rate);
        self.reset();
    }

    /// Silence, with every voice free.
    pub fn reset(&mut self) {
        self.voices = [Voice::default(); MAX_VOICES];
    }

    /// The intervals each partial is sounded at, as (semitones, linear gain).
    ///
    /// Past [`MAX_INTERVALS`] the rest are ignored. Takes effect at the next
    /// [`Resynth::set_tones`], where each voice's steps are worked out.
    pub fn set_intervals(&mut self, intervals: &[(f32, f32)]) {
        self.intervals = intervals.len().min(MAX_INTERVALS);
        for (i, &(semitones, gain)) in intervals.iter().take(MAX_INTERVALS).enumerate() {
            self.ratios[i] = (semitones / 12.0).exp2();
            self.gains[i] = gain;
        }
    }

    /// The partials for the next block.
    ///
    /// A voice already holding a partial's id follows it to its new frequency and level. An
    /// id with no voice claims a free one and starts from silence at phase zero. A voice
    /// whose id is absent fades out. Past [`MAX_VOICES`] the extra partials are not sounded,
    /// which a caller handing them over loudest first loses least to.
    pub fn set_tones(&mut self, tones: impl IntoIterator<Item = Voiced>) {
        for v in &mut self.voices {
            v.held = false;
        }
        for t in tones {
            let slot = match self.voices.iter().position(|v| v.busy && v.id == t.id) {
                Some(i) => Some(i),
                None => self.voices.iter().position(|v| !v.busy).inspect(|&i| {
                    let v = &mut self.voices[i];
                    *v = Voice {
                        id: t.id,
                        busy: true,
                        z: [(1.0, 0.0); MAX_INTERVALS],
                        w: [(1.0, 0.0); MAX_INTERVALS],
                        // The amplitude does the fading in, so the intervals start where
                        // they are wanted rather than gliding in on top of it.
                        gain: self.gains,
                        ..Voice::default()
                    };
                }),
            };
            let Some(i) = slot else { continue };
            let v = &mut self.voices[i];
            v.held = true;
            v.hz = t.hz;
            v.target = SQRT_2 * 10f32.powf(t.level_db / 20.0);
        }
        let ceiling = CEILING * self.sample_rate;
        for v in &mut self.voices {
            if !v.busy {
                continue;
            }
            if !v.held {
                v.target = 0.0;
            }
            for i in 0..self.intervals {
                let hz = v.hz * self.ratios[i];
                // Past the ceiling an interval fades out at the last frequency it could
                // sound, rather than folding back or freezing into a constant.
                if hz < ceiling {
                    let (s, c) = (TAU * hz / self.sample_rate).sin_cos();
                    v.w[i] = (c, s);
                    v.wanted[i] = self.gains[i];
                } else {
                    v.wanted[i] = 0.0;
                }
                // Rounding drifts the magnitude off one a little each sample; put it back.
                let (zr, zi) = v.z[i];
                let m = (zr * zr + zi * zi).sqrt().max(f32::MIN_POSITIVE);
                v.z[i] = (zr / m, zi / m);
            }
        }
    }

    /// Write one block of the voices, summed, into `out`.
    pub fn process(&mut self, out: &mut [f32]) {
        out.fill(0.0);
        for v in &mut self.voices {
            if !v.busy {
                continue;
            }
            for y in out.iter_mut() {
                v.amp += (v.target - v.amp) * self.glide;
                let mut sum = 0.0;
                for i in 0..self.intervals {
                    let (zr, zi) = v.z[i];
                    let (wr, wi) = v.w[i];
                    v.z[i] = (zr * wr - zi * wi, zr * wi + zi * wr);
                    v.gain[i] += (v.wanted[i] - v.gain[i]) * self.glide;
                    sum += v.gain[i] * v.z[i].1;
                }
                *y += v.amp * sum;
            }
            if !v.held && v.amp < SILENT {
                v.busy = false;
            }
        }
    }

    /// How many voices are sounding or fading.
    pub fn voices(&self) -> usize {
        self.voices.iter().filter(|v| v.busy).count()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SR: f32 = 48_000.0;
    const BLOCK: usize = 128;

    fn render(r: &mut Resynth, secs: f32, tones: &[Voiced]) -> Vec<f32> {
        let n = (secs * SR) as usize;
        let mut out = vec![0.0; n];
        for block in out.chunks_mut(BLOCK) {
            r.set_tones(tones.iter().copied());
            r.process(block);
        }
        out
    }

    /// Frequency by zero crossings, interpolated, over a whole steady signal.
    fn frequency(signal: &[f32]) -> f32 {
        let mut crossings = Vec::new();
        for (n, w) in signal.windows(2).enumerate() {
            if w[0] <= 0.0 && w[1] > 0.0 {
                crossings.push(n as f64 + f64::from(w[0] / (w[0] - w[1])));
            }
        }
        let (first, last) = (crossings[0], crossings[crossings.len() - 1]);
        ((crossings.len() - 1) as f64 * f64::from(SR) / (last - first)) as f32
    }

    fn rms_db(signal: &[f32]) -> f32 {
        let p = signal.iter().map(|x| x * x).sum::<f32>() / signal.len() as f32;
        10.0 * p.log10()
    }

    fn tone(id: u32, hz: f32, level_db: f32) -> Voiced {
        Voiced { id, hz, level_db }
    }

    /// The steepest a sine of this peak and frequency can be from one sample to the next.
    fn steepest(peak: f32, hz: f32) -> f32 {
        peak * TAU * hz / SR
    }

    /// A voice sounds its partial at each interval it is given, exactly.
    #[test]
    fn a_voice_sounds_its_partial_at_each_interval() {
        for (semitones, ratio) in [
            (0.0f32, 1.0f32),
            (12.0, 2.0),
            (7.0, 1.498_307),
            (-12.0, 0.5),
        ] {
            let mut r = Resynth::new(SR);
            r.set_intervals(&[(semitones, 1.0)]);
            let out = render(&mut r, 2.0, &[tone(1, 440.0, -20.0)]);
            let found = frequency(&out[SR as usize / 2..]);
            let cents = 1_200.0 * (found / (440.0 * ratio)).log2();
            assert!(
                cents.abs() < 0.05,
                "{semitones} semitones read {found} Hz, {cents} cents"
            );
        }
    }

    /// A voice settles at its partial's level times the interval's gain.
    #[test]
    fn a_voice_stands_at_its_partials_level_times_the_gain() {
        let mut r = Resynth::new(SR);
        r.set_intervals(&[(0.0, 0.5)]);
        let out = render(&mut r, 1.0, &[tone(1, 1_000.0, -12.0)]);
        let db = rms_db(&out[SR as usize / 2..]);
        let want = -12.0 + 20.0 * 0.5f32.log10();
        assert!((db - want).abs() < 0.05, "read {db} dB, not {want}");
    }

    /// A partial that arrives fades in, and one that leaves fades out, with no step.
    ///
    /// No sample-to-sample move is ever steeper than the sine itself can be, which is
    /// what a click would break. A gone partial's voice is then free for another.
    #[test]
    fn a_partial_comes_and_goes_without_a_click() {
        let mut r = Resynth::new(SR);
        // Silence ahead of it, so the step in from nothing is judged too.
        let mut out = vec![0.0];
        out.extend(render(&mut r, 0.3, &[tone(7, 1_937.0, -6.0)]));
        out.extend(render(&mut r, 0.5, &[]));
        let peak = SQRT_2 * 10f32.powf(-6.0 / 20.0);
        let worst = out
            .windows(2)
            .map(|w| (w[1] - w[0]).abs())
            .fold(0.0, f32::max);
        assert!(
            worst <= steepest(peak, 2_000.0) * 1.001,
            "a step of {worst}"
        );
        assert!(out.last().unwrap().abs() < 1e-4, "still sounding");
        assert_eq!(r.voices(), 0, "the voice was not freed");
    }

    /// A gliding partial keeps its phase through every change of frequency.
    #[test]
    fn a_glide_has_no_seam() {
        let mut r = Resynth::new(SR);
        let mut out = Vec::new();
        let mut hz = 500.0f32;
        for _ in 0..400 {
            let mut block = vec![0.0; BLOCK];
            r.set_tones([tone(3, hz, -6.0)]);
            r.process(&mut block);
            out.extend(block);
            hz *= 1.003;
        }
        let peak = SQRT_2 * 10f32.powf(-6.0 / 20.0);
        let settled = &out[SR as usize / 10..];
        let worst = settled
            .windows(2)
            .map(|w| (w[1] - w[0]).abs())
            .fold(0.0, f32::max);
        assert!(
            worst <= steepest(peak, hz) * 1.001,
            "a step of {worst} below {hz} Hz"
        );
    }

    /// An interval over the ceiling is silent rather than folded back to somewhere else.
    #[test]
    fn an_interval_past_the_top_is_silent() {
        let mut r = Resynth::new(SR);
        r.set_intervals(&[(24.0, 1.0)]);
        let out = render(&mut r, 0.5, &[tone(1, 9_000.0, -6.0)]);
        assert!(out.iter().all(|x| x.abs() < 1e-6));
    }

    /// More partials than voices sounds as many as there are voices, in the order given.
    #[test]
    fn more_partials_than_voices_sounds_the_first_ones() {
        let mut r = Resynth::new(SR);
        let many: Vec<Voiced> = (0..MAX_VOICES as u32 + 8)
            .map(|k| tone(k, 200.0 + 50.0 * k as f32, -30.0))
            .collect();
        render(&mut r, 0.1, &many);
        assert_eq!(r.voices(), MAX_VOICES);
        r.reset();
        assert_eq!(r.voices(), 0);
    }

    /// A voice held for a minute is at the level it started at.
    ///
    /// A rotation in single precision walks its magnitude off one by rounding every
    /// sample, which over a held note is a slow swell or fade nobody asked for.
    #[test]
    fn a_held_voice_keeps_its_level_for_a_minute() {
        let mut r = Resynth::new(SR);
        let out = render(&mut r, 60.0, &[tone(1, 3_131.0, -6.0)]);
        let second = SR as usize;
        let early = rms_db(&out[second..2 * second]);
        let late = rms_db(&out[out.len() - second..]);
        assert!((late - early).abs() < 0.01, "{early} dB became {late} dB");
    }

    /// An interval that glides up past the ceiling fades out, with no click and no
    /// constant left behind.
    #[test]
    fn an_interval_gliding_past_the_top_fades_out() {
        let mut r = Resynth::new(SR);
        r.set_intervals(&[(12.0, 1.0)]);
        let mut out = Vec::new();
        let mut hz = 9_000.0f32;
        for _ in 0..600 {
            let mut block = vec![0.0; BLOCK];
            r.set_tones([tone(1, hz, -6.0)]);
            r.process(&mut block);
            out.extend(block);
            hz = (hz * 1.001).min(14_000.0);
        }
        let peak = SQRT_2 * 10f32.powf(-6.0 / 20.0);
        let worst = out
            .windows(2)
            .map(|w| (w[1] - w[0]).abs())
            .fold(0.0, f32::max);
        assert!(
            worst <= steepest(peak, CEILING * SR) * 1.001,
            "a step of {worst}"
        );
        let tail = &out[out.len() - SR as usize / 10..];
        assert!(
            tail.iter().all(|x| x.abs() < 1e-4),
            "still sounding past the top"
        );
    }

    /// Turning an interval up under a held note brings it in without a step.
    ///
    /// The case the per-interval glide exists for: an interval's gain is a control, and a
    /// control moved while a voice sounds must not zipper.
    #[test]
    fn an_interval_turned_up_under_a_held_note_comes_in_without_a_step() {
        let mut r = Resynth::new(SR);
        r.set_intervals(&[(0.0, 1.0), (12.0, 0.0)]);
        let mut out = render(&mut r, 0.3, &[tone(1, 1_013.0, -6.0)]);
        r.set_intervals(&[(0.0, 1.0), (12.0, 1.0)]);
        out.extend(render(&mut r, 0.3, &[tone(1, 1_013.0, -6.0)]));
        let peak = SQRT_2 * 10f32.powf(-6.0 / 20.0);
        let bound = steepest(peak, 1_013.0) + steepest(peak, 2_026.0);
        let worst = out
            .windows(2)
            .map(|w| (w[1] - w[0]).abs())
            .fold(0.0, f32::max);
        // A step to the octave at full level would add up to its whole peak in one sample.
        assert!(worst <= bound * 1.001, "a step of {worst} against {bound}");
        let at_switch = out[(0.3 * SR) as usize + 1] - out[(0.3 * SR) as usize];
        assert!(
            at_switch.abs() < steepest(peak, 1_013.0) * 1.1,
            "{at_switch} at the switch"
        );
    }
}
