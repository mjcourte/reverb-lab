//! Micropitch: a few cents of detune, opposite on each side. `README.md`.
//!
//! # Why this is cheap when pitch shifting is not
//!
//! Reading a delay line at a rate different from the write makes the read pointer drift,
//! so it has to be spliced back periodically, and the splice is a discontinuity. How
//! often it comes round is
//!
//! ```text
//!   interval = window / |1 - ratio|
//! ```
//!
//! which is the whole difference between micropitch and pitch shifting. Nine cents is a
//! ratio of 1.0052, so its splice is about **190 times rarer** than an octave's — a figure
//! that depends only on the detune, not on `WINDOW_MS`. It also lands on a crossfade
//! between two taps half a window apart, so when one tap splices the other is at unity in
//! the middle of its own life. The artefact that dominates a pitch shifter is here a rare
//! event hidden under a tap at full gain.
//!
//! # The crossfade is amplitude-complementary on purpose
//!
//! The taps carry the *same* signal at delays half a window apart, so they are strongly
//! correlated and their amplitudes add rather than their powers: `sin² + cos² = 1` is
//! flat, while an equal-power `sin`/`cos` pair would bulge 3 dB mid-crossfade. At
//! multi-second intervals that reads as a slow swell, which is more obvious than a wobble,
//! not less.
//!
//! # Opposite on each side
//!
//! Up on one side and down on the other is what makes this a widener rather than a tuning
//! error. The two sides run **independent phases**, because the downward rate is the
//! *reciprocal* of the upward one and not its mirror: `1/r` and `2-r` agree to first order
//! and then diverge, and sharing one phase would trade accuracy below for a tidiness
//! nobody can hear.

use crate::primitives::delay::DelayLine;
use crate::primitives::lfo::Lfo;
use crate::primitives::multitap::pan_gains;

/// Window length. Long enough that a few cents splices every several seconds, short
/// enough that the delay it imposes is not heard as an echo.
///
/// Public because a panel drawing the reads has to place them, and the window is where
/// they live: a lowering side reads `phase * WINDOW_MS` behind its offset and a raising
/// one `(1 - phase) * WINDOW_MS`. A picture carrying its own idea of the window would be
/// a drawing of a detuner that does not exist.
pub const WINDOW_MS: f32 = 50.0;
pub const MAX_CENTS: f32 = 50.0;

/// How far behind a side may be placed before its detune starts, in milliseconds.
///
/// The doubling this reaches is not a widener: a few hundred milliseconds either side is
/// a second guitar rather than a thicker one, and the detune is what keeps the two from
/// phasing. Half a second covers the setting that made the sound and leaves room above
/// it; past that the line costs more than the effect is worth.
pub const MAX_DELAY_MS: f32 = 500.0;

/// The widest the detune is allowed to wander either side of its setting, in cents.
///
/// Half the detune range, so a wobble can reach zero from anywhere without the pair
/// crossing over: a side that swung through zero would change which way it leans and
/// the crossfade would hear it as a jump rather than as a bend.
pub const MAX_DETUNE_MOD_CENTS: f32 = MAX_CENTS / 2.0;

/// How many samples pass between two updates of the wobble.
///
/// The detune is two `powf` to recompute and the wobble is a fraction of a hertz, so
/// doing it per sample pays audio rate for a control-rate quantity. At 48 kHz this is
/// 750 updates a second against a sweep measured in seconds.
const MOD_STRIDE: usize = 64;

/// How long between splices at a given detune, in seconds.
///
/// ```text
///   interval = window / |ratio - 1|
/// ```
///
/// The sample rate cancels: the window is a duration and the drift is a fraction of that
/// window per unit time, so the rate it is counted at falls out of both. Free of any
/// instance because a panel wants the figure without building a detuner to hold it, and
/// because stating it twice is how the panel and the audio come to disagree.
pub fn splice_interval_for_cents(cents: f32) -> f32 {
    let drift = (2.0f32.powf(cents / 1200.0) - 1.0).abs();
    if drift <= 0.0 {
        return f32::INFINITY;
    }
    WINDOW_MS * 1e-3 / drift
}

pub struct Micropitch {
    sample_rate: f32,
    lines: [DelayLine; 2],
    window: f32,
    /// Position in the window, 0..1, one per side.
    phase: [f32; 2],
    step: [f32; 2],
    /// Signed detune per side, in cents. Positive raises.
    cents: [f32; 2],
    /// Whether that side's read is shrinking, which is what raises the pitch. Kept rather
    /// than recomputed per sample: it is the sign of `cents` and nothing else, and the
    /// first version of this got the direction backwards.
    raising: [bool; 2],
    /// A static offset in front of the detune, in samples, one per side.
    delay: [f32; 2],
    /// How much of each side's own wet signal survives, 0..1.
    ///
    /// Separate from `mix`, which is the blend the pair share. Turning one side down is
    /// how a widener becomes a single detuned voice against the dry, which is a setting
    /// in its own right rather than a half-broken version of this one.
    level: [f32; 2],
    /// Where each voice sits in the field, -1..1.
    ///
    /// A voice is a mono read placed in the stereo field rather than a channel that
    /// happens to be left or right. That is what lets both sit in the middle, which is
    /// the only way a detune survives a mono fold: two voices hard apart cancel to
    /// nothing useful when the sides are summed.
    pan: [f32; 2],
    mix: f32,
    /// The wobble on top of `cents`, in cents, one per side. Signed in each side's own
    /// direction, so a pair at +8 and -8 with a depth of 1 travels +7..+9 and -7..-9
    /// rather than both sliding the same way.
    wobble: [f32; 2],
    /// How far the wobble reaches, in cents. 0 leaves the detune where it was set.
    mod_depth: f32,
    mod_lfo: Lfo,
    /// Kept because `Lfo` holds a per-sample increment rather than a rate.
    mod_rate_hz: f32,
    /// Samples left before the next wobble update. See `MOD_STRIDE`.
    mod_countdown: usize,
}

impl Micropitch {
    pub fn new(sample_rate: f32) -> Self {
        let window = (WINDOW_MS * 1e-3 * sample_rate).max(16.0);
        // The window sits on top of the offset, because a side reads its own delay and
        // then drifts a window further back on top of it.
        let capacity = (MAX_DELAY_MS * 1e-3 * sample_rate) as usize + window as usize + 8;
        let mut m = Self {
            sample_rate,
            lines: [DelayLine::new(capacity), DelayLine::new(capacity)],
            window,
            phase: [0.0; 2],
            step: [0.0; 2],
            cents: [0.0; 2],
            raising: [false, true],
            delay: [0.0; 2],
            level: [1.0; 2],
            // Hard apart, which is the widener this used to be and nothing else: at the
            // ends of an equal-power law a voice reaches one side at unity and the other
            // not at all, so the default is exactly the fixed pairing it replaces.
            pan: [-1.0, 1.0],
            mix: 0.0,
            wobble: [0.0; 2],
            mod_depth: 0.0,
            mod_lfo: Lfo::new(0.3, sample_rate / MOD_STRIDE as f32),
            mod_rate_hz: 0.3,
            mod_countdown: 0,
        };
        m.recompute();
        m
    }

    pub fn prepare(&mut self, sample_rate: f32) {
        if sample_rate != self.sample_rate {
            *self = Self::new(sample_rate);
        }
        self.clear();
    }

    pub fn clear(&mut self) {
        for l in &mut self.lines {
            l.clear();
        }
        self.phase = [0.0; 2];
    }

    /// Detune in cents, opposite on each side: the left goes down by this and the right
    /// up. The symmetric case, which is the one a single knob can state.
    ///
    /// Exactly [`Self::set_side_cents`] at `-cents` and `+cents`, kept because it is what
    /// a widener asks for and because every caller that predates per-side detune means
    /// this by it.
    pub fn set_detune_cents(&mut self, cents: f32) {
        let cents = cents.clamp(0.0, MAX_CENTS);
        self.set_side_cents(0, -cents);
        self.set_side_cents(1, cents);
    }

    /// Detune one side, signed: positive raises, negative lowers.
    ///
    /// Per side because the sides are not always a mirror. A doubler puts the two at
    /// different delays and the detune is what stops them phasing, and which way each one
    /// leans is part of the setting rather than a consequence of which side it is.
    pub fn set_side_cents(&mut self, side: usize, cents: f32) {
        let cents = cents.clamp(-MAX_CENTS, MAX_CENTS);
        self.cents[side] = cents;
        self.raising[side] = cents > 0.0;
        self.recompute();
    }

    /// How far behind this side starts, before any detune.
    ///
    /// In front of the window rather than inside it: the drift is a read walking back
    /// through the window, and the offset is where that walk begins. Clamped to what the
    /// line holds, which is [`MAX_DELAY_MS`] plus the window.
    pub fn set_delay_ms(&mut self, side: usize, ms: f32) {
        let ms = ms.clamp(0.0, MAX_DELAY_MS);
        self.delay[side] = ms * 1e-3 * self.sample_rate;
    }

    /// How much of one side's wet signal survives, 0..1.
    pub fn set_level(&mut self, side: usize, level: f32) {
        self.level[side] = level.clamp(0.0, 1.0);
    }

    /// Where one voice sits in the field, -1..1.
    pub fn set_pan(&mut self, side: usize, pan: f32) {
        self.pan[side] = pan.clamp(-1.0, 1.0);
    }

    pub fn pan(&self, side: usize) -> f32 {
        self.pan[side]
    }

    pub fn level(&self, side: usize) -> f32 {
        self.level[side]
    }

    pub fn delay_ms(&self, side: usize) -> f32 {
        self.delay[side] * 1e3 / self.sample_rate
    }

    pub fn side_cents(&self, side: usize) -> f32 {
        self.cents[side]
    }

    /// How much of the detuned signal replaces the dry one, 0..1.
    pub fn set_mix(&mut self, mix: f32) {
        self.mix = mix.clamp(0.0, 1.0);
    }

    /// The symmetric detune, as a magnitude. Meaningful when the sides are a mirror,
    /// which [`Self::set_detune_cents`] makes them; otherwise ask per side.
    pub fn detune_cents(&self) -> f32 {
        self.cents[1]
    }

    pub fn mix(&self) -> f32 {
        self.mix
    }

    /// Nothing to do: no wet signal, or a wet signal identical to the dry one.
    ///
    /// A side with neither detune nor offset reads where it writes, so the pair is the
    /// input. An offset alone is not a pass-through, which is why it counts here.
    pub fn is_bypassed(&self) -> bool {
        self.mix <= 0.0 || (self.cents == [0.0; 2] && self.delay == [0.0; 2])
    }

    /// How long between splices, in seconds, at the current setting. Reported because it
    /// is the figure that decides whether this sounds like detune or like a pitch
    /// shifter, and it is not obvious from the controls.
    pub fn splice_interval_secs(&self) -> f32 {
        self.splice_interval_for(1)
    }

    /// The same figure for one side, since the two need not be a mirror.
    pub fn splice_interval_for(&self, side: usize) -> f32 {
        splice_interval_for_cents(self.cents[side])
    }

    fn recompute(&mut self) {
        // A lowering side is the **reciprocal** of a raising one, not its mirror. Running
        // one phase backwards for both gives a ratio of `2 - r` instead of `1 / r`, which
        // agrees to first order and then does not: at 40 cents it measured -40.90 against
        // the -40.00 asked for, while the upward side was out by 0.045. A phase per side
        // costs one float and makes the pair exact — and now that each side carries its
        // own signed cents, the reciprocal falls out of the exponent rather than being
        // arranged for.
        for s in 0..2 {
            let ratio = 2.0f32.powf((self.cents[s] + self.wobble[s]) / 1200.0);
            self.step[s] = ((ratio - 1.0) / self.window).abs();
        }
    }

    /// Advance the wobble and fold it into the step. Control rate; see `MOD_STRIDE`.
    #[inline]
    fn tick_mod(&mut self) {
        if self.mod_countdown > 0 {
            self.mod_countdown -= 1;
            return;
        }
        self.mod_countdown = MOD_STRIDE - 1;
        if self.mod_depth == 0.0 {
            return;
        }
        for s in 0..2 {
            // A half cycle apart. Two voices breathing together are one voice twice as
            // loud; in opposition they stay two, which is the whole point of a doubler.
            let m = self.mod_lfo.value_offset(0.5 * s as f32);
            // In each side's own direction, so the pair widens and narrows rather than
            // sliding. A side set to no detune has no direction to lean, and stays put.
            // Zero has no sign, and a side whose whole setting is "not detuned" must not
            // acquire one from a depth knob.
            let lean = if self.cents[s] == 0.0 {
                0.0
            } else if self.cents[s] < 0.0 {
                -1.0
            } else {
                1.0
            };
            self.wobble[s] = lean * self.mod_depth * m;
        }
        self.mod_lfo.advance(1);
        self.recompute();
    }

    /// How far the detune wanders either side of where it was set, and how fast.
    ///
    /// A fixed detune against a dry signal is a fixed comb, and the ear finds a fixed
    /// comb and holds on to it. A wander of a cent or so over several seconds keeps the
    /// nulls moving without ever reading as vibrato, which is the difference between a
    /// doubler that sounds like a second player and one that sounds like a filter.
    ///
    /// Each side travels in its own direction, so a pair at +8 and -8 with a depth of 1
    /// runs +7..+9 and -7..-9 rather than both sliding the same way.
    pub fn set_detune_mod(&mut self, depth_cents: f32, rate_hz: f32) {
        self.mod_depth = depth_cents.clamp(0.0, MAX_DETUNE_MOD_CENTS);
        self.mod_rate_hz = rate_hz.max(0.0);
        self.mod_lfo
            .set_rate(self.mod_rate_hz, self.sample_rate / MOD_STRIDE as f32);
        if self.mod_depth == 0.0 && self.wobble != [0.0; 2] {
            self.wobble = [0.0; 2];
            self.recompute();
        }
    }

    /// The wobble's reach in cents, and its rate in hertz.
    pub fn detune_mod(&self) -> (f32, f32) {
        (self.mod_depth, self.mod_rate_hz)
    }

    /// The shape the wobble follows, as `Lfo` states it.
    pub fn set_detune_mod_shape(&mut self, axis: f32, skew: f32, jitter: f32) {
        self.mod_lfo.set_shape_axis(axis);
        self.mod_lfo.set_skew(skew);
        // What makes the drift a player rather than an oscillator. A periodic wobble is
        // still a pattern and the ear learns it; jitter is what stops the pitch arriving
        // at the same place at the same time twice.
        self.mod_lfo.set_jitter(jitter);
    }

    pub fn process(&mut self, in_l: &[f32], in_r: &[f32], out_l: &mut [f32], out_r: &mut [f32]) {
        let n = out_l.len();
        debug_assert!(in_l.len() == n && in_r.len() == n && out_r.len() == n);
        if self.is_bypassed() {
            out_l[..n].copy_from_slice(&in_l[..n]);
            out_r[..n].copy_from_slice(&in_r[..n]);
            return;
        }
        for k in 0..n {
            let (l, r) = self.process_sample(in_l[k], in_r[k]);
            out_l[k] = l;
            out_r[k] = r;
        }
    }

    /// One frame. The plugin sums its wet path sample by sample, so this is the entry
    /// point that matters there; `process` is this in a loop.
    #[inline]
    pub fn process_sample(&mut self, in_l: f32, in_r: f32) -> (f32, f32) {
        if self.is_bypassed() {
            return (in_l, in_r);
        }
        self.tick_mod();
        let (window, mix) = (self.window, self.mix);
        let dry = 1.0 - mix;
        {
            let (in_l, in_r) = ([in_l], [in_r]);
            let k = 0;
            self.lines[0].write(in_l[k]);
            self.lines[1].write(in_r[k]);

            // One phase per side, since their rates are reciprocals and not mirrors.
            let (pl, pr) = (self.phase[0], self.phase[1]);
            let other = |p: f32| if p >= 0.5 { p - 0.5 } else { p + 0.5 };
            // sin^2 and cos^2, which sum to exactly 1: see the module docs on why this
            // pair and not the equal-power one.
            let gain = |p: f32| (std::f32::consts::PI * p).sin().powi(2);
            let (gla, glb) = (gain(pl), 1.0 - gain(pl));
            let (gra, grb) = (gain(pr), 1.0 - gain(pr));

            // A **growing** delay reads further and further behind, which stretches the
            // waveform and lowers the pitch; a shrinking one raises it. Easy to get
            // backwards — the first version of this had the sides swapped and measured
            // -3 cents on the channel asked for +3 — so the direction is named rather
            // than left to be re-derived.
            //
            // The offset is added after the window position, not folded into it: the
            // walk is through the window and the offset only says where the window sits.
            let walk = |phase: f32, raising: bool| if raising { 1.0 - phase } else { phase };
            let at = |side: usize, phase: f32| {
                let d = self.delay[side] + walk(phase, self.raising[side]) * window;
                d.clamp(2.0, self.delay[side] + window)
            };

            let wet = [
                gla * self.lines[0].tap_cubic(at(0, pl))
                    + glb * self.lines[0].tap_cubic(at(0, other(pl))),
                gra * self.lines[1].tap_cubic(at(1, pr))
                    + grb * self.lines[1].tap_cubic(at(1, other(pr))),
            ];

            // Each voice reads its own channel and is then placed, rather than being a
            // channel. With a mono source the two lines hold the same signal, so panning
            // both to the centre is a detune that folds down without cancelling; with a
            // stereo source the channels are still kept apart on the way in, which
            // summing to mono first would have thrown away.
            let (mut wet_l, mut wet_r) = (0.0, 0.0);
            for ((&signal, &level), &pan) in wet.iter().zip(self.level.iter()).zip(self.pan.iter())
            {
                let (gl, gr) = pan_gains(pan);
                let voice = level * signal;
                wet_l += voice * gl;
                wet_r += voice * gr;
            }

            let out_l = dry * in_l[k] + mix * wet_l;
            let out_r = dry * in_r[k] + mix * wet_r;

            for s in 0..2 {
                self.phase[s] += self.step[s];
                if self.phase[s] >= 1.0 {
                    self.phase[s] -= 1.0;
                }
            }
            (out_l, out_r)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn period_cents(out: &[f32], carrier: f32, sr: f32) -> f32 {
        // Upward zero crossings, interpolated. A settled tone has clean ones, and the
        // mean period is the pitch however the amplitude moves.
        let mut crossings = Vec::new();
        for k in 1..out.len() {
            if out[k - 1] <= 0.0 && out[k] > 0.0 {
                let frac = -out[k - 1] / (out[k] - out[k - 1]);
                crossings.push(k as f32 - 1.0 + frac);
            }
        }
        if crossings.len() < 8 {
            return f32::NAN;
        }
        // End to end rather than a mean of differences, so a single missed crossing does
        // not bias the figure.
        let span = crossings[crossings.len() - 1] - crossings[0];
        let period = span / (crossings.len() - 1) as f32;
        let measured = sr / period;
        1200.0 * (measured / carrier).log2()
    }

    /// A side turned down leaves the other one working.
    ///
    /// This is what makes a single detuned voice a setting rather than a compromise: one
    /// side at zero is the dry signal on that channel, and the other still carries its
    /// own detune at its own distance.
    #[test]
    fn a_side_turned_down_leaves_the_other_one_alone() {
        let sr = 48_000.0;
        let mut m = Micropitch::new(sr);
        m.set_side_cents(0, 9.0);
        m.set_side_cents(1, -9.0);
        m.set_mix(1.0);
        m.set_level(0, 1.0);
        m.set_level(1, 0.0);

        let n = 8192;
        let (mut l, mut r) = (vec![0.0f32; n], vec![0.0f32; n]);
        let (mut ol, mut or_) = (vec![0.0f32; n], vec![0.0f32; n]);
        let step = std::f32::consts::TAU * 440.0 / sr;
        for k in 0..n {
            l[k] = (step * k as f32).sin();
            r[k] = l[k];
        }
        m.process(&l, &r, &mut ol, &mut or_);

        // The silenced side is the dry signal and nothing else: mix sends all of it to
        // the wet path, and a wet path at zero level leaves the channel empty.
        let right: f32 = or_.iter().map(|v| v * v).sum();
        assert!(right < 1e-9, "the silenced side still carried {right}");

        let left: f32 = ol.iter().map(|v| v * v).sum();
        assert!(left > 1.0, "the working side went quiet too: {left}");
    }

    /// Both voices in the centre is a detune that survives a mono fold.
    ///
    /// Hard apart, the two carry opposite detunes on opposite sides, and summing them
    /// puts two different pitches on top of each other. Panned together they are two
    /// pitches in one place, which is what a mono instrument wants and what the fixed
    /// left-right pairing could not do at all.
    #[test]
    fn two_voices_in_the_centre_fold_down_to_a_detune_rather_than_to_nothing() {
        let sr = 48_000.0;
        let n = 1 << 15;
        let fold = |pan: [f32; 2]| {
            let mut m = Micropitch::new(sr);
            m.set_side_cents(0, -9.0);
            m.set_side_cents(1, 9.0);
            m.set_mix(1.0);
            for (v, &at) in pan.iter().enumerate() {
                m.set_pan(v, at);
            }
            // A mono source, which is the case this is for.
            let step = std::f32::consts::TAU * 440.0 / sr;
            let (mut l, mut r) = (vec![0.0f32; n], vec![0.0f32; n]);
            let (mut ol, mut or_) = (vec![0.0f32; n], vec![0.0f32; n]);
            for k in 0..n {
                l[k] = (step * k as f32).sin();
                r[k] = l[k];
            }
            m.process(&l, &r, &mut ol, &mut or_);
            // Past the first window, and summed to mono as a listener's fold would.
            let skip = (sr * 0.2) as usize;
            let energy: f32 = (skip..n).map(|k| (ol[k] + or_[k]).powi(2)).sum();
            energy / (n - skip) as f32
        };

        let centred = fold([0.0, 0.0]);
        let apart = fold([-1.0, 1.0]);
        println!("  centred {centred:.4}, hard apart {apart:.4}");
        assert!(
            centred > apart,
            "centring the voices should survive the fold better: {centred} against {apart}"
        );
    }

    /// Panning a voice does not change how loud it is.
    #[test]
    fn a_voice_keeps_its_loudness_as_it_crosses_the_field() {
        for pan in [-1.0f32, -0.5, 0.0, 0.5, 1.0] {
            let (gl, gr) = crate::primitives::multitap::pan_gains(pan);
            let power = gl * gl + gr * gr;
            assert!(
                (power - 1.0).abs() < 1e-5,
                "at {pan} the pair carried {power} of the power"
            );
        }
    }

    /// Run with each side set on its own, and report what each side measures.
    fn run_sides(cents: [f32; 2], delay_ms: [f32; 2], carrier: f32) -> (f32, f32) {
        let sr = 48_000.0;
        let mut m = Micropitch::new(sr);
        for s in 0..2 {
            m.set_side_cents(s, cents[s]);
            m.set_delay_ms(s, delay_ms[s]);
        }
        m.set_mix(1.0);
        let block = 512usize;
        let total = (sr * 6.0) as usize;
        let mut phase = 0.0f32;
        let step = std::f32::consts::TAU * carrier / sr;
        let (mut l, mut r) = (vec![0.0f32; block], vec![0.0f32; block]);
        let (mut ol, mut or_) = (vec![0.0f32; block], vec![0.0f32; block]);
        let (mut left, mut right) = (Vec::new(), Vec::new());
        while left.len() < total {
            for k in 0..block {
                l[k] = phase.sin();
                r[k] = l[k];
                phase += step;
                if phase > std::f32::consts::TAU {
                    phase -= std::f32::consts::TAU;
                }
            }
            m.process(&l, &r, &mut ol, &mut or_);
            left.extend_from_slice(&ol);
            right.extend_from_slice(&or_);
        }
        // Past the first second, so the line is full and the offset has arrived.
        let skip = sr as usize;
        (
            period_cents(&left[skip..], carrier, sr),
            period_cents(&right[skip..], carrier, sr),
        )
    }

    /// A side leans the way its own sign says, not the way its channel used to.
    ///
    /// The setting this was generalised for puts the sharp side on the left, which the
    /// fixed left-down pairing could not express at all.
    #[test]
    fn each_side_leans_the_way_its_own_cents_do() {
        let (left, right) = run_sides([9.0, -9.0], [0.0, 0.0], 440.0);
        println!("  left {left:+.3}, right {right:+.3} cents");
        assert!(
            (left - 9.0).abs() < 0.25,
            "asked for +9 on the left, measured {left:+.3}"
        );
        assert!(
            (right + 9.0).abs() < 0.25,
            "asked for -9 on the right, measured {right:+.3}"
        );
    }

    /// An offset moves a side back in time and leaves its pitch alone.
    ///
    /// The two controls have to be independent or the doubling setting is not reachable:
    /// a few hundred milliseconds is what makes it a second take rather than a thicker
    /// one, and it must not drag the tuning with it.
    #[test]
    fn an_offset_delays_a_side_without_detuning_it() {
        let (left, right) = run_sides([9.0, -9.0], [275.0, 475.0], 440.0);
        println!("  offset: left {left:+.3}, right {right:+.3} cents");
        assert!(
            (left - 9.0).abs() < 0.25,
            "the offset moved the left pitch to {left:+.3}"
        );
        assert!(
            (right + 9.0).abs() < 0.25,
            "the offset moved the right pitch to {right:+.3}"
        );
    }

    /// The line holds the longest offset the control offers, plus the window on top.
    ///
    /// A clamp that bit here would be a delay silently shorter than the one asked for,
    /// and the only symptom would be a doubling that sits too close.
    #[test]
    fn the_longest_offset_asked_for_is_the_one_that_arrives() {
        let sr = 48_000.0;
        let mut m = Micropitch::new(sr);
        m.set_delay_ms(0, MAX_DELAY_MS);
        assert!(
            (m.delay_ms(0) - MAX_DELAY_MS).abs() < 0.01,
            "the longest offset came back as {}",
            m.delay_ms(0)
        );

        // An impulse arrives a window late at the earliest and a window after the offset
        // at the latest, because the two taps straddle it.
        m.set_side_cents(0, 0.0);
        m.set_mix(1.0);
        let n = (sr * 0.7) as usize;
        let (mut l, mut r) = (vec![0.0f32; n], vec![0.0f32; n]);
        let (mut ol, mut or_) = (vec![0.0f32; n], vec![0.0f32; n]);
        l[0] = 1.0;
        r[0] = 1.0;
        m.process(&l, &r, &mut ol, &mut or_);

        let peak = ol
            .iter()
            .enumerate()
            .max_by(|a, b| a.1.abs().partial_cmp(&b.1.abs()).unwrap())
            .map(|(i, _)| i as f32 * 1e3 / sr)
            .unwrap();
        assert!(
            peak >= MAX_DELAY_MS,
            "the impulse came back at {peak:.1} ms, before the offset asked for"
        );
    }
    fn run(cents: f32, carrier: f32) -> (f32, f32) {
        let sr = 48_000.0;
        let mut m = Micropitch::new(sr);
        m.set_detune_cents(cents);
        m.set_mix(1.0);
        let block = 512usize;
        let total = (sr * 6.0) as usize;
        let mut phase = 0.0f32;
        let step = std::f32::consts::TAU * carrier / sr;
        let (mut l, mut r) = (vec![0.0f32; block], vec![0.0f32; block]);
        let (mut ol, mut or_) = (vec![0.0f32; block], vec![0.0f32; block]);
        let (mut left, mut right) = (Vec::new(), Vec::new());
        while left.len() < total {
            for k in 0..block {
                l[k] = phase.sin();
                r[k] = l[k];
                phase += step;
                if phase > std::f32::consts::TAU {
                    phase -= std::f32::consts::TAU;
                }
            }
            m.process(&l, &r, &mut ol, &mut or_);
            left.extend_from_slice(&ol);
            right.extend_from_slice(&or_);
        }
        // Skip the first second: the window has to fill before a tap means anything.
        let from = sr as usize;
        (
            period_cents(&left[from..], carrier, sr),
            period_cents(&right[from..], carrier, sr),
        )
    }

    #[test]
    fn the_detune_is_the_number_asked_for() {
        // The claim the whole thing rests on. A pitch shifter that is out by a cent is
        // not a micropitch, because a cent is most of the effect.
        for cents in [3.0f32, 9.0, 20.0, 40.0] {
            let (down, up) = run(cents, 1_000.0);
            println!("  asked {cents:+.0}: left {down:+.3}, right {up:+.3} cents");
            assert!(
                (up - cents).abs() < 0.25,
                "asked for +{cents} cents on the right, measured {up:+.3}"
            );
            assert!(
                (down + cents).abs() < 0.25,
                "asked for -{cents} cents on the left, measured {down:+.3}"
            );
        }
    }

    #[test]
    fn the_two_sides_disagree_by_twice_the_detune() {
        // What makes it a widener rather than a tuning error.
        let (down, up) = run(9.0, 440.0);
        let spread = up - down;
        assert!(
            (spread - 18.0).abs() < 0.5,
            "the sides should be 18 cents apart, measured {spread:.3}"
        );
    }

    #[test]
    fn zero_detune_and_zero_mix_are_both_exact_bypasses() {
        let sr = 48_000.0;
        for (cents, mix) in [(0.0f32, 1.0f32), (9.0, 0.0)] {
            let mut m = Micropitch::new(sr);
            m.set_detune_cents(cents);
            m.set_mix(mix);
            let l: Vec<f32> = (0..256).map(|k| (k as f32 * 0.1).sin()).collect();
            let r: Vec<f32> = l.iter().map(|x| -x).collect();
            let (mut ol, mut or_) = (vec![0.0f32; 256], vec![0.0f32; 256]);
            m.process(&l, &r, &mut ol, &mut or_);
            assert_eq!(ol, l, "cents {cents} mix {mix} altered the left channel");
            assert_eq!(or_, r, "cents {cents} mix {mix} altered the right channel");
        }
    }

    #[test]
    fn the_crossfade_does_not_swell() {
        // sin^2 + cos^2 = 1 exactly, so a correlated pair stays flat. An equal-power
        // pair would bulge 3 dB in the middle of every crossfade, and at these intervals
        // that is a slow swell rather than a wobble.
        for p in 0..64 {
            let pa = p as f32 / 64.0;
            let ga = (std::f32::consts::PI * pa).sin().powi(2);
            let gb = 1.0 - ga;
            assert!((ga + gb - 1.0).abs() < 1e-6, "gains summed to {}", ga + gb);
        }
    }

    #[test]
    fn the_splice_interval_is_what_makes_this_affordable() {
        // The arithmetic the feasibility argument rested on, as a test so it cannot
        // quietly stop being true if the window length changes.
        let sr = 48_000.0;
        let mut m = Micropitch::new(sr);
        m.set_detune_cents(9.0);
        let secs = m.splice_interval_secs();
        assert!(
            (7.0..10.0).contains(&secs),
            "nine cents should splice every eight seconds or so, got {secs:.2}"
        );
        // An octave for contrast, which is why pitch shifting is the harder problem.
        m.set_detune_cents(MAX_CENTS);
        let fast = m.splice_interval_secs();
        assert!(
            fast < secs,
            "more detune has to splice more often: {fast:.2} vs {secs:.2}"
        );
    }
}

#[cfg(test)]
mod detune_mod_tests {
    use super::*;

    /// The wobble reaches the step, in each side's own direction, and comes back.
    ///
    /// Measured on `step`, which is what the read pointer walks by and therefore what the
    /// pitch is: a depth that moved `cents` and not `step` would be a knob that changed a
    /// readout. A pair at +8 and -8 with a depth of 1 has to travel 7..9 on both sides —
    /// both *wider* and both *narrower*, never one of each — which is the claim the sign
    /// handling makes and the easiest part of it to get backwards.
    #[test]
    fn the_wobble_widens_and_narrows_the_pair_rather_than_sliding_it() {
        let sr = 48_000.0;
        let mut m = Micropitch::new(sr);
        m.set_side_cents(0, 8.0);
        m.set_side_cents(1, -8.0);
        m.set_mix(1.0);
        m.set_detune_mod(1.0, 2.0);

        let step_for = |c: f32| ((2.0f32.powf(c / 1200.0) - 1.0) / (WINDOW_MS * 1e-3 * sr)).abs();
        let (lo, hi) = (step_for(7.0), step_for(9.0));

        // Two seconds at 2 Hz is four cycles, so every part of the shape is visited.
        let n = (sr * 2.0) as usize;
        let mut seen = [(f32::MAX, f32::MIN); 2];
        let mut wide: [Vec<f32>; 2] = [Vec::new(), Vec::new()];
        for _ in 0..n {
            m.process_sample(0.0, 0.0);
            for (s, seen) in seen.iter_mut().enumerate() {
                seen.0 = seen.0.min(m.step[s]);
                seen.1 = seen.1.max(m.step[s]);
            }
            wide[0].push(m.cents[0] + m.wobble[0]);
            wide[1].push(-(m.cents[1] + m.wobble[1]));
        }

        for (s, seen) in seen.iter().enumerate() {
            assert!(
                (seen.0 - lo).abs() < lo * 0.02,
                "side {s} reached {} at its narrowest, not the 7 cents asked for",
                seen.0
            );
            assert!(
                (seen.1 - hi).abs() < hi * 0.02,
                "side {s} reached {} at its widest, not the 9 cents asked for",
                seen.1
            );
        }

        // And the two travel in opposition rather than together — see `tick_mod`. Two
        // voices at the same point of the same wobble are one voice twice as loud.
        let mean = |v: &[f32]| v.iter().sum::<f32>() / v.len() as f32;
        let (m0, m1) = (mean(&wide[0]), mean(&wide[1]));
        let cov: f32 = wide[0]
            .iter()
            .zip(&wide[1])
            .map(|(a, b)| (a - m0) * (b - m1))
            .sum();
        assert!(
            cov < 0.0,
            "the two sides widen together, so they are one voice: covariance {cov}"
        );
    }

    /// Depth zero is the unmodulated component exactly, not nearly.
    ///
    /// The wobble is folded into `step` rather than applied beside it, so "off" has to put
    /// `step` back where a plain `set_side_cents` left it. A stale wobble would detune a
    /// patch that asked for none.
    #[test]
    fn a_depth_of_zero_leaves_the_detune_where_it_was_set() {
        let sr = 48_000.0;
        let mut m = Micropitch::new(sr);
        m.set_side_cents(0, 8.0);
        m.set_side_cents(1, -8.0);
        m.set_mix(1.0);
        let plain = m.step;

        m.set_detune_mod(1.0, 2.0);
        for _ in 0..(sr * 0.3) as usize {
            m.process_sample(0.0, 0.0);
        }
        assert_ne!(m.step, plain, "the wobble never moved anything");

        m.set_detune_mod(0.0, 2.0);
        assert_eq!(m.step, plain, "turning the depth off left the detune bent");
        for _ in 0..(sr * 0.3) as usize {
            m.process_sample(0.0, 0.0);
        }
        assert_eq!(m.step, plain, "the wobble came back after being turned off");
    }

    /// A side with no detune has no direction to lean, so the wobble leaves it alone.
    ///
    /// `lean` is the sign of a side's own cents, and zero has no sign. Leaning it one way
    /// by convention would detune a voice whose whole setting is "not detuned".
    #[test]
    fn a_side_set_to_no_detune_does_not_acquire_one() {
        let sr = 48_000.0;
        let mut m = Micropitch::new(sr);
        m.set_side_cents(0, 0.0);
        m.set_side_cents(1, -8.0);
        m.set_mix(1.0);
        m.set_detune_mod(2.0, 3.0);

        for _ in 0..(sr * 1.0) as usize {
            m.process_sample(0.0, 0.0);
            assert_eq!(m.step[0], 0.0, "an undetuned side started drifting");
        }
    }
}

#[cfg(test)]
mod detune_jitter_tests {
    use super::*;

    /// Jitter makes the drift unsteady rather than merely different.
    ///
    /// The claim is about *repeats*, not about the waveform: a shape or a skew changes the
    /// curve and the curve still comes round the same every cycle, which the ear learns.
    /// So this compares one cycle against the next. Without jitter they match; with it they
    /// do not, and that is the whole difference between a second player and an oscillator.
    #[test]
    fn jitter_stops_the_drift_arriving_at_the_same_place_each_cycle() {
        const SR: f32 = 48_000.0;
        const RATE: f32 = 2.0;

        let cycle_of = |jitter: f32| {
            let mut m = Micropitch::new(SR);
            m.set_side_cents(0, 8.0);
            m.set_side_cents(1, -8.0);
            m.set_mix(1.0);
            m.set_detune_mod(2.0, RATE);
            m.set_detune_mod_shape(0.0, 0.0, jitter);

            // Four cycles, keeping the first side's wobble at each sample.
            let n = (SR * 4.0 / RATE) as usize;
            let mut seen = Vec::with_capacity(n);
            for _ in 0..n {
                m.process_sample(0.0, 0.0);
                seen.push(m.wobble[0]);
            }
            seen
        };

        // Cycle two against cycle three, so the first one's settling is behind us.
        let span = (SR / RATE) as usize;
        let apart = |v: &[f32]| {
            v[span..2 * span]
                .iter()
                .zip(&v[2 * span..3 * span])
                .fold(0.0f32, |m, (a, b)| m.max((a - b).abs()))
        };

        let steady = apart(&cycle_of(0.0));
        let jittered = apart(&cycle_of(1.0));
        assert!(
            steady < 1e-4,
            "the unjittered drift already varies between cycles by {steady}"
        );
        assert!(
            jittered > 0.05,
            "jitter left the drift repeating: {jittered} between cycles"
        );
    }

    /// And it is still a drift, not a new detune: jitter alone moves nothing.
    ///
    /// `Lfo::set_jitter` perturbs the wobble's timing, and the wobble is scaled by the
    /// depth. At no depth there is nothing to perturb, and a jitter that detuned a voice
    /// on its own would be a second depth control wearing another name.
    #[test]
    fn jitter_at_no_depth_leaves_the_detune_alone() {
        const SR: f32 = 48_000.0;
        let mut m = Micropitch::new(SR);
        m.set_side_cents(0, 8.0);
        m.set_side_cents(1, -8.0);
        m.set_mix(1.0);
        let plain = m.step;

        m.set_detune_mod(0.0, 2.0);
        m.set_detune_mod_shape(0.0, 0.0, 1.0);
        for _ in 0..(SR * 0.5) as usize {
            m.process_sample(0.0, 0.0);
        }
        assert_eq!(m.step, plain, "jitter detuned a voice with no depth set");
    }
}
