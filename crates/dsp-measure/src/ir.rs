//! Impulse-response and noise capture, and WAV output.

use dsp_core::{DenormalGuard, Engine, Routing, StereoProcessor};
use std::path::Path;

/// A captured stereo impulse response.
#[derive(Clone, Debug)]
pub struct Ir {
    pub left: Vec<f32>,
    pub right: Vec<f32>,
    pub sample_rate: f32,
}

impl Ir {
    pub fn len(&self) -> usize {
        self.left.len()
    }

    pub fn is_empty(&self) -> bool {
        self.left.is_empty()
    }

    pub fn duration_secs(&self) -> f32 {
        self.len() as f32 / self.sample_rate
    }

    /// Largest absolute sample across both channels.
    pub fn peak(&self) -> f32 {
        self.left
            .iter()
            .chain(self.right.iter())
            .fold(0.0f32, |m, x| m.max(x.abs()))
    }
}

/// Drive `reverb` with a unit impulse and capture `secs` seconds of output.
///
/// Processing is blocked at `block` samples so the capture exercises the same code path
/// a host would, including any block-boundary behaviour such as block-rate modulation.
pub fn capture_ir<R: StereoProcessor>(
    reverb: &mut R,
    sample_rate: f32,
    secs: f32,
    block: usize,
) -> Ir {
    let len = (secs * sample_rate).ceil() as usize;
    reverb.prepare(sample_rate, block);
    reverb.reset();

    let mut input = vec![0.0f32; len];
    input[0] = 1.0;

    let mut left = Vec::with_capacity(len);
    let mut right = Vec::with_capacity(len);
    let mut out_l = vec![0.0f32; block];
    let mut out_r = vec![0.0f32; block];

    let _guard = DenormalGuard::new();
    for chunk in input.chunks(block) {
        let n = chunk.len();
        reverb.process(chunk, chunk, &mut out_l[..n], &mut out_r[..n]);
        left.extend_from_slice(&out_l[..n]);
        right.extend_from_slice(&out_r[..n]);
    }

    Ir {
        left,
        right,
        sample_rate,
    }
}

/// Write a stereo 32-bit float WAV.
pub fn write_wav(path: impl AsRef<Path>, ir: &Ir) -> Result<(), hound::Error> {
    let spec = hound::WavSpec {
        channels: 2,
        sample_rate: ir.sample_rate as u32,
        bits_per_sample: 32,
        sample_format: hound::SampleFormat::Float,
    };
    let mut writer = hound::WavWriter::create(path, spec)?;
    for (&l, &r) in ir.left.iter().zip(ir.right.iter()) {
        writer.write_sample(l)?;
        writer.write_sample(r)?;
    }
    writer.finalize()
}

/// Read a WAV of any bit depth or channel count into an [`Ir`].
///
/// Mono becomes a pair of identical channels and anything past the second channel is
/// dropped, because every tool here is stereo in and stereo out. Integer formats are
/// scaled by their own full scale, so a 16-bit file and a float file of the same recording
/// read the same.
pub fn read_wav(path: impl AsRef<Path>) -> Result<Ir, hound::Error> {
    let mut reader = hound::WavReader::open(path)?;
    let spec = reader.spec();
    let full = match spec.sample_format {
        hound::SampleFormat::Float => 1.0,
        // 2^(bits-1), which is what an integer sample is a count of.
        hound::SampleFormat::Int => (1u64 << (spec.bits_per_sample - 1)) as f32,
    };
    let samples: Vec<f32> = match spec.sample_format {
        hound::SampleFormat::Float => reader.samples::<f32>().collect::<Result<_, _>>()?,
        hound::SampleFormat::Int => reader
            .samples::<i32>()
            .map(|s| s.map(|v| v as f32 / full))
            .collect::<Result<_, _>>()?,
    };
    let channels = spec.channels.max(1) as usize;
    let mut ir = Ir {
        left: Vec::with_capacity(samples.len() / channels),
        right: Vec::with_capacity(samples.len() / channels),
        sample_rate: spec.sample_rate as f32,
    };
    for frame in samples.chunks(channels) {
        let l = frame.first().copied().unwrap_or(0.0);
        ir.left.push(l);
        ir.right.push(frame.get(1).copied().unwrap_or(l));
    }
    Ok(ir)
}

/// xorshift64*, so a capture is the same burst on every run and between settings.
///
/// Public because a bin that feeds the engine itself, rather than taking a capture, still
/// wants the same burst every other measurement used.
pub struct Rng(pub u64);

impl Rng {
    /// The next sample, in -1 to 1.
    pub fn next_f32(&mut self) -> f32 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        let v = x.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 40;
        v as f32 / (1u32 << 24) as f32 * 2.0 - 1.0
    }
}

/// How loud the burst below is fed, as a peak amplitude.
const BURST_PEAK: f32 = 0.25;

/// The burst every steady-state measurement in this crate is taken over, `secs` of it.
///
/// One sequence at one level, so two settings are compared over the same signal and a
/// figure read against the input is read against a signal the caller can reproduce. A bin
/// that feeds the engine itself, to read the input and the output side by side, takes this
/// rather than seeding its own.
pub fn noise_burst(sample_rate: f32, secs: f32) -> Vec<f32> {
    let len = (secs * sample_rate) as usize;
    let mut rng = Rng(0x9E37_79B9_7F4A_7C15);
    (0..len).map(|_| rng.next_f32() * BURST_PEAK).collect()
}

/// Drive `engine` with `secs` of the same noise in both channels and capture the output.
///
/// An impulse says what a network does to one arrival. Some questions are about what it
/// does to a signal that keeps arriving, anything whose answer is a steady state, such as
/// how wide a detuner opens a summed bus, and those need something to detune for longer
/// than an impulse lasts. The noise is deterministic, so two settings are compared over the
/// same burst and not over two draws.
pub fn capture_noise(
    engine: &mut Engine,
    routing: &Routing,
    sample_rate: f32,
    secs: f32,
    block: usize,
) -> Ir {
    let fed = noise_burst(sample_rate, secs);
    let len = fed.len();

    let (mut left, mut right) = (vec![0.0f32; len], vec![0.0f32; len]);
    let _guard = DenormalGuard::new();
    let mut at = 0;
    while at < len {
        let take = block.min(len - at);
        engine.process(
            routing,
            &fed[at..at + take],
            &fed[at..at + take],
            &mut left[at..at + take],
            &mut right[at..at + take],
        );
        at += take;
    }

    Ir {
        left,
        right,
        sample_rate,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DELAY: usize = 37;

    /// The left late by [`DELAY`] samples and the right at half level and at once.
    #[derive(Default)]
    struct Late {
        held: std::collections::VecDeque<f32>,
    }

    impl StereoProcessor for Late {
        fn prepare(&mut self, _sample_rate: f32, _max_block: usize) {}

        fn reset(&mut self) {
            self.held = vec![0.0; DELAY].into();
        }

        fn process(&mut self, in_l: &[f32], in_r: &[f32], out_l: &mut [f32], out_r: &mut [f32]) {
            for k in 0..in_l.len() {
                self.held.push_back(in_l[k]);
                out_l[k] = self.held.pop_front().unwrap();
                out_r[k] = in_r[k] * 0.5;
            }
        }
    }

    /// Each channel lands where it was put, whatever block the capture runs in.
    ///
    /// A block shorter than the delay, one longer, and one that does not divide the
    /// length, so the last chunk is a partial one.
    #[test]
    fn a_capture_is_the_response_whatever_the_block() {
        for block in [1, 16, 64, 333] {
            let ir = capture_ir(&mut Late::default(), 48_000.0, 0.01, block);
            assert_eq!(ir.len(), 480, "block {block}");
            assert!((ir.duration_secs() - 0.01).abs() < 1e-6);
            assert_eq!(ir.peak(), 1.0);
            for k in 0..ir.len() {
                let left = if k == DELAY { 1.0 } else { 0.0 };
                let right = if k == 0 { 0.5 } else { 0.0 };
                assert_eq!((ir.left[k], ir.right[k]), (left, right), "{block}: {k}");
            }
        }
    }

    /// Same burst every run, centred, and filling the range it is stated to.
    #[test]
    fn the_burst_repeats_and_is_the_uniform_noise_it_says() {
        let burst = noise_burst(48_000.0, 1.0);
        assert_eq!(burst.len(), 48_000);
        assert_eq!(burst, noise_burst(48_000.0, 1.0));

        let n = burst.len() as f32;
        let mean = burst.iter().sum::<f32>() / n;
        let rms = (burst.iter().map(|x| x * x).sum::<f32>() / n).sqrt();
        assert!(mean.abs() < 0.005, "offset {mean}");
        // Uniform noise of peak `p` has an RMS of `p / sqrt(3)`.
        let want = BURST_PEAK / 3f32.sqrt();
        assert!((rms - want).abs() / want < 0.02, "{rms} against {want}");
        assert!(burst.iter().all(|x| x.abs() <= BURST_PEAK));
    }
}
