//! Impulse-response capture and WAV output.

use reverb_core::{DenormalGuard, Reverb};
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
pub fn capture_ir<R: Reverb>(reverb: &mut R, sample_rate: f32, secs: f32, block: usize) -> Ir {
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
