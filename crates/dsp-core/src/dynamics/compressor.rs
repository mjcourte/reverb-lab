//! A feed-forward compressor whose release time is swept by an oscillator.
//!
//! The ordinary parts are ordinary: peak detection, a soft knee, attack and release
//! ballistics on the gain reduction rather than on the detector, and linked stereo. Stereo
//! is linked for the reason the gate gives — one detector and one gain, because
//! per-channel gains move the image every time the compressor works.
//!
//! The part worth explaining is the flutter. Release is not a fixed time here: an [`Lfo`]
//! walks it, and because release governs how fast gain reduction *recovers*, sweeping it
//! makes the recovery alternately lazy and eager. What comes out is amplitude movement
//! that exists only where the compressor is working — a tremolo the signal has to earn by
//! crossing the threshold, rather than one applied over the top of it.
//!
//! That is also the honest limit, and `--bin flutter` is where the figures are. Release
//! acts only while gain reduction is coming *back*, so how much flutter there is depends
//! on how much recovering the material gives it to do. A signal that never moves gives
//! release almost nothing to govern; one that moves gives it a great deal. The control is
//! program-dependent by construction and cannot be made otherwise without modulating
//! something that is not release.
//!
//! The sweep is multiplicative, in octaves of release time rather than milliseconds: a
//! swing of ±50 ms means everything at a 40 ms release and nothing at a 2 s one, while a
//! swing of ±1 octave means the same gesture at both. The depth control is therefore a
//! ratio, and `FLUTTER_OCTAVES` is how far full depth reaches.
//!
//! Release is recomputed once per block rather than per sample. That is not an
//! approximation to apologise for: a release coefficient sets the *rate* at which gain
//! reduction moves, so stepping it changes a slope and never a value, and no step in it
//! can produce a discontinuity in the gain. Recomputing it per sample would buy nothing
//! and cost an `exp` per sample.

use crate::primitives::envelope::{coefficient, Envelope};
use crate::primitives::lfo::Lfo;
use crate::util::{db_to_lin, lin_to_db};

/// How far full flutter depth sweeps the release time, in octaves either way.
///
/// Two octaves is a factor of four in each direction, so a 100 ms release travels between
/// 25 ms and 400 ms. Wider than this and the long end stops recovering between events at
/// any musical rate, which reads as the compressor having simply stopped rather than as
/// movement.
pub const FLUTTER_OCTAVES: f32 = 2.0;

/// The detector's own release, which is not the Release control.
///
/// The Release control is ballistics on the gain reduction. This is the peak follower
/// feeding it, and it is short because a detector that holds is a detector that hides the
/// recovery the Release control exists to shape.
const DETECTOR_RELEASE_MS: f32 = 1.0;

/// The ratio at and below which the compressor does nothing.
pub const BYPASS_RATIO: f32 = 1.0;

#[derive(Clone, Debug)]
pub struct Compressor {
    sample_rate: f32,
    detector: Envelope,

    threshold_db: f32,
    ratio: f32,
    knee_db: f32,
    makeup_db: f32,
    mix: f32,

    attack_secs: f32,
    release_secs: f32,
    attack_coef: f32,
    release_coef: f32,

    lfo: Lfo,
    flutter_depth: f32,
    flutter_rate: f32,
    threshold_sweep_db: f32,

    /// Current gain reduction in decibels, at or below zero.
    gr_db: f32,
    /// The threshold this block is using, refreshed with the release coefficient.
    swept_threshold_db: f32,
}

impl Compressor {
    pub fn new(sample_rate: f32) -> Self {
        let mut c = Self {
            sample_rate,
            detector: Envelope::new(0.0, DETECTOR_RELEASE_MS * 1e-3, sample_rate),
            threshold_db: -18.0,
            ratio: 4.0,
            knee_db: 6.0,
            makeup_db: 0.0,
            mix: 1.0,
            attack_secs: 0.010,
            release_secs: 0.120,
            attack_coef: 0.0,
            release_coef: 0.0,
            lfo: Lfo::new(4.0, sample_rate),
            flutter_depth: 0.0,
            flutter_rate: 4.0,
            threshold_sweep_db: 0.0,
            gr_db: 0.0,
            swept_threshold_db: -18.0,
        };
        c.recompute_ballistics();
        c
    }

    pub fn prepare(&mut self, sample_rate: f32) {
        self.sample_rate = sample_rate;
        self.detector
            .set_times(0.0, DETECTOR_RELEASE_MS * 1e-3, sample_rate);
        self.lfo.set_rate(self.flutter_rate, sample_rate);
        self.recompute_ballistics();
        self.reset();
    }

    pub fn reset(&mut self) {
        self.detector.reset();
        self.lfo.reset();
        self.gr_db = 0.0;
        self.swept_threshold_db = self.threshold_db;
        self.recompute_ballistics();
    }

    pub fn set_threshold_db(&mut self, db: f32) {
        self.threshold_db = db;
        self.swept_threshold_db = db;
    }

    /// Compression ratio. At or below [`BYPASS_RATIO`] the static curve is flat and the
    /// compressor passes the signal, flutter included: with no gain reduction there is
    /// nothing for a release time to govern.
    pub fn set_ratio(&mut self, ratio: f32) {
        self.ratio = ratio.max(BYPASS_RATIO);
    }

    /// Width of the soft knee in decibels, centred on the threshold.
    pub fn set_knee_db(&mut self, db: f32) {
        self.knee_db = db.max(0.0);
    }

    pub fn set_makeup_db(&mut self, db: f32) {
        self.makeup_db = db;
    }

    /// Dry/wet, for parallel compression. The dry path is the input, so this blends the
    /// flutter in with it rather than around it.
    pub fn set_mix(&mut self, mix: f32) {
        self.mix = mix.clamp(0.0, 1.0);
    }

    pub fn set_times_ms(&mut self, attack_ms: f32, release_ms: f32) {
        self.attack_secs = (attack_ms * 1e-3).max(0.0);
        self.release_secs = (release_ms * 1e-3).max(1e-5);
        self.recompute_ballistics();
    }

    /// How far the release time sweeps, and how fast.
    ///
    /// Depth is a share of [`FLUTTER_OCTAVES`] rather than a time, so the same setting is
    /// the same gesture at every release. Zero is off, and off is the ordinary
    /// compressor: there is no flutter switch, because a depth of zero already is one
    /// (ADR-0029).
    pub fn set_flutter(&mut self, depth: f32, rate_hz: f32) {
        self.flutter_depth = depth.clamp(0.0, 1.0);
        self.flutter_rate = rate_hz.max(0.0);
        self.lfo.set_rate(self.flutter_rate, self.sample_rate);
    }

    /// How far the same oscillator walks the threshold, in decibels either way.
    ///
    /// The second destination, not a second modulator: one oscillator, one rate, one
    /// shape, and a depth per place it reaches — the same arrangement the reverb's
    /// network uses for its three. Moving the threshold moves the gain reduction's
    /// *target* rather than the speed it travels at, which is why this is the one that
    /// makes audible movement and the release sweep is not (`--bin flutter`).
    ///
    /// It keeps the property the release sweep was reached for in the first place: the
    /// threshold only means anything to a signal that crosses it, so this is still a
    /// tremolo the signal has to earn, and silence stays silent.
    pub fn set_threshold_sweep_db(&mut self, db: f32) {
        self.threshold_sweep_db = db.max(0.0);
    }

    /// The threshold currently in force, in decibels, sweep included.
    pub fn threshold_now_db(&self) -> f32 {
        self.threshold_db + self.threshold_sweep_db * self.lfo.value()
    }

    /// Waveform, skew, bias and jitter of the release sweep, as [`Lfo`] takes them.
    ///
    /// Jitter is the one worth reaching for here: a periodic flutter beats against the
    /// material, and enough jitter turns it into a wow with nothing to lock onto.
    pub fn set_flutter_shape(&mut self, axis: f32, skew: f32, bias: f32, jitter: f32) {
        self.lfo.set_shape_axis(axis);
        self.lfo.set_skew(skew);
        self.lfo.set_bias(bias);
        self.lfo.set_jitter(jitter);
    }

    /// Gain reduction in decibels, at or below zero. For metering and for tests.
    pub fn gain_reduction_db(&self) -> f32 {
        self.gr_db
    }

    /// What the detector is hearing, as a linear amplitude, for a meter: the level the
    /// threshold is compared against. It reads at a ratio of one too, since the detector
    /// runs whether or not the curve is flat.
    #[inline]
    pub fn key_level(&self) -> f32 {
        self.detector.value()
    }

    /// The release time currently in force, in seconds, flutter included.
    pub fn release_now_secs(&self) -> f32 {
        let octaves = self.flutter_depth * FLUTTER_OCTAVES * self.lfo.value();
        self.release_secs * octaves.exp2()
    }

    fn recompute_ballistics(&mut self) {
        self.attack_coef = coefficient(self.attack_secs, self.sample_rate);
        self.release_coef = coefficient(self.release_now_secs(), self.sample_rate);
    }

    /// The static curve: how much gain reduction, in decibels, a level this far over the
    /// threshold earns. Zero or negative.
    ///
    /// The quadratic middle is the standard soft knee — it meets the flat region and the
    /// straight region at the knee's edges with matching slope, which is the whole reason
    /// to prefer it to a straight interpolation.
    fn static_gr_db(&self, over_db: f32) -> f32 {
        let slope = 1.0 / self.ratio - 1.0;
        let half = self.knee_db * 0.5;
        if self.knee_db > 0.0 && over_db > -half && over_db < half {
            let t = over_db + half;
            slope * t * t / (2.0 * self.knee_db)
        } else if over_db >= half {
            slope * over_db
        } else {
            0.0
        }
    }

    /// One sample, inside a block that [`Compressor::begin_block`] opened and
    /// [`Compressor::end_block`] will close.
    ///
    /// Private, because on its own it never moves the sweep: the threshold and the release
    /// are refreshed and the oscillator advanced once a block, at those two edges. A plugin
    /// once called this sample by sample and its Sweep did nothing in a host while
    /// `--bin flutter`, driving [`Compressor::process`], measured it working.
    #[inline]
    fn process_sample(&mut self, l: f32, r: f32) -> (f32, f32) {
        // One detector for both channels, fed the louder of the two: a compressor with a
        // gain per channel widens or narrows the image whenever it works.
        let key = if l.abs() > r.abs() { l } else { r };
        let peak = self.detector.follow(key);
        let target = self.static_gr_db(lin_to_db(peak) - self.swept_threshold_db);

        // Attack when the reduction is deepening, release when it is coming back. This
        // is the only place release enters, and so the only place the flutter acts.
        let c = if target < self.gr_db {
            self.attack_coef
        } else {
            self.release_coef
        };
        self.gr_db += (target - self.gr_db) * c;

        let gain = db_to_lin(self.gr_db + self.makeup_db);
        let dry = 1.0 - self.mix;
        (l * (gain * self.mix + dry), r * (gain * self.mix + dry))
    }

    /// A block, with the release time refreshed once at the top of it.
    pub fn process(&mut self, in_l: &[f32], in_r: &[f32], out_l: &mut [f32], out_r: &mut [f32]) {
        let n = in_l.len().min(in_r.len()).min(out_l.len()).min(out_r.len());
        if n == 0 {
            return;
        }
        self.begin_block();
        for k in 0..n {
            let (l, r) = self.process_sample(in_l[k], in_r[k]);
            out_l[k] = l;
            out_r[k] = r;
        }
        self.end_block(n);
    }

    /// [`Compressor::process`], writing back over its input.
    pub fn process_in_place(&mut self, left: &mut [f32], right: &mut [f32]) {
        let n = left.len().min(right.len());
        if n == 0 {
            return;
        }
        self.begin_block();
        for k in 0..n {
            (left[k], right[k]) = self.process_sample(left[k], right[k]);
        }
        self.end_block(n);
    }

    /// Where the oscillator stands now, read into the threshold and the release.
    ///
    /// Once per block: a release coefficient sets a slope, so stepping it cannot put a
    /// step in the gain. See the module header.
    fn begin_block(&mut self) {
        self.release_coef = coefficient(self.release_now_secs(), self.sample_rate);
        self.swept_threshold_db = self.threshold_now_db();
    }

    /// The oscillator moved on by the block just played.
    fn end_block(&mut self, n: usize) {
        self.lfo.advance(n);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settled(comp: &mut Compressor, level: f32, blocks: usize) -> f32 {
        let n = 256;
        let (mut l, mut r) = (vec![0.0f32; n], vec![0.0f32; n]);
        let (mut ol, mut or_) = (vec![0.0f32; n], vec![0.0f32; n]);
        let mut phase = 0.0f32;
        let step = std::f32::consts::TAU * 220.0 / 48_000.0;
        for _ in 0..blocks {
            for k in 0..n {
                l[k] = level * phase.sin();
                r[k] = l[k];
                phase += step;
            }
            comp.process(&l, &r, &mut ol, &mut or_);
        }
        comp.gain_reduction_db()
    }

    /// Below the threshold the compressor does nothing, whatever the flutter is set to.
    ///
    /// The claim the flutter rests on: it is movement the signal earns by crossing the
    /// threshold, so with nothing crossing there is nothing to move.
    #[test]
    fn a_signal_under_the_threshold_is_left_alone_however_hard_the_flutter_is_driven() {
        let mut comp = Compressor::new(48_000.0);
        comp.set_threshold_db(-6.0);
        comp.set_ratio(8.0);
        comp.set_knee_db(0.0);
        comp.set_times_ms(5.0, 100.0);
        comp.set_flutter(1.0, 6.0);
        comp.prepare(48_000.0);

        let gr = settled(&mut comp, 0.05, 40);
        assert!(
            gr.abs() < 0.05,
            "the compressor reduced {gr:.3} dB on a signal below its threshold"
        );
    }

    /// The static curve is what a compressor's ratio means.
    /// A threshold is set by watching the key against it, and Ratio 1:1 is where a
    /// player starts, so the key has to read there while nothing is taken off.
    #[test]
    fn the_key_reads_at_a_ratio_of_one() {
        let mut comp = Compressor::new(48_000.0);
        comp.set_ratio(BYPASS_RATIO);
        // A square rather than a sine: the detector's release is short enough to follow a
        // sine down between peaks, and the key is read at whatever sample a block ends on.
        let level = db_to_lin(-12.0);
        for k in 0..4800 {
            let s = if k % 2 == 0 { level } else { -level };
            assert_eq!(
                comp.process_sample(s, -s),
                (s, -s),
                "a ratio of one touched it"
            );
        }
        let key_db = lin_to_db(comp.key_level());
        assert!(
            (key_db + 12.0).abs() < 0.5,
            "the key read {key_db} dB where the source peaked at -12 dB"
        );
    }

    #[test]
    fn a_level_over_the_threshold_is_reduced_by_the_ratio() {
        let mut comp = Compressor::new(48_000.0);
        comp.set_threshold_db(-20.0);
        comp.set_ratio(4.0);
        comp.set_knee_db(0.0);
        // Hard knee and a 12 dB overshoot: 4:1 should leave a quarter of it, so the
        // reduction is three quarters of 12.
        let gr = comp.static_gr_db(12.0);
        assert!(
            (gr + 9.0).abs() < 1e-4,
            "4:1 on 12 dB over gave {gr:.4} dB, not -9"
        );
    }

    /// The knee joins the two straight parts without a corner.
    ///
    /// Worth a test rather than a comment because the quadratic's constants are the easy
    /// thing to get wrong, and a knee that does not meet its neighbours is audible as a
    /// kink exactly where most material sits.
    #[test]
    fn the_soft_knee_meets_the_straight_parts_at_both_edges() {
        let mut comp = Compressor::new(48_000.0);
        comp.set_ratio(4.0);
        comp.set_knee_db(8.0);
        let half = 4.0;

        // The probe straddles each edge closely enough that the curve's own slope across
        // the gap stays well under the tolerance: at 4:1 that slope is 0.75, so a
        // 2e-5 straddle moves the value by 1.5e-5 and a step would have to be larger
        // than that to be a step rather than the function doing its job.
        let below = comp.static_gr_db(-half - 1e-5);
        let at_low = comp.static_gr_db(-half + 1e-5);
        assert!(
            (below - at_low).abs() < 1e-3,
            "the knee steps at its lower edge: {below:.5} then {at_low:.5}"
        );

        let at_high = comp.static_gr_db(half - 1e-5);
        let above = comp.static_gr_db(half + 1e-5);
        assert!(
            (at_high - above).abs() < 1e-3,
            "the knee steps at its upper edge: {at_high:.5} then {above:.5}"
        );
    }

    /// Flutter sweeps the release time about the one that was set, in both directions.
    #[test]
    fn the_flutter_sweeps_the_release_time_around_the_one_that_was_set() {
        let mut comp = Compressor::new(48_000.0);
        comp.set_times_ms(5.0, 100.0);
        comp.prepare(48_000.0);

        comp.set_flutter(0.0, 4.0);
        let still = comp.release_now_secs();
        assert!(
            (still - 0.1).abs() < 1e-6,
            "with no depth the release was not the one set: {still}"
        );

        comp.set_flutter(1.0, 4.0);
        let (mut lo, mut hi) = (f32::INFINITY, 0.0f32);
        let n = 64;
        let (l, r) = (vec![0.0f32; n], vec![0.0f32; n]);
        let (mut ol, mut or_) = (vec![0.0f32; n], vec![0.0f32; n]);
        for _ in 0..240 {
            comp.process(&l, &r, &mut ol, &mut or_);
            let now = comp.release_now_secs();
            lo = lo.min(now);
            hi = hi.max(now);
        }
        assert!(
            lo < 0.09 && hi > 0.11,
            "the release did not sweep both ways: {lo:.4} to {hi:.4}"
        );
        // And it stays inside what the depth promises.
        let reach = FLUTTER_OCTAVES.exp2();
        assert!(
            lo >= 0.1 / reach - 1e-4 && hi <= 0.1 * reach + 1e-4,
            "the sweep left its own range: {lo:.4} to {hi:.4}"
        );
    }

    /// The flutter changes how much the compressor is reducing, and only while it works.
    ///
    /// The pairing is the point. On material that recovers between events the swept
    /// release leaves a different average reduction from a still one; on nothing at all
    /// there is no difference to find, because release governs a recovery that is not
    /// happening.
    #[test]
    fn sweeping_the_release_moves_the_reduction_on_material_that_recovers() {
        fn average_gr(depth: f32) -> f32 {
            let mut comp = Compressor::new(48_000.0);
            comp.set_threshold_db(-24.0);
            comp.set_ratio(8.0);
            comp.set_knee_db(0.0);
            comp.set_times_ms(2.0, 150.0);
            comp.set_flutter(depth, 5.0);
            comp.prepare(48_000.0);

            let n = 256;
            let (mut l, mut r) = (vec![0.0f32; n], vec![0.0f32; n]);
            let (mut ol, mut or_) = (vec![0.0f32; n], vec![0.0f32; n]);
            let mut phase = 0.0f32;
            let step = std::f32::consts::TAU * 220.0 / 48_000.0;
            let mut total = 0.0f32;
            let mut count = 0usize;
            // Bursts with gaps: something for the release to recover across.
            for block in 0..400 {
                let on = (block / 8) % 2 == 0;
                for k in 0..n {
                    l[k] = if on { 0.6 * phase.sin() } else { 0.0 };
                    r[k] = l[k];
                    phase += step;
                }
                comp.process(&l, &r, &mut ol, &mut or_);
                if block > 50 {
                    total += comp.gain_reduction_db();
                    count += 1;
                }
            }
            total / count as f32
        }

        let still = average_gr(0.0);
        let swept = average_gr(1.0);
        assert!(
            (still - swept).abs() > 0.2,
            "sweeping the release changed the average reduction by only \
             {:.3} dB ({still:.3} vs {swept:.3}), so the control does nothing",
            (still - swept).abs()
        );
    }
}

#[cfg(test)]
mod threshold_sweep_tests {
    use super::*;

    /// Drive the compressor with bursts and report the spread of the output's envelope.
    fn envelope_spread_db(level: f32, sweep_db: f32) -> (f32, f32) {
        let mut comp = Compressor::new(48_000.0);
        comp.set_threshold_db(-24.0);
        comp.set_ratio(6.0);
        comp.set_knee_db(3.0);
        comp.set_times_ms(3.0, 150.0);
        comp.set_threshold_sweep_db(sweep_db);
        comp.set_flutter(0.0, 5.0);
        comp.prepare(48_000.0);

        let n = 256;
        let (mut l, mut r) = (vec![0.0f32; n], vec![0.0f32; n]);
        let (mut ol, mut or_) = (vec![0.0f32; n], vec![0.0f32; n]);
        let mut phase = 0.0f32;
        let step = std::f32::consts::TAU * 220.0 / 48_000.0;
        let mut env = Vec::new();
        let mut gr = 0.0f32;
        let mut count = 0usize;
        for block in 0..900 {
            for k in 0..n {
                l[k] = level * phase.sin();
                r[k] = l[k];
                phase += step;
            }
            comp.process(&l, &r, &mut ol, &mut or_);
            if block > 150 {
                env.push((ol.iter().map(|v| v * v).sum::<f32>() / n as f32).sqrt());
                gr += comp.gain_reduction_db();
                count += 1;
            }
        }
        env.sort_by(|a, b| a.partial_cmp(b).unwrap());
        let lo = env[env.len() / 10].max(1e-12);
        let hi = env[env.len() * 9 / 10];
        (20.0 * (hi / lo).log10(), gr / count as f32)
    }

    /// Sweeping the threshold moves the output, and sweeping it further moves it more.
    ///
    /// The release sweep does not do this, which is the finding `--bin flutter` exists to
    /// record: release governs how fast gain reduction recovers and not where it is
    /// heading, so on material that recovers fully between events it changes the journey
    /// and not the destination. Moving the threshold moves the destination.
    #[test]
    fn sweeping_the_threshold_moves_the_output_and_further_moves_it_more() {
        let (still, _) = envelope_spread_db(0.5, 0.0);
        let (some, _) = envelope_spread_db(0.5, 6.0);
        let (lots, _) = envelope_spread_db(0.5, 12.0);
        assert!(
            some > still + 1.0,
            "a 6 dB sweep earned only {:.2} dB of movement",
            some - still
        );
        assert!(
            lots > some + 1.0,
            "doubling the sweep added only {:.2} dB",
            lots - some
        );
    }

    /// And it is still a tremolo the signal has to earn.
    ///
    /// The property that makes this worth having over a tremolo after the compressor: a
    /// threshold means nothing to a signal that never reaches it, so quiet passages stay
    /// still however hard the sweep is driven.
    ///
    /// "Below the threshold" has to mean below its lowest excursion, which is the part
    /// worth stating: a 12 dB sweep carries the threshold 12 dB down as well as up, so
    /// a signal sitting 10 dB under the resting threshold is over the swept one for
    /// part of every cycle and moves accordingly. That is the control working, not
    /// leaking. The level here is under the bottom of the swing and the knee below it.
    #[test]
    fn a_signal_below_the_threshold_does_not_flutter_however_wide_the_sweep() {
        let (quiet_still, gr_quiet) = envelope_spread_db(0.004, 0.0);
        let (quiet_swept, _) = envelope_spread_db(0.004, 12.0);
        assert!(
            gr_quiet.abs() < 0.05,
            "the quiet case was already being compressed: {gr_quiet:.3} dB"
        );
        assert!(
            (quiet_swept - quiet_still).abs() < 0.2,
            "a signal under the threshold moved {:.2} dB when swept",
            quiet_swept - quiet_still
        );

        // And the same sweep on a signal that does reach the threshold does move it,
        // so this is not a test that would pass with the sweep disconnected.
        let (loud_still, _) = envelope_spread_db(0.5, 0.0);
        let (loud_swept, _) = envelope_spread_db(0.5, 12.0);
        assert!(
            loud_swept > loud_still + 1.0,
            "the sweep did nothing on a signal over the threshold either, so the \
             quiet result proves nothing"
        );
    }
}
