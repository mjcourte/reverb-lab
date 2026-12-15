//! Power-of-two ring buffer delay line.
//!
//! Capacity is rounded up to a power of two so index wrapping is a single `AND`; `%` on
//! a runtime value costs tens of cycles and would sit in the innermost loop.
//!
//! Block methods are the fast path. Because every delay in a reverb is much longer than
//! an audio block, a block-length read never overlaps its own write, so reads and writes
//! become at most two contiguous `copy_from_slice` calls each and the wrap test leaves
//! the per-sample loop entirely.
//!
//! [`ModMapping`] and [`swept_position`] live here rather than with any one modulator:
//! how a sweep lands on a delay time is a property of the time, and the stereo delay and
//! the network both need it.

/// How a modulator's output lands on a delay time.
///
/// A choice and not a position on an axis, for [`crate::controls::character::Flavour`]'s
/// reason: the two differ in kind. A digital delay modulates where it reads from, so the
/// sweep is added to the time. A bucket brigade cannot do that — it has no read pointer,
/// only a clock — so its sweep is applied to the clock, and the time is whatever that
/// implies. The midpoint of a line between them is not a third device.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ModMapping {
    /// The sweep is added to the delay time. What every modulator here did before there
    /// was a choice, and the default so that none of them moved.
    #[default]
    Linear,
    /// The sweep is applied to the clock, and the delay time is its reciprocal.
    Clock,
}

/// The widest fractional clock swing [`ModMapping::Clock`] will accept.
///
/// The reciprocal's upper excursion runs away as the swing approaches the whole clock —
/// at a swing of one the delay is unbounded — and what the read clamp would make of that
/// is a sweep flattened against the end of the line rather than a glide. Bounded here so
/// the mapping cannot produce one, which leaves the depth control free to be bounded for
/// musical reasons instead of arithmetic ones.
pub const CLOCK_SWING_CEILING: f32 = 0.95;

/// Where a sweep of `m` in `-1..=1` puts the read pointer, in samples.
///
/// A free function because the mapping is the whole of the difference between a digital
/// chorus and a bucket-brigade one, and a claim that size should be checkable without
/// building a delay around it.
///
/// For [`ModMapping::Clock`] the delay is `tau = N / 2 f_clock`, so a clock at
/// `f(1 - delta m)` gives `tau / (1 - delta m)`: **a symmetric swing of the clock is an
/// asymmetric swing of the time**, longer on the long side than it is short on the short
/// one. That asymmetry is not a shape and not a skew — it is what the reciprocal does —
/// and it is the reason `delta` is the depth as a *fraction of the base time*. The sign is
/// chosen so a rising sweep lengthens the delay in both mappings, which is what keeps the
/// stereo phase control meaning the same thing in either.
#[inline(always)]
pub fn swept_position(mapping: ModMapping, base: f32, depth: f32, m: f32) -> f32 {
    match mapping {
        ModMapping::Linear => base + depth * m,
        ModMapping::Clock => {
            let delta = (depth / base.max(1e-6)).min(CLOCK_SWING_CEILING);
            base / (1.0 - delta * m)
        }
    }
}

/// A mono delay line with a power-of-two backing buffer.
#[derive(Clone, Debug)]
pub struct DelayLine {
    buf: Vec<f32>,
    mask: usize,
    /// Index the next sample will be written to.
    write: usize,
}

impl DelayLine {
    /// Create a line able to hold at least `max_delay` samples of history.
    pub fn new(max_delay: usize) -> Self {
        let cap = (max_delay + 1).next_power_of_two().max(2);
        Self {
            buf: vec![0.0; cap],
            mask: cap - 1,
            write: 0,
        }
    }

    /// Backing buffer length in samples (a power of two, >= requested max delay + 1).
    #[inline]
    pub fn capacity(&self) -> usize {
        self.buf.len()
    }

    /// Maximum usable delay in samples.
    #[inline]
    pub fn max_delay(&self) -> usize {
        self.buf.len() - 1
    }

    /// Zero the history. Does not reallocate.
    pub fn clear(&mut self) {
        self.buf.fill(0.0);
        self.write = 0;
    }

    /// Push one sample and advance.
    #[inline(always)]
    pub fn write(&mut self, x: f32) {
        // SAFETY-free: `write` is always masked, so the index is in bounds. The bounds
        // check survives here; it is cheap relative to the cache miss and this is the
        // clarity path, not the block path.
        self.buf[self.write] = x;
        self.write = (self.write + 1) & self.mask;
    }

    /// Sample written `delay` calls to [`write`](Self::write) ago. `delay == 1` is the
    /// most recently written sample; `delay == 0` reads the slot about to be overwritten.
    #[inline(always)]
    pub fn tap(&self, delay: usize) -> f32 {
        debug_assert!(delay <= self.max_delay());
        self.buf[self.write.wrapping_sub(delay) & self.mask]
    }

    /// Fractionally delayed tap with linear interpolation.
    ///
    /// Linear interpolation imposes a mild comb-shaped lowpass whose error moves with the
    /// fractional part, which is exactly why it is acceptable for slow, shallow
    /// modulation and not for static fractional delays (use an allpass there) or deep
    /// modulation (use Lagrange).
    #[inline(always)]
    pub fn tap_lerp(&self, delay: f32) -> f32 {
        let i = delay.floor();
        let frac = delay - i;
        let i = i as usize;
        let a = self.tap(i);
        let b = self.tap(i + 1);
        a + (b - a) * frac
    }

    /// Fractionally delayed tap with 4-point cubic (Catmull-Rom) interpolation.
    ///
    /// Use this, not [`tap_lerp`](Self::tap_lerp), wherever the delay is swept and the
    /// result is summed with the dry signal — i.e. flanging and chorus. Linear
    /// interpolation's fractional-delay filter is `(1-f) + f*z^-1`, whose gain at
    /// Nyquist is `1-2f`: unity at `f = 0` and a complete null at `f = 0.5`. Sweeping the
    /// fraction therefore sweeps the high end in and out, which in a reverb is buried and
    /// in a flanger is an audible level pump locked to the LFO.
    ///
    /// The half-sample kernel here is `[-1/16, 9/16, 9/16, -1/16]`, which loses 0.8 % at
    /// 6 kHz / 48 kHz against linear's 7.6 %. It is exact at integer delays.
    ///
    /// Requires `2 <= delay <= max_delay - 2` so the four taps are in range.
    #[inline(always)]
    pub fn tap_cubic(&self, delay: f32) -> f32 {
        debug_assert!(delay >= 2.0 && delay <= self.max_delay() as f32 - 2.0);
        let i = delay.floor();
        let f = delay - i;
        let i = i as usize;
        // y0..y3 are consecutive taps with increasing delay; f interpolates y1 -> y2.
        let y0 = self.tap(i - 1);
        let y1 = self.tap(i);
        let y2 = self.tap(i + 1);
        let y3 = self.tap(i + 2);
        let c0 = y1;
        let c1 = 0.5 * (y2 - y0);
        let c2 = y0 - 2.5 * y1 + 2.0 * y2 - 0.5 * y3;
        let c3 = 1.5 * (y1 - y2) + 0.5 * (y3 - y0);
        ((c3 * f + c2) * f + c1) * f + c0
    }
    /// Copy `out.len()` consecutive samples into `out`, oldest first, starting from
    /// `delay` samples ago.
    ///
    /// Requires `delay >= out.len()`, which holds for every reverb delay against any
    /// sane block size, and guarantees the read never touches a slot this block writes.
    pub fn read_block(&self, delay: usize, out: &mut [f32]) {
        let n = out.len();
        debug_assert!(delay >= n, "block read would overlap the write head");
        debug_assert!(delay <= self.max_delay());
        let start = self.write.wrapping_sub(delay) & self.mask;
        let first = n.min(self.buf.len() - start);
        out[..first].copy_from_slice(&self.buf[start..start + first]);
        if first < n {
            out[first..].copy_from_slice(&self.buf[..n - first]);
        }
    }

    /// Append a block and advance the write head by `src.len()`.
    pub fn write_block(&mut self, src: &[f32]) {
        let n = src.len();
        debug_assert!(n <= self.buf.len());
        let first = n.min(self.buf.len() - self.write);
        self.buf[self.write..self.write + first].copy_from_slice(&src[..first]);
        if first < n {
            self.buf[..n - first].copy_from_slice(&src[first..]);
        }
        self.write = (self.write + n) & self.mask;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn capacity_rounds_up() {
        let d = DelayLine::new(1000);
        assert_eq!(d.capacity(), 1024);
        assert_eq!(d.max_delay(), 1023);
    }

    #[test]
    fn tap_indexes_history() {
        let mut d = DelayLine::new(16);
        for i in 1..=8 {
            d.write(i as f32);
        }
        assert_eq!(d.tap(1), 8.0);
        assert_eq!(d.tap(8), 1.0);
    }

    #[test]
    fn lerp_sits_between_taps() {
        let mut d = DelayLine::new(16);
        d.write(0.0);
        d.write(10.0);
        d.write(20.0);
        // tap(1) == 20, tap(2) == 10, so delay 1.5 is the midpoint.
        assert!((d.tap_lerp(1.5) - 15.0).abs() < 1e-6);
    }

    #[test]
    fn block_io_matches_scalar_io_across_wrap() {
        let delay = 67;
        let block = 16;
        let mut scalar = DelayLine::new(delay + block);
        let mut blocked = scalar.clone();
        let signal: Vec<f32> = (0..1000).map(|i| (i as f32 * 0.31).sin()).collect();

        let mut from_scalar = Vec::new();
        let mut from_block = Vec::new();
        let mut scratch = vec![0.0; block];

        for chunk in signal.chunks(block) {
            // The blocked path reads the whole chunk up front, then writes it.
            blocked.read_block(delay, &mut scratch[..chunk.len()]);
            from_block.extend_from_slice(&scratch[..chunk.len()]);
            blocked.write_block(chunk);

            for &x in chunk {
                from_scalar.push(scalar.tap(delay));
                scalar.write(x);
            }
        }
        assert_eq!(from_scalar, from_block);
    }

    /// Cubic interpolation must be far flatter than linear at high frequencies, because
    /// that error becomes an LFO-rate level pump in a flanger.
    #[test]
    fn cubic_beats_linear_at_high_frequency() {
        let fs = 48_000.0f32;
        let freq = 6_000.0f32;
        let delay = 64.5f32; // half-sample fraction, where linear is at its worst
        let mut d = DelayLine::new(256);
        let (mut sq_lin, mut sq_cub, mut count) = (0.0f64, 0.0f64, 0u32);

        // Compare against the ideal delayed sine, not against unity: the sample grid of
        // a half-sample-shifted sine never reaches its own peak, so comparing peaks
        // would measure the grid rather than the interpolator.
        let phase = std::f32::consts::TAU * freq / fs;
        for i in 0..4_000 {
            // Tap before writing, as the FDN and StereoDelay loops do, so `tap(d)` is
            // the sample from exactly `d` samples ago.
            if i > 200 {
                let ideal = (phase * (i as f32 - delay)).sin();
                sq_lin += (d.tap_lerp(delay) - ideal).powi(2) as f64;
                sq_cub += (d.tap_cubic(delay) - ideal).powi(2) as f64;
                count += 1;
            }
            d.write((phase * i as f32).sin());
        }
        let rms_lin = (sq_lin / count as f64).sqrt();
        let rms_cub = (sq_cub / count as f64).sqrt();
        assert!(rms_lin > 0.03, "linear error unexpectedly small: {rms_lin}");
        assert!(rms_cub < 0.015, "cubic error too large: {rms_cub}");
        assert!(
            rms_cub * 3.0 < rms_lin,
            "cubic {rms_cub} vs linear {rms_lin}"
        );
    }

    #[test]
    fn cubic_is_exact_at_integer_delays() {
        let mut d = DelayLine::new(64);
        for i in 1..=20 {
            d.write(i as f32 * 0.37);
        }
        for delay in 2..=18 {
            assert!(
                (d.tap_cubic(delay as f32) - d.tap(delay)).abs() < 1e-6,
                "mismatch at {delay}"
            );
        }
    }

    /// The linear mapping is the arithmetic the delay always did, so no patch moves.
    #[test]
    fn the_linear_mapping_is_the_sum_it_always_was() {
        for base in [48.0f32, 672.0, 4800.0] {
            for depth in [0.0f32, 12.0, 240.0] {
                for step in -8..=8 {
                    let m = step as f32 / 8.0;
                    assert_eq!(
                        swept_position(ModMapping::Linear, base, depth, m),
                        base + depth * m,
                        "base {base}, depth {depth}, m {m}"
                    );
                }
            }
        }
    }

    /// Both mappings agree at the centre of the sweep, which is what lets the time knob
    /// go on meaning the delay time when the mapping changes under it.
    #[test]
    fn the_two_mappings_agree_at_the_centre() {
        for base in [48.0f32, 672.0, 4800.0] {
            for depth in [0.0f32, 12.0, 240.0] {
                assert_eq!(
                    swept_position(ModMapping::Clock, base, depth, 0.0),
                    swept_position(ModMapping::Linear, base, depth, 0.0),
                    "base {base}, depth {depth}"
                );
            }
        }
    }

    /// The claim the clock mapping exists for: a symmetric swing of the clock is an
    /// asymmetric swing of the time, and by the amount the reciprocal implies rather than
    /// by an amount somebody chose.
    ///
    /// Checked against the closed form at a chorus-ish depth, and then shown to grow with
    /// the depth, because a mapping whose asymmetry did not depend on how hard it was
    /// driven would be a skew control wearing a physical name.
    #[test]
    fn the_clock_mapping_reaches_further_out_than_in() {
        let base = 672.0f32; // 14 ms at 48 kHz
        let asymmetry = |depth: f32| {
            let out = swept_position(ModMapping::Clock, base, depth, 1.0) - base;
            let back = base - swept_position(ModMapping::Clock, base, depth, -1.0);
            out / back
        };

        // delta = depth/base, so the excursions are base*delta/(1-delta) and
        // base*delta/(1+delta), whose ratio is (1+delta)/(1-delta).
        let depth = 0.11 * base;
        let delta = 0.11f32;
        let expected = (1.0 + delta) / (1.0 - delta);
        assert!(
            (asymmetry(depth) - expected).abs() < 1e-3,
            "at a swing of {delta} the ratio is {}, and the reciprocal says {expected}",
            asymmetry(depth)
        );

        // Driven harder, it leans harder. A linear mapping is flat at one here.
        assert!(asymmetry(0.4 * base) > asymmetry(0.11 * base));
        assert!(asymmetry(0.04 * base) < asymmetry(0.11 * base));
        for depth in [0.0f32, 0.1 * base, 0.5 * base] {
            let out = swept_position(ModMapping::Linear, base, depth, 1.0) - base;
            let back = base - swept_position(ModMapping::Linear, base, depth, -1.0);
            assert_eq!(out, back, "the linear mapping leaned at depth {depth}");
        }
    }

    /// No setting of a control may ask the mapping for a position that is not a position.
    /// The reciprocal has a pole, and the only thing standing between a depth knob and it
    /// is `CLOCK_SWING_CEILING`.
    #[test]
    fn the_clock_mapping_has_no_pole_a_control_can_reach() {
        for base in [4.0f32, 48.0, 672.0, 48_000.0] {
            for depth_mult in [0.0f32, 0.5, 1.0, 2.0, 50.0] {
                for step in -16..=16 {
                    let m = step as f32 / 16.0;
                    let p = swept_position(ModMapping::Clock, base, depth_mult * base, m);
                    assert!(
                        p.is_finite() && p > 0.0,
                        "base {base}, depth {}x, m {m} gives {p}",
                        depth_mult
                    );
                }
            }
        }
        // Even a base of zero, which `prepare` should never hand it, stays finite.
        assert!(swept_position(ModMapping::Clock, 0.0, 1.0, 1.0).is_finite());
    }
}
