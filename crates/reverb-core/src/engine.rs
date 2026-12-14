//! The whole chain in one place, so that what a preset does can be measured.
//!
//! Every other module here is a component that knows nothing about the signal chain.
//! This one is the chain, and it is the exception on purpose: while the assembly lived in
//! the plugin crate, nothing could measure what a preset sounds like, only what its
//! pieces do one at a time, and two notes once quoted mixing times that reproduced under
//! no method available (R53, R52). An engine over plain slices is what lets
//! `reverb-measure` drive the instrument rather than its parts.
//!
//! ```text
//!                             ┌──────────────┐
//!   in ───┬── × In→Delay ────►│ stereo delay │──┬──► × Delay Level ──┐
//!         │                   │ fb/cross/damp│  │                    │
//!         │                   └──────────────┘  │                    ├─► wet ─┐
//!         │                                     × Send               │        │
//!         │                                     │                    │        ▼
//!         ├── × In→Reverb ──────────────────────┴─► predelay ─► FDN ─┘      Mix ──► × Out ──► out
//!         │                                                     × Late Level        ▲
//!         └──────────────────────────────────────────────────── dry ────────────────┘
//! ```
//!
//! Five controls decide what is heard: the two input feeds, the send between the halves,
//! and the two output levels. Series and parallel are positions on them rather than a
//! routing mode (ADR-0029): In→Reverb at zero with the send up puts the halves in series;
//! both feeds up with the send at zero is parallel; Late Level at zero is a pure stereo
//! delay; Delay Level and Send at zero is a plain reverb with the delay running but
//! inaudible. `the_feeds_place_the_halves_in_series_or_parallel` holds that table.
//!
//! **Settings are made on the components, not on this.** `delay_mut` and the rest hand
//! out the pieces, because a config struct over every parameter of every component would
//! be a second copy of all of them, kept in step by hand. What this owns is the routing:
//! the order, the feeds, the levels, and which stage the gate acts at.
//!
//! **Levels are ramps the caller renders.** A host smooths a parameter its own way, and a
//! block-linear approximation of that is audibly not the same on a moving fader, so the
//! caller writes a value per sample into [`Engine::levels_mut`] and this reads them.
//! Measurement fills them with a constant through [`Engine::set_levels`].

use crate::dynamics::Dynamics;
use crate::limiter::Limiter;
use crate::{Biquad, DelayLine, Fdn, Gate, Micropitch, Reverb, StereoDelay, Tremolo};

/// Lowest frequency the post high-pass can be set to, and the value at which it is off.
pub const POST_HP_MIN_HZ: f32 = 20.0;

/// Highest frequency the post low-pass can be set to, and the value at which it is off.
pub const POST_LP_MAX_HZ: f32 = 20_000.0;

/// Butterworth, so two cascaded stages are maximally flat rather than peaking.
pub const BUTTERWORTH_Q: f32 = core::f32::consts::FRAC_1_SQRT_2;

/// Where in the chain the gate acts.
///
/// Two positions and not one, because they are different effects. Ahead of the effects it
/// is a dynamic feed: quiet playing never reaches the delay or the network, and the dry
/// path the listener hears underneath is untouched. On the wet output, keyed on the dry,
/// it chops the tail when the source stops, which is the gated-reverb sound. ADR-0037.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum GateAt {
    #[default]
    Off,
    IntoEffects,
    WetOutput,
}

/// Where in the chain the tremolo acts.
///
/// Two positions for the same reason the gate has two, and the same two signals: ahead of
/// the dry split it is the pedal in front of the amp, and the dry the listener hears under
/// the effects pulses with them; on the effect feed it is a tremolo on a send, and the dry
/// stays a steady reference underneath. Mix decides how much that distinction is worth, so
/// at full wet the two positions are the same thing.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum TremAt {
    #[default]
    Off,
    Input,
    IntoEffects,
}

/// The routing decisions that are not levels, resolved for one block.
#[derive(Clone, Copy, Debug)]
pub struct Routing {
    /// Collapse the input to mono before anything downstream sees it. A mono source on a
    /// stereo track arrives as two identical channels and the host cannot say so, so this
    /// is the caller's statement about its own input.
    pub mono_in: bool,
    /// Collapse the output after the wet path has been allowed to develop its field.
    pub mono_out: bool,
    pub gate_at: GateAt,
    pub trem_at: TremAt,
    /// How much of the delay's input is the mono sum rather than the side's own channel.
    pub input_focus: f32,
    pub predelay_ms: f32,
    pub post_hp_hz: f32,
    pub post_lp_hz: f32,
}

impl Default for Routing {
    fn default() -> Self {
        Self {
            mono_in: false,
            mono_out: false,
            gate_at: GateAt::Off,
            trem_at: TremAt::Off,
            input_focus: 0.0,
            predelay_ms: 0.0,
            post_hp_hz: POST_HP_MIN_HZ,
            post_lp_hz: POST_LP_MAX_HZ,
        }
    }
}

/// The five controls that place the halves, plus mix and output gain, as one value each.
///
/// For callers that do not smooth: [`Engine::set_levels`] fills every ramp with these.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Levels {
    pub input_to_delay: f32,
    pub input_to_reverb: f32,
    pub send: f32,
    pub delay_level: f32,
    pub late_level: f32,
    pub mix: f32,
    pub output_gain: f32,
}

impl Default for Levels {
    fn default() -> Self {
        Self {
            input_to_delay: 1.0,
            input_to_reverb: 1.0,
            send: 0.0,
            delay_level: 1.0,
            late_level: 1.0,
            mix: 1.0,
            output_gain: 1.0,
        }
    }
}

/// The per-sample level ramps, for a caller that smooths its own parameters.
///
/// Each slice is `max_block` long; only the first `n` entries of each are read by a block
/// of `n` samples.
pub struct LevelRamps<'a> {
    pub input_to_delay: &'a mut [f32],
    pub input_to_reverb: &'a mut [f32],
    pub send: &'a mut [f32],
    pub delay_level: &'a mut [f32],
    pub late_level: &'a mut [f32],
    pub mix: &'a mut [f32],
    pub output_gain: &'a mut [f32],
}

/// What the delay is given.
///
/// The left level is held constant across the focus sweep, so turning focus up does not
/// change how loud the first repeat is. A free function so the routing positions can be
/// stated as a table in a test rather than inferred from the process loop (R21).
pub fn delay_input(fed_l: f32, fed_r: f32, focus: f32, feed: f32) -> (f32, f32) {
    let mono = 0.5 * (fed_l + fed_r);
    (
        feed * ((1.0 - focus) * fed_l + focus * mono),
        feed * ((1.0 - focus) * fed_r),
    )
}

/// What the reverb is given, before its pre-delay: `feed` is In→Reverb and `send` is
/// Delay→Reverb. R21.
pub fn reverb_input(fed: f32, delayed: f32, feed: f32, send: f32) -> f32 {
    fed * feed + delayed * send
}

/// The assembled instrument: delay and network, their feeds, and the shared output stage.
pub struct Engine {
    sample_rate: f32,
    max_block: usize,

    delay: StereoDelay,
    predelay: [DelayLine; 2],
    late: Fdn,
    micropitch: Micropitch,
    tremolo: Tremolo,
    gate: Gate,
    dynamics: Dynamics,
    limiter: Limiter,

    post_hp: [Biquad; 2],
    post_lp: [Biquad; 2],
    post_hp_hz: f32,
    post_lp_hz: f32,

    dry: [Vec<f32>; 2],
    /// The dry signal as the effects hear it: the gated copy when the gate is ahead of
    /// them. Separate from `dry`, because gating what the delay is fed must not gate what
    /// the listener hears underneath it.
    fed: [Vec<f32>; 2],
    din: [Vec<f32>; 2],
    del: [Vec<f32>; 2],
    send: [Vec<f32>; 2],
    wet: [Vec<f32>; 2],
    ramps: [Vec<f32>; 7],
}

impl Engine {
    /// Allocate for `max_block` samples a block and `max_delay_secs` of delay.
    ///
    /// Every buffer this needs is taken here, off the audio thread, which is the contract
    /// in the crate header: `process` allocates nothing.
    pub fn new(
        sample_rate: f32,
        max_block: usize,
        max_delay_secs: f32,
        predelay_secs: f32,
    ) -> Self {
        let predelay_samples = (predelay_secs * sample_rate) as usize + 8;
        let buffer = || [vec![0.0; max_block], vec![0.0; max_block]];
        Self {
            sample_rate,
            max_block,
            delay: StereoDelay::new(sample_rate, max_delay_secs),
            predelay: [
                DelayLine::new(predelay_samples),
                DelayLine::new(predelay_samples),
            ],
            late: Fdn::new(sample_rate),
            micropitch: Micropitch::new(sample_rate),
            tremolo: Tremolo::new(sample_rate),
            gate: Gate::new(sample_rate),
            dynamics: Dynamics::new(sample_rate),
            limiter: Limiter::new(sample_rate),
            post_hp: [Biquad::highpass(POST_HP_MIN_HZ, BUTTERWORTH_Q, sample_rate); 2],
            post_lp: [Biquad::lowpass(POST_LP_MAX_HZ, BUTTERWORTH_Q, sample_rate); 2],
            post_hp_hz: POST_HP_MIN_HZ,
            post_lp_hz: POST_LP_MAX_HZ,
            dry: buffer(),
            fed: buffer(),
            din: buffer(),
            del: buffer(),
            send: buffer(),
            wet: buffer(),
            ramps: std::array::from_fn(|_| vec![1.0; max_block]),
        }
    }

    /// Re-allocate for a new sample rate or block size, off the audio thread.
    ///
    /// Component settings survive: a host changing block size mid-session must not reset
    /// the instrument to its defaults, and every setting is re-applied per block anyway.
    pub fn prepare(
        &mut self,
        sample_rate: f32,
        max_block: usize,
        max_delay_secs: f32,
        predelay_secs: f32,
    ) {
        self.sample_rate = sample_rate;
        self.max_block = max_block;
        self.late.prepare(sample_rate, max_block);
        self.delay.set_sample_rate(sample_rate, max_delay_secs);
        self.micropitch.prepare(sample_rate);
        self.tremolo.prepare(sample_rate);
        self.gate.prepare(sample_rate);
        self.limiter.prepare(sample_rate);
        self.dynamics.prepare(sample_rate);
        let predelay_samples = (predelay_secs * sample_rate) as usize + 8;
        self.predelay = [
            DelayLine::new(predelay_samples),
            DelayLine::new(predelay_samples),
        ];
        for buffer in self
            .dry
            .iter_mut()
            .chain(self.fed.iter_mut())
            .chain(self.din.iter_mut())
            .chain(self.del.iter_mut())
            .chain(self.send.iter_mut())
            .chain(self.wet.iter_mut())
        {
            buffer.clear();
            buffer.resize(max_block, 0.0);
        }
        for ramp in &mut self.ramps {
            let held = ramp.first().copied().unwrap_or(1.0);
            ramp.clear();
            ramp.resize(max_block, held);
        }
        // The filters are the one piece whose coefficients depend on the sample rate and
        // are not re-applied per block unless their cutoff moves, so they are redesigned
        // here at whatever cutoff is current.
        let (hp, lp) = (self.post_hp_hz, self.post_lp_hz);
        for f in &mut self.post_hp {
            f.set_highpass(hp, BUTTERWORTH_Q, sample_rate);
            f.reset();
        }
        for f in &mut self.post_lp {
            f.set_lowpass(lp, BUTTERWORTH_Q, sample_rate);
            f.reset();
        }
    }

    /// The longest block this can be given. A longer one is the caller's error to catch:
    /// the audio thread cannot grow a buffer.
    pub fn max_block(&self) -> usize {
        self.max_block
    }

    pub fn sample_rate(&self) -> f32 {
        self.sample_rate
    }

    pub fn delay(&self) -> &StereoDelay {
        &self.delay
    }

    pub fn delay_mut(&mut self) -> &mut StereoDelay {
        &mut self.delay
    }

    pub fn late(&self) -> &Fdn {
        &self.late
    }

    pub fn late_mut(&mut self) -> &mut Fdn {
        &mut self.late
    }

    pub fn micropitch_mut(&mut self) -> &mut Micropitch {
        &mut self.micropitch
    }

    pub fn tremolo_mut(&mut self) -> &mut Tremolo {
        &mut self.tremolo
    }

    pub fn gate_mut(&mut self) -> &mut Gate {
        &mut self.gate
    }

    pub fn dynamics(&self) -> &Dynamics {
        &self.dynamics
    }

    pub fn dynamics_mut(&mut self) -> &mut Dynamics {
        &mut self.dynamics
    }

    pub fn limiter_mut(&mut self) -> &mut Limiter {
        &mut self.limiter
    }

    /// The level ramps, to be written before each block by a caller that smooths.
    pub fn levels_mut(&mut self) -> LevelRamps<'_> {
        let [a, b, c, d, e, f, g] = &mut self.ramps;
        LevelRamps {
            input_to_delay: a,
            input_to_reverb: b,
            send: c,
            delay_level: d,
            late_level: e,
            mix: f,
            output_gain: g,
        }
    }

    /// Hold every level constant for the blocks that follow.
    pub fn set_levels(&mut self, levels: Levels) {
        let values = [
            levels.input_to_delay,
            levels.input_to_reverb,
            levels.send,
            levels.delay_level,
            levels.late_level,
            levels.mix,
            levels.output_gain,
        ];
        for (ramp, value) in self.ramps.iter_mut().zip(values) {
            ramp.fill(value);
        }
    }

    /// Clear every tail, so the next block starts from silence.
    pub fn clear(&mut self) {
        self.delay.clear();
        for line in &mut self.predelay {
            line.clear();
        }
        self.late.reset();
        self.tremolo.reset();
        self.gate.reset();
        self.dynamics.reset();
        self.limiter.reset();
        for filter in self.post_hp.iter_mut().chain(self.post_lp.iter_mut()) {
            filter.reset();
        }
    }

    /// Run a block, writing the result over the input.
    pub fn process_in_place(&mut self, routing: &Routing, left: &mut [f32], right: &mut [f32]) {
        let n = left.len().min(right.len()).min(self.max_block);
        self.dry[0][..n].copy_from_slice(&left[..n]);
        self.dry[1][..n].copy_from_slice(&right[..n]);
        self.run(routing, n, left, right);
    }

    /// Run a block from separate input and output buffers.
    pub fn process(
        &mut self,
        routing: &Routing,
        in_l: &[f32],
        in_r: &[f32],
        out_l: &mut [f32],
        out_r: &mut [f32],
    ) {
        let n = in_l
            .len()
            .min(in_r.len())
            .min(out_l.len())
            .min(out_r.len())
            .min(self.max_block);
        self.dry[0][..n].copy_from_slice(&in_l[..n]);
        self.dry[1][..n].copy_from_slice(&in_r[..n]);
        self.run(routing, n, out_l, out_r);
    }

    /// The chain itself, from `self.dry` to the output slices.
    fn run(&mut self, routing: &Routing, n: usize, out_l: &mut [f32], out_r: &mut [f32]) {
        // Retuned only on a change: a biquad recomputes five coefficients, and a control
        // that is not moving should not pay for that every block.
        let hp_hz = routing.post_hp_hz;
        let lp_hz = routing.post_lp_hz;
        if hp_hz != self.post_hp_hz {
            self.post_hp_hz = hp_hz;
            for f in &mut self.post_hp {
                f.set_highpass(hp_hz, BUTTERWORTH_Q, self.sample_rate);
            }
        }
        if lp_hz != self.post_lp_hz {
            self.post_lp_hz = lp_hz;
            for f in &mut self.post_lp {
                f.set_lowpass(lp_hz, BUTTERWORTH_Q, self.sample_rate);
            }
        }
        // At the extremes the filters are bypassed outright, so "off" is truly off.
        let hp_active = hp_hz > POST_HP_MIN_HZ * 1.001;
        let lp_active = lp_hz < POST_LP_MAX_HZ * 0.999;
        if !hp_active {
            for f in &mut self.post_hp {
                f.reset();
            }
        }
        if !lp_active {
            for f in &mut self.post_lp {
                f.reset();
            }
        }

        let predelay_samples = ((routing.predelay_ms * 1e-3 * self.sample_rate) as usize)
            .clamp(1, self.predelay[0].max_delay() - 1);

        if routing.mono_in {
            for k in 0..n {
                let m = 0.5 * (self.dry[0][k] + self.dry[1][k]);
                self.dry[0][k] = m;
                self.dry[1][k] = m;
            }
        }

        // Ahead of the dry split, so what the listener hears underneath pulses with the
        // effects. The split is below, so putting this above it is the whole difference
        // between the two positions.
        if routing.trem_at == TremAt::Input {
            let (dry_l, dry_r) = self.dry.split_at_mut(1);
            self.tremolo
                .process_in_place(&mut dry_l[0][..n], &mut dry_r[0][..n]);
        }

        // The gate ahead of the effects, keyed on the signal it is attenuating.
        let gating = routing.gate_at == GateAt::IntoEffects;
        for k in 0..n {
            let (dry_l, dry_r) = (self.dry[0][k], self.dry[1][k]);
            let (l, r) = if gating {
                self.gate.process_sample(dry_l, dry_r, dry_l, dry_r)
            } else {
                (dry_l, dry_r)
            };
            self.fed[0][k] = l;
            self.fed[1][k] = r;
        }

        // On the effect feed only, after the gate, so a gate set Into Effects decides what
        // the tremolo is given rather than the other way round. Both orders are defensible
        // and this one keeps `fed` meaning one thing: what the effects are about to hear.
        if routing.trem_at == TremAt::IntoEffects {
            let (fed_l, fed_r) = self.fed.split_at_mut(1);
            self.tremolo
                .process_in_place(&mut fed_l[0][..n], &mut fed_r[0][..n]);
        }

        // The delay's feed, taken from `fed` so a gate set Into Effects applies to it.
        for k in 0..n {
            let (l, r) = delay_input(
                self.fed[0][k],
                self.fed[1][k],
                routing.input_focus,
                self.ramps[0][k],
            );
            self.din[0][k] = l;
            self.din[1][k] = r;
        }

        let (din, del) = (&self.din, &mut self.del);
        let (del_l, del_r) = del.split_at_mut(1);
        self.delay.process(
            &din[0][..n],
            &din[1][..n],
            &mut del_l[0][..n],
            &mut del_r[0][..n],
        );

        // Two pre-delay lines rather than one. In the mono cases both sides carry the
        // same signal and the network sums them, so this is arithmetically identical to
        // the single line it replaces — the pre-delay is linear and both sides use the
        // same delay, so summing after it equals summing before. In the stereo cases it
        // is what lets left and right reach the network as themselves.
        for k in 0..n {
            let feed = self.ramps[1][k];
            let send = self.ramps[2][k];
            for ch in 0..2 {
                self.predelay[ch].write(reverb_input(self.fed[ch][k], self.del[ch][k], feed, send));
                self.send[ch][k] = self.predelay[ch].tap(predelay_samples);
            }
        }

        let (snd, wet) = (&self.send, &mut self.wet);
        let (wet_l, wet_r) = wet.split_at_mut(1);
        self.late.process(
            &snd[0][..n],
            &snd[1][..n],
            &mut wet_l[0][..n],
            &mut wet_r[0][..n],
        );

        for k in 0..n {
            let delay_level = self.ramps[3][k];
            let late_level = self.ramps[4][k];
            let mix = self.ramps[5][k];
            let gain = self.ramps[6][k];
            let (dry_l, dry_r) = (self.dry[0][k], self.dry[1][k]);

            let mut wet_l = self.del[0][k] * delay_level + self.wet[0][k] * late_level;
            let mut wet_r = self.del[1][k] * delay_level + self.wet[1][k] * late_level;

            // Keyed on the dry rather than on the tail it is cutting: self-keying would
            // follow the tail's own decay and only shorten it.
            if routing.gate_at == GateAt::WetOutput {
                let (l, r) = self.gate.process_sample(wet_l, wet_r, dry_l, dry_r);
                wet_l = l;
                wet_r = r;
            }
            // On the summed wet path, so it widens delay and reverb together, and ahead
            // of the post filters so the detuned copy stays inside the same band.
            let detuned = self.micropitch.process_sample(wet_l, wet_r);
            wet_l = detuned.0;
            wet_r = detuned.1;

            // Wet only. Filtering the dry as well would make this an EQ on the track
            // rather than a reverb tone control.
            if hp_active {
                wet_l = self.post_hp[0].process(wet_l);
                wet_r = self.post_hp[1].process(wet_r);
            }
            if lp_active {
                wet_l = self.post_lp[0].process(wet_l);
                wet_r = self.post_lp[1].process(wet_r);
            }

            // Last thing on the wet, so what steps back is the whole of it, and keyed on
            // the input as the wet gate is.
            let ducked = self.dynamics.process_sample(wet_l, wet_r, dry_l, dry_r);
            wet_l = ducked.0;
            wet_r = ducked.1;

            let mut left = (dry_l * (1.0 - mix) + wet_l * mix) * gain;
            let mut right = (dry_r * (1.0 - mix) + wet_r * mix) * gain;

            if routing.mono_out {
                let m = 0.5 * (left + right);
                left = m;
                right = m;
            }

            // After the mix, the gain and the collapse: it bounds what leaves, and
            // anything placed after a limiter is a way to exceed its ceiling.
            let (left, right) = self.limiter.process_sample(left, right);
            out_l[k] = left;
            out_r[k] = right;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::DensitySpine;

    const SR: f32 = 48_000.0;

    fn engine() -> Engine {
        let mut e = Engine::new(SR, 512, 1.0, 0.2);
        e.delay_mut().set_times_ms(50.0, 50.0);
        e.delay_mut().snap_times();
        e.delay_mut().set_feedback(0.5);
        e.delay_mut().set_crossfeed(0.0);
        e.late_mut().set_t60(1.0);
        DensitySpine::new(0.5).apply_to(e.late_mut());
        e
    }

    /// A single-line slapback is reachable, and this is the whole list of what it needs.
    ///
    /// Mono out does not make one line: `MonoToMono` sums the input and collapses the
    /// output at the very end, so two sides running differently are still two delays when
    /// they are added up (R56). What makes one line is the sides being the same signal,
    /// which is a property of the settings rather than of the mode — so this test is the
    /// recipe, and it fails if any part of the chain starts decorrelating the sides on
    /// its own.
    #[test]
    fn a_single_line_slapback_is_what_these_settings_reach() {
        let single = crate::Settings {
            channels: crate::Channels::MonoToMono,
            // Equal times and equal feedback: Link R to L, and the feedback link.
            delay_ms: (115.0, 115.0),
            delay_offset: (0.0, 0.0),
            feedback: (0.25, 0.25),
            // No sweep. A sweep is allowed, but only with the sides in phase: at the
            // default quarter turn the two copies sweep apart and the collapse sums a
            // comb rather than one echo.
            mod_depth_ms: 0.0,
            // Character's tape flavour is the one block that decorrelates the sides by
            // design — two heads are not the same head — so a single line wants it off.
            character: 0.0,
            levels: crate::Levels {
                input_to_delay: 1.0,
                input_to_reverb: 0.0,
                send: 0.0,
                delay_level: 1.0,
                late_level: 0.0,
                mix: 1.0,
                output_gain: 1.0,
            },
            ..crate::Settings::base()
        };

        // Measured with the collapse off, because collapsing is what would hide a
        // difference between the sides.
        let open = crate::Settings {
            channels: crate::Channels::MonoToStereo,
            ..single
        };
        let mut engine = Engine::new(SR, 256, 4.0, 0.5);
        let routing = open.apply_to(&mut engine);

        let warm = (SR * 0.3) as usize;
        let n = warm + (SR * 0.5) as usize;
        let mut input = vec![0.0f32; n];
        input[warm] = 0.5;
        let silence = vec![0.0f32; n];
        let (mut left, mut right) = (vec![0.0f32; n], vec![0.0f32; n]);
        let mut at = 0;
        while at < n {
            let take = 256.min(n - at);
            engine.process(
                &routing,
                &input[at..at + take],
                &silence[at..at + take],
                &mut left[at..at + take],
                &mut right[at..at + take],
            );
            at += take;
        }

        let diff: f32 = left
            .iter()
            .zip(&right)
            .map(|(l, r)| (l - r) * (l - r))
            .sum();
        let sum: f32 = left
            .iter()
            .zip(&right)
            .map(|(l, r)| (l + r) * (l + r))
            .sum();
        assert!(sum > 0.0, "nothing came out");
        let db = 10.0 * (diff / sum).max(1e-12).log10();
        assert!(
            db < -60.0,
            "the two sides are {db:.1} dB apart, not one line"
        );
    }

    /// Feed an impulse and collect the output, a block at a time.
    fn run(e: &mut Engine, routing: &Routing, len: usize, block: usize) -> (Vec<f32>, Vec<f32>) {
        let mut input = vec![0.0f32; len];
        input[0] = 0.1;
        let (mut l, mut r) = (Vec::new(), Vec::new());
        let (mut ol, mut or) = (vec![0.0f32; block], vec![0.0f32; block]);
        for chunk in input.chunks(block) {
            let n = chunk.len();
            e.process(routing, chunk, chunk, &mut ol[..n], &mut or[..n]);
            l.extend_from_slice(&ol[..n]);
            r.extend_from_slice(&or[..n]);
        }
        (l, r)
    }

    /// A steady tone rather than the impulse [`run`] uses: a tremolo is an envelope, and
    /// an impulse has no envelope to shape.
    fn run_tone(e: &mut Engine, routing: &Routing, len: usize, block: usize) -> Vec<f32> {
        let input: Vec<f32> = (0..len)
            .map(|k| 0.2 * (k as f32 * 400.0 * std::f32::consts::TAU / SR).sin())
            .collect();
        let mut out = Vec::new();
        let (mut ol, mut or) = (vec![0.0f32; block], vec![0.0f32; block]);
        for chunk in input.chunks(block) {
            let n = chunk.len();
            e.process(routing, chunk, chunk, &mut ol[..n], &mut or[..n]);
            out.extend_from_slice(&ol[..n]);
        }
        out
    }

    /// Peak-to-trough swing of the output's envelope, as a fraction of its peak.
    fn pulse_depth(v: &[f32]) -> f32 {
        let window = (SR * 0.002) as usize;
        let env: Vec<f32> = v
            .chunks(window)
            .map(|c| c.iter().fold(0.0f32, |m, x| m.max(x.abs())))
            .collect();
        // Skip the first windows: the delay and the network are still filling.
        let settled = &env[env.len() / 2..];
        let hi = settled.iter().fold(0.0f32, |m, &x| m.max(x));
        let lo = settled.iter().fold(f32::MAX, |m, &x| m.min(x));
        if hi <= 0.0 {
            0.0
        } else {
            (hi - lo) / hi
        }
    }

    /// 8 Hz, so one tremolo period is 125 ms and a delay time can be placed against it.
    const TREM_HZ: f32 = 8.0;

    fn tremolo_engine_at(at: TremAt, levels: Levels, delay_ms: f32) -> (Engine, Routing) {
        let mut e = engine();
        e.delay_mut().set_times_ms(delay_ms, delay_ms);
        e.delay_mut().snap_times();
        e.set_levels(levels);
        let trem = e.tremolo_mut();
        trem.set_rate(TREM_HZ);
        trem.set_depth(1.0);
        (
            e,
            Routing {
                trem_at: at,
                ..Routing::default()
            },
        )
    }

    /// The claim in [`TremAt`]'s own documentation, isolated from the wet path.
    ///
    /// The wet path is identical under both positions — `fed` is copied from `dry`, so
    /// `Input` reaches the effects too — and the only difference is whether the dry in the
    /// output mix pulses. Silencing the wet path is what makes that difference the only
    /// thing the assertion can see. Measuring it with the wet path *open* says something
    /// else entirely, which is
    /// `which_tremolo_position_pulses_deeper_depends_on_the_delay_time` below.
    #[test]
    fn the_tremolo_positions_differ_by_whether_the_dry_pulses() {
        let len = (SR * 0.5) as usize;
        let dry_only = Levels {
            mix: 0.5,
            delay_level: 0.0,
            late_level: 0.0,
            ..Levels::default()
        };

        let (mut a, ra) = tremolo_engine_at(TremAt::Input, dry_only, 50.0);
        let (mut b, rb) = tremolo_engine_at(TremAt::IntoEffects, dry_only, 50.0);
        let pulsing = pulse_depth(&run_tone(&mut a, &ra, len, 128));
        let flat = pulse_depth(&run_tone(&mut b, &rb, len, 128));
        assert!(
            pulsing > 0.9,
            "Input should pulse the dry to silence at full depth, got {pulsing:.3}"
        );
        assert!(
            flat < 0.01,
            "Into Effects should leave the dry alone, got {flat:.3}"
        );

        // At full wet the dry term is multiplied by zero, so the only signal left has
        // been through the tremolo either way and the two must agree sample for sample.
        let wet = Levels {
            mix: 1.0,
            ..Levels::default()
        };
        let (mut c, rc) = tremolo_engine_at(TremAt::Input, wet, 50.0);
        let (mut d, rd) = tremolo_engine_at(TremAt::IntoEffects, wet, 50.0);
        let wet_in = run_tone(&mut c, &rc, len, 128);
        let wet_fed = run_tone(&mut d, &rd, len, 128);
        let worst = wet_in
            .iter()
            .zip(&wet_fed)
            .map(|(x, y)| (x - y).abs())
            .fold(0.0f32, f32::max);
        assert!(
            worst < 1e-6,
            "at full wet the positions differed by {worst}"
        );
    }

    /// Which position pulses deeper is not a property of the positions.
    ///
    /// A tremolo in front of a delay sends a pulsing signal into it, and the repeat comes
    /// back a delay time later still pulsing. Where that lands against the tremolo's own
    /// cycle decides whether the repeat deepens the pulse or fills its troughs: at a whole
    /// period the two agree and the dry's pulse survives nearly intact, and at half a
    /// period they oppose and most of it cancels. A tremolo on the send cannot do either,
    /// because its dry is steady — so it is the *steadier* of the two at some delay times
    /// and the livelier at others.
    ///
    /// This was measured after the first version of the test above asserted the opposite
    /// and failed. The engineering log entry carries the sweep.
    #[test]
    fn which_tremolo_position_pulses_deeper_depends_on_the_delay_time() {
        let len = (SR * 1.0) as usize;
        let levels = Levels {
            mix: 0.5,
            late_level: 0.0,
            ..Levels::default()
        };
        let period_ms = 1_000.0 / TREM_HZ;

        let depth = |at, delay_ms| {
            let (mut e, r) = tremolo_engine_at(at, levels, delay_ms);
            pulse_depth(&run_tone(&mut e, &r, len, 128))
        };

        // One whole period: the repeat pulses in step with the dry.
        let in_front = depth(TremAt::Input, period_ms);
        let on_send = depth(TremAt::IntoEffects, period_ms);
        assert!(
            in_front > on_send + 0.1,
            "at one period in front should be deeper: {in_front:.3} vs {on_send:.3}"
        );

        // Half a period: the repeat arrives in opposition and fills the troughs, and the
        // ordering reverses. Nothing about the two positions changed.
        let in_front = depth(TremAt::Input, period_ms * 0.5);
        let on_send = depth(TremAt::IntoEffects, period_ms * 0.5);
        assert!(
            on_send > in_front + 0.05,
            "at half a period the send should be deeper: {on_send:.3} vs {in_front:.3}"
        );
    }

    /// Off is off: the chain is bit-identical to one with no tremolo in it.
    #[test]
    fn a_tremolo_set_off_changes_nothing_at_any_depth() {
        let len = (SR * 0.25) as usize;
        let mut plain = engine();
        plain.set_levels(Levels::default());
        let reference = run_tone(&mut plain, &Routing::default(), len, 128);

        let mut loud = engine();
        loud.set_levels(Levels::default());
        loud.tremolo_mut().set_depth(1.0);
        loud.tremolo_mut().set_rate(8.0);
        let off = run_tone(
            &mut loud,
            &Routing {
                trem_at: TremAt::Off,
                ..Routing::default()
            },
            len,
            128,
        );
        assert_eq!(reference, off);
    }

    fn energy(v: &[f32], from_ms: f32, to_ms: f32) -> f32 {
        let a = (from_ms * 1e-3 * SR) as usize;
        let b = ((to_ms * 1e-3 * SR) as usize).min(v.len());
        v[a..b].iter().map(|x| x * x).sum()
    }

    /// The table from the module header, which is the whole of R21: series and parallel
    /// are positions on the feeds, not a routing mode.
    #[test]
    fn the_feeds_place_the_halves_in_series_or_parallel() {
        let routing = Routing::default();

        // Series: the network hears only the repeats, so nothing reaches it until the
        // first one does, and the output before the delay time is silence.
        let mut series = engine();
        series.set_levels(Levels {
            input_to_delay: 1.0,
            input_to_reverb: 0.0,
            send: 1.0,
            delay_level: 0.0,
            late_level: 1.0,
            ..Levels::default()
        });
        let (l, _) = run(&mut series, &routing, (SR * 0.3) as usize, 128);
        let before = energy(&l, 0.0, 45.0);
        let after = energy(&l, 55.0, 300.0);
        assert!(
            before < 1e-12 && after > 1e-8,
            "series let {before} through before the first repeat and {after} after it"
        );

        // Parallel: the network is fed the input itself, so it answers immediately.
        let mut parallel = engine();
        parallel.set_levels(Levels {
            input_to_delay: 1.0,
            input_to_reverb: 1.0,
            send: 0.0,
            delay_level: 0.0,
            late_level: 1.0,
            ..Levels::default()
        });
        let (l, _) = run(&mut parallel, &routing, (SR * 0.3) as usize, 128);
        assert!(
            energy(&l, 0.0, 45.0) > 1e-8,
            "parallel was silent before the first repeat, so the network was not fed"
        );
    }

    /// Late Level at zero is a working stereo delay and nothing else, which is why the
    /// delay is a complete one rather than a pre-delay with taps.
    #[test]
    fn late_level_at_zero_leaves_a_working_delay() {
        let mut e = engine();
        e.set_levels(Levels {
            late_level: 0.0,
            send: 0.0,
            ..Levels::default()
        });
        let routing = Routing::default();
        let (l, _) = run(&mut e, &routing, (SR * 0.3) as usize, 128);

        let mut bare = StereoDelay::new(SR, 1.0);
        bare.set_times_ms(50.0, 50.0);
        bare.snap_times();
        bare.set_feedback(0.5);
        bare.set_crossfeed(0.0);
        let n = (SR * 0.3) as usize;
        let mut input = vec![0.0f32; n];
        input[0] = 0.1;
        let (mut bl, mut br) = (vec![0.0f32; n], vec![0.0f32; n]);
        bare.process(&input, &input, &mut bl, &mut br);

        let worst = l
            .iter()
            .zip(bl.iter())
            .map(|(a, b)| (a - b).abs())
            .fold(0.0f32, f32::max);
        assert!(
            worst < 1e-6,
            "the chain with no late level differed from a bare delay by {worst}"
        );
    }

    /// The send is taken ahead of the delay's own level, so muting the delay to listen to
    /// the tail does not also stop feeding the tail.
    #[test]
    fn muting_the_delay_does_not_stop_it_feeding_the_network() {
        let mut e = engine();
        e.set_levels(Levels {
            input_to_delay: 1.0,
            input_to_reverb: 0.0,
            send: 1.0,
            delay_level: 0.0,
            late_level: 1.0,
            ..Levels::default()
        });
        let routing = Routing::default();
        let (l, _) = run(&mut e, &routing, (SR * 0.3) as usize, 128);
        assert!(
            energy(&l, 55.0, 300.0) > 1e-8,
            "a muted delay fed the network nothing"
        );
    }

    /// Nothing in the chain depends on where a block boundary falls, which is what lets
    /// `reverb-measure` capture at one block size and a host run at another.
    #[test]
    fn a_block_boundary_cannot_be_heard() {
        let routing = Routing {
            predelay_ms: 20.0,
            post_hp_hz: 120.0,
            post_lp_hz: 8_000.0,
            gate_at: GateAt::WetOutput,
            ..Routing::default()
        };
        let levels = Levels {
            send: 0.5,
            mix: 0.7,
            ..Levels::default()
        };
        let mut big = engine();
        big.set_levels(levels);
        big.micropitch_mut().set_detune_cents(9.0);
        big.micropitch_mut().set_mix(0.5);
        let (a, _) = run(&mut big, &routing, (SR * 0.25) as usize, 512);

        let mut small = engine();
        small.set_levels(levels);
        small.micropitch_mut().set_detune_cents(9.0);
        small.micropitch_mut().set_mix(0.5);
        let (b, _) = run(&mut small, &routing, (SR * 0.25) as usize, 37);

        let worst = a
            .iter()
            .zip(b.iter())
            .map(|(x, y)| (x - y).abs())
            .fold(0.0f32, f32::max);
        assert!(worst < 1e-6, "a 37-sample block differed by {worst}");
    }
    /// Every buffer grows together, and the whole of a full-length block is written.
    ///
    /// The bug this guards against has happened: in the plugin, three per-block buffers
    /// were sized once at construction and never resized while the guard measured only
    /// one of them, so a host negotiating a longer block indexed off the end of a
    /// shorter one. One owner for all of them is the fix; this is the check.
    #[test]
    fn every_buffer_grows_with_the_block() {
        let mut e = engine();
        for max_block in [1usize, 64, 777, 4096] {
            e.prepare(SR, max_block, 1.0, 0.2);
            assert_eq!(e.max_block(), max_block);
            e.set_levels(Levels::default());
            let input = vec![0.1f32; max_block];
            let (mut l, mut r) = (vec![-1.0f32; max_block], vec![-1.0f32; max_block]);
            e.process(&Routing::default(), &input, &input, &mut l, &mut r);
            assert!(
                l.iter()
                    .chain(r.iter())
                    .all(|x| *x != -1.0 && x.is_finite()),
                "a block of {max_block} left part of the output unwritten"
            );
        }
    }
}
