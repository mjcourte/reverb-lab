//! The block contract a tool drives a stereo processor through.

/// Stereo in, stereo out, a block at a time.
///
/// `process` is the real-time entry point and must not allocate. Buffers may alias
/// nothing: input and output slices are distinct and all four have equal length.
pub trait StereoProcessor {
    /// Allocate for the given sample rate and maximum block size. Not real-time safe.
    fn prepare(&mut self, sample_rate: f32, max_block: usize);

    /// Clear all internal state without reallocating. Real-time safe.
    fn reset(&mut self);

    /// Process one block. All four slices must have the same length.
    fn process(&mut self, in_l: &[f32], in_r: &[f32], out_l: &mut [f32], out_r: &mut [f32]);
}
