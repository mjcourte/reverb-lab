//! The whole chain in one place, so that what a preset does can be measured.
//!
//! Every other module here is a component that knows nothing about the signal chain.
//! This one is the chain, and it is the exception on purpose: while the assembly lived in
//! the plugin crate, nothing could measure what a preset sounds like, only what its
//! pieces do one at a time, and two notes once quoted mixing times that reproduced under
//! no method available (R53, R52). An engine over plain slices is what lets
//! `dsp-measure` drive the instrument rather than its parts.
//!
//! ```text
//!              ┌──────────┐
//!   in ──┬────►│ tremolo  │──┬──────────────────► × Trem Level ──────┐
//!        │     └──────────┘  │                                       │
//!        │     × In→Trem     ├── × Trem→Delay ──┐                     │
//!        │                   │                  ▼                     │
//!        │                   │          ┌──────────────┐              │
//!        ├── × In→Delay ─────┼─────────►│ stereo delay │──┬► × Delay Level ─┤
//!        │                   │          │ fb/cross/damp│  │              │  │
//!        │                   │          └──────────────┘  │              ├─► wet ─┐
//!        │                   └── × Trem→Reverb ──┐        × Send         │        │
//!        │                                       ▼        │              │        ▼
//!        ├── × In→Reverb ──────────────────────► + ◄──────┴─► predelay ─► FDN ──┘  Mix ──► × Out ──► out
//!        │                                                        × Late Level            ▲
//!        └──────────────────────────────────────────────────────── dry ──────────────────┘
//! ```
//!
//! The `FDN` box has two stages of its own that the art has no room for: a driver on the
//! way in and a recovery stage on the way out, so the reverb path is `predelay ─► driver
//! ─► FDN ─► recovery ─► × Late Level`. They are one block in two positions and that is
//! the whole of the difference between them; `README.md` says why it makes two effects.
//!
//! **Three inserts in a fixed order, and the feeds between them are a triangle.** Each may
//! be fed from the input and from any insert before it, never after, and each has an
//! output level of its own: nine controls, and [`Levels`] draws the matrix. Forward-only is
//! what makes the three safe to chain — a feed backwards would close a loop between two
//! modules that each hold delay, and nothing here could guarantee its stability.
//!
//! Series and parallel are positions on those feeds rather than a routing mode (ADR-0029):
//! In→Reverb at zero with the send up puts delay and reverb in series; both feeds up with
//! the send at zero is parallel; the same holds a row higher for the tremolo. Late Level at
//! zero is a pure stereo delay; Delay Level and Send at zero is a plain reverb with the
//! delay running but inaudible. `the_feeds_place_the_halves_in_series_or_parallel` holds
//! that table, and `a_feed_reaches_its_destination_and_no_other` holds the triangle.
//!
//! The dry path is the one thing outside the matrix: `Mix` blends the *raw* input against
//! the sum, so what it adds has been through none of the three. Routing the input through
//! an insert and turning Mix up is not the same as turning Mix down — a point worth knowing
//! before reaching for Mix to tame a tremolo.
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

use crate::dynamics::follower::Dynamics;
use crate::dynamics::limiter::Limiter;
use crate::instrument::tank::TankAmps;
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
/// it chops the tail when the source stops, which is the gated-reverb sound.
/// `../dynamics/README.md`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum GateAt {
    #[default]
    Off,
    IntoEffects,
    WetOutput,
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
/// # The feeds are a triangular matrix
///
/// The three inserts sit in a fixed order — tremolo, delay, reverb — and each may be fed
/// from the input and from any insert *before* it, never after. That is the whole of the
/// routing, and the restriction is what makes it safe rather than merely simple: a feed
/// backwards would close a loop between two modules that each hold delay, and the
/// stability of that is nobody's to guarantee. Forward-only means the three form a DAG in
/// a fixed order, so no setting of these can feed back.
///
/// ```text
///            from in   from trem   from delay        out
///   trem     in→Trem       —            —         Trem Level
///   delay    in→Delay   Trem→Delay      —         Delay Level
///   reverb   in→Reverb  Trem→Reverb   Send        Late Level
/// ```
///
/// Series and parallel are positions on these rather than a routing mode (ADR-0029):
/// in→Reverb at zero with Send up puts delay and reverb in series, both input feeds up
/// with Send at zero is parallel, and the same holds a row higher for the tremolo. There
/// is no switch, and every point between is reachable.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Levels {
    pub input_to_trem: f32,
    pub input_to_delay: f32,
    pub input_to_reverb: f32,
    pub trem_to_delay: f32,
    pub trem_to_reverb: f32,
    /// Delay→Reverb. Named for what it was when it was the only send.
    pub send: f32,
    pub trem_level: f32,
    pub delay_level: f32,
    pub late_level: f32,
    /// The dry's own level, the matrix's fourth output: In→Out.
    ///
    /// It scales the dry before `mix` blends it, so the two stack rather than replace each
    /// other, and at unity this is the behaviour that existed before the control did. Two
    /// controls over one path is a question for play-testing rather than for the chain:
    /// what the chain can say is that at `mix` 1.0 the dry is gone whatever this is set to,
    /// because the blend multiplies it by zero. The dry is also the one path the inserts do
    /// not touch, so what it adds has been through none of them.
    pub input_to_out: f32,
    pub mix: f32,
    pub output_gain: f32,
}

impl Default for Levels {
    fn default() -> Self {
        // The tremolo's row is silent, so the default is the two-insert chain this had
        // before it gained a third: anything that does not mention the tremolo gets
        // exactly what it got then, sample for sample.
        Self {
            input_to_trem: 0.0,
            input_to_delay: 1.0,
            input_to_reverb: 1.0,
            trem_to_delay: 0.0,
            trem_to_reverb: 0.0,
            send: 0.0,
            trem_level: 0.0,
            delay_level: 1.0,
            late_level: 1.0,
            input_to_out: 1.0,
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
    pub input_to_trem: &'a mut [f32],
    pub trem_to_delay: &'a mut [f32],
    pub trem_to_reverb: &'a mut [f32],
    pub trem_level: &'a mut [f32],
    pub input_to_out: &'a mut [f32],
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
    /// The driver and recovery stages the network sits between (`README.md`).
    tank: TankAmps,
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
    /// What the tremolo produced this block, before any of its three destinations.
    trm: [Vec<f32>; 2],
    ramps: [Vec<f32>; 12],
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
            tank: TankAmps::new(sample_rate),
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
            trm: buffer(),
            // From the default levels rather than a blanket 1.0: a tremolo ramp left at
            // unity would put the tremolo in circuit for a caller that never set levels,
            // and `Send` had the same wart in the other direction.
            ramps: {
                let d = Levels::default();
                let values = [
                    d.input_to_delay,
                    d.input_to_reverb,
                    d.send,
                    d.delay_level,
                    d.late_level,
                    d.mix,
                    d.output_gain,
                    d.input_to_trem,
                    d.trem_to_delay,
                    d.trem_to_reverb,
                    d.trem_level,
                    d.input_to_out,
                ];
                std::array::from_fn(|i| vec![values[i]; max_block])
            },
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
        self.tank.set_sample_rate(sample_rate);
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
            .chain(self.trm.iter_mut())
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

    /// The amplifier stages around the network. The chain drives both from one setting;
    /// the per-stage setters are the bench's (`README.md`).
    pub fn tank(&self) -> &TankAmps {
        &self.tank
    }

    pub fn tank_mut(&mut self) -> &mut TankAmps {
        &mut self.tank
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
        let [a, b, c, d, e, f, g, h, i, j, k, l] = &mut self.ramps;
        LevelRamps {
            input_to_delay: a,
            input_to_reverb: b,
            send: c,
            delay_level: d,
            late_level: e,
            mix: f,
            output_gain: g,
            input_to_trem: h,
            trem_to_delay: i,
            trem_to_reverb: j,
            trem_level: k,
            input_to_out: l,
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
            levels.input_to_trem,
            levels.trem_to_delay,
            levels.trem_to_reverb,
            levels.trem_level,
            levels.input_to_out,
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
        self.tank.reset();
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

        // The tremolo, the first insert, fed from `fed` so a gate set Into Effects decides
        // what it is given. It is a module like the other two: its own feed in, its own
        // level out, and sends to everything downstream of it. The enum that used to say
        // where it sat is gone — the feeds say it, and say more (R90).
        for k in 0..n {
            self.trm[0][k] = self.fed[0][k] * self.ramps[7][k];
            self.trm[1][k] = self.fed[1][k] * self.ramps[7][k];
        }
        {
            let (trm_l, trm_r) = self.trm.split_at_mut(1);
            self.tremolo
                .process_in_place(&mut trm_l[0][..n], &mut trm_r[0][..n]);
        }

        // The delay's feed: the input's own, plus whatever the tremolo sends it. Focus is
        // applied to each term rather than to their sum, which is the same thing —
        // `delay_input` is linear in the pair — and keeps its table of routing positions
        // readable one source at a time.
        for k in 0..n {
            let (il, ir) = delay_input(
                self.fed[0][k],
                self.fed[1][k],
                routing.input_focus,
                self.ramps[0][k],
            );
            let (tl, tr) = delay_input(
                self.trm[0][k],
                self.trm[1][k],
                routing.input_focus,
                self.ramps[8][k],
            );
            self.din[0][k] = il + tl;
            self.din[1][k] = ir + tr;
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
            let from_trem = self.ramps[9][k];
            for ch in 0..2 {
                let source = reverb_input(self.fed[ch][k], self.del[ch][k], feed, send)
                    + self.trm[ch][k] * from_trem;
                self.predelay[ch].write(source);
                // The driver: the last thing before the network, so what the springs are
                // given is already clipped and what comes back is a reverb of a
                // distortion rather than a distortion of the reverb (`README.md`).
                let tapped = self.predelay[ch].tap(predelay_samples);
                self.send[ch][k] = self.tank.drive_in(ch, tapped);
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

        // The recovery stage: the first thing out of the network and ahead of Late Level,
        // because the stage reading the pickup feeds the reverb pot and not the reverse.
        // Guarded rather than written through unconditionally: at zero drive the block is
        // a wire and a pass over the buffer is all it would cost.
        if !self.tank.is_bypassed() {
            for k in 0..n {
                for ch in 0..2 {
                    self.wet[ch][k] = self.tank.recover(ch, self.wet[ch][k]);
                }
            }
        }

        for k in 0..n {
            let delay_level = self.ramps[3][k];
            let late_level = self.ramps[4][k];
            let mix = self.ramps[5][k];
            let gain = self.ramps[6][k];
            let (dry_l, dry_r) = (self.dry[0][k], self.dry[1][k]);

            let trem_level = self.ramps[10][k];
            let mut wet_l = self.trm[0][k] * trem_level
                + self.del[0][k] * delay_level
                + self.wet[0][k] * late_level;
            let mut wet_r = self.trm[1][k] * trem_level
                + self.del[1][k] * delay_level
                + self.wet[1][k] * late_level;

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

            // In→Out scales the dry before the blend, so it is the matrix's fourth output
            // level and `mix` stays the master between dry and wet. Stacked rather than
            // either-or, which keeps every setting that predates the control.
            let to_out = self.ramps[11][k];
            let mut left = (dry_l * to_out * (1.0 - mix) + wet_l * mix) * gain;
            let mut right = (dry_r * to_out * (1.0 - mix) + wet_r * mix) * gain;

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
    use crate::controls::character::ValveKind;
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

    /// A reverb with the wet path alone audible, for the two tank-amplifier tests.
    fn tank_bench() -> crate::Settings {
        crate::Settings {
            decay_secs: 1.5,
            density: 1.0,
            predelay_ms: 0.0,
            late_mod_depth: 0.0,
            matrix_depth: 0.0,
            dist_depth: 0.0,
            dist_rate: 0.3,
            late_mod_shape: 0.0,
            late_mod_skew: 0.0,
            late_mod_bias: 0.0,
            late_mod_jitter: 0.0,
            micropitch_mix: 0.0,
            levels: crate::Levels {
                input_to_delay: 0.0,
                input_to_reverb: 1.0,
                send: 0.0,
                delay_level: 0.0,
                // Well under the limiter, which is the last thing in the chain and whose
                // ceiling stops at 0 dBFS: at unity this bench measures the limiter too.
                late_level: 0.25,
                input_to_out: 0.0,
                mix: 1.0,
                output_gain: 1.0,
                ..crate::Levels::default()
            },
            ..crate::Settings::base()
        }
    }

    /// Renders a burst and its tail with the two stages driven as asked.
    fn through_the_tank(kind: ValveKind, driver: f32, recovery: f32) -> Vec<f32> {
        let settings = tank_bench();
        let mut engine = Engine::new(SR, 256, 1.0, 0.1);
        let routing = settings.apply_to(&mut engine);
        engine.tank_mut().set_kind(kind);
        engine.tank_mut().set_driver_drive(driver);
        engine.tank_mut().set_recovery_drive(recovery);

        let total = (SR * 0.5) as usize;
        let burst = (SR * 0.2) as usize;
        let mut out = Vec::with_capacity(total);
        let (mut il, mut ir) = (vec![0.0f32; 256], vec![0.0f32; 256]);
        let (mut ol, mut or_) = (vec![0.0f32; 256], vec![0.0f32; 256]);
        let mut k = 0usize;
        while k < total {
            let n = 256.min(total - k);
            for j in 0..n {
                let i = k + j;
                let v = if i < burst {
                    0.8 * (std::f32::consts::TAU * 400.0 * i as f32 / SR).sin()
                } else {
                    0.0
                };
                il[j] = v;
                ir[j] = v;
            }
            engine.process(&routing, &il[..n], &ir[..n], &mut ol[..n], &mut or_[..n]);
            out.extend_from_slice(&ol[..n]);
            k += n;
        }
        out
    }
    /// One setting reaches both stages and the device reaches both too.
    ///
    /// `Settings` is the only path a preset or a host parameter takes, so a field that
    /// resolves to nothing is a control that silently does not exist. The two bench
    /// setters the other tests use go round this, which is why it is checked on its own.
    #[test]
    fn one_setting_reaches_both_stages_of_the_pair() {
        let settings = crate::Settings {
            tank_amp: ValveKind::SolidState,
            tank_drive: 0.8,
            ..crate::Settings::base()
        };
        let mut engine = Engine::new(SR, 256, 1.0, 0.1);
        settings.apply_to(&mut engine);
        assert_eq!(engine.tank().driver_drive(), 0.8, "the driver");
        assert_eq!(engine.tank().recovery_drive(), 0.8, "the recovery stage");
        assert_eq!(engine.tank().kind(), ValveKind::SolidState, "the device");
        assert!(!engine.tank().is_bypassed());
    }

    /// Clearing the engine clears the pair's operating points with every other tail.
    ///
    /// A charged coupling capacitor is not a tail anyone thinks of, but it is state, and a
    /// transport that stops and starts would otherwise hand the next bar the last one's
    /// loud passage as a reduced gain.
    #[test]
    fn clearing_the_engine_clears_the_pair() {
        let probe: Vec<f32> = (0..3000)
            .map(|k| 0.9 * (std::f32::consts::TAU * 300.0 * k as f32 / SR).sin())
            .collect();
        let loud: Vec<f32> = (0..3000)
            .map(|k| 0.99 * (std::f32::consts::TAU * 90.0 * k as f32 / SR).sin())
            .collect();
        let through = |amps: &mut TankAmps, input: &[f32]| -> Vec<f32> {
            input
                .iter()
                .map(|&x| {
                    let driven = amps.drive_in(0, x);
                    amps.recover(0, driven)
                })
                .collect()
        };

        let mut fresh = TankAmps::new(SR);
        fresh.set_drive(1.0);
        let want = through(&mut fresh, &probe);

        let mut engine = Engine::new(SR, 256, 1.0, 0.1);
        engine.tank_mut().set_drive(1.0);
        through(engine.tank_mut(), &loud);
        engine.clear();
        assert_eq!(
            through(engine.tank_mut(), &probe),
            want,
            "the pair kept an operating point the engine was told to clear"
        );
    }

    /// A host changing sample rate re-rates the tank's two stages with everything else.
    ///
    /// Their envelopes and coupling capacitors are in seconds, so a pair left at the old
    /// rate blocks for the wrong length of time, audible only as a slightly different
    /// amplifier, which is exactly the kind of fault that survives a listen. Compared
    /// against a freshly built pair rather than against the whole chain, so what fails is
    /// this propagation and not some other component's.
    ///
    /// Close rather than bit-identical, and the second assertion is what makes that safe.
    /// Two inlined copies of one nonlinear stage are not obliged to be the same
    /// instructions, and on aarch64 they are not: the coefficients agree to the bit and
    /// the outputs still part after both stages. The fault this is for parts four orders
    /// of magnitude further, so the tolerance sits in a gap nothing contests.
    #[test]
    fn preparing_the_engine_at_a_new_rate_re_rates_the_tank() {
        let input: Vec<f32> = (0..3000)
            .map(|k| 0.9 * (std::f32::consts::TAU * 300.0 * k as f32 / (2.0 * SR)).sin())
            .collect();
        let through = |amps: &mut TankAmps| -> Vec<f32> {
            input
                .iter()
                .map(|&x| {
                    let driven = amps.drive_in(0, x);
                    amps.recover(0, driven)
                })
                .collect()
        };

        let mut fresh = TankAmps::new(2.0 * SR);
        fresh.set_drive(1.0);
        let want = through(&mut fresh);

        let apart = |got: &[f32]| -> f32 {
            got.iter()
                .zip(&want)
                .map(|(a, b)| (a - b).abs())
                .fold(0.0, f32::max)
        };

        let mut engine = Engine::new(SR, 256, 1.0, 0.1);
        engine.prepare(2.0 * SR, 256, 1.0, 0.1);
        engine.tank_mut().set_drive(1.0);
        let prepared = apart(&through(engine.tank_mut()));
        assert!(
            prepared < 1e-4,
            "the pair kept the rate the engine was built at: {prepared:.3e}"
        );

        // What the tolerance is read against, and the reason it is not a round guess: the
        // fault itself, a pair that was never re-rated at all.
        let mut stale = TankAmps::new(SR);
        stale.set_drive(1.0);
        let stale = apart(&through(&mut stale));
        assert!(
            stale > 1e-2,
            "a pair left at the old rate measured the same as one at the new: {stale:.3e}"
        );
    }

    /// Zero drive is the chain as it was before the pair existed.
    ///
    /// Bit-identical and not merely close, and with the device changed under it, because a
    /// stage that is off must not depend on which device it is off as. This is what lets
    /// every preset and every saved session carry on measuring as it did.
    #[test]
    fn the_tank_amplifiers_are_a_wire_until_they_are_driven() {
        let tube = through_the_tank(ValveKind::Tube, 0.0, 0.0);
        let solid = through_the_tank(ValveKind::SolidState, 0.0, 0.0);
        assert_eq!(tube, solid, "an undriven pair still coloured the tail");
        assert!(
            tube.iter().any(|v| v.abs() > 1e-3),
            "the bench produced no tail to compare"
        );
    }

    /// Each stage is wired to its own end of the network.
    ///
    /// Three claims in one, and the middle one is why this test exists: the driver was
    /// once added to this chain by an edit that silently matched nothing, and every
    /// measurement of it read exactly like a bypassed pair for an hour. Driver-only equal
    /// to bypassed is that failure; driver-only equal to recovery-only is the other one,
    /// where both placements end up calling the same stage. Neither can be seen by reading
    /// the code, because both leave it looking right.
    #[test]
    fn each_tank_stage_is_wired_to_its_own_end_of_the_network() {
        let bypassed = through_the_tank(ValveKind::Tube, 0.0, 0.0);
        let driver = through_the_tank(ValveKind::Tube, 1.0, 0.0);
        let recovery = through_the_tank(ValveKind::Tube, 0.0, 1.0);

        let apart = |a: &[f32], b: &[f32]| {
            let sum: f32 = a.iter().zip(b).map(|(x, y)| (x - y) * (x - y)).sum();
            (sum / a.len() as f32).sqrt()
        };
        let reference: f32 = {
            let sum: f32 = bypassed.iter().map(|v| v * v).sum();
            (sum / bypassed.len() as f32).sqrt()
        };

        assert!(
            apart(&driver, &bypassed) > 0.05 * reference,
            "driving the driver changed nothing: it is not in the chain"
        );
        assert!(
            apart(&recovery, &bypassed) > 0.05 * reference,
            "driving the recovery stage changed nothing: it is not in the chain"
        );
        assert!(
            apart(&driver, &recovery) > 0.05 * reference,
            "the two placements produced the same output, so one stage is doing both jobs"
        );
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
                ..crate::Levels::default()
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

    fn tremolo_engine_at(levels: Levels, delay_ms: f32) -> Engine {
        let mut e = engine();
        e.delay_mut().set_times_ms(delay_ms, delay_ms);
        e.delay_mut().snap_times();
        e.set_levels(levels);
        let trem = e.tremolo_mut();
        trem.set_rate(TREM_HZ);
        trem.set_depth(1.0);
        e
    }

    /// Each feed reaches where it is pointed and nowhere else.
    ///
    /// This is the whole of the routing claim, and it replaces the position enum the
    /// tremolo used to carry: with its output going only to the mix, nothing downstream can
    /// reach it, and with its output going only to the delay, the direct path is silent.
    #[test]
    fn a_feed_reaches_its_destination_and_no_other() {
        let len = (SR * 0.5) as usize;

        // Tremolo straight out: the delay is fed nothing and heard at nothing, so moving
        // its time cannot change a sample.
        let direct = Levels {
            input_to_trem: 1.0,
            input_to_delay: 0.0,
            input_to_reverb: 0.0,
            trem_level: 1.0,
            delay_level: 0.0,
            late_level: 0.0,
            mix: 1.0,
            ..Levels::default()
        };
        let mut a = tremolo_engine_at(direct, 50.0);
        let mut b = tremolo_engine_at(direct, 211.0);
        let short = run_tone(&mut a, &Routing::default(), len, 128);
        let long = run_tone(&mut b, &Routing::default(), len, 128);
        assert_eq!(short, long, "the delay leaked into a path it is not fed to");
        assert!(
            pulse_depth(&short) > 0.9,
            "the tremolo should be heard in full on its own feed"
        );

        // Tremolo to the delay only: its own output is at zero, so what is heard is the
        // repeat and not the tremolo.
        let sent = Levels {
            trem_level: 0.0,
            delay_level: 1.0,
            ..direct
        };
        let mut c = tremolo_engine_at(sent, 50.0);
        let quiet = run_tone(&mut c, &Routing::default(), len, 128);
        assert!(
            quiet.iter().all(|x| x.abs() < 1e-9),
            "with no send to the delay and no direct level, something was still audible"
        );

        let sent = Levels {
            trem_to_delay: 1.0,
            ..sent
        };
        let mut d = tremolo_engine_at(sent, 50.0);
        let heard = run_tone(&mut d, &Routing::default(), len, 128);
        assert!(
            heard.iter().any(|x| x.abs() > 1e-4),
            "the send to the delay carried nothing"
        );
    }

    /// The triangle is forward-only, which is what makes the three safe to chain.
    #[test]
    fn no_feed_runs_backwards_through_the_chain() {
        let len = (SR * 0.5) as usize;
        // The reverb heard alone, fed only from the input. Nothing downstream of the delay
        // exists, so nothing the delay does may reach the output.
        let reverb_only = Levels {
            input_to_trem: 1.0,
            input_to_delay: 1.0,
            input_to_reverb: 1.0,
            trem_level: 0.0,
            delay_level: 0.0,
            late_level: 1.0,
            send: 0.0,
            mix: 1.0,
            ..Levels::default()
        };
        let mut a = tremolo_engine_at(reverb_only, 50.0);
        let mut b = tremolo_engine_at(reverb_only, 311.0);
        assert_eq!(
            run_tone(&mut a, &Routing::default(), len, 128),
            run_tone(&mut b, &Routing::default(), len, 128),
            "the delay reached the reverb with Send at zero"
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
        let off = run_tone(&mut loud, &Routing::default(), len, 128);
        assert_eq!(
            reference, off,
            "the default feeds give the tremolo no input, so it cannot be heard"
        );
    }

    /// Where the pulse goes deep and where it nulls is a fact about the delay time.
    ///
    /// A tremolo feeding a delay with feedback sends a pulsing signal into it, and every
    /// repeat comes back still pulsing. The repeats interfere with each other and with any
    /// direct path, so depth is a function of the delay time against the tremolo period,
    /// with nulls at the odd half-periods. It holds whether or not the tremolo's own output
    /// is in the mix, which is why this is about the delay time and not about the routing:
    /// at half a period the repeats oppose each other, and no feed setting rescues it.
    ///
    /// Measured twice, because the first two things asserted here were both wrong — see
    /// `README.md` and `--bin trem`.
    #[test]
    fn the_pulse_nulls_where_the_delay_is_half_a_tremolo_period() {
        let len = (SR * 1.0) as usize;
        let period_ms = 1_000.0 / TREM_HZ;

        for &direct in &[0.0f32, 1.0] {
            let levels = Levels {
                input_to_trem: 1.0,
                input_to_delay: 0.0,
                input_to_reverb: 0.0,
                trem_to_delay: 1.0,
                trem_level: direct,
                delay_level: 1.0,
                late_level: 0.0,
                mix: 0.5,
                ..Levels::default()
            };
            let depth = |mult: f32| {
                let mut e = tremolo_engine_at(levels, period_ms * mult);
                pulse_depth(&run_tone(&mut e, &Routing::default(), len, 128))
            };
            let whole = depth(1.0);
            let half = depth(0.5);
            assert!(
                half + 0.2 < whole,
                "at trem_level {direct} the half-period null should be far below the \
                 whole-period depth: {half:.3} against {whole:.3}"
            );
        }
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
    /// `dsp-measure` capture at one block size and a host run at another.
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
