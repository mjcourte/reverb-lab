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
