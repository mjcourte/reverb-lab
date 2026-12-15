//! Amplitude modulation of the signal entering the effects.
//!
//! The one place in the chain nothing modulated: every other modulator here moves a delay
//! time, which changes pitch, and this one moves a gain, which does not. A single delay
//! line at full mix becomes a tremolo'd slap; a long tail fed through it pumps at the
//! input rather than in the tail, which is a different sound from modulating the tail and
//! is the reason this is worth having as its own block (S5).
//!
//! The gain never exceeds unity. Tremolo that swings above 1 is a gain stage with a wobble
//! on it, and it clips the stage after it at settings that look like they only changed the
//! depth; peak-normalised is the convention on every desk this follows.
//!
//! **The gain is ramped across the block, not held for it.** The rest of this crate holds
//! modulation offsets for a block on purpose — at a sample or two of delay depth and
//! sub-hertz rates the per-block step is below the interpolator's noise floor
//! ([`crate::fdn::network`] says so where it does it). That argument does not transfer to an
//! amplitude control: at full depth and a few hertz the LFO moves a few per cent of full
//! scale across one block, and a few per cent of gain applied as a step at the block edge
//! is an audible click. R19 is the ticket about exactly that class of fault.

//! **A harmonic tremolo is this one with a second offset, not a second effect.** The
//! Brownface circuit splits the signal in two, modulates each half against the other and
//! puts them back together: what moves is the balance between the bands rather than the
//! level, so it is heard as a sweep in tone where this is heard as a pulse in loudness.
//! That is one structure away from plain tremolo and not two â the split is a
//! *complementary* pair, `hp = x - lp`, so the halves sum back to the signal exactly and
//! a band offset of zero is the plain tremolo it was, bit for bit, at any crossover.
//! [`Tremolo::set_band_phase`] is the axis and the two named effects are its ends, which
//! is ADR-0029's shape and the reason there is no mode switch here.
//!
//! The real circuit's two filters are *not* exactly complementary, and the phase error
//! between them is part of what it sounds like. Exact reconstruction is chosen over that,
//! because it is what makes the zero end provable rather than merely quiet.
//!
//! **The oscillator is the whole oscillator.** Shape, skew, bias and jitter all reach it,
//! because [`Lfo`] is one component and a tremolo that offered three waveforms where the
//! delay sweeps offer an axis would be the same control with less of it. What the four
//! mean here is amplitude rather than delay, which changes what they sound like and not
//! what they are: ADR-0029's argument for an axis is about the control, not about the
//! quantity on the end of it.

use crate::primitives::filter::OnePoleLp;
use crate::primitives::lfo::{Lfo, LfoShape};

/// Fastest rate the control offers. Past this a tremolo stops being an amplitude envelope
/// and starts adding sidebands, which is ring modulation and a different block.
pub const MAX_RATE_HZ: f32 = 20.0;

/// Where the two bands divide by default, in hertz.
///
/// The Brownface circuit lands between six hundred and a kilohertz depending on which
/// values were in the bin that week. Low enough that the bass is genuinely one band and
/// not a corner of the other.
pub const DEFAULT_CROSSOVER_HZ: f32 = 800.0;

/// An LFO on the signal's gain, stereo-linked except for a phase offset.
#[derive(Clone, Debug)]
pub struct Tremolo {
    lfo: Lfo,
    depth: f32,
    stereo_phase_turns: f32,
    /// Offset between the two bands, in turns. Zero is one band and no filter runs.
    band_phase_turns: f32,
    crossover_hz: f32,
    /// The low half, per channel. The high half is the signal minus it, which is what
    /// makes the pair sum back to the signal and the zero end exact.
    low: [OnePoleLp; 2],
    rate_hz: f32,
    sample_rate: f32,
}

impl Tremolo {
    pub fn new(sample_rate: f32) -> Self {
        Self {
            lfo: Lfo::new(4.0, sample_rate),
            depth: 0.0,
            stereo_phase_turns: 0.0,
            band_phase_turns: 0.0,
            crossover_hz: DEFAULT_CROSSOVER_HZ,
            low: [OnePoleLp::new(DEFAULT_CROSSOVER_HZ, sample_rate); 2],
            rate_hz: 4.0,
            sample_rate,
        }
    }

    pub fn prepare(&mut self, sample_rate: f32) {
        self.sample_rate = sample_rate;
        self.lfo.set_rate(self.rate_hz, sample_rate);
        for f in &mut self.low {
            f.set_cutoff(self.crossover_hz, sample_rate);
        }
    }

    pub fn reset(&mut self) {
        self.lfo.reset();
        for f in &mut self.low {
            f.reset();
        }
    }

    /// How far the gain falls at the bottom of the cycle, as a fraction. At 1 the signal
    /// reaches silence; at 0 nothing happens and [`Self::process_in_place`] is a no-op.
    pub fn set_depth(&mut self, depth: f32) {
        self.depth = depth.clamp(0.0, 1.0);
    }

    pub fn depth(&self) -> f32 {
        self.depth
    }

    pub fn set_rate(&mut self, rate_hz: f32) {
        self.rate_hz = rate_hz.clamp(0.0, MAX_RATE_HZ);
        self.lfo.set_rate(self.rate_hz, self.sample_rate);
    }

    pub fn rate(&self) -> f32 {
        self.rate_hz
    }

    /// Stand on one of the three named shapes. Exactly [`Self::set_shape_axis`] at its
    /// position.
    pub fn set_shape(&mut self, shape: LfoShape) {
        self.lfo.set_shape(shape);
    }

    /// Move along the shape axis: `-1` triangle, `0` sine, `+1` square.
    pub fn set_shape_axis(&mut self, position: f32) {
        self.lfo.set_shape_axis(position);
    }

    pub fn shape_axis(&self) -> f32 {
        self.lfo.shape_axis()
    }

    /// How asymmetric the cycle is, `-1` to `1`.
    ///
    /// On a delay this decides which way the sweep leans. Here it is the difference
    /// between a shape that falls quickly and recovers slowly and one that does the
    /// reverse, which is most of what separates one tremolo circuit from another.
    pub fn set_skew(&mut self, skew: f32) {
        self.lfo.set_skew(skew);
    }

    /// Move the baseline without widening the excursion, `-1` to `1`.
    ///
    /// On a delay this shifts which end of the sweep the read pointer loiters at; here it
    /// shifts which end of the *gain* it loiters at, so a positive bias is a signal that
    /// is mostly open and dips and a negative one is mostly shut and pulses. The gain
    /// still reaches both ends, because the bound [`Lfo::set_bias`] holds is exactly what
    /// keeps [`Self::gain_for`] inside `1 - depth ..= 1`.
    pub fn set_bias(&mut self, bias: f32) {
        self.lfo.set_bias(bias);
    }

    /// Blend filtered noise into the cycle, `0` to `1`.
    ///
    /// At one there is no oscillator left and the gain wanders, which is a lamp on a
    /// failing supply rather than a tremolo. A blend and not a sum, so the gain's bound
    /// survives it.
    pub fn set_jitter(&mut self, jitter: f32) {
        self.lfo.set_jitter(jitter);
    }

    /// The oscillator itself, for a caller that has to walk the cycle without running
    /// audio through it.
    ///
    /// [`Lfo`] is `Copy`, so what a caller gets is a snapshot it may re-rate and advance
    /// as it likes. It is exposed because the alternative is a second oscillator built to
    /// resemble this one, and the copy is the convincing one the first time the two
    /// disagree. [`Self::gain_for`] is the other half of the same argument.
    pub fn lfo(&self) -> &Lfo {
        &self.lfo
    }

    /// Phase offset of the right channel, in turns. Half a turn is the two channels in
    /// opposition, which is an auto-pan rather than a tremolo.
    pub fn set_stereo_phase(&mut self, turns: f32) {
        self.stereo_phase_turns = turns.rem_euclid(1.0);
    }

    pub fn stereo_phase(&self) -> f32 {
        self.stereo_phase_turns
    }

    /// Phase offset of the high band against the low, in turns.
    ///
    /// Zero is one band: the filter is stepped over outright and the block is the plain
    /// tremolo it was, down to the last bit, whatever the crossover says. Half a turn is
    /// the two bands in opposition, which is a harmonic tremolo â the balance between
    /// them moves while the sum of them barely does, so it is heard as tone rather than
    /// as level. Everything between is on the axis, which is the whole reason this is a
    /// control and not a second block (see the module header).
    ///
    /// Past a half the two bands simply swap, as the stereo offset's sides do.
    pub fn set_band_phase(&mut self, turns: f32) {
        self.band_phase_turns = turns.rem_euclid(1.0);
    }

    pub fn band_phase(&self) -> f32 {
        self.band_phase_turns
    }

    /// Where the two bands divide, in hertz. Inert while the band offset is zero.
    pub fn set_crossover_hz(&mut self, hz: f32) {
        let hz = hz.clamp(20.0, self.sample_rate * 0.45);
        if hz != self.crossover_hz {
            self.crossover_hz = hz;
            for f in &mut self.low {
                f.set_cutoff(hz, self.sample_rate);
            }
        }
    }

    pub fn crossover_hz(&self) -> f32 {
        self.crossover_hz
    }

    /// Gain for a bipolar LFO reading, in `1 - depth ..= 1`.
    ///
    /// Public because a panel drawing the cycle has to ask the gain law rather than write
    /// it out a second time, and a picture built from its own idea of the law is the
    /// convincing one the first time the two disagree.
    #[inline(always)]
    pub fn gain_for(&self, lfo: f32) -> f32 {
        1.0 - self.depth * 0.5 * (1.0 - lfo)
    }

    /// Apply the tremolo to one block, in place.
    ///
    /// At zero depth this returns without touching the buffers, so the chain pays nothing
    /// for a block the control is off for — and, more to the point, cannot change the
    /// signal in the bit-exact sense while it is off.
    /// The four gains one block needs, read at the offsets the two sides and two bands
    /// sit at. Low left, low right, high left, high right.
    #[inline]
    fn gains(&self) -> [f32; 4] {
        let (s, b) = (self.stereo_phase_turns, self.band_phase_turns);
        [
            self.gain_for(self.lfo.value_offset(0.0)),
            self.gain_for(self.lfo.value_offset(s)),
            self.gain_for(self.lfo.value_offset(b)),
            self.gain_for(self.lfo.value_offset(s + b)),
        ]
    }

    pub fn process_in_place(&mut self, left: &mut [f32], right: &mut [f32]) {
        let n = left.len().min(right.len());
        if self.depth <= 0.0 || n == 0 {
            self.lfo.advance(n);
            return;
        }

        // Four transcendentals a block rather than four a sample, with the gains between
        // them interpolated. A sine over one block is close enough to a line that the
        // error is second order in the block length, and the thing this is avoiding is a
        // step.
        let start = self.gains();
        self.lfo.advance(n);
        let end = self.gains();
        let step = 1.0 / n as f32;

        // One band, and the filter never runs. Not an optimisation: it is what makes a
        // band offset of zero the plain tremolo it was rather than one that has been
        // through a filter pair and come back nearly unchanged.
        if self.band_phase_turns == 0.0 {
            for k in 0..n {
                let t = k as f32 * step;
                left[k] *= start[0] + (end[0] - start[0]) * t;
                right[k] *= start[1] + (end[1] - start[1]) * t;
            }
            return;
        }

        for k in 0..n {
            let t = k as f32 * step;
            let g = [
                start[0] + (end[0] - start[0]) * t,
                start[1] + (end[1] - start[1]) * t,
                start[2] + (end[2] - start[2]) * t,
                start[3] + (end[3] - start[3]) * t,
            ];
            // The high half is what the low one did not take, so the pair reconstructs
            // the input exactly and the two gains meet on a signal with no gap and no
            // overlap between them.
            let lo_l = self.low[0].process(left[k]);
            let lo_r = self.low[1].process(right[k]);
            left[k] = lo_l * g[0] + (left[k] - lo_l) * g[2];
            right[k] = lo_r * g[1] + (right[k] - lo_r) * g[3];
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SR: f32 = 48_000.0;

    fn block(trem: &mut Tremolo, n: usize) -> (Vec<f32>, Vec<f32>) {
        let mut l = vec![1.0f32; n];
        let mut r = vec![1.0f32; n];
        trem.process_in_place(&mut l, &mut r);
        (l, r)
    }

    #[test]
    fn zero_depth_leaves_every_sample_exactly_alone() {
        let mut trem = Tremolo::new(SR);
        trem.set_rate(5.0);
        trem.set_depth(0.0);
        for _ in 0..16 {
            let (l, r) = block(&mut trem, 128);
            assert!(l.iter().chain(r.iter()).all(|&x| x == 1.0));
        }
    }

    #[test]
    fn the_gain_never_rises_above_unity_at_any_depth_or_phase() {
        for depth in [0.1f32, 0.5, 1.0] {
            let mut trem = Tremolo::new(SR);
            trem.set_rate(20.0);
            trem.set_depth(depth);
            for _ in 0..200 {
                let (l, r) = block(&mut trem, 64);
                for x in l.iter().chain(r.iter()) {
                    assert!(*x <= 1.0 + 1e-6, "depth {depth} gave {x}");
                    assert!(*x >= -1e-6, "depth {depth} gave {x}");
                }
            }
        }
    }

    #[test]
    fn full_depth_reaches_silence_and_returns() {
        let mut trem = Tremolo::new(SR);
        trem.set_rate(10.0);
        trem.set_depth(1.0);
        let (mut lo, mut hi) = (f32::MAX, f32::MIN);
        // One full cycle at 10 Hz is 4800 samples.
        for _ in 0..100 {
            let (l, _) = block(&mut trem, 64);
            for x in l {
                lo = lo.min(x);
                hi = hi.max(x);
            }
        }
        assert!(lo < 0.01, "never reached silence, floor was {lo}");
        assert!(hi > 0.99, "never reached unity, peak was {hi}");
    }

    /// The gain moves *within* the block. Holding one value for a block is what the delay
    /// modulators do, and at amplitude it is a step at every block edge — the fault R19
    /// spent three commits on.
    #[test]
    fn the_gain_moves_inside_the_block_rather_than_stepping_at_its_edge() {
        let mut trem = Tremolo::new(SR);
        trem.set_rate(5.0);
        trem.set_depth(1.0);
        // A quarter turn in, where a sine is steepest, so the block has real movement.
        for _ in 0..4 {
            block(&mut trem, 600);
        }
        let (l, _) = block(&mut trem, 512);
        let first = l[0];
        let last = l[l.len() - 1];
        assert!(
            (last - first).abs() > 1e-4,
            "the block was flat: {first} to {last}"
        );
        // And monotonic across it, which a held value would also satisfy only by being
        // flat, so this pairs with the assertion above rather than standing alone.
        let rising = last > first;
        for pair in l.windows(2) {
            if rising {
                assert!(pair[1] >= pair[0] - 1e-6);
            } else {
                assert!(pair[1] <= pair[0] + 1e-6);
            }
        }
    }

    #[test]
    fn a_half_turn_of_stereo_phase_puts_the_channels_in_opposition() {
        let mut trem = Tremolo::new(SR);
        trem.set_rate(5.0);
        trem.set_depth(1.0);
        trem.set_stereo_phase(0.5);
        let mut worst = 0.0f32;
        for _ in 0..40 {
            let (l, r) = block(&mut trem, 256);
            for (a, b) in l.iter().zip(&r) {
                // Opposition: one channel's gain is the other's reflected about the mean,
                // so the pair sums to a constant.
                worst = worst.max((a + b - 1.0).abs());
            }
        }
        assert!(
            worst < 0.02,
            "channels are not in opposition, worst {worst}"
        );
    }

    #[test]
    fn the_rate_is_clamped_to_what_the_block_is_for() {
        let mut trem = Tremolo::new(SR);
        trem.set_rate(5_000.0);
        assert_eq!(trem.rate(), MAX_RATE_HZ);
        trem.set_rate(-1.0);
        assert_eq!(trem.rate(), 0.0);
    }

    #[test]
    fn a_reset_puts_the_cycle_back_to_its_start() {
        let mut trem = Tremolo::new(SR);
        trem.set_rate(5.0);
        trem.set_depth(1.0);
        let (before, _) = block(&mut trem, 64);
        for _ in 0..10 {
            block(&mut trem, 64);
        }
        trem.reset();
        let (after, _) = block(&mut trem, 64);
        assert_eq!(before, after);
    }
    /// Every one of the four deep controls, against the one bound the block promises.
    ///
    /// The gain law is affine in the LFO, so this holds exactly as long as the oscillator
    /// stays inside `-1..=1` â which is [`Lfo`]'s own claim, made here against the thing
    /// that depends on it. Bias is the control that would break it if the normalisation
    /// in `set_bias` were ever dropped, and jitter is the one that would break it if the
    /// noise were summed rather than blended.
    #[test]
    fn no_shape_skew_bias_or_jitter_takes_the_gain_outside_its_bound() {
        for shape in [-1.0f32, -0.4, 0.0, 0.6, 1.0] {
            for skew in [-1.0f32, 0.0, 0.7] {
                for bias in [-1.0f32, -0.5, 0.0, 0.5, 1.0] {
                    for jitter in [0.0f32, 0.5, 1.0] {
                        let mut trem = Tremolo::new(SR);
                        trem.set_rate(7.0);
                        trem.set_depth(1.0);
                        trem.set_shape_axis(shape);
                        trem.set_skew(skew);
                        trem.set_bias(bias);
                        trem.set_jitter(jitter);
                        for _ in 0..300 {
                            let (l, r) = block(&mut trem, 64);
                            for x in l.iter().chain(r.iter()) {
                                assert!(
                                    (-1e-5..=1.0 + 1e-5).contains(x),
                                    "shape {shape} skew {skew} bias {bias} \
                                     jitter {jitter} gave {x}"
                                );
                            }
                        }
                    }
                }
            }
        }
    }

    /// Bias moves the average gain, and pulls in the end it leans away from.
    ///
    /// The second half is a correction to what this test first asserted. [`Lfo::set_bias`]
    /// promises the excursion is never *widened*, and the normalisation that keeps that
    /// promise divides the whole cycle by its own peak â so the far end comes in by
    /// whatever the near end was overshooting by. A positive bias therefore still reaches
    /// unity but no longer reaches silence, and a negative one still reaches silence but
    /// no longer reaches unity. Neither is a fault; both are what "does not widen" costs,
    /// and a tremolo biased open that still went fully silent would be the one with the
    /// bug in it. `--bin trem` carries the figures.
    #[test]
    fn bias_moves_the_average_gain_and_pulls_in_the_end_it_leans_away_from() {
        let walk = |bias: f32| {
            let mut trem = Tremolo::new(SR);
            trem.set_rate(5.0);
            trem.set_depth(1.0);
            trem.set_bias(bias);
            let (mut sum, mut n, mut lo, mut hi) = (0.0f64, 0usize, f32::MAX, f32::MIN);
            // 150 blocks of 64 at 5 Hz is one whole cycle at this sample rate, so the
            // average is the cycle's and not a window's.
            for _ in 0..150 {
                let (l, _) = block(&mut trem, 64);
                for x in l {
                    sum += x as f64;
                    n += 1;
                    lo = lo.min(x);
                    hi = hi.max(x);
                }
            }
            (sum / n as f64, lo, hi)
        };
        let (open, lo_open, hi_open) = walk(0.8);
        let (flat, lo_flat, hi_flat) = walk(0.0);
        let (shut, lo_shut, hi_shut) = walk(-0.8);

        assert!(
            open > flat + 0.05,
            "a positive bias should sit open: {open} against {flat}"
        );
        assert!(
            shut < flat - 0.05,
            "a negative bias should sit shut: {shut} against {flat}"
        );
        // Unbiased reaches both ends.
        assert!(lo_flat < 0.01 && hi_flat > 0.99, "{lo_flat} to {hi_flat}");
        // Biased open: unity kept, silence given up.
        assert!(hi_open > 0.99, "lost unity biased open: {hi_open}");
        assert!(
            lo_open > lo_flat + 0.02,
            "kept silence biased open: {lo_open}"
        );
        // Biased shut: the mirror of it.
        assert!(lo_shut < 0.01, "lost silence biased shut: {lo_shut}");
        assert!(
            hi_shut < hi_flat - 0.02,
            "kept unity biased shut: {hi_shut}"
        );
    }

    /// Standing on a landmark of the axis is the named shape, bit for bit.
    #[test]
    fn the_axis_passes_through_each_named_shape_exactly() {
        for shape in [LfoShape::Triangle, LfoShape::Sine, LfoShape::Square] {
            let mut named = Tremolo::new(SR);
            named.set_rate(3.0);
            named.set_depth(0.8);
            named.set_shape(shape);
            let mut axis = Tremolo::new(SR);
            axis.set_rate(3.0);
            axis.set_depth(0.8);
            axis.set_shape_axis(shape.position());
            for _ in 0..40 {
                assert_eq!(block(&mut named, 64), block(&mut axis, 64), "{shape:?}");
            }
        }
    }

    /// A copy of the oscillator, read through the gain law, is what the audio gets.
    ///
    /// This is what makes a panel allowed to draw the cycle: [`Tremolo::lfo`] and
    /// [`Tremolo::gain_for`] are not a description of the block, they are the block's own
    /// two halves, and a picture built from them cannot drift away from what is heard.
    /// Checked at the block's first sample, which is where `process_in_place` reads the
    /// oscillator before advancing it.
    #[test]
    fn a_copy_of_the_oscillator_through_the_gain_law_is_what_the_audio_gets() {
        let mut trem = Tremolo::new(SR);
        trem.set_rate(6.0);
        trem.set_depth(0.75);
        trem.set_shape_axis(-0.3);
        trem.set_skew(0.4);
        trem.set_bias(0.25);
        trem.set_stereo_phase(0.2);
        let mut copy = *trem.lfo();
        for _ in 0..60 {
            let want = (
                trem.gain_for(copy.value_offset(0.0)),
                trem.gain_for(copy.value_offset(trem.stereo_phase())),
            );
            let (l, r) = block(&mut trem, 64);
            assert_eq!((l[0], r[0]), want);
            copy.advance(64);
        }
    }

    /// Two tones, one each side of the crossover, so the bands have something of their
    /// own to carry.
    fn two_tones(n: usize) -> Vec<f32> {
        (0..n)
            .map(|k| {
                let t = k as f32 / SR;
                0.35 * (t * 150.0 * core::f32::consts::TAU).sin()
                    + 0.35 * (t * 3_000.0 * core::f32::consts::TAU).sin()
            })
            .collect()
    }

    /// Run a signal through, in blocks, and give back the left channel.
    fn run(trem: &mut Tremolo, input: &[f32]) -> Vec<f32> {
        let mut l = input.to_vec();
        let mut r = input.to_vec();
        for k in (0..input.len()).step_by(128) {
            let n = 128.min(input.len() - k);
            let (a, b) = (&mut l[k..k + n], &mut r[k..k + n]);
            trem.process_in_place(a, b);
        }
        l
    }

    /// Per-window RMS over the second half, which is where the filters have settled.
    fn envelope(v: &[f32], window: usize) -> Vec<f32> {
        let half = v.len() / 2;
        v[half..]
            .chunks(window)
            .map(|c| (c.iter().map(|x| x * x).sum::<f32>() / c.len() as f32).sqrt())
            .collect()
    }

    fn swing(env: &[f32]) -> f32 {
        let hi = env.iter().fold(0.0f32, |m, &x| m.max(x));
        let lo = env.iter().fold(f32::MAX, |m, &x| m.min(x));
        if hi <= 0.0 {
            0.0
        } else {
            (hi - lo) / hi
        }
    }

    /// A band offset of zero is the plain tremolo it was, bit for bit, at any crossover.
    ///
    /// The whole justification for this being a knob rather than a second block. If the
    /// split were an ordinary filter pair left running, the zero end would be *nearly*
    /// the tremolo â and "nearly" is what a mode switch exists to avoid. The pair is
    /// complementary and the path is stepped over outright, so the claim is exact and
    /// checkable rather than a tolerance.
    #[test]
    fn a_band_offset_of_zero_is_exactly_the_tremolo_it_was() {
        let input = two_tones((SR * 0.4) as usize);
        for depth in [0.3f32, 1.0] {
            for stereo in [0.0f32, 0.25, 0.5] {
                let mut plain = Tremolo::new(SR);
                plain.set_rate(5.0);
                plain.set_depth(depth);
                plain.set_stereo_phase(stereo);
                let want = run(&mut plain, &input);

                for crossover in [100.0f32, 800.0, 5_000.0] {
                    let mut split = Tremolo::new(SR);
                    split.set_rate(5.0);
                    split.set_depth(depth);
                    split.set_stereo_phase(stereo);
                    split.set_crossover_hz(crossover);
                    split.set_band_phase(0.0);
                    assert_eq!(
                        run(&mut split, &input),
                        want,
                        "depth {depth} stereo {stereo} crossover {crossover}"
                    );
                }
            }
        }
    }

    /// The two bands put the signal back together.
    ///
    /// Checked just off zero, where the filter is running and the two gains are all but
    /// equal: if the pair did not reconstruct, the output here would differ from the
    /// plain tremolo by whatever the crossover costs, which at 800 Hz on a signal with
    /// energy either side of it would be a great deal more than this bound. This is the
    /// claim the test above gets for free by stepping the path over, made against the
    /// path that actually runs.
    #[test]
    fn the_two_bands_put_the_signal_back_together() {
        let input = two_tones((SR * 0.4) as usize);
        let mut plain = Tremolo::new(SR);
        plain.set_rate(5.0);
        plain.set_depth(1.0);
        let want = run(&mut plain, &input);

        let mut split = Tremolo::new(SR);
        split.set_rate(5.0);
        split.set_depth(1.0);
        split.set_crossover_hz(800.0);
        split.set_band_phase(1e-6);
        let got = run(&mut split, &input);

        let worst = want
            .iter()
            .zip(&got)
            .fold(0.0f32, |m, (a, b)| m.max((a - b).abs()));
        assert!(worst < 1e-4, "the bands do not reconstruct: worst {worst}");
    }

    /// A harmonic tremolo moves the tone and barely moves the level.
    ///
    /// The signature of the thing, and the reason it earns a place on the axis rather
    /// than being a curiosity at one end of it. With the bands in opposition they trade
    /// energy rather than losing it together, so the broadband level steadies while the
    /// balance between the bands swings right across. At a band offset of zero the
    /// balance cannot move at all â both bands take the same gain â which is the control
    /// group this needs.
    #[test]
    fn bands_in_opposition_move_the_balance_and_leave_the_level_alone() {
        let input = two_tones((SR * 2.0) as usize);
        // A whole number of cycles of both tones: 640 samples is two of the 150 Hz and
        // forty of the 3 kHz at this rate. A window that is not makes the low band's RMS
        // ripple by a few per cent as the phase walks through it, and that ripple showed
        // up as a balance moving where no balance could move.
        let window = 640;

        let measure = |band: f32| {
            let mut trem = Tremolo::new(SR);
            trem.set_rate(2.0);
            trem.set_depth(1.0);
            trem.set_crossover_hz(800.0);
            trem.set_band_phase(band);
            let out = run(&mut trem, &input);

            // Split the output the same way the block does, so "the balance" is the
            // balance between the two bands it actually acted on.
            let mut lp = OnePoleLp::new(800.0, SR);
            let low: Vec<f32> = out.iter().map(|&x| lp.process(x)).collect();
            let high: Vec<f32> = out.iter().zip(&low).map(|(x, l)| x - l).collect();

            let (el, eh) = (envelope(&low, window), envelope(&high, window));
            // Only where there is something to be balanced. At full depth a plain
            // tremolo passes through silence, and the share of nothing that is low is
            // not a reading â it was 0.14 of noise the first time this was written,
            // which is the same order as the effect being looked for.
            let loudest = el.iter().zip(&eh).fold(0.0f32, |m, (l, h)| m.max(l + h));
            let balance: Vec<f32> = el
                .iter()
                .zip(&eh)
                .filter(|(l, h)| *l + *h > 0.25 * loudest)
                .map(|(l, h)| l / (l + h))
                .collect();
            (swing(&envelope(&out, window)), swing(&balance))
        };

        let (level_plain, balance_plain) = measure(0.0);
        let (level_harmonic, balance_harmonic) = measure(0.5);

        assert!(
            balance_plain < 0.01,
            "one band cannot change the balance: {balance_plain}"
        );
        assert!(
            balance_harmonic > 0.3,
            "the bands did not trade: {balance_harmonic}"
        );
        assert!(
            level_harmonic < level_plain * 0.5,
            "the level should steady: {level_harmonic} against {level_plain}"
        );
    }
}
