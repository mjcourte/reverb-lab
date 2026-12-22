//! One chain in one place, so that what a preset does can be measured.
//!
//! Every other module here is a component that knows nothing about the signal chain.
//! This one is the chain, and it is the exception on purpose: with the assembly in the
//! plugin crate nothing could measure what a preset sounds like, only what its pieces do
//! one at a time. An engine over plain slices is what lets `dsp-measure` drive the
//! instrument rather than its parts (`README.md`).
//!
//! **Two front ends view this and the rest do not** (ADR-0053), so a stage earns its place
//! here from a panel that draws it. Anything only one other plugin shows is that plugin's
//! own chain over the components (`DEAD-ENDS.md`).
//!
//! ```text
//!   in ─► pitch ─► delays A, B ─► predelay ─► FDN ─► tremolo
//!                  × A  +  × B
//! ```
//!
//! Four stages in a fixed order, and the line above is only that order. What each one
//! hears is the feed matrix, a triangle that [`Levels`] draws: every stage may be fed from
//! the input and from any stage ahead of it, and every stage has a level into the wet sum.
//! That sum goes through the gate, the post filters and the ducker, and `Mix` blends it
//! against the dry.
//!
//! The `FDN` has two stages of its own that the art has no room for: a driver on the way
//! in and a recovery stage on the way out, so the reverb path is `predelay ─► driver ─►
//! FDN ─► recovery ─► × Late Level` (`tank/README.md`).
//!
//! Two controls of the network's live inside the stage rather than beside it: a loop that
//! lengthens what the tail holds and feeds voices of it back, and voices at intervals of
//! what the network is fed, played in after the driver. Both are heard only as reverb.
//! While either is engaged the network runs in strides, so its judgements fall on the same
//! samples at any block size (`README.md`).
//!
//! Series and parallel are positions on the feeds rather than a routing mode (ADR-0029).
//! `the_feeds_place_the_halves_in_series_or_parallel` holds those positions, and
//! `every_cell_carries_its_source_to_its_destination` holds the triangle.
//!
//! The dry path is the one thing outside the matrix: `Mix` blends the *raw* input against
//! the sum, so what it adds has been through no stage. Routing the input through a stage
//! and turning Mix up is not the same as turning Mix down.
//!
//! Settings are made on the components rather than on this, which owns the routing: the
//! order, the feeds and the levels. Levels are ramps the
//! caller renders into [`Engine::levels_mut`], because a host smooths a parameter its own
//! way and a block-linear approximation of that is audibly not the same on a moving
//! fader. Measurement fills them with a constant through [`Engine::set_levels`].

use crate::dynamics::follower::Dynamics;
use crate::dynamics::limiter::Limiter;
use crate::instrument::tank::TankAmps;
use crate::{
    Biquad, DelayLine, DelayPair, Fdn, Gate, Micropitch, PartialVoices, StereoDelay,
    StereoProcessor, TailLoop, Tremolo, VOICE_STRIDE,
};

/// Lowest frequency the post high-pass can be set to, and the value at which it is off.
pub const POST_HP_MIN_HZ: f32 = 20.0;

/// Highest frequency the post low-pass can be set to, and the value at which it is off.
pub const POST_LP_MAX_HZ: f32 = 20_000.0;

/// Butterworth, so two cascaded stages are maximally flat rather than peaking.
pub const BUTTERWORTH_Q: f32 = core::f32::consts::FRAC_1_SQRT_2;

/// The routing decisions that are not levels, resolved for one block.
#[derive(Clone, Copy, Debug)]
pub struct Routing {
    /// Collapse the input to mono before anything downstream sees it. A mono source on a
    /// stereo track arrives as two identical channels and the host cannot say so, so this
    /// is the caller's statement about its own input.
    pub mono_in: bool,
    /// Collapse the output after the wet path has been allowed to develop its field.
    pub mono_out: bool,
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
            input_focus: 0.0,
            predelay_ms: 0.0,
            post_hp_hz: POST_HP_MIN_HZ,
            post_lp_hz: POST_LP_MAX_HZ,
        }
    }
}

/// The feed matrix, plus mix and output gain, as one value each.
///
/// For callers that do not smooth: [`Engine::set_levels`] fills every ramp with these.
///
/// # The feeds are a triangular matrix
///
/// The stages sit in a fixed order and each may be fed from the input and from any stage
/// *before* it, never after. Forward-only is what makes them safe to chain: no feed closes
/// a loop, so the only loops are the ones each stage already bounds (`README.md`).
///
/// ```text
///            from in    from pitch    from delay    from reverb       out
///   pitch    in→Pitch        —             —              —        Pitch Level
///   delay    in→Delay    Pitch→Delay       —              —        Delay Level
///   reverb   in→Reverb   Pitch→Reverb     Send            —        Late Level
///   trem     in→Trem     Pitch→Trem    Delay→Trem     Late→Trem    Trem Level
/// ```
///
/// Series and parallel are positions on these rather than a routing mode (ADR-0029):
/// in→Reverb at zero with Send up is series, both input feeds up with Send at zero is
/// parallel. Late Level at zero is a pure stereo delay; Delay Level and Send at zero is a
/// plain reverb, and in→Delay belongs at zero with them so the delay is not fed for
/// nothing ([`Levels::live_feed`]). Every point between is reachable and there is no
/// switch.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Levels {
    pub input_to_delay: f32,
    pub input_to_reverb: f32,
    /// Delay→Reverb. Named for what it was when it was the only send.
    pub send: f32,
    /// How much of each early delay, A and B, the stage returns. Ahead of both the send and
    /// `delay_level`, so they balance the pair rather than placing it: the send hears the
    /// same balance the output does.
    pub early_a: f32,
    pub early_b: f32,
    pub delay_level: f32,
    pub late_level: f32,
    /// The dry's own level: In→Out.
    ///
    /// It scales the dry before `mix` blends it, so the two stack rather than replace
    /// each other. At `mix` 1.0 the dry is gone whatever this is set to, the blend
    /// multiplying it by zero. The dry is also the one path the inserts do not touch.
    pub input_to_out: f32,

    // ---- the pitch insert, first in the chain ----
    pub input_to_pitch: f32,
    pub pitch_to_delay: f32,
    pub pitch_to_reverb: f32,
    pub pitch_to_trem: f32,
    /// How much of the detuned voices is heard directly.
    pub pitch_level: f32,

    // ---- the tremolo insert, last in the chain ----
    pub input_to_trem: f32,
    /// The early stage's balanced pair, so it pulses as the send hears it.
    pub delay_to_trem: f32,
    /// The network's return ahead of Late Level.
    pub late_to_trem: f32,
    pub trem_level: f32,

    pub mix: f32,
    pub output_gain: f32,
}

impl Default for Levels {
    fn default() -> Self {
        Self {
            input_to_delay: 1.0,
            input_to_reverb: 1.0,
            send: 0.0,
            early_a: 1.0,
            // Silent, so a caller that never mentions the second delay hears one.
            early_b: 0.0,
            delay_level: 1.0,
            late_level: 1.0,
            input_to_out: 1.0,
            // Both inserts out of circuit, so a caller that never mentions them hears the
            // chain without them.
            input_to_pitch: 0.0,
            pitch_to_delay: 0.0,
            pitch_to_reverb: 0.0,
            pitch_to_trem: 0.0,
            pitch_level: 0.0,
            input_to_trem: 0.0,
            delay_to_trem: 0.0,
            late_to_trem: 0.0,
            trem_level: 0.0,
            mix: 1.0,
            output_gain: 1.0,
        }
    }
}

/// A place a feed leaves or arrives at, in chain order: the input, the four stages, and
/// the output.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    In,
    Pitch,
    Early,
    Late,
    Trem,
    Out,
}

impl Stage {
    pub const ALL: [Stage; 6] = [
        Stage::In,
        Stage::Pitch,
        Stage::Early,
        Stage::Late,
        Stage::Trem,
        Stage::Out,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Stage::In => "In",
            Stage::Pitch => "Pitch",
            Stage::Early => "Early",
            Stage::Late => "Late",
            Stage::Trem => "Trem",
            Stage::Out => "Out",
        }
    }
}

/// The triangle above as a graph and which parts of it carry anything to the output.
///
/// A feed is **live** when it is up, something reaches its source from the input, and its
/// destination reaches the output. One that is up and not live does nothing audible and
/// still reads as routing on a panel, which is why no preset may hold one
/// (`no_preset_routes_signal_where_it_is_not_heard`).
impl Levels {
    /// The feed from `from` to `to`, or `None` where the triangle has no cell.
    pub fn feed(&self, from: Stage, to: Stage) -> Option<f32> {
        let mut copy = *self;
        copy.feed_mut(from, to).map(|level| *level)
    }

    pub fn feed_mut(&mut self, from: Stage, to: Stage) -> Option<&mut f32> {
        use Stage::*;
        Some(match (from, to) {
            (In, Pitch) => &mut self.input_to_pitch,
            (In, Early) => &mut self.input_to_delay,
            (In, Late) => &mut self.input_to_reverb,
            (In, Trem) => &mut self.input_to_trem,
            (In, Out) => &mut self.input_to_out,
            (Pitch, Early) => &mut self.pitch_to_delay,
            (Pitch, Late) => &mut self.pitch_to_reverb,
            (Pitch, Trem) => &mut self.pitch_to_trem,
            (Pitch, Out) => &mut self.pitch_level,
            (Early, Late) => &mut self.send,
            (Early, Trem) => &mut self.delay_to_trem,
            (Early, Out) => &mut self.delay_level,
            (Late, Trem) => &mut self.late_to_trem,
            (Late, Out) => &mut self.late_level,
            (Trem, Out) => &mut self.trem_level,
            _ => return None,
        })
    }

    /// Whether the cell passes anything at all. Into the output that also takes the
    /// blend: the dry is gone at a mix of 1 and every wet route at a mix of 0.
    fn carries(&self, from: Stage, to: Stage) -> bool {
        let up = self.feed(from, to).is_some_and(|level| level != 0.0);
        up && match (from, to) {
            (Stage::In, Stage::Out) => self.mix < 1.0,
            (_, Stage::Out) => self.mix > 0.0,
            _ => true,
        }
    }

    /// Whether anything from the input arrives at `stage`.
    pub fn fed(&self, stage: Stage) -> bool {
        stage == Stage::In
            || Stage::ALL
                .iter()
                .any(|&from| self.carries(from, stage) && self.fed(from))
    }

    /// Whether anything `stage` makes arrives at the output.
    pub fn heard(&self, stage: Stage) -> bool {
        stage == Stage::Out
            || Stage::ALL
                .iter()
                .any(|&to| self.carries(stage, to) && self.heard(to))
    }

    /// Whether the feed from `from` to `to` is on a path from the input to the output.
    pub fn live_feed(&self, from: Stage, to: Stage) -> bool {
        self.carries(from, to) && self.fed(from) && self.heard(to)
    }

    /// Whether `stage` is in circuit: fed, and heard.
    pub fn stage_live(&self, stage: Stage) -> bool {
        self.fed(stage) && self.heard(stage)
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
    pub early_a: &'a mut [f32],
    pub early_b: &'a mut [f32],
    pub late_level: &'a mut [f32],
    pub mix: &'a mut [f32],
    pub output_gain: &'a mut [f32],
    pub input_to_out: &'a mut [f32],
    pub input_to_pitch: &'a mut [f32],
    pub pitch_to_delay: &'a mut [f32],
    pub pitch_to_reverb: &'a mut [f32],
    pub pitch_to_trem: &'a mut [f32],
    pub pitch_level: &'a mut [f32],
    pub input_to_trem: &'a mut [f32],
    pub delay_to_trem: &'a mut [f32],
    pub late_to_trem: &'a mut [f32],
    pub trem_level: &'a mut [f32],
}

/// Which row of [`Engine::levels_mut`] each level is, so `process` names what it reads.
///
/// `levels_mut` hands out one disjoint mutable slice per level, which has to be a
/// positional destructure for the borrow checker to accept it. Reading those rows back by
/// number is the part that was fragile, and `each_level_ramp_is_the_row_it_names` is what
/// holds the two halves together.
mod ramp {
    pub const INPUT_TO_DELAY: usize = 0;
    pub const INPUT_TO_REVERB: usize = 1;
    pub const SEND: usize = 2;
    pub const DELAY_LEVEL: usize = 3;
    pub const LATE_LEVEL: usize = 4;
    pub const MIX: usize = 5;
    pub const OUTPUT_GAIN: usize = 6;
    pub const INPUT_TO_OUT: usize = 7;
    pub const EARLY_A: usize = 8;
    pub const EARLY_B: usize = 9;
    pub const INPUT_TO_PITCH: usize = 10;
    pub const PITCH_TO_DELAY: usize = 11;
    pub const PITCH_TO_REVERB: usize = 12;
    pub const PITCH_TO_TREM: usize = 13;
    pub const PITCH_LEVEL: usize = 14;
    pub const INPUT_TO_TREM: usize = 15;
    pub const DELAY_TO_TREM: usize = 16;
    pub const LATE_TO_TREM: usize = 17;
    pub const TREM_LEVEL: usize = 18;
    /// How many there are, which is the length of the array they index.
    pub const COUNT: usize = 19;
}

/// Every level in row order, which is the one place that order is written down.
///
/// Both the constructor and `set_levels` fill the ramps from this, so neither states the
/// order itself and `levels_mut` is the only other place it appears.
fn level_rows(levels: Levels) -> [f32; ramp::COUNT] {
    let mut rows = [0.0; ramp::COUNT];
    rows[ramp::INPUT_TO_DELAY] = levels.input_to_delay;
    rows[ramp::INPUT_TO_REVERB] = levels.input_to_reverb;
    rows[ramp::SEND] = levels.send;
    rows[ramp::DELAY_LEVEL] = levels.delay_level;
    rows[ramp::LATE_LEVEL] = levels.late_level;
    rows[ramp::MIX] = levels.mix;
    rows[ramp::OUTPUT_GAIN] = levels.output_gain;
    rows[ramp::INPUT_TO_OUT] = levels.input_to_out;
    rows[ramp::EARLY_A] = levels.early_a;
    rows[ramp::EARLY_B] = levels.early_b;
    rows[ramp::INPUT_TO_PITCH] = levels.input_to_pitch;
    rows[ramp::PITCH_TO_DELAY] = levels.pitch_to_delay;
    rows[ramp::PITCH_TO_REVERB] = levels.pitch_to_reverb;
    rows[ramp::PITCH_TO_TREM] = levels.pitch_to_trem;
    rows[ramp::PITCH_LEVEL] = levels.pitch_level;
    rows[ramp::INPUT_TO_TREM] = levels.input_to_trem;
    rows[ramp::DELAY_TO_TREM] = levels.delay_to_trem;
    rows[ramp::LATE_TO_TREM] = levels.late_to_trem;
    rows[ramp::TREM_LEVEL] = levels.trem_level;
    rows
}

/// What the delay is given.
///
/// The left level is held constant across the focus sweep, so turning focus up does not
/// change how loud the first repeat is. A free function so the routing positions can be
/// stated as a table in a test rather than inferred from the process loop.
pub fn delay_input(fed_l: f32, fed_r: f32, focus: f32, feed: f32) -> (f32, f32) {
    let mono = 0.5 * (fed_l + fed_r);
    (
        feed * ((1.0 - focus) * fed_l + focus * mono),
        feed * ((1.0 - focus) * fed_r),
    )
}

/// What the reverb is given, before its pre-delay: `feed` is In→Reverb and `send` is
/// Delay→Reverb.
pub fn reverb_input(fed: f32, delayed: f32, feed: f32, send: f32) -> f32 {
    fed * feed + delayed * send
}

/// What an insert adds to a sum it feeds, or what reaches the tremolo from one source.
///
/// Every cell of the matrix past the three original feeds is this: one source, one level,
/// added to whatever the destination already had.
fn feed_into(into: &mut [f32], from: &[f32], level: &[f32]) {
    for ((into, from), level) in into.iter_mut().zip(from).zip(level) {
        *into += from * level;
    }
}

/// The voices as an insert, fully wet.
fn wet_pitch(sample_rate: f32) -> Micropitch {
    let mut pitch = Micropitch::new(sample_rate);
    pitch.set_mix(1.0);
    pitch
}

/// How long the tremolo's band filters take to ring out once nothing feeds it, in
/// seconds. Its lowest crossover is 20 Hz, where this is thirty time constants.
const TREM_DRAIN_SECS: f32 = 0.25;

/// The assembled instrument: the inserts in order, their feeds, and the shared output stage.
pub struct Engine {
    sample_rate: f32,
    max_block: usize,

    /// First in the chain, so what it makes can be repeated, reverberated and pulsed.
    pitch: Micropitch,
    /// The early stage: two delays in parallel from one feed (`README.md`).
    early: DelayPair,
    predelay: [DelayLine; 2],
    late: Fdn,
    /// The network's tail, listened to and handed back as bells and voices.
    tail_loop: TailLoop,
    /// Voices at intervals of what the network is fed.
    late_voices: PartialVoices,
    /// Where the network is in its stride, counted whether or not anything strides, so a
    /// loop engaged mid-stream judges on the same samples it would have from the start.
    late_pos: usize,
    /// Whether each ran last block, so one engaged afresh starts from nothing.
    loop_ran: bool,
    voices_ran: bool,
    /// The driver and recovery stages the network sits between (`README.md`).
    tank: TankAmps,
    /// Last in the chain, so it can pulse anything the others make.
    tremolo: Tremolo,
    gate: Gate,
    dynamics: Dynamics,
    limiter: Limiter,

    post_hp: [Biquad; 2],
    post_lp: [Biquad; 2],
    post_hp_hz: f32,
    post_lp_hz: f32,

    /// The input as it arrived: the dry at the output, and the key for the gate and the
    /// ducker.
    dry: [Vec<f32>; 2],
    /// The input as the stages hear it, summed when the input is mono.
    fed: [Vec<f32>; 2],
    din: [Vec<f32>; 2],
    /// Delay A's wet, then the stage's balanced sum once both are in.
    del: [Vec<f32>; 2],
    /// Delay B's wet, which cannot be written into the buffer A already holds.
    del_b: [Vec<f32>; 2],
    send: [Vec<f32>; 2],
    wet: [Vec<f32>; 2],
    /// The voices' output, read only while `pitch_idle` says they are sounding.
    pit: [Vec<f32>; 2],
    /// The late voices, one side, which is both sides: they start centred.
    lvo: Vec<f32>,
    /// The tremolo's input, then its output in place.
    tre: [Vec<f32>; 2],
    /// Samples since each insert was last fed. Past its drain an insert is stepped over.
    pitch_idle: usize,
    trem_idle: usize,
    /// Whether anything has fed the early pair since it was cleared. A loop has no length
    /// after which its tail is surely out, so only a pair still empty is stepped over.
    early_fed: bool,
    ramps: [Vec<f32>; ramp::COUNT],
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
            pitch: wet_pitch(sample_rate),
            early: DelayPair::new(sample_rate, max_delay_secs, max_block),
            predelay: [
                DelayLine::new(predelay_samples),
                DelayLine::new(predelay_samples),
            ],
            late: Fdn::new(sample_rate),
            tail_loop: TailLoop::new(sample_rate),
            late_voices: PartialVoices::new(sample_rate),
            late_pos: 0,
            loop_ran: false,
            voices_ran: false,
            tank: TankAmps::new(sample_rate),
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
            del_b: buffer(),
            send: buffer(),
            wet: buffer(),
            pit: buffer(),
            lvo: vec![0.0; max_block],
            tre: buffer(),
            pitch_idle: usize::MAX,
            trem_idle: usize::MAX,
            early_fed: false,
            // From the default levels rather than a blanket 1.0, which would put `Send` in
            // circuit for a caller that never set them.
            ramps: {
                let values = level_rows(Levels::default());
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
        self.pitch.prepare(sample_rate);
        // A new rate rebuilds the component at its own defaults, which is a mix of zero.
        self.pitch.set_mix(1.0);
        self.tremolo.prepare(sample_rate);
        self.tremolo.reset();
        self.pitch_idle = usize::MAX;
        self.trem_idle = usize::MAX;
        self.early_fed = false;
        self.late.prepare(sample_rate, max_block);
        self.tail_loop.prepare(sample_rate);
        self.late_voices.prepare(sample_rate);
        self.late_pos = 0;
        self.loop_ran = false;
        self.voices_ran = false;
        self.lvo.clear();
        self.lvo.resize(max_block, 0.0);
        self.tank.set_sample_rate(sample_rate);
        self.early.prepare(sample_rate, max_delay_secs, max_block);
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
            .chain(self.del_b.iter_mut())
            .chain(self.send.iter_mut())
            .chain(self.wet.iter_mut())
            .chain(self.pit.iter_mut())
            .chain(self.tre.iter_mut())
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

    /// The detuned voices, first in the chain. Held fully wet: the feeds are the blend.
    pub fn pitch(&self) -> &Micropitch {
        &self.pitch
    }

    pub fn pitch_mut(&mut self) -> &mut Micropitch {
        &mut self.pitch
    }

    /// The tremolo, last in the chain.
    pub fn tremolo(&self) -> &Tremolo {
        &self.tremolo
    }

    pub fn tremolo_mut(&mut self) -> &mut Tremolo {
        &mut self.tremolo
    }

    /// The two early delays, A first.
    pub fn delays(&self) -> &[StereoDelay; 2] {
        self.early.delays()
    }

    pub fn delays_mut(&mut self) -> &mut [StereoDelay; 2] {
        self.early.delays_mut()
    }

    pub fn late(&self) -> &Fdn {
        &self.late
    }

    pub fn late_mut(&mut self) -> &mut Fdn {
        &mut self.late
    }

    /// The loop around the network: Length and the voices it feeds back.
    pub fn tail_loop(&self) -> &TailLoop {
        &self.tail_loop
    }

    pub fn tail_loop_mut(&mut self) -> &mut TailLoop {
        &mut self.tail_loop
    }

    /// The voices played into the network.
    pub fn late_voices(&self) -> &PartialVoices {
        &self.late_voices
    }

    pub fn late_voices_mut(&mut self) -> &mut PartialVoices {
        &mut self.late_voices
    }

    /// The amplifier stages around the network. The chain drives both from one setting;
    /// the per-stage setters are the bench's (`README.md`).
    pub fn tank(&self) -> &TankAmps {
        &self.tank
    }

    pub fn tank_mut(&mut self) -> &mut TankAmps {
        &mut self.tank
    }

    pub fn gate(&self) -> &Gate {
        &self.gate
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
        let [a, b, c, d, e, f, g, h, i, j, k, l, m, n, o, p, q, r, s] = &mut self.ramps;
        LevelRamps {
            input_to_delay: a,
            input_to_reverb: b,
            send: c,
            delay_level: d,
            late_level: e,
            mix: f,
            output_gain: g,
            input_to_out: h,
            early_a: i,
            early_b: j,
            input_to_pitch: k,
            pitch_to_delay: l,
            pitch_to_reverb: m,
            pitch_to_trem: n,
            pitch_level: o,
            input_to_trem: p,
            delay_to_trem: q,
            late_to_trem: r,
            trem_level: s,
        }
    }

    /// Hold every level constant for the blocks that follow.
    pub fn set_levels(&mut self, levels: Levels) {
        for (ramp, value) in self.ramps.iter_mut().zip(level_rows(levels)) {
            ramp.fill(value);
        }
    }

    /// Clear every tail, so the next block starts from silence.
    pub fn clear(&mut self) {
        self.pitch.clear();
        self.tremolo.reset();
        self.pitch_idle = usize::MAX;
        self.trem_idle = usize::MAX;
        self.early_fed = false;
        self.early.clear();
        for line in &mut self.predelay {
            line.clear();
        }
        self.late.reset();
        self.tank.reset();
        self.gate.reset();
        self.tail_loop.reset();
        self.late_voices.reset();
        self.late_pos = 0;
        self.loop_ran = false;
        self.voices_ran = false;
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

    /// The network over `send` into `wet`, with its loop and its voices if either is
    /// engaged.
    ///
    /// With both off this is the network over the whole block, as it was before either
    /// existed. With either on, the block is cut at every stride boundary, counted from the
    /// engine's start, and each is committed there, so a host's block size cannot move a
    /// judgement. The voices hear what the driver hands the network and are added after
    /// it, so a sine reaches the network unclipped.
    fn run_late(&mut self, n: usize) {
        let loop_on = self.tail_loop.engaged(&self.late);
        let voices_on = self.late_voices.engaged();
        // Whatever either held when it last went quiet is from another time.
        if loop_on && !self.loop_ran {
            self.tail_loop.reset();
        }
        if voices_on && !self.voices_ran {
            self.late_voices.reset();
        }
        self.loop_ran = loop_on;
        self.voices_ran = voices_on;

        if !loop_on && !voices_on {
            let (snd, wet) = (&self.send, &mut self.wet);
            let (wet_l, wet_r) = wet.split_at_mut(1);
            self.late.process(
                &snd[0][..n],
                &snd[1][..n],
                &mut wet_l[0][..n],
                &mut wet_r[0][..n],
            );
            self.late_pos = (self.late_pos + n) % VOICE_STRIDE;
            return;
        }

        let mut at = 0;
        while at < n {
            let m = (VOICE_STRIDE - self.late_pos).min(n - at);
            let span = at..at + m;
            let [send_l, send_r] = &mut self.send;
            let (send_l, send_r) = (&mut send_l[span.clone()], &mut send_r[span.clone()]);
            if voices_on {
                self.late_voices.hear(send_l, send_r);
                let voiced = &mut self.lvo[..m];
                self.late_voices.play(voiced);
                for k in 0..m {
                    send_l[k] += voiced[k];
                    send_r[k] += voiced[k];
                }
            }
            if loop_on {
                self.tail_loop.voice(send_l, send_r);
            }
            let [wet_l, wet_r] = &mut self.wet;
            let (wet_l, wet_r) = (&mut wet_l[span.clone()], &mut wet_r[span]);
            self.late.process(send_l, send_r, wet_l, wet_r);
            if loop_on {
                self.tail_loop.listen(wet_l, wet_r);
            }
            self.late_pos += m;
            if self.late_pos == VOICE_STRIDE {
                self.late_pos = 0;
                if voices_on {
                    self.late_voices.commit();
                }
                if loop_on {
                    self.tail_loop.commit(&mut self.late);
                }
            }
            at += m;
        }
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

        // What the stages hear. A mono input is summed here for the stages only: the dry
        // that reaches the output and keys the gate and the ducker stays as it arrived, so
        // Mono says what is fed in and not what the player hears of their own signal
        // (`README.md`).
        for k in 0..n {
            let (l, r) = (self.dry[0][k], self.dry[1][k]);
            let (l, r) = if routing.mono_in {
                let m = 0.5 * (l + r);
                (m, m)
            } else {
                (l, r)
            };
            self.fed[0][k] = l;
            self.fed[1][k] = r;
        }

        // The voices, first. Stepped over once nothing has fed them for as long as their
        // line can hold a tail, so a feed turned to zero still lets that tail out and an
        // insert nobody uses costs a comparison.
        let pitch_on = {
            let feed = &self.ramps[ramp::INPUT_TO_PITCH][..n];
            if feed.iter().any(|f| *f != 0.0) {
                self.pitch_idle = 0;
            } else {
                self.pitch_idle = self.pitch_idle.saturating_add(n);
            }
            self.pitch_idle.saturating_sub(n) <= self.pitch.tail_samples()
        };
        if pitch_on {
            for k in 0..n {
                let feed = self.ramps[ramp::INPUT_TO_PITCH][k];
                let (l, r) = self
                    .pitch
                    .process_sample(self.fed[0][k] * feed, self.fed[1][k] * feed);
                self.pit[0][k] = l;
                self.pit[1][k] = r;
            }
        }

        // The delay's feed. Focus is applied to the pair rather than to a sum, which keeps
        // `delay_input`'s table of routing positions readable one source at a time.
        for k in 0..n {
            let (il, ir) = delay_input(
                self.fed[0][k],
                self.fed[1][k],
                routing.input_focus,
                self.ramps[ramp::INPUT_TO_DELAY][k],
            );
            self.din[0][k] = il;
            self.din[1][k] = ir;
        }
        // Through the same focus, so what the voices send is collapsed as the input is.
        if pitch_on {
            for k in 0..n {
                let (il, ir) = delay_input(
                    self.pit[0][k],
                    self.pit[1][k],
                    routing.input_focus,
                    self.ramps[ramp::PITCH_TO_DELAY][k],
                );
                self.din[0][k] += il;
                self.din[1][k] += ir;
            }
        }

        let opened = |row: usize| self.ramps[row][..n].iter().any(|f| *f != 0.0);
        self.early_fed |=
            opened(ramp::INPUT_TO_DELAY) || (pitch_on && opened(ramp::PITCH_TO_DELAY));
        if self.early_fed {
            let (din, del, del_b) = (&self.din, &mut self.del, &mut self.del_b);
            let (a_l, a_r) = del.split_at_mut(1);
            let (b_l, b_r) = del_b.split_at_mut(1);
            self.early.process(
                &din[0][..n],
                &din[1][..n],
                (&mut a_l[0][..n], &mut a_r[0][..n]),
                (&mut b_l[0][..n], &mut b_r[0][..n]),
            );
            // The pair balanced into one wet, which is what both the send and Delay Level
            // hear.
            for k in 0..n {
                let (a, b) = (self.ramps[ramp::EARLY_A][k], self.ramps[ramp::EARLY_B][k]);
                for ch in 0..2 {
                    self.del[ch][k] = self.del[ch][k] * a + self.del_b[ch][k] * b;
                }
            }
        } else {
            for side in &mut self.del {
                side[..n].fill(0.0);
            }
        }

        // Two pre-delay lines rather than one. The pre-delay is linear and both sides use
        // the same delay, so in the mono cases summing after it equals summing before. In
        // the stereo cases it is what lets left and right reach the network as themselves.
        for k in 0..n {
            let feed = self.ramps[ramp::INPUT_TO_REVERB][k];
            let send = self.ramps[ramp::SEND][k];
            for ch in 0..2 {
                let mut source = reverb_input(self.fed[ch][k], self.del[ch][k], feed, send);
                if pitch_on {
                    source += self.pit[ch][k] * self.ramps[ramp::PITCH_TO_REVERB][k];
                }
                self.predelay[ch].write(source);
                // The driver: the last thing before the network, so what the springs are
                // given is already clipped and what comes back is a reverb of a
                // distortion rather than a distortion of the reverb (`README.md`).
                let tapped = self.predelay[ch].tap(predelay_samples);
                self.send[ch][k] = self.tank.drive_in(ch, tapped);
            }
        }

        self.run_late(n);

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

        // The tremolo, last: whatever of the dry, the voices, the early pair and the
        // network's return is sent to it, summed and then pulsed together.
        const TREM_FEEDS: [usize; 4] = [
            ramp::INPUT_TO_TREM,
            ramp::PITCH_TO_TREM,
            ramp::DELAY_TO_TREM,
            ramp::LATE_TO_TREM,
        ];
        let trem_on = {
            let fed = TREM_FEEDS
                .iter()
                .any(|row| self.ramps[*row][..n].iter().any(|f| *f != 0.0));
            if fed {
                self.trem_idle = 0;
            } else {
                self.trem_idle = self.trem_idle.saturating_add(n);
            }
            let drain = (TREM_DRAIN_SECS * self.sample_rate) as usize;
            self.trem_idle.saturating_sub(n) <= drain
        };
        if trem_on {
            for ch in 0..2 {
                let into = &mut self.tre[ch][..n];
                into.fill(0.0);
                feed_into(into, &self.fed[ch], &self.ramps[ramp::INPUT_TO_TREM]);
                if pitch_on {
                    feed_into(into, &self.pit[ch], &self.ramps[ramp::PITCH_TO_TREM]);
                }
                feed_into(into, &self.del[ch], &self.ramps[ramp::DELAY_TO_TREM]);
                feed_into(into, &self.wet[ch], &self.ramps[ramp::LATE_TO_TREM]);
            }
            let (l, r) = self.tre.split_at_mut(1);
            self.tremolo
                .process_in_place(&mut l[0][..n], &mut r[0][..n]);
        }

        for k in 0..n {
            let delay_level = self.ramps[ramp::DELAY_LEVEL][k];
            let late_level = self.ramps[ramp::LATE_LEVEL][k];
            let mix = self.ramps[ramp::MIX][k];
            let gain = self.ramps[ramp::OUTPUT_GAIN][k];
            let (dry_l, dry_r) = (self.dry[0][k], self.dry[1][k]);

            let mut wet_l = self.del[0][k] * delay_level + self.wet[0][k] * late_level;
            let mut wet_r = self.del[1][k] * delay_level + self.wet[1][k] * late_level;
            // Into the wet with the rest, so the gate, the filters and the ducker act on
            // everything the matrix returns and Mix stays the one master.
            if pitch_on {
                let level = self.ramps[ramp::PITCH_LEVEL][k];
                wet_l += self.pit[0][k] * level;
                wet_r += self.pit[1][k] * level;
            }
            if trem_on {
                let level = self.ramps[ramp::TREM_LEVEL][k];
                wet_l += self.tre[0][k] * level;
                wet_r += self.tre[1][k] * level;
            }

            // Keyed on the dry rather than on the tail it is cutting: self-keying would
            // follow the tail's own decay and only shorten it. At a ratio of 1:1, which is
            // the default, the block returns the pair untouched.
            let (gated_l, gated_r) = self.gate.process_sample(wet_l, wet_r, dry_l, dry_r);
            wet_l = gated_l;
            wet_r = gated_r;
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

            // In→Out scales the dry before the blend, so it is the dry's own output level and `mix` stays the master between dry and wet. Stacked rather than
            // either-or, which keeps every setting that predates the control.
            let to_out = self.ramps[ramp::INPUT_TO_OUT][k];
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
    use crate::{DensitySpine, LengthenSetting, VoicesSetting};

    const SR: f32 = 48_000.0;

    fn engine() -> Engine {
        let mut e = Engine::new(SR, 512, 1.0, 0.2);
        e.delays_mut()[0].set_times_ms(50.0, 50.0);
        e.delays_mut()[0].snap_times();
        e.delays_mut()[0].set_feedback(0.5);
        e.delays_mut()[0].set_crossfeed(0.0);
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
    /// rate blocks for the wrong length of time: audible only as a slightly different
    /// amplifier, which is the kind of fault that survives a listen. Compared against a
    /// freshly built pair rather than against the whole chain, so what fails is this
    /// propagation and not some other component's.
    ///
    /// Close rather than bit-identical. Two inlined copies of one nonlinear stage are not
    /// obliged to be the same instructions, and on aarch64 they are not: the coefficients
    /// agree to the bit and the outputs still part. The fault this is for parts four
    /// orders of magnitude further, so the tolerance sits in a gap nothing contests.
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
    /// Three claims in one. Driver-only equal to bypassed is a stage that was never
    /// wired in; driver-only equal to recovery-only is both placements calling the same
    /// stage. Neither can be seen by reading the code, because both leave it looking
    /// right (`tank/DEAD-ENDS.md`).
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
    /// added up. What makes one line is the sides being the same signal, a property of the
    /// settings rather than of the mode, so this test is the recipe and it fails if any
    /// part of the chain starts decorrelating the sides on its own.
    #[test]
    fn a_single_line_slapback_is_what_these_settings_reach() {
        let single = crate::Settings {
            channels: crate::Channels::MonoToMono,
            early: [
                crate::controls::delay::DelaySetting {
                    // Equal times and equal feedback: Link R to L, and the feedback link.
                    time_ms: (115.0, 115.0),
                    offset: (0.0, 0.0),
                    feedback: (0.25, 0.25),
                    // No sweep. A sweep is allowed, but only with the sides in phase: at the
                    // default quarter turn the two copies sweep apart and the collapse sums a
                    // comb rather than one echo.
                    mod_depth_ms: 0.0,
                    // Character's tape flavour is the one block that decorrelates the sides by
                    // design — two heads are not the same head — so a single line wants it off.
                    character: 0.0,
                    ..crate::controls::delay::DelaySetting::default()
                },
                crate::controls::delay::DelaySetting::default(),
            ],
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
    /// A 400 Hz sine, which is what every routing test is driven with.
    fn tone(len: usize) -> Vec<f32> {
        (0..len)
            .map(|k| 0.2 * (k as f32 * 400.0 * std::f32::consts::TAU / SR).sin())
            .collect()
    }

    fn run_tone(e: &mut Engine, routing: &Routing, len: usize, block: usize) -> Vec<f32> {
        let input = tone(len);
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

    fn engine_at(levels: Levels, delay_ms: f32) -> Engine {
        let mut e = engine();
        e.delays_mut()[0].set_times_ms(delay_ms, delay_ms);
        e.delays_mut()[0].snap_times();
        e.set_levels(levels);
        e
    }

    /// Each named row is the row `levels_mut` hands out under that name.
    ///
    /// The two halves of the level plumbing are a positional destructure and a set of
    /// named indices, and nothing in the language ties them together. A marker per row,
    /// written through the name and read back at the index, is what does.
    #[test]
    fn each_level_ramp_is_the_row_it_names() {
        let mut e = engine();
        e.set_levels(Levels {
            input_to_delay: 0.0,
            input_to_reverb: 1.0,
            send: 2.0,
            delay_level: 3.0,
            late_level: 4.0,
            mix: 5.0,
            output_gain: 6.0,
            input_to_out: 7.0,
            early_a: 8.0,
            early_b: 9.0,
            input_to_pitch: 10.0,
            pitch_to_delay: 11.0,
            pitch_to_reverb: 12.0,
            pitch_to_trem: 13.0,
            pitch_level: 14.0,
            input_to_trem: 15.0,
            delay_to_trem: 16.0,
            late_to_trem: 17.0,
            trem_level: 18.0,
        });

        let rows = [
            ("input_to_delay", ramp::INPUT_TO_DELAY),
            ("input_to_reverb", ramp::INPUT_TO_REVERB),
            ("send", ramp::SEND),
            ("delay_level", ramp::DELAY_LEVEL),
            ("late_level", ramp::LATE_LEVEL),
            ("mix", ramp::MIX),
            ("output_gain", ramp::OUTPUT_GAIN),
            ("input_to_out", ramp::INPUT_TO_OUT),
            ("early_a", ramp::EARLY_A),
            ("early_b", ramp::EARLY_B),
            ("input_to_pitch", ramp::INPUT_TO_PITCH),
            ("pitch_to_delay", ramp::PITCH_TO_DELAY),
            ("pitch_to_reverb", ramp::PITCH_TO_REVERB),
            ("pitch_to_trem", ramp::PITCH_TO_TREM),
            ("pitch_level", ramp::PITCH_LEVEL),
            ("input_to_trem", ramp::INPUT_TO_TREM),
            ("delay_to_trem", ramp::DELAY_TO_TREM),
            ("late_to_trem", ramp::LATE_TO_TREM),
            ("trem_level", ramp::TREM_LEVEL),
        ];
        for (name, index) in rows {
            assert_eq!(e.ramps[index][0], index as f32, "{name} is not row {index}");
        }

        // And the same order the other way round, through the slices a caller writes.
        let mut e = engine();
        let ramps = e.levels_mut();
        for (slot, (_, index)) in [
            (ramps.input_to_delay, rows[0]),
            (ramps.input_to_reverb, rows[1]),
            (ramps.send, rows[2]),
            (ramps.delay_level, rows[3]),
            (ramps.late_level, rows[4]),
            (ramps.mix, rows[5]),
            (ramps.output_gain, rows[6]),
            (ramps.input_to_out, rows[7]),
            (ramps.early_a, rows[8]),
            (ramps.early_b, rows[9]),
            (ramps.input_to_pitch, rows[10]),
            (ramps.pitch_to_delay, rows[11]),
            (ramps.pitch_to_reverb, rows[12]),
            (ramps.pitch_to_trem, rows[13]),
            (ramps.pitch_level, rows[14]),
            (ramps.input_to_trem, rows[15]),
            (ramps.delay_to_trem, rows[16]),
            (ramps.late_to_trem, rows[17]),
            (ramps.trem_level, rows[18]),
        ] {
            slot.fill(index as f32);
        }
        for (name, index) in rows {
            assert_eq!(
                e.ramps[index][0], index as f32,
                "{name} is not the slice at row {index}"
            );
        }
    }

    /// Each feed reaches only where it is pointed.
    ///
    /// The whole of the routing claim: the delay's feed reaches the delay, and with the
    /// delay neither fed nor heard, moving its time cannot change a sample.
    #[test]
    fn a_feed_reaches_its_destination_and_no_other() {
        let len = (SR * 0.5) as usize;

        // The reverb's own feed, with the delay silent on both sides of itself.
        let reverb_only = Levels {
            input_to_delay: 0.0,
            input_to_reverb: 1.0,
            send: 0.0,
            delay_level: 0.0,
            late_level: 1.0,
            mix: 1.0,
            ..Levels::default()
        };
        let mut a = engine_at(reverb_only, 50.0);
        let mut b = engine_at(reverb_only, 211.0);
        assert_eq!(
            run_tone(&mut a, &Routing::default(), len, 128),
            run_tone(&mut b, &Routing::default(), len, 128),
            "the delay leaked into a path it is not fed to"
        );

        // Fed but not heard, and nothing downstream is up either, so the output is silent.
        let fed_and_unheard = Levels {
            input_to_delay: 1.0,
            input_to_reverb: 0.0,
            late_level: 0.0,
            ..reverb_only
        };
        let mut c = engine_at(fed_and_unheard, 50.0);
        let quiet = run_tone(&mut c, &Routing::default(), len, 128);
        assert!(
            quiet.iter().all(|x| x.abs() < 1e-9),
            "with the delay fed and at no level, something was still audible"
        );

        let heard = Levels {
            delay_level: 1.0,
            ..fed_and_unheard
        };
        let mut d = engine_at(heard, 50.0);
        let out = run_tone(&mut d, &Routing::default(), len, 128);
        assert!(
            out.iter().any(|x| x.abs() > 1e-4),
            "the feed to the delay carried nothing"
        );
    }

    /// Each early delay is heard only through its own level, and B is silent by
    /// default.
    ///
    /// Moving a delay's time cannot change a sample while its level is zero, and can once
    /// it is up. Neither delay sends across, so each is the only path its time is on.
    #[test]
    fn each_early_delay_is_heard_through_its_own_level() {
        let len = (SR * 0.5) as usize;
        let run = |levels: Levels, a_ms: f32, b_ms: f32| {
            let mut e = engine_at(levels, a_ms);
            e.delays_mut()[1].set_times_ms(b_ms, b_ms);
            e.delays_mut()[1].snap_times();
            e.delays_mut()[1].set_feedback(0.5);
            run_tone(&mut e, &Routing::default(), len, 128)
        };
        let a_alone = Levels {
            input_to_delay: 1.0,
            input_to_reverb: 0.0,
            send: 0.0,
            delay_level: 1.0,
            late_level: 0.0,
            mix: 1.0,
            ..Levels::default()
        };
        assert_eq!(
            run(a_alone, 50.0, 120.0),
            run(a_alone, 50.0, 300.0),
            "B was heard at the default levels"
        );
        assert_ne!(
            run(a_alone, 50.0, 120.0),
            run(a_alone, 80.0, 120.0),
            "A was not heard at the default levels"
        );

        let b_alone = Levels {
            early_a: 0.0,
            early_b: 1.0,
            ..a_alone
        };
        assert_eq!(
            run(b_alone, 50.0, 120.0),
            run(b_alone, 80.0, 120.0),
            "A was heard with its level at zero"
        );
        assert_ne!(
            run(b_alone, 50.0, 120.0),
            run(b_alone, 50.0, 300.0),
            "B was not heard through its own level"
        );
    }

    /// The stages in chain order, with the input ahead of them and the output after.
    const IN: usize = Stage::In as usize;
    const PITCH: usize = Stage::Pitch as usize;
    const EARLY: usize = Stage::Early as usize;
    const LATE: usize = Stage::Late as usize;
    const TREM: usize = Stage::Trem as usize;
    const OUT: usize = Stage::Out as usize;
    const STAGES: [usize; 4] = [PITCH, EARLY, LATE, TREM];

    /// Every cell there is, as source and destination. The triangle, written once.
    fn cells() -> Vec<(usize, usize)> {
        (IN..OUT)
            .flat_map(|from| (from + 1..=OUT).map(move |to| (from, to)))
            .collect()
    }

    fn cell(levels: &mut Levels, from: usize, to: usize) -> &mut f32 {
        levels
            .feed_mut(Stage::ALL[from], Stage::ALL[to])
            .unwrap_or_else(|| {
                panic!(
                    "no cell runs from {} to {}",
                    Stage::ALL[from].name(),
                    Stage::ALL[to].name()
                )
            })
    }

    /// A feed is live only on a path from the input to the output, and the blend counts.
    #[test]
    fn a_feed_is_live_only_on_a_path_from_in_to_out() {
        use Stage::*;
        // The delay fed, and heard nowhere.
        let fed_only = Levels {
            input_to_delay: 1.0,
            send: 0.0,
            delay_level: 0.0,
            mix: 0.5,
            ..Levels::default()
        };
        assert!(fed_only.fed(Early) && !fed_only.heard(Early));
        assert!(!fed_only.live_feed(In, Early));
        assert!(fed_only.live_feed(In, Late) && fed_only.live_feed(Late, Out));

        // Heard through the reverb, two cells from the output.
        let through_send = Levels {
            send: 0.5,
            ..fed_only
        };
        assert!(through_send.live_feed(In, Early) && through_send.stage_live(Early));

        // An exit up from a stage nothing feeds is just as dead.
        let unfed = Levels {
            input_to_delay: 0.0,
            delay_level: 1.0,
            ..fed_only
        };
        assert!(!unfed.live_feed(Early, Out) && !unfed.stage_live(Early));

        // The dry is gone at a mix of 1, and every wet route at 0.
        let all_wet = Levels {
            mix: 1.0,
            ..fed_only
        };
        assert!(!all_wet.live_feed(In, Out) && all_wet.live_feed(Late, Out));
        let all_dry = Levels {
            mix: 0.0,
            ..fed_only
        };
        assert!(all_dry.live_feed(In, Out) && !all_dry.stage_live(Late));

        assert_eq!(fed_only.feed(Late, Early), None, "a cell running backwards");
    }

    /// Every cell at `level`. Mix sits at a half, so the dry's cell is heard too.
    fn matrix(level: f32) -> Levels {
        let mut levels = Levels {
            mix: 0.5,
            ..Levels::default()
        };
        for (from, to) in cells() {
            *cell(&mut levels, from, to) = level;
        }
        levels
    }

    /// A tone through the matrix, with one stage set differently when `altered` names it.
    ///
    /// Changing a stage is how its presence on a path is read: the output moves if and
    /// only if the signal went through it.
    fn through(levels: Levels, altered: Option<usize>) -> Vec<f32> {
        let mut e = engine_at(levels, if altered == Some(EARLY) { 70.0 } else { 50.0 });
        let cents = if altered == Some(PITCH) { 20.0 } else { 9.0 };
        crate::PitchSetting {
            cents: [-cents, cents],
            ..Default::default()
        }
        .apply_to(e.pitch_mut());
        crate::TremoloSetting {
            rate_hz: if altered == Some(TREM) { 9.0 } else { 4.0 },
            depth: 1.0,
            ..Default::default()
        }
        .apply_to(e.tremolo_mut());
        e.late_mut()
            .set_size(if altered == Some(LATE) { 0.6 } else { 1.0 });
        run_tone(&mut e, &Routing::default(), (SR * 0.3) as usize, 128)
    }

    /// Each cell carries only its own source to its own destination.
    ///
    /// One path is opened at a time, from the input through the cell to the output, and
    /// the output has to move with every stage on that path and with no stage off it. A
    /// cell reading the wrong buffer or summing into the wrong one fails by name.
    #[test]
    fn every_cell_carries_its_source_to_its_destination() {
        for (from, to) in cells() {
            let name = format!("{} -> {}", Stage::ALL[from].name(), Stage::ALL[to].name());
            let mut levels = matrix(0.0);
            if from != IN {
                *cell(&mut levels, IN, from) = 1.0;
            }
            if to != OUT {
                *cell(&mut levels, to, OUT) = 1.0;
            }
            assert!(
                through(levels, None).iter().all(|x| x.abs() < 1e-9),
                "{name}: something was heard with the cell shut"
            );

            *cell(&mut levels, from, to) = 1.0;
            let heard = through(levels, None);
            assert!(
                heard.iter().any(|x| x.abs() > 1e-4),
                "{name} carried nothing"
            );
            for stage in STAGES {
                let moved = through(levels, Some(stage)) != heard;
                let on_the_path = stage == from || stage == to;
                assert_eq!(
                    moved,
                    on_the_path,
                    "{name}: {} on the path is {on_the_path}, heard is {moved}",
                    Stage::ALL[stage].name()
                );
            }
        }
    }

    /// The triangle is forward-only, which is what makes the stages safe to chain.
    ///
    /// Every cell is open except one stage's own outputs. If anything that stage made
    /// could reach an earlier one, or itself, changing it would be heard.
    #[test]
    fn no_feed_runs_backwards_through_the_chain() {
        for stage in STAGES {
            let open = matrix(1.0);
            assert_ne!(
                through(open, None),
                through(open, Some(stage)),
                "{} was not in circuit, so shutting its outputs shows nothing",
                Stage::ALL[stage].name()
            );
            let mut shut = open;
            for to in stage + 1..=OUT {
                *cell(&mut shut, stage, to) = 0.0;
            }
            assert_eq!(
                through(shut, None),
                through(shut, Some(stage)),
                "{} was heard with every one of its outputs shut",
                Stage::ALL[stage].name()
            );
        }
    }

    /// An insert nothing feeds is out of the path to the last bit, whatever it is set to
    /// and however far its outputs are up.
    ///
    /// What lets a front end without the two inserts share the engine: it hears the chain
    /// as it was before they were in it.
    #[test]
    fn an_insert_nothing_feeds_is_not_in_the_path() {
        let plain = Levels {
            send: 0.7,
            ..Levels::default()
        };
        let outputs_up = Levels {
            pitch_to_delay: 1.0,
            pitch_to_reverb: 1.0,
            pitch_level: 1.0,
            trem_level: 1.0,
            ..plain
        };
        let reference = through(plain, None);
        for stage in [PITCH, TREM] {
            assert_eq!(
                reference,
                through(plain, Some(stage)),
                "{}",
                Stage::ALL[stage].name()
            );
        }
        assert_eq!(
            reference,
            through(outputs_up, None),
            "an unfed insert's outputs added something"
        );
    }

    /// An early pair nothing has fed is stepped over, and wakes as if it had been running.
    ///
    /// Against the same engine with the feed held open and the *input* silent instead, so
    /// the pair runs throughout. Agreeing to the last bit says the times did not glide from
    /// wherever they stood and nothing stale was left in the pair's output.
    #[test]
    fn an_early_pair_nothing_has_fed_wakes_as_if_it_had_been_running() {
        const BLOCK: usize = 128;
        let run = |shut_at_first: bool| {
            let mut e = engine();
            e.set_levels(Levels {
                send: 0.5,
                ..Levels::default()
            });
            let burst = tone(BLOCK * 8);
            let silence = vec![0.0f32; BLOCK];
            let mut out = Vec::new();
            let mut ran_while_shut = false;
            // Twice, with a clear in the middle of a repeat, so what the pair last played
            // is there to be left behind.
            for _ in 0..2 {
                for k in 0..129 {
                    let shut = k < 50;
                    let feed = if shut && shut_at_first { 0.0 } else { 1.0 };
                    e.levels_mut().input_to_delay.fill(feed);
                    let input = match k {
                        50..58 => &burst[(k - 50) * BLOCK..][..BLOCK],
                        _ => &silence[..],
                    };
                    let (mut l, mut r) = (vec![0.0f32; BLOCK], vec![0.0f32; BLOCK]);
                    e.process(&Routing::default(), input, input, &mut l, &mut r);
                    out.extend(l);
                    ran_while_shut |= shut && e.early_fed;
                }
                e.clear();
            }
            (out, ran_while_shut)
        };
        let (woken, ran) = run(true);
        let (running, always) = run(false);
        assert!(!ran && always, "{ran}, {always}");
        assert!(energy(&woken, 180.0, 400.0) > 1e-6, "no repeats to compare");
        assert_eq!(woken, running);
    }

    /// The voices stay fully wet through a change of rate, which rebuilds the component at
    /// its own default of none.
    #[test]
    fn preparing_the_engine_at_a_new_rate_keeps_the_voices_wet() {
        let mut e = engine();
        assert_eq!(e.pitch().mix(), 1.0);
        e.prepare(96_000.0, 256, 1.0, 0.5);
        assert_eq!(e.pitch().mix(), 1.0);
    }

    /// A feed turned to zero lets the voices' tail out, and only then are they stepped
    /// over.
    ///
    /// Against the same engine with the feed held up and the *input* silenced instead,
    /// which never steps over anything: the two have to agree for the whole run, so
    /// neither the tail nor the moment of stepping over can be heard.
    #[test]
    fn an_insert_rings_out_before_it_is_stepped_over() {
        const BLOCK: usize = 128;
        let levels = Levels {
            input_to_pitch: 1.0,
            pitch_level: 1.0,
            ..matrix(0.0)
        };
        let run = |cut_the_feed: bool| {
            let mut e = engine();
            crate::PitchSetting {
                delay_ms: [400.0; 2],
                ..Default::default()
            }
            .apply_to(e.pitch_mut());
            e.set_levels(levels);
            let burst = tone(BLOCK * 8);
            let silence = vec![0.0f32; BLOCK];
            let mut out = Vec::new();
            for k in 0..(SR * 1.5) as usize / BLOCK {
                let sounding = k < 8;
                if !sounding && cut_the_feed {
                    e.levels_mut().input_to_pitch.fill(0.0);
                }
                let input = if sounding {
                    &burst[k * BLOCK..][..BLOCK]
                } else {
                    &silence[..]
                };
                let (mut l, mut r) = (vec![0.0f32; BLOCK], vec![0.0f32; BLOCK]);
                e.process(&Routing::default(), input, input, &mut l, &mut r);
                out.extend(l);
            }
            (out, e.pitch_idle > e.pitch.tail_samples())
        };
        let (cut, stepped_over) = run(true);
        let (held, never) = run(false);
        assert!(
            energy(&cut, 395.0, 480.0) > 1e-6,
            "the tail was cut off with the feed"
        );
        assert!(stepped_over && !never, "{stepped_over}, {never}");
        assert_eq!(cut, held);
    }

    /// Where the pulse goes deep and where it nulls is a fact about the delay time.
    ///
    /// A tremolo feeding a delay with feedback sends a pulsing signal into it and every
    /// repeat comes back still pulsing, so depth is a function of the delay time against
    /// the tremolo period, with nulls at the odd half-periods.
    ///
    /// Measured through a [`Tremolo`](crate::Tremolo) in front of the engine rather than
    /// inside it, which is the Tremolo plugin ahead of a delay in a host and is the only
    /// arrangement the suite ships. The first two things asserted here were both wrong
    /// (`DEAD-ENDS.md`, `--bin trem`).
    #[test]
    fn the_pulse_nulls_where_the_delay_is_half_a_tremolo_period() {
        let len = (SR * 1.0) as usize;
        let period_ms = 1_000.0 / TREM_HZ;

        // With the tremolo ahead of the engine its own output is the engine's input, so
        // the dry under the repeats pulses too. `mix` is what sets how much of it there is.
        let levels = Levels {
            input_to_delay: 1.0,
            input_to_reverb: 0.0,
            delay_level: 1.0,
            late_level: 0.0,
            mix: 0.5,
            ..Levels::default()
        };
        let depth = |mult: f32| {
            let mut trem = crate::Tremolo::new(SR);
            trem.set_rate(TREM_HZ);
            trem.set_depth(1.0);
            let mut e = engine_at(levels, period_ms * mult);

            let input = tone(len);
            let mut out = Vec::with_capacity(len);
            let (mut ol, mut or) = (vec![0.0f32; 128], vec![0.0f32; 128]);
            for chunk in input.chunks(128) {
                let n = chunk.len();
                let (mut tl, mut tr) = (chunk.to_vec(), chunk.to_vec());
                trem.process_in_place(&mut tl, &mut tr);
                e.process(&Routing::default(), &tl, &tr, &mut ol[..n], &mut or[..n]);
                out.extend_from_slice(&ol[..n]);
            }
            pulse_depth(&out)
        };

        let whole = depth(1.0);
        let half = depth(0.5);
        assert!(
            half + 0.2 < whole,
            "the half-period null should be far below the whole-period depth: \
             {half:.3} against {whole:.3}"
        );
    }

    fn energy(v: &[f32], from_ms: f32, to_ms: f32) -> f32 {
        let a = (from_ms * 1e-3 * SR) as usize;
        let b = ((to_ms * 1e-3 * SR) as usize).min(v.len());
        v[a..b].iter().map(|x| x * x).sum()
    }

    /// The table from the module header: series and parallel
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

    /// Late Level at zero is a working stereo delay, which is why the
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
            ..Routing::default()
        };
        let levels = Levels {
            send: 0.5,
            mix: 0.7,
            ..Levels::default()
        };
        // A gate steep enough to be in circuit, so the stage that carries per-sample
        // state across a block boundary is one of the stages under test.
        let armed = |e: &mut Engine| {
            e.gate_mut().set_ratio(20.0);
            e.gate_mut().set_threshold_db(-30.0);
        };
        let mut big = engine();
        big.set_levels(levels);
        armed(&mut big);
        let (a, _) = run(&mut big, &routing, (SR * 0.25) as usize, 512);

        let mut small = engine();
        small.set_levels(levels);
        armed(&mut small);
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
    /// The bug this guards against has happened: three per-block buffers sized once at
    /// construction and never resized, while the guard measured only one of them, so a
    /// host negotiating a longer block indexed off the end of a shorter one
    /// (`../dynamics/DEAD-ENDS.md`). One owner for all of them is the fix.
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

    /// The Lab's late stage alone, a plain network with nothing modulated, with the loop and
    /// the voices as given. Nothing modulated, because the network holds its modulation for
    /// a call, which is a block boundary of its own the strides would otherwise answer for.
    fn late_stage(lengthen: LengthenSetting, voices: VoicesSetting) -> crate::Settings {
        crate::Settings {
            predelay_ms: 0.0,
            late_mod_depth: 0.0,
            matrix_depth: 0.0,
            dist_depth: 0.0,
            lengthen,
            voices,
            levels: Levels {
                mix: 1.0,
                ..crate::Settings::base().levels
            },
            ..crate::Settings::base()
        }
    }

    /// The test tone for half a second and then its tail, to 1.5 s, a block at a time.
    fn a_note(settings: &crate::Settings, block: usize) -> Vec<f32> {
        let mut e = Engine::new(SR, 512, 1.0, 0.2);
        let routing = settings.apply_to(&mut e);
        let len = (SR * 1.5) as usize;
        let on = (SR * 0.5) as usize;
        let mut input = tone(len);
        input[on..].fill(0.0);
        let mut out = Vec::new();
        let (mut ol, mut or) = (vec![0.0f32; block], vec![0.0f32; block]);
        for chunk in input.chunks(block) {
            let n = chunk.len();
            e.process(&routing, chunk, chunk, &mut ol[..n], &mut or[..n]);
            out.extend_from_slice(&ol[..n]);
        }
        out
    }

    /// The level of one frequency over a window, in dB.
    fn level_at(v: &[f32], hz: f32, from_ms: f32, to_ms: f32) -> f32 {
        let a = (from_ms * 1e-3 * SR) as usize;
        let b = ((to_ms * 1e-3 * SR) as usize).min(v.len());
        let (mut re, mut im) = (0.0f64, 0.0f64);
        for (k, x) in v[a..b].iter().enumerate() {
            let p = std::f64::consts::TAU * f64::from(hz) * k as f64 / f64::from(SR);
            re += f64::from(*x) * p.cos();
            im += f64::from(*x) * p.sin();
        }
        let amplitude = 2.0 * re.hypot(im) / (b - a) as f64;
        20.0 * amplitude.max(1e-12).log10() as f32
    }

    fn worst_gap(a: &[f32], b: &[f32]) -> f32 {
        a.iter()
            .zip(b)
            .map(|(x, y)| (x - y).abs())
            .fold(0.0f32, f32::max)
    }

    fn an_octave_up() -> VoicesSetting {
        VoicesSetting {
            intervals: [(12.0, 1.0), (19.0, 0.0), (0.0, 0.0), (-12.0, 0.0)],
            shape: 0.0,
        }
    }

    /// The loop and the voices judge on the same samples whatever the host's block, so
    /// with both engaged a 37-sample block plays what a 512 one does, to the sample.
    #[test]
    fn the_late_loop_and_voices_fall_on_the_same_samples_at_any_block_size() {
        let fed = LengthenSetting {
            feedback: 0.5,
            semitones: 7.0,
            ..LengthenSetting::default()
        };
        let both = late_stage(fed, an_octave_up());
        let (big, small) = (a_note(&both, 512), a_note(&both, 37));
        assert!(big.iter().any(|x| x.abs() > 1e-3), "nothing came out");
        assert_eq!(
            worst_gap(&big, &small),
            0.0,
            "a 37-sample block moved a judgement"
        );
    }

    /// Length's bells are the one part that hears a block boundary: the network glides and
    /// redesigns them once a call, and a call ends at the host's block as well as at a
    /// stride. Measured at 6e-4 on a 0.2 tone; bounded here so a change that widens it is
    /// seen.
    #[test]
    fn lengthened_bells_hear_a_block_boundary_only_faintly() {
        let long = LengthenSetting {
            factor: 4.0,
            ..LengthenSetting::default()
        };
        let settings = late_stage(long, an_octave_up());
        let gap = worst_gap(&a_note(&settings, 512), &a_note(&settings, 37));
        assert!(gap < 1e-3, "a 37-sample block differed by {gap}");
    }

    /// Length lets a note the tail holds ring on: four times as long puts the tone's own
    /// partial about 12 dB higher half a second after it stops.
    #[test]
    fn length_rings_a_note_on_in_the_late_stage() {
        let long = LengthenSetting {
            factor: 4.0,
            ..LengthenSetting::default()
        };
        let off = VoicesSetting::default();
        let plain = a_note(&late_stage(LengthenSetting::default(), off), 256);
        let longer = a_note(&late_stage(long, off), 256);
        let (was, is) = (
            level_at(&plain, 400.0, 900.0, 1400.0),
            level_at(&longer, 400.0, 900.0, 1400.0),
        );
        assert!(
            is > was + 6.0,
            "the tail at 400 Hz went from {was:.1} to {is:.1} dB"
        );
    }

    /// A voice row an octave up puts the octave into the tail, where the tone alone has
    /// next to none.
    #[test]
    fn a_late_voice_puts_its_interval_into_the_tail() {
        let off = LengthenSetting::default();
        let plain = a_note(&late_stage(off, VoicesSetting::default()), 256);
        let voiced = a_note(&late_stage(off, an_octave_up()), 256);
        let (was, is) = (
            level_at(&plain, 800.0, 200.0, 500.0),
            level_at(&voiced, 800.0, 200.0, 500.0),
        );
        assert!(is > was + 40.0, "800 Hz went from {was:.1} to {is:.1} dB");
    }

    /// The voices hear only what the network is fed, so with no feed into it there is
    /// nothing for them to sound, whatever the dry and the delays are doing.
    #[test]
    fn the_late_voices_hear_only_what_the_network_is_fed() {
        let unfed = |voices| crate::Settings {
            levels: Levels {
                input_to_reverb: 0.0,
                input_to_delay: 1.0,
                early_a: 1.0,
                delay_level: 1.0,
                ..late_stage(LengthenSetting::default(), voices).levels
            },
            ..late_stage(LengthenSetting::default(), voices)
        };
        let quiet = a_note(&unfed(VoicesSetting::default()), 256);
        let voiced = a_note(&unfed(an_octave_up()), 256);
        assert!(quiet.iter().any(|x| x.abs() > 1e-3), "nothing came out");
        assert_eq!(worst_gap(&quiet, &voiced), 0.0, "the voices sounded unfed");
    }
}
