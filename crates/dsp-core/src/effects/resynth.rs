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
//!
//! Each interval has a pan. Played in stereo against the input it came from, each voice
//! also reads where its own partial sits: one more rotation at the partial's frequency,
//! multiplied into each side and smoothed, is a lock-in amplifier that reports the
//! partial's level on the left and on the right. That costs a few multiplies a voice a
//! sample and needs no second analysis, so the detector goes on listening to the sum. The
//! voice starts from that angle and its pan moves it from there.

use core::f32::consts::{FRAC_PI_2, FRAC_PI_4, SQRT_2, TAU};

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

/// How long a voice's reading of where its partial sits looks back, in seconds.
///
/// A one-pole this long passes the partial's own line and lets a neighbour 20 Hz away
/// through at a sixth of its level, which pulls the reading only part way towards the
/// neighbour's side. Shorter would follow a partial moving across the image sooner and
/// hear its neighbours more.
pub const IMAGE_SECS: f32 = 0.05;

/// Added to both sides of a reading before its angle is taken, so a voice with nothing
/// read yet sits in the centre rather than hard left.
const UNREAD: f32 = 1e-9;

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
    /// Oscillator state and step per interval, as (cos, sin), and each interval's gain on
    /// the left and right with its pan folded in, now, and its gain wanted. The gains glide
    /// like the amplitude does, so an interval crossing the ceiling fades out rather than
    /// stopping, and a pan moves rather than jumps.
    z: [(f32, f32); MAX_INTERVALS],
    w: [(f32, f32); MAX_INTERVALS],
    gain: [(f32, f32); MAX_INTERVALS],
    wanted: [f32; MAX_INTERVALS],
    /// The lock-in: a rotation at the partial's own frequency, its step, and the partial's
    /// smoothed (cos, sin) components on the left and on the right.
    q: (f32, f32),
    u: (f32, f32),
    left: (f32, f32),
    right: (f32, f32),
}

impl Voice {
    /// Where the partial sits, from hard left at zero to hard right at a quarter turn.
    fn angle(&self) -> f32 {
        let l = self.left.0.hypot(self.left.1) + UNREAD;
        let r = self.right.0.hypot(self.right.1) + UNREAD;
        r.atan2(l)
    }
}

/// The left and right gains for a voice whose partial sits at `angle`, moved by `pan`.
///
/// Constant power as the pan moves, and scaled so each side matches what the partial
/// itself carries there: the partial's level is read off the mean of the two sides, which
/// is half of a partial that is all on one. A centred partial left in the centre comes out
/// at one on each side, which is what the mono path gives.
fn pan_gains(angle: f32, pan: f32) -> (f32, f32) {
    let to = (angle + pan * FRAC_PI_4).clamp(0.0, FRAC_PI_2);
    let (sin, cos) = to.sin_cos();
    let (s0, c0) = angle.sin_cos();
    let scale = 2.0 / (c0 + s0);
    (scale * cos, scale * sin)
}

/// A bank of sine voices, one per partial, each at the same set of intervals.
#[derive(Clone, Debug)]
pub struct Resynth {
    sample_rate: f32,
    voices: [Voice; MAX_VOICES],
    ratios: [f32; MAX_INTERVALS],
    gains: [f32; MAX_INTERVALS],
    pans: [f32; MAX_INTERVALS],
    intervals: usize,
    glide: f32,
    image: f32,
}

impl Resynth {
    /// Sounds each partial at unison and nothing else until told otherwise.
    pub fn new(sample_rate: f32) -> Self {
        let mut r = Self {
            sample_rate,
            voices: [Voice::default(); MAX_VOICES],
            ratios: [1.0; MAX_INTERVALS],
            gains: [0.0; MAX_INTERVALS],
            pans: [0.0; MAX_INTERVALS],
            intervals: 0,
            glide: 0.0,
            image: 0.0,
        };
        r.set_intervals(&[(0.0, 1.0)]);
        r.prepare(sample_rate);
        r
    }

    pub fn prepare(&mut self, sample_rate: f32) {
        self.sample_rate = sample_rate.max(1.0);
        self.glide = coefficient(GLIDE_SECS, self.sample_rate);
        self.image = coefficient(IMAGE_SECS, self.sample_rate);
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

    /// Each interval's pan, in the order [`Resynth::set_intervals`] took them: -1 moves it
    /// a quarter turn left of where its partial sits, 1 a quarter turn right.
    ///
    /// From the centre, -1 and 1 are hard left and hard right. Past [`MAX_INTERVALS`] the
    /// rest are ignored. Heard only by [`Resynth::process_stereo`], gliding.
    pub fn set_pans(&mut self, pans: &[f32]) {
        for (slot, &pan) in self.pans.iter_mut().zip(pans) {
            *slot = pan.clamp(-1.0, 1.0);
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
                    // The amplitude does the fading in, so the intervals start where they
                    // are wanted rather than gliding in on top of it, placed as if the
                    // partial were in the centre until a reading says otherwise.
                    let gain = core::array::from_fn(|k| {
                        let (l, r) = pan_gains(FRAC_PI_4, self.pans[k]);
                        (self.gains[k] * l, self.gains[k] * r)
                    });
                    self.voices[i] = Voice {
                        id: t.id,
                        busy: true,
                        z: [(1.0, 0.0); MAX_INTERVALS],
                        w: [(1.0, 0.0); MAX_INTERVALS],
                        gain,
                        q: (1.0, 0.0),
                        u: (1.0, 0.0),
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
            let (s, c) = (TAU * v.hz.min(ceiling) / self.sample_rate).sin_cos();
            v.u = (c, s);
            let (qr, qi) = v.q;
            let m = (qr * qr + qi * qi).sqrt().max(f32::MIN_POSITIVE);
            v.q = (qr / m, qi / m);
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
    ///
    /// One side has nowhere to pan to, so every interval is heard at its gain alone.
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
                    let g = &mut v.gain[i].0;
                    *g += (v.wanted[i] - *g) * self.glide;
                    sum += *g * v.z[i].1;
                }
                *y += v.amp * sum;
            }
            for g in &mut v.gain {
                g.1 = g.0;
            }
            if !v.held && v.amp < SILENT {
                v.busy = false;
            }
        }
    }

    /// Read one block of the two sides the partials were read from, so each voice knows
    /// where its own partial sits in them.
    ///
    /// Called with every block of that signal, in order, so each voice's reading rotation
    /// stays in step with it. Heard by [`Resynth::process_stereo`] when asked to place.
    pub fn listen(&mut self, left: &[f32], right: &[f32]) {
        let k = self.image;
        for v in &mut self.voices {
            if !v.busy {
                continue;
            }
            for (&xl, &xr) in left.iter().zip(right) {
                let (qr, qi) = v.q;
                let (ur, ui) = v.u;
                v.q = (qr * ur - qi * ui, qr * ui + qi * ur);
                v.left.0 += (xl * v.q.0 - v.left.0) * k;
                v.left.1 += (xl * v.q.1 - v.left.1) * k;
                v.right.0 += (xr * v.q.0 - v.right.0) * k;
                v.right.1 += (xr * v.q.1 - v.right.1) * k;
            }
        }
    }

    /// Write one block of the voices into `left` and `right`, each interval at its pan.
    ///
    /// With `placed`, each voice starts from where [`Resynth::listen`] last heard its
    /// partial sit. Without, every voice starts from the centre. As long as the shorter of
    /// `left` and `right`.
    pub fn process_stereo(&mut self, placed: bool, left: &mut [f32], right: &mut [f32]) {
        let n = left.len().min(right.len());
        let (left, right) = (&mut left[..n], &mut right[..n]);
        left.fill(0.0);
        right.fill(0.0);
        for v in &mut self.voices {
            if !v.busy {
                continue;
            }
            // A block or so late, which against a reading that looks back fifty
            // milliseconds is nothing.
            let angle = if placed { v.angle() } else { FRAC_PI_4 };
            let mut target = [(0.0, 0.0); MAX_INTERVALS];
            for (i, t) in target.iter_mut().enumerate().take(self.intervals) {
                let (l, r) = pan_gains(angle, self.pans[i]);
                *t = (v.wanted[i] * l, v.wanted[i] * r);
            }
            for (yl, yr) in left.iter_mut().zip(right.iter_mut()) {
                v.amp += (v.target - v.amp) * self.glide;
                let (mut sl, mut sr) = (0.0, 0.0);
                for i in 0..self.intervals {
                    let (zr, zi) = v.z[i];
                    let (wr, wi) = v.w[i];
                    v.z[i] = (zr * wr - zi * wi, zr * wi + zi * wr);
                    let (gl, gr) = &mut v.gain[i];
                    *gl += (target[i].0 - *gl) * self.glide;
                    *gr += (target[i].1 - *gr) * self.glide;
                    sl += *gl * v.z[i].1;
                    sr += *gr * v.z[i].1;
                }
                *yl += v.amp * sl;
                *yr += v.amp * sr;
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

    /// Render in stereo, listening to `image`, a function of the sample index giving both
    /// sides, and placing each voice from what was heard if `placed`.
    fn render_stereo(
        r: &mut Resynth,
        secs: f32,
        tones: &[Voiced],
        image: Option<&dyn Fn(usize) -> (f32, f32)>,
        placed: bool,
    ) -> (Vec<f32>, Vec<f32>) {
        let n = (secs * SR) as usize;
        let (mut left, mut right) = (vec![0.0; n], vec![0.0; n]);
        let (mut il, mut ir) = (vec![0.0; BLOCK], vec![0.0; BLOCK]);
        let mut start = 0;
        for (l, rt) in left.chunks_mut(BLOCK).zip(right.chunks_mut(BLOCK)) {
            r.set_tones(tones.iter().copied());
            let m = l.len();
            r.process_stereo(placed, l, rt);
            if let Some(f) = image {
                for k in 0..m {
                    (il[k], ir[k]) = f(start + k);
                }
                r.listen(&il[..m], &ir[..m]);
            }
            start += m;
        }
        (left, right)
    }

    fn sine(hz: f32, peak: f32) -> impl Fn(usize) -> f32 {
        move |n| peak * (TAU * hz * n as f32 / SR).sin()
    }

    /// With no image, a centred interval is the mono path on each side, and a pan of one
    /// puts it all on that side at the power of both.
    #[test]
    fn a_pan_moves_an_interval_from_the_centre_at_constant_power() {
        let partial = [tone(1, 700.0, -12.0)];
        let mut mono = Resynth::new(SR);
        let reference = rms_db(&render(&mut mono, 1.0, &partial)[SR as usize / 2..]);
        for (pan, want_l, want_r) in [
            (0.0, reference, reference),
            (-1.0, reference + 3.01, f32::NEG_INFINITY),
            (1.0, f32::NEG_INFINITY, reference + 3.01),
            (
                0.5,
                reference + 20.0 * (SQRT_2 * 0.382_683).log10(),
                reference + 20.0 * (SQRT_2 * 0.923_88).log10(),
            ),
        ] {
            let mut r = Resynth::new(SR);
            r.set_pans(&[pan]);
            let (l, rt) = render_stereo(&mut r, 1.0, &partial, None, false);
            let half = SR as usize / 2;
            for (side, got, want) in [
                ("left", rms_db(&l[half..]), want_l),
                ("right", rms_db(&rt[half..]), want_r),
            ] {
                let ok = if want.is_finite() {
                    (got - want).abs() < 0.05
                } else {
                    got < reference - 100.0
                };
                assert!(ok, "pan {pan}: {side} read {got} dB, not {want}");
            }
        }
    }

    /// In stereo, each voice sits where its own partial does, read against its neighbour.
    ///
    /// Two partials 100 Hz apart, one hard left and one at two thirds right, each handed
    /// over at the level of the mean of the sides, as a detector listening to the sum
    /// reads it. Each voice comes out on each side at the level its partial has there.
    #[test]
    fn a_voice_sits_where_its_partial_does_in_the_image() {
        let (a, b) = (sine(1_000.0, 0.5), sine(1_100.0, 0.5));
        let (gl, gr) = (1.0f32 / 3.0, 2.0f32 / 3.0);
        let image = |n: usize| (a(n) + gl * b(n), gr * b(n));
        // The mean of the sides, in dB RMS, for a sine of 0.5 peak and the given shares.
        let mean = |share: f32| 20.0 * (0.5 * share * 0.5 / SQRT_2).log10();
        let tones = [tone(1, 1_000.0, mean(1.0)), tone(2, 1_100.0, mean(1.0))];
        let mut r = Resynth::new(SR);
        let (l, rt) = render_stereo(&mut r, 2.0, &tones, Some(&image), true);
        let tail = SR as usize;
        // Separate the two voices on each side by correlating against each frequency.
        let level = |x: &[f32], hz: f32| {
            let (mut c, mut s) = (0.0f64, 0.0f64);
            for (k, &y) in x.iter().enumerate() {
                let p = f64::from(TAU) * f64::from(hz) * (tail + k) as f64 / f64::from(SR);
                c += f64::from(y) * p.cos();
                s += f64::from(y) * p.sin();
            }
            (2.0 * c.hypot(s) / x.len() as f64) as f32
        };
        for (side, x, want_a, want_b) in [
            ("left", &l[tail..], 0.5, 0.5 * gl),
            ("right", &rt[tail..], 0.0, 0.5 * gr),
        ] {
            let (got_a, got_b) = (level(x, 1_000.0), level(x, 1_100.0));
            assert!(
                (got_a - want_a).abs() < 0.02,
                "{side}: the hard-left voice read {got_a}, not {want_a}"
            );
            assert!(
                (got_b - want_b).abs() < 0.02,
                "{side}: the right voice read {got_b}, not {want_b}"
            );
        }
    }

    /// A voice heard hard left is placed there only when asked to place; otherwise it is
    /// in the centre, whatever was heard.
    #[test]
    fn a_voice_not_asked_to_place_is_in_the_centre() {
        let a = sine(1_000.0, 0.5);
        let image = |n: usize| (a(n), 0.0);
        let tones = [tone(1, 1_000.0, -20.0)];
        let mut r = Resynth::new(SR);
        let (l, rt) = render_stereo(&mut r, 1.0, &tones, Some(&image), true);
        let half = SR as usize / 2;
        assert!(
            rms_db(&rt[half..]) < -100.0,
            "read as hard left with the image"
        );
        let mut r = Resynth::new(SR);
        let (l2, r2) = render_stereo(&mut r, 1.0, &tones, Some(&image), false);
        let (dl, dr) = (rms_db(&l2[half..]), rms_db(&r2[half..]));
        assert!(
            (dl - dr).abs() < 0.01 && (dl + 20.0).abs() < 0.05,
            "{dl} and {dr} dB"
        );
        assert!(rms_db(&l[half..]) > dl + 5.0);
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
