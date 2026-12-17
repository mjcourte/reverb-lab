//! Stereo feedback delay.
//!
//! This is a full delay effect in its own right, not just a pre-delay. It sits in front
//! of the reverb so the chain degrades gracefully: turn the late level to zero and what
//! is left is a usable stereo delay with feedback, cross-feed and damping.
//!
//! Stability: the feedback matrix is `[[1-c, c], [c, 1-c]]`, whose largest eigenvalue is
//! 1 for any cross-feed `c` in `0..=1`, so the loop is stable whenever `feedback < 1`
//! regardless of how the cross-feed is set.
//!
//! # Structure
//!
//! ```text
//!   in -> [ line_i ] -> taps -> pan -> L / R
//!            ^  |
//!            |  +-> diffusers xD -> damp -> character -> gain_i -> cross-feed -+
//!            +----------------------------------------------------------------+
//! ```
//!
//! D is [`DIFFUSERS_PER_LINE`]. The taps are read from the line and never from the loop,
//! which is a tap's rule in `../primitives/README.md`, and also what lets the diffusers
//! be corrected for without moving
//! them: see [`StereoDelay::feedback_lead`].
//!
//! The order of the loop's four stages is read off what each one stands for rather than
//! chosen. The diffusers are the geometry of the medium, so they come first; damping is
//! the loss coming off it; the character blocks are the electronics after it; the gain is
//! the level going back on. `README.md`.

use crate::controls::character::{bbd_cutoff_hz, Character};
use crate::primitives::allpass::{SchroederAllpass, MIN_INTERPOLATED_DELAY};
use crate::primitives::delay::{swept_position, DelayLine, ModMapping};
use crate::primitives::filter::OnePoleLp;
use crate::primitives::lfo::{Lfo, LfoShape};
use crate::primitives::multitap::{pan_gains, Tap, MAX_TAPS};

/// Schroeder diffusers in each line's feedback path.
pub const DIFFUSERS_PER_LINE: usize = 4;

/// Diffuser lengths in milliseconds, at full amount.
///
/// Milliseconds and not fractions of the delay time, which is where this parts company
/// with [`Fdn`](crate::Fdn)'s per-line chain. The network's lines are tens of
/// milliseconds long, so a third of one is still a smear; a third of a 600 ms delay is a
/// second echo. What a diffuser does is set by its length against the ear's fusion
/// window, not by its length against the loop it sits in, so the length is the figure
/// and the fraction is not.
///
/// Mutually coprime-ish, so the four do not reinforce into a single longer echo, and the
/// same reasoning picked `INPUT_DIFFUSER_MS`. The second line reads them in the reverse
/// order, so the two sides smear differently without a second table.
pub const DIFFUSER_MS: [f32; DIFFUSERS_PER_LINE] = [10.93, 7.31, 19.27, 4.79];

/// Largest allpass coefficient the diffusion control reaches.
///
/// A third of [`Fdn`](crate::Fdn)'s ceiling, and the gap is the whole of why a delay's
/// diffusion is not the network's turned down. A Schroeder section's impulse response
/// begins with `-g` at zero delay, so a chain of four passes `g^4` of its input straight
/// through undelayed. The loop-length correction then puts that straight-through copy a
/// chain-length *ahead* of the repeat, where it is a pre-echo. The network buries it
/// under sixteen lines and a mixing matrix; one delay line has nothing to bury it behind,
/// so the delay's ceiling is set by that precursor and not by the ringing that sets the
/// network's.
///
/// Measured on a 400 ms repeat: the precursor rises about 6 dB per tenth of the control,
/// reaching the repeat's own level at a coefficient of 0.64 and passing it above that,
/// which is no longer a smear but the repeat landing early. Echo density, meanwhile, is
/// flat from a coefficient of about 0.16 upward — so the entire top half of the network's
/// range buys a delay nothing and costs it the one thing a delay is for. This lands the
/// precursor near -23 dB with the density within noise of the best figure anywhere in the
/// sweep. `README.md`; `--bin diffusers` prints the trade.
const MAX_DIFFUSION: f32 = 0.25;

/// The most of the delay time the diffuser chain may occupy, summed.
///
/// A smear that approaches the repeat spacing is not a smear, it is the next repeat
/// arriving early; and the correction in [`StereoDelay::feedback_lead`] has to come out
/// of the feedback read, so a chain longer than the delay cannot be corrected for at all.
/// One cap answers both: at the long times the nominal lengths are far below it and it
/// never binds, and at slapback times it scales the whole chain down together, which
/// keeps the smear proportionate to the repeat rather than special-casing short delays.
const MAX_DIFFUSER_SHARE: f32 = 0.25;

/// Glide applied to delay-time changes, in seconds. Without this, moving a delay-time
/// knob steps the read pointer and the interpolator turns each step into a click.
const TIME_GLIDE_SECS: f32 = 0.05;

/// The most feedback a loop with nothing bounding it may have. Below unity, because a
/// linear loop at unity never decays and above it diverges.
const SAFE_FEEDBACK: f32 = 0.995;

/// The most it may have when an in-loop saturator *is* bounding it.
///
/// A nonlinearity inside the feedback path cuts the loop gain it is inside as level
/// rises, so the loop finds a level and stays there instead of diverging. That is what a
/// tape delay does when its repeats are pushed past unity, and the reason the ceiling can
/// be lifted at all. It applies only in the loop: a saturator *after* the delay bounds
/// what you hear and does nothing whatever to the loop, so the lower ceiling still holds.
const MAX_FEEDBACK: f32 = 1.5;

/// Where the character blocks run.
///
/// Not a detail. In the loop, each repeat passes through the blocks again, so distortion
/// and grain build up as the echo dies. After it, every repeat is shaped identically and
/// the result is a filter rather than a character. See
/// `grain_in_the_loop_cannot_be_faked_outside_it`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Placement {
    InLoop,
    Post,
}

/// Two delay lines with shared feedback, cross-feed and damping.
#[derive(Clone, Debug)]
pub struct StereoDelay {
    sample_rate: f32,
    lines: [DelayLine; 2],
    /// Where the read pointer actually is, in samples.
    current: [f32; 2],
    /// Whether the time may still jump: true until a block of audio has run.
    ///
    /// A host calls `activate` and `reset` before the plugin has seen one parameter, so
    /// when the delay is cleared its time is still the constructor's one sample, and the
    /// patch's arrives on the first `process`. Gliding there sweeps every read — and
    /// every tap with it, since a tap reads at `base + spacing * time` — from one sample
    /// up to the patch, which is heard as a zip into the first sound. There is no audio
    /// behind the delay yet for a jump to break, so until one block has run the time
    /// arrives rather than travels.
    snap_pending: bool,
    /// Where it is heading.
    target: [f32; 2],
    glide: f32,
    damp: [OnePoleLp; 2],
    feedback: [f32; 2],
    /// Per side: how much of the *other* line's feedback is written into this one.
    ///
    /// Two rather than one because the sides need not agree. One line circulating into the
    /// other while the other stays independent is a figure a single scalar cannot state, and
    /// nothing about the loop needed it to be symmetric: each side's own written gain is
    /// still `(1 - cf) + cf == 1` times its feedback, so the stability criterion is per side
    /// and unchanged (`README.md`).
    crossfeed: [f32; 2],
    max_delay_samples: f32,
    /// Shared LFO; the right channel reads it at `stereo_phase_turns` offset so
    /// the stereo relationship cannot drift.
    lfo: Lfo,
    stereo_phase_turns: f32,
    mod_depth_samples: f32,
    /// How the sweep lands on the read position. See [`ModMapping`].
    mod_mapping: ModMapping,
    /// Output-tap offset per channel, in samples. Read position for the OUTPUT
    /// only; the feedback tap stays at the base time. See `set_offsets_ms`.
    offset_samples: [f32; 2],
    /// Extra output pickups, all of them outside the loop. See `multitap`.
    taps: [Tap; MAX_TAPS],
    tap_count: usize,
    tap_spread: f32,
    /// Last modulated read position per channel, for tests and diagnostics.
    last_delays: [f32; 2],
    /// The same for each output tap, which is the only way a per-tap sweep is visible
    /// from outside: the taps are summed before they reach a buffer, so no amount of
    /// listening to the output separates two voices that disagree about phase.
    last_tap_delays: [[f32; MAX_TAPS]; 2],
    /// Allpass diffusion in the feedback path, per line. Line 1 reads [`DIFFUSER_MS`]
    /// backwards, so the two sides smear differently.
    diffusers: [[SchroederAllpass; DIFFUSERS_PER_LINE]; 2],
    diffusion: f32,
    /// How far ahead of the base time the feedback tap reads, in samples per line. See
    /// [`Self::feedback_lead`].
    diffuser_lead: [f32; 2],
    character: Character,
    placement: Placement,
    /// The damping the user asked for, before the BBD coupling is folded in. Kept
    /// separately because the coupling depends on the delay time, so it has to be
    /// recomputed when either that or this changes.
    base_damping_hz: f32,
    bbd_amount: f32,
}

impl Default for StereoDelay {
    fn default() -> Self {
        Self::new(48_000.0, 2.0)
    }
}

impl StereoDelay {
    /// Allocate for up to `max_delay_secs` of delay per channel.
    pub fn new(sample_rate: f32, max_delay_secs: f32) -> Self {
        let max = (max_delay_secs * sample_rate).ceil() as usize + 8;
        let mut this = Self {
            sample_rate,
            lines: std::array::from_fn(|_| DelayLine::new(max)),
            current: [1.0; 2],
            snap_pending: true,
            target: [1.0; 2],
            glide: 0.0,
            damp: [OnePoleLp::new(8_000.0, sample_rate); 2],
            feedback: [0.0; 2],
            crossfeed: [0.0; 2],
            max_delay_samples: max as f32 - 4.0,
            lfo: Lfo::new(0.0, sample_rate),
            stereo_phase_turns: 0.0,
            mod_depth_samples: 0.0,
            mod_mapping: ModMapping::Linear,
            offset_samples: [0.0; 2],
            taps: [Tap::default(); MAX_TAPS],
            tap_count: 1,
            tap_spread: 0.0,
            last_delays: [1.0; 2],
            last_tap_delays: [[1.0; MAX_TAPS]; 2],
            diffusers: [[(); DIFFUSERS_PER_LINE]; 2].map(|row| {
                row.map(|_| {
                    // Allocated for the longest the chain is ever asked for, which is the
                    // longest entry at full amount; the amount then moves the tap inside
                    // what is already there, so no setter reallocates.
                    let longest = DIFFUSER_MS.iter().fold(0.0f32, |m, &x| m.max(x));
                    let max = (longest * 1e-3 * sample_rate).ceil() as usize + 8;
                    SchroederAllpass::with_capacity(max, 2, 0.0)
                })
            }),
            diffusion: 0.0,
            diffuser_lead: [0.0; 2],
            character: Character::with_sample_rate(sample_rate),
            placement: Placement::InLoop,
            base_damping_hz: 20_000.0,
            bbd_amount: 0.0,
        };
        this.set_sample_rate(sample_rate, max_delay_secs);
        this
    }

    /// Reallocate for a new sample rate. Not real-time safe.
    pub fn set_sample_rate(&mut self, sample_rate: f32, max_delay_secs: f32) {
        self.sample_rate = sample_rate;
        let max = (max_delay_secs * sample_rate).ceil() as usize + 8;
        self.lines = std::array::from_fn(|_| DelayLine::new(max));
        self.max_delay_samples = max as f32 - 4.0;
        let longest = DIFFUSER_MS.iter().fold(0.0f32, |m, &x| m.max(x));
        let ap_max = (longest * 1e-3 * sample_rate).ceil() as usize + 8;
        self.diffusers = [[(); DIFFUSERS_PER_LINE]; 2]
            .map(|row| row.map(|_| SchroederAllpass::with_capacity(ap_max, 2, 0.0)));
        // One-pole glide coefficient for a ~TIME_GLIDE_SECS time constant.
        self.glide = 1.0 - (-1.0 / (TIME_GLIDE_SECS * sample_rate)).exp();
        for f in &mut self.damp {
            f.set_cutoff(8_000.0, sample_rate);
        }
        // The character block's filters are normalised and need no rate, but its
        // companding, hysteresis and bias recovery are in seconds and do.
        self.character.set_sample_rate(sample_rate);
        // The chain was just reallocated at the stub gain and length, so the amount has
        // to be put back on it; the lengths are in milliseconds and depend on the rate.
        self.apply_diffusion();
        self.clear();
    }

    /// Target delay per channel in milliseconds. Reached over ~50 ms, not instantly.
    pub fn set_times_ms(&mut self, left_ms: f32, right_ms: f32) {
        let to_samples =
            |ms: f32| (ms * 1e-3 * self.sample_rate).clamp(2.0, self.max_delay_samples);
        self.target = [to_samples(left_ms), to_samples(right_ms)];
        // The BBD coupling is a function of the delay time, so moving the time moves the
        // filter with it. That is the whole effect.
        self.apply_damping();
        // And the diffuser budget is a function of it too: see `MAX_DIFFUSER_SHARE`.
        self.apply_diffusion();
        if self.snap_pending {
            self.current = self.target;
        }
    }

    /// Jump to the target delay without gliding. Use on `reset`, never mid-audio.
    pub fn snap_times(&mut self) {
        self.current = self.target;
    }

    /// Loop gain, 0..<1. Values at or above 1 are clamped; this is a stability bound,
    /// not a taste decision.
    /// Feedback on both lines.
    pub fn set_feedback(&mut self, feedback: f32) {
        let g = feedback.clamp(0.0, MAX_FEEDBACK);
        self.feedback = [g, g];
    }

    /// Feedback per line.
    ///
    /// Separate values let two sides with different delay times decay over the same
    /// span. Amplitude after `k` repeats is `g^k` at time `k * tau`, so equal T60 needs
    /// `tau_l / ln(g_l) = tau_r / ln(g_r)`, that is `g_r = g_l^(tau_r / tau_l)`: the
    /// shorter line repeats more often per second and so needs the higher feedback. For
    /// a quarter note against a dotted eighth the exponent is 0.75 exactly.
    ///
    /// Cross-feed mixes the two loops, so the matching only holds exactly while the
    /// sides are independent — which is the case this exists for.
    pub fn set_feedback_lr(&mut self, left: f32, right: f32) {
        self.feedback = [
            left.clamp(0.0, MAX_FEEDBACK),
            right.clamp(0.0, MAX_FEEDBACK),
        ];
    }

    pub fn feedback_lr(&self) -> (f32, f32) {
        (self.feedback[0], self.feedback[1])
    }

    /// 0 keeps the channels independent, 0.5 is full ping-pong, 1 fully swaps them.
    ///
    /// Both sides at once, which is what every caller wanted before the sides could differ.
    pub fn set_crossfeed(&mut self, crossfeed: f32) {
        let cf = crossfeed.clamp(0.0, 1.0);
        self.crossfeed = [cf, cf];
    }

    /// How much of the other line reaches each one, stated per side.
    ///
    /// `left` is what the **left** line is written from the right one, so a left of one and
    /// a right of zero sends the left side's repeats away into the right and never gets them
    /// back: a train that crosses once instead of bouncing.
    pub fn set_crossfeed_lr(&mut self, left: f32, right: f32) {
        self.crossfeed = [left.clamp(0.0, 1.0), right.clamp(0.0, 1.0)];
    }

    pub fn crossfeed_lr(&self) -> (f32, f32) {
        (self.crossfeed[0], self.crossfeed[1])
    }

    /// Lowpass cutoff inside the feedback path: each repeat is darker than the last.
    /// Bucket-brigade clock coupling: brightness follows the delay time, as it must in a
    /// device whose delay *is* its clock rate. 0 leaves the damping setting alone.
    pub fn set_bbd(&mut self, amount: f32) {
        self.bbd_amount = amount.clamp(0.0, 1.0);
        self.apply_damping();
    }

    pub fn bbd(&self) -> f32 {
        self.bbd_amount
    }

    pub fn character_mut(&mut self) -> &mut Character {
        &mut self.character
    }

    pub fn character(&self) -> &Character {
        &self.character
    }

    pub fn set_placement(&mut self, placement: Placement) {
        self.placement = placement;
    }

    pub fn placement(&self) -> Placement {
        self.placement
    }

    /// Fold the BBD coupling into the one-poles. Called whenever the damping setting or
    /// the delay time changes, since the coupling is a function of both.
    fn apply_damping(&mut self) {
        for ch in 0..2 {
            let ms = self.target[ch] / self.sample_rate * 1000.0;
            let hz = bbd_cutoff_hz(self.base_damping_hz, ms, self.bbd_amount);
            self.damp[ch].set_cutoff(hz, self.sample_rate);
        }
    }

    pub fn set_damping_hz(&mut self, hz: f32) {
        self.base_damping_hz = hz;
        self.apply_damping();
    }

    /// Allpass diffusion in the feedback path, 0 to 1. 0 takes the chain out.
    ///
    /// The amount moves the lengths as well as the coefficients, so the smear gets longer
    /// as it gets deeper rather than only denser; [`Fdn::set_diffusion`](crate::Fdn::set_diffusion)
    /// scales its lengths the same way and for the same reason.
    pub fn set_diffusion(&mut self, amount: f32) {
        self.diffusion = amount.clamp(0.0, 1.0);
        self.apply_diffusion();
    }

    pub fn diffusion(&self) -> f32 {
        self.diffusion
    }

    /// How far ahead of the base time the feedback tap reads, per line, in samples.
    ///
    /// Zero without diffusion. This is the delay's form of the network's loop-length
    /// correction, and it goes somewhere the network's does not: an allpass of order `M`
    /// has mean group delay `M`, so four of them in the feedback path lengthen the loop
    /// by their summed lengths and the repeats stop landing where the time knob says. The
    /// network only had to correct the *decay* for that, since nobody reads a line
    /// length off an FDN; a delay states its time in dotted eighths and has to correct
    /// the *timing*.
    ///
    /// It comes off the **feedback** read and not off the base time, which is the whole
    /// of why the repeats survive it. Shorten the base time and every output tap moves
    /// early with it, so the spacing is right and the train leads the beat by the chain's
    /// length. Shorten only the feedback read and the loop closes at `(T - G) + G`, which
    /// is `T`: the first arrival is at `T` because it is read from the line and not from
    /// the loop, the second at `2T`, and the taps never knew. See
    /// `diffusion_leaves_the_repeats_where_the_time_knob_put_them`.
    pub fn feedback_lead(&self) -> [f32; 2] {
        self.diffuser_lead
    }

    /// Diffuser lengths in samples for `line`, at the current amount and delay time.
    fn diffuser_samples(&self, line: usize) -> [f32; DIFFUSERS_PER_LINE] {
        let mut ms = DIFFUSER_MS;
        if line == 1 {
            ms.reverse();
        }
        let sum: f32 = ms.iter().sum();
        // The cap is against the shorter of the two times, so the two lines keep the same
        // chain: a diffuser that is a different length on each side of a 20 ms slapback
        // would make the cap audible as a width.
        let shortest = self.target[0].min(self.target[1]);
        let budget = shortest * MAX_DIFFUSER_SHARE;
        let full = sum * 1e-3 * self.sample_rate;
        let fit = if full > budget && full > 0.0 {
            budget / full
        } else {
            1.0
        };
        // The amount scales the lengths from the interpolation floor rather than from
        // zero, for the reason in `../primitives/allpass/README.md`: below two samples
        // the stage rounds its read and
        // the bottom of the sweep quantises however well the rest of it interpolates.
        ms.map(|m| {
            let full = m * 1e-3 * self.sample_rate * fit;
            MIN_INTERPOLATED_DELAY + (full - MIN_INTERPOLATED_DELAY).max(0.0) * self.diffusion
        })
    }

    fn apply_diffusion(&mut self) {
        let g = self.diffusion * MAX_DIFFUSION;
        for line in 0..2 {
            let lengths = self.diffuser_samples(line);
            // Skipped entirely at zero, and the lead goes with it, so the loop is `T`
            // either way and the two paths agree on the timing exactly.
            //
            // `../primitives/allpass/README.md` forbids bypassing a chain whose stages
            // are at their full length,
            // because the chain then appears and disappears as the amount leaves zero.
            // That is the same arithmetic reaching the opposite answer here: the lengths
            // above scale from the interpolation floor, so by the time the amount is zero
            // the chain has already shrunk to four two-sample stages. What the bypass
            // skips is a tenth of a millisecond of smear, not the thirty the input chain
            // would have lost.
            self.diffuser_lead[line] = if self.diffusion > 0.0 {
                lengths.iter().sum()
            } else {
                0.0
            };
            for (ap, len) in self.diffusers[line].iter_mut().zip(lengths) {
                ap.set_delay(len);
                ap.set_gain(g);
            }
        }
    }

    /// Delay modulation: depth in milliseconds, rate in Hz, shape, and the
    /// right-channel phase offset in turns (0.25 = quadrature, 0.5 = opposed).
    ///
    /// Depth is in milliseconds rather than as a fraction of the delay time,
    /// because a percentage that is right for a 1 ms flanger sweep is absurd on a
    /// 1 s delay. The caller is expected to scale the available depth to the
    /// delay range in use.
    pub fn set_modulation(
        &mut self,
        depth_ms: f32,
        rate_hz: f32,
        shape: LfoShape,
        stereo_phase_turns: f32,
    ) {
        self.mod_depth_samples =
            (depth_ms.max(0.0) * 1e-3 * self.sample_rate).min(self.max_delay_samples * 0.5);
        self.lfo.set_rate(rate_hz, self.sample_rate);
        self.lfo.set_shape(shape);
        self.stereo_phase_turns = stereo_phase_turns;
    }

    /// Whether the sweep is added to the delay time or applied to the clock it is
    /// counted in. [`ModMapping::Linear`] is what this delay always did.
    ///
    /// The depth stays in milliseconds either way, and means the same thing at the centre
    /// of the sweep. What changes is the excursion: in clock space the same depth reaches
    /// further out than it reaches in, because the reciprocal says so.
    pub fn set_mod_mapping(&mut self, mapping: ModMapping) {
        self.mod_mapping = mapping;
    }

    pub fn mod_mapping(&self) -> ModMapping {
        self.mod_mapping
    }

    /// How asymmetric the sweep is, `-1.0` to `1.0`, zero being the plain shape.
    ///
    /// Separate from [`Self::set_modulation`] because it is the one modulation setting a
    /// preset may leave alone: the shapes that existed before it are what zero gives, so
    /// nothing has to be said about skew for a patch to sound as it did. R78.
    pub fn set_mod_skew(&mut self, skew: f32) {
        self.lfo.set_skew(skew);
    }

    /// Where the sweep sits on the shape axis: `-1` triangle, `0` sine, `+1` square.
    ///
    /// Beside [`Self::set_modulation`] rather than inside it for the reason skew is: the
    /// landmark that call takes is what a preset says when it only wants a named shape,
    /// and a caller with a knob sets the axis after it. The two agree at the landmarks, so
    /// either route reaches the same oscillator.
    pub fn set_mod_shape_axis(&mut self, position: f32) {
        self.lfo.set_shape_axis(position);
    }

    pub fn mod_shape_axis(&self) -> f32 {
        self.lfo.shape_axis()
    }

    /// Shift the sweep's baseline off centre, `-1.0` to `1.0`, without widening it.
    ///
    /// The excursion is still bounded by the depth, whatever the bias, which is what lets
    /// a depth chosen to keep the read pointer off the floor go on doing that.
    pub fn set_mod_bias(&mut self, bias: f32) {
        self.lfo.set_bias(bias);
    }

    /// Mix filtered noise into the sweep, `0.0..=1.0`. A blend and not a sum.
    pub fn set_mod_jitter(&mut self, jitter: f32) {
        self.lfo.set_jitter(jitter);
    }

    /// Per-channel output-tap offset in milliseconds, default 0.
    ///
    /// The offset shifts where the OUTPUT is read from, while the feedback tap
    /// stays at the base delay time. That distinction is what makes it useful:
    /// because the loop length is unchanged, the repeat train keeps its original
    /// spacing and the whole train simply arrives later on that channel.
    ///
    /// With equal times and one channel offset by half the delay time, the two
    /// channels interleave perfectly and stay interleaved forever — L at T, 2T,
    /// 3T and R at 1.5T, 2.5T, 3.5T. That is a ping-pong pattern with no
    /// cross-feed at all, hence "fake": each channel keeps its own echoes, so it
    /// survives summing to mono differently than true cross-fed ping-pong does.
    ///
    /// Offsets must be non-negative; a negative output tap would be acausal.
    /// Offset the other channel instead.
    pub fn set_offsets_ms(&mut self, left_ms: f32, right_ms: f32) {
        let to_samples = |ms: f32| ms.max(0.0) * 1e-3 * self.sample_rate;
        self.offset_samples = [to_samples(left_ms), to_samples(right_ms)];
    }

    /// Replace the tap pattern. A count of one restores the single output tap.
    ///
    /// Taps beyond `count` are kept but not read, so a pattern can be set once and the
    /// count swept without rebuilding it.
    ///
    /// **A tap with a non-zero `send` also goes back into the loop**, which is what makes
    /// the repeats keep moving instead of settling into one mixture that decays: the bus
    /// carries a blend of arrivals, and the taps re-pan that blend on its way out, every
    /// pass. The PCM70's Circular Delays is the preset this exists for (R72).
    ///
    /// The sends are **shares, not gains**. The base read is pinned at one and the sends
    /// are weighed against it, so a round trip sums to the Feedback value however many
    /// taps send and however hard — the stability criterion is the one the delay always
    /// had, and nothing here can be asked to exceed it
    /// (`../primitives/README.md`). Two consequences
    /// follow and neither is a bug: a sending pattern has a quieter first repeat, because
    /// the base read gave up part of its share; and a train with two loop lengths in it no
    /// longer decays as one exponential, so Decay sets the sum of the rates rather than
    /// any single one, which is the same thing `../fdn/README.md` says about the network.
    ///
    /// A send reads the tap's own position measured from the **feedback** tap, never from
    /// the output offset. The loop length is the one thing a tap may not change.
    pub fn set_taps(&mut self, taps: &[Tap]) {
        self.tap_count = taps.len().clamp(1, MAX_TAPS);
        for (slot, tap) in self.taps.iter_mut().zip(taps.iter()) {
            *slot = *tap;
        }
    }

    /// How much of the stereo image is made by the taps rather than by the two channels.
    ///
    /// At zero each channel's taps stay on that channel's side, which is the delay as it
    /// has always been. At one each tap sits where its own `pan` says, the same place
    /// for both channels — so a mono source gets a panned train, which it cannot get
    /// from a law that mirrors the two sides, because the mirror sums back to the
    /// centre. That is the whole reason this is a crossfade and not a pan control.
    pub fn set_tap_spread(&mut self, spread: f32) {
        self.tap_spread = spread.clamp(0.0, 1.0);
    }

    pub fn tap_count(&self) -> usize {
        self.tap_count
    }

    /// Output-tap offsets in samples.
    pub fn offset_samples(&self) -> [f32; 2] {
        self.offset_samples
    }

    /// Modulation depth in samples, after clamping.
    pub fn mod_depth_samples(&self) -> f32 {
        self.mod_depth_samples
    }

    /// Read positions actually used on the last processed sample.
    /// Where each output tap last read, per channel, in samples.
    ///
    /// Only the first [`Self::tap_count`] entries mean anything. Beside
    /// [`Self::last_delays`] because the two answer different questions: that one is the
    /// base read, which sets the loop length, and this one is what each voice is doing,
    /// which the loop never sees.
    pub fn last_tap_delays(&self) -> [[f32; MAX_TAPS]; 2] {
        self.last_tap_delays
    }

    pub fn last_delays(&self) -> [f32; 2] {
        self.last_delays
    }

    pub fn clear(&mut self) {
        for line in &mut self.lines {
            line.clear();
        }
        for f in &mut self.damp {
            f.reset();
        }
        for row in &mut self.diffusers {
            for ap in row {
                ap.reset();
            }
        }
        self.lfo.reset();
        self.snap_times();
        self.snap_pending = true;
    }

    /// Current delay times in samples, after glide.
    pub fn times_samples(&self) -> [f32; 2] {
        self.current
    }

    /// Process a block. Output is the delayed signal only, with no dry component.
    pub fn process(&mut self, in_l: &[f32], in_r: &[f32], out_l: &mut [f32], out_r: &mut [f32]) {
        self.process_crossed(in_l, in_r, None, out_l, out_r, None);
    }

    /// Process a block, exchanging a feedback share with another delay.
    ///
    /// `cross_in` joins this delay's feedback write; `cross_out` receives what this
    /// delay's taps routed away through [`Tap::cross`]. Two delays each handed the
    /// other's buffer are one two-line network, and the shares are normalised so that
    /// network's column sums are still Feedback — see [`Tap::cross`] and
    /// `../primitives/README.md`.
    ///
    /// The caller owns the buffers because this crate's `process` must not allocate and
    /// nothing here knows a maximum block size. They must be as long as the input.
    pub fn process_crossed(
        &mut self,
        in_l: &[f32],
        in_r: &[f32],
        cross_in: Option<(&[f32], &[f32])>,
        out_l: &mut [f32],
        out_r: &mut [f32],
        mut cross_out: Option<(&mut [f32], &mut [f32])>,
    ) {
        let n = out_l.len();
        debug_assert!(in_l.len() == n && in_r.len() == n && out_r.len() == n);
        let cf = self.crossfeed;
        let direct = [1.0 - cf[0], 1.0 - cf[1]];

        // The LFO is evaluated at the block edges and linearly ramped across the block.
        // Holding it constant per block instead would step the read pointer once per
        // block; at flanger depths that step is a fraction of a sample every block,
        // which is an audible stair in the sweep. Ramping costs two sine calls per block
        // and makes the sweep piecewise-linear instead.
        // Per tap as well as per channel, because a tap may sweep on its own: a voice
        // with its own depth and its own place in the cycle is what a tri-chorus is, and
        // `multitap`'s header has why that is several machines rather than one. Sixteen
        // evaluations a block at the maximum tap count, against the two this used to do —
        // a cost per block and not per sample, which is why it is affordable at all.
        let channel_phase = [0.0, self.stereo_phase_turns];
        let mut tap_start = [[0.0f32; MAX_TAPS]; 2];
        let mut tap_end = [[0.0f32; MAX_TAPS]; 2];
        let start = [
            self.lfo.value_offset(0.0),
            self.lfo.value_offset(self.stereo_phase_turns),
        ];
        for (ch, phase) in channel_phase.iter().enumerate() {
            for (slot, tap) in tap_start[ch]
                .iter_mut()
                .zip(self.taps[..self.tap_count].iter())
            {
                *slot = self.lfo.value_offset(phase + tap.phase_turns);
            }
        }
        self.lfo.advance(n);
        let end = [
            self.lfo.value_offset(0.0),
            self.lfo.value_offset(self.stereo_phase_turns),
        ];
        for (ch, phase) in channel_phase.iter().enumerate() {
            for (slot, tap) in tap_end[ch]
                .iter_mut()
                .zip(self.taps[..self.tap_count].iter())
            {
                *slot = self.lfo.value_offset(phase + tap.phase_turns);
            }
        }
        let inv_n = if n > 0 { 1.0 / n as f32 } else { 0.0 };

        // Cubic interpolation needs two taps of headroom on each side.
        let limit = [
            self.lines[0].max_delay() as f32 - 2.0,
            self.lines[1].max_delay() as f32 - 2.0,
        ];
        let depth = self.mod_depth_samples;
        let mapping = self.mod_mapping;
        let off = self.offset_samples;
        let lead = self.diffuser_lead;
        let diffusing = self.diffusion > 0.0;
        let active = !self.character.is_bypassed();
        let in_loop = active && self.placement == Placement::InLoop;
        let post = active && self.placement == Placement::Post;
        // Feedback past unity is only safe while something in the loop is bounding it.
        let ceiling = if in_loop && self.character.bounds_a_loop() {
            MAX_FEEDBACK
        } else {
            SAFE_FEEDBACK
        };
        let fb = [self.feedback[0].min(ceiling), self.feedback[1].min(ceiling)];

        // Shares of the feedback bus. The base read is pinned at one and the sending
        // taps are weighed against it, so the shares sum to one and the round trip is
        // the Feedback value whatever the sends are. The criterion is the delay's
        // original one: a loop whose single gain is below unity.
        // `../primitives/README.md`.
        //
        // The base read keeps its place at the modulated base position whatever tap
        // zero's spacing says. Moving it would move the loop length, which is the one
        // thing a tap is not allowed to do.
        let mut shares = [0.0f32; MAX_TAPS];
        let mut total = 1.0f32;
        // A tap's cross share is weighed in the *same* sum as its send, so routing a tap
        // out of this delay takes from what stays rather than adding to it. That is what
        // lets two delays read each other's cross bus without the pair being able to run
        // away: the column sums of the two-line matrix are still one, so the round trip is
        // still Feedback (`../primitives/README.md`).
        let mut crosses = [0.0f32; MAX_TAPS];
        for ((share, cross), tap) in shares
            .iter_mut()
            .zip(crosses.iter_mut())
            .zip(self.taps[..self.tap_count].iter())
            .skip(1)
        {
            *share = tap.send;
            *cross = tap.cross;
            total += tap.send.abs() + tap.cross.abs();
        }
        let crossing = crosses.iter().any(|c| *c != 0.0);
        let sending = total > 1.0;
        let base_share = 1.0 / total;
        for share in shares.iter_mut().chain(crosses.iter_mut()) {
            *share /= total;
        }

        for k in 0..n {
            let t = k as f32 * inv_n;
            for ch in 0..2 {
                self.current[ch] += (self.target[ch] - self.current[ch]) * self.glide;
            }
            let m_l = start[0] + (end[0] - start[0]) * t;
            let m_r = start[1] + (end[1] - start[1]) * t;
            // Clamped at the bottom because a delay cannot go below zero; a deep sweep
            // around a short base time will flatten against this, which is physical.
            let read_l = swept_position(mapping, self.current[0], depth, m_l).clamp(2.0, limit[0]);
            let read_r = swept_position(mapping, self.current[1], depth, m_r).clamp(2.0, limit[1]);
            self.last_delays = [read_l, read_r];
            // What the loop reads, which is earlier than what the output reads by
            // whatever the diffuser chain is about to add back. `feedback_lead` is the
            // argument; the clamp is the one case it cannot win, a chain longer than the
            // delay, which `MAX_DIFFUSER_SHARE` is sized to keep out of reach.
            let reads = [
                (read_l - lead[0]).clamp(2.0, limit[0]),
                (read_r - lead[1]).clamp(2.0, limit[1]),
            ];

            // Feedback taps at the base (modulated) position: these set the loop length
            // and therefore the repeat spacing.
            // What leaves this delay for whoever is reading the cross bus. Read from the
            // feedback position like a send, not from the output tap, because it is a
            // share of the feedback bus and the output offset belongs to the output.
            if crossing {
                let mut out = [0.0f32; 2];
                for (share, tap) in crosses
                    .iter()
                    .zip(self.taps[..self.tap_count].iter())
                    .skip(1)
                {
                    if *share == 0.0 {
                        continue;
                    }
                    for (ch, o) in out.iter_mut().enumerate() {
                        let pos = reads[ch] + tap.spacing * self.current[ch];
                        *o += self.lines[ch].tap_cubic(pos.clamp(2.0, limit[ch])) * share;
                    }
                }
                if let Some((cl, cr)) = cross_out.as_mut() {
                    cl[k] = out[0] * fb[0];
                    cr[k] = out[1] * fb[1];
                }
            } else if let Some((cl, cr)) = cross_out.as_mut() {
                cl[k] = 0.0;
                cr[k] = 0.0;
            }

            let (f0, f1) = if sending {
                // A sending tap reads its own position on the same line and adds its
                // share to the bus, so what circulates is a mixture of arrivals rather
                // than one of them. That mixture is re-panned on the way out by whatever
                // the taps do with it, which is the property R72 is named for and the
                // one the network gets for free by being a network.
                let mut bus = [
                    self.lines[0].tap_cubic(reads[0]) * base_share,
                    self.lines[1].tap_cubic(reads[1]) * base_share,
                ];
                for (share, tap) in shares
                    .iter()
                    .zip(self.taps[..self.tap_count].iter())
                    .skip(1)
                {
                    if *share == 0.0 {
                        continue;
                    }
                    for ch in 0..2 {
                        // No output offset here: that offset belongs to the output tap,
                        // and adding it would make the loop length depend on it.
                        let pos = reads[ch] + tap.spacing * self.current[ch];
                        bus[ch] += self.lines[ch].tap_cubic(pos.clamp(2.0, limit[ch])) * share;
                    }
                }
                (bus[0], bus[1])
            } else {
                (
                    self.lines[0].tap_cubic(reads[0]),
                    self.lines[1].tap_cubic(reads[1]),
                )
            };

            // Output taps. Every tap is heard here, outside the loop; a sending tap's
            // share of the bus is the separate read above, so the two are independent
            // and a tap can be loud at the output and silent into the loop or either way
            // round. Tap zero sits at the output offset and
            // is the tap this delay always had; the rest are further reads on the same
            // line, spaced in multiples of the base time. They hit cache lines the
            // feedback tap just touched, so they cost arithmetic and not memory.
            let (mut sum_l, mut sum_r) = (0.0f32, 0.0f32);
            for ch in 0..2 {
                // Where this channel's taps sit when Spread is zero.
                let own = if ch == 0 { -1.0 } else { 1.0 };
                for (ti, tap) in self.taps[..self.tap_count].iter().enumerate() {
                    // This tap's own sweep, about its own centre. At the default — full
                    // depth, no phase offset — this is the base read plus the spacing,
                    // which is the arithmetic it always was.
                    let m = tap_start[ch][ti] + (tap_end[ch][ti] - tap_start[ch][ti]) * t;
                    let centre = self.current[ch] * (1.0 + tap.spacing);
                    let pos = swept_position(mapping, centre, depth * tap.depth_scale, m) + off[ch];
                    let pos = pos.clamp(2.0, limit[ch]);
                    self.last_tap_delays[ch][ti] = pos;
                    let v = self.lines[ch].tap_cubic(pos) * tap.gain;
                    // At full Spread both channels put tap k in the same place, which is
                    // what lets a mono source hear a panned train: a law that mirrored
                    // the two sides would sum back to the centre. The left channel is
                    // therefore the one whose train stays put, and the right channel's
                    // crosses over it.
                    let (gl, gr) = pan_gains(own + (tap.pan - own) * self.tap_spread);
                    sum_l += v * gl;
                    sum_r += v * gr;
                }
            }
            if post {
                sum_l = self.character.process(0, sum_l);
                sum_r = self.character.process(1, sum_r);
            }
            out_l[k] = sum_l;
            out_r[k] = sum_r;

            // Diffusion is the geometry of the medium, so it runs before the loss coming
            // off it: the chain goes between the read and the damping, which is where the
            // network puts its own. The character blocks are the electronics after the
            // medium and stay after both. One ordering, read off what each stage is
            // standing for rather than chosen (`README.md`).
            let (mut f0, mut f1) = (f0, f1);
            if diffusing {
                for ch in 0..2 {
                    let f = if ch == 0 { &mut f0 } else { &mut f1 };
                    for ap in &mut self.diffusers[ch] {
                        *f = ap.process(*f);
                    }
                }
            }

            // Damping is the loss coming off the medium; the character blocks are the
            // electronics after it; the feedback gain is the level going back on. In
            // the loop, so each repeat passes through them again.
            let mut f0 = self.damp[0].process(f0);
            let mut f1 = self.damp[1].process(f1);
            if in_loop {
                f0 = self.character.process(0, f0);
                f1 = self.character.process(1, f1);
            }
            let f0 = f0 * fb[0];
            let f1 = f1 * fb[1];
            // Whatever another delay routed here joins the *feedback*, not the input: it
            // is already a share of that delay's feedback bus and arrives having been
            // through its gain, so putting it in the input would let it round the loop at
            // full Feedback a second time and the pair could grow without bound. Into the
            // write it goes once, which is what makes the two delays one matrix whose
            // column sums are still Feedback (`../primitives/README.md`).
            let (xl, xr) = match cross_in {
                Some((l, r)) => (l[k], r[k]),
                None => (0.0, 0.0),
            };
            self.lines[0].write(in_l[k] + f0 * direct[0] + f1 * cf[0] + xl);
            self.lines[1].write(in_r[k] + f1 * direct[1] + f0 * cf[1] + xr);
        }

        // Audio has been through it, so there is history behind the read head now and a
        // later time change has something to break. From here the time glides.
        self.snap_pending = false;
    }
}

#[cfg(test)]
mod tests {

    /// A symmetric cross-feed cannot be heard through a spread tap, and the reason is
    /// arithmetic rather than a bug.
    ///
    /// The write is `line0 <- (1-c)*f0 + c*f1` against `line1 <- c*f0 + (1-c)*f1`, so the
    /// **sum** `f0 + f1` comes through untouched at every `c`: a symmetric cross-feed
    /// rotates the pair and preserves its sum. A tap at full [`StereoDelay::set_tap_spread`]
    /// places itself by panning what it reads, and what it reads is that sum. Two controls,
    /// one of which is a rotation the other integrates away.
    ///
    /// So Cross-feed is live only where a tap is not reading the sum â Spread at zero â or
    /// where the two sides disagree, which is what `set_crossfeed_lr` is for and why the
    /// Dual Delay's cross-feed is per side. An asymmetric pair changes the sum to
    /// `(1-c0+c1)*f0 + (1-c1+c0)*f1` and survives any amount of spread.
    ///
    /// Measured at 400 ms, 0.6 feedback and two taps hard apart, cross-feed 0 against 1: a
    /// symmetric pair moves the output by 0.000000 and an asymmetric one by 0.415282.
    #[test]
    fn a_symmetric_crossfeed_is_invisible_through_a_spread_tap() {
        let fs = 48_000.0;
        let run = |cf: (f32, f32), spread: f32| {
            let mut d = StereoDelay::new(fs, 3.0);
            d.set_times_ms(400.0, 400.0);
            d.set_feedback_lr(0.6, 0.6);
            d.set_crossfeed_lr(cf.0, cf.1);
            d.set_damping_hz(9_000.0);
            d.set_tap_spread(spread);
            d.set_taps(&[
                Tap {
                    spacing: 0.0,
                    gain: 1.0,
                    pan: -1.0,
                    send: 0.0,
                    cross: 0.0,
                    depth_scale: 1.0,
                    phase_turns: 0.0,
                },
                Tap {
                    spacing: 0.5,
                    gain: 1.0,
                    pan: 1.0,
                    send: 0.0,
                    cross: 0.0,
                    depth_scale: 1.0,
                    phase_turns: 0.0,
                },
            ]);
            d.snap_times();
            let n = (fs * 2.5) as usize;
            // One side only: with the same signal in both lines they are identical whatever
            // the cross-feed does, which is the stronger null and not the one under test.
            let (mut il, ir) = (vec![0.0f32; n], vec![0.0f32; n]);
            il[0] = 1.0;
            let (mut ol, mut or_) = (vec![0.0f32; n], vec![0.0f32; n]);
            d.process(&il, &ir, &mut ol, &mut or_);
            (ol, or_)
        };
        let moved = |a: (Vec<f32>, Vec<f32>), b: (Vec<f32>, Vec<f32>)| {
            a.0.iter()
                .zip(b.0.iter())
                .chain(a.1.iter().zip(b.1.iter()))
                .fold(0.0f32, |m, (x, y)| m.max((x - y).abs()))
        };

        let symmetric = moved(run((0.0, 0.0), 1.0), run((1.0, 1.0), 1.0));
        assert!(
            symmetric < 1e-6,
            "a symmetric cross-feed moved a fully spread output by {symmetric}, so the tap \
             is no longer reading the sum"
        );

        // The same patch with the sides disagreeing, which is the control that survives.
        let asymmetric = moved(run((0.0, 0.0), 1.0), run((1.0, 0.0), 1.0));
        assert!(
            asymmetric > 0.1,
            "an asymmetric cross-feed moved the output by only {asymmetric}"
        );

        // And with the taps not placing, the symmetric pair is live again.
        let unspread = moved(run((0.0, 0.0), 0.0), run((1.0, 1.0), 0.0));
        assert!(
            unspread > 0.1,
            "a symmetric cross-feed at zero spread moved the output by only {unspread}"
        );
    }
    use super::*;
    use crate::primitives::multitap::TapSpine;

    fn run(d: &mut StereoDelay, len: usize) -> (Vec<f32>, Vec<f32>) {
        let mut input = vec![0.0f32; len];
        input[0] = 1.0;
        let mut l = Vec::new();
        let mut r = Vec::new();
        let mut ol = [0.0f32; 32];
        let mut or_ = [0.0f32; 32];
        for chunk in input.chunks(32) {
            let n = chunk.len();
            d.process(chunk, chunk, &mut ol[..n], &mut or_[..n]);
            l.extend_from_slice(&ol[..n]);
            r.extend_from_slice(&or_[..n]);
        }
        (l, r)
    }

    #[test]
    fn impulse_appears_at_the_delay_time() {
        let fs = 48_000.0;
        let mut d = StereoDelay::new(fs, 1.0);
        d.set_times_ms(10.0, 10.0);
        d.snap_times();
        let (l, _) = run(&mut d, 2_000);
        let expected = (0.010 * fs) as usize;
        let peak = l
            .iter()
            .enumerate()
            .max_by(|a, b| a.1.abs().partial_cmp(&b.1.abs()).unwrap())
            .unwrap()
            .0;
        assert!(
            (peak as i64 - expected as i64).abs() <= 2,
            "peak at {peak}, expected ~{expected}"
        );
    }

    #[test]
    fn feedback_produces_decaying_repeats() {
        let fs = 48_000.0;
        let mut d = StereoDelay::new(fs, 1.0);
        d.set_times_ms(10.0, 10.0);
        d.set_feedback(0.5);
        d.set_damping_hz(20_000.0);
        d.snap_times();
        let (l, _) = run(&mut d, 48_000);
        let step = (0.010 * fs) as usize;
        let first = l[step].abs();
        let second = l[step * 2].abs();
        let third = l[step * 3].abs();
        assert!(first > 0.9, "first repeat {first}");
        assert!(
            (second / first - 0.5).abs() < 0.05,
            "ratio {}",
            second / first
        );
        assert!(third < second);
    }

    #[test]
    fn full_crossfeed_is_stable_at_high_feedback() {
        let mut d = StereoDelay::new(48_000.0, 1.0);
        d.set_times_ms(7.0, 11.0);
        d.set_feedback(0.99);
        d.set_crossfeed(1.0);
        d.snap_times();
        let (l, r) = run(&mut d, 48_000 * 2);
        let peak = l.iter().chain(r.iter()).fold(0.0f32, |m, x| m.max(x.abs()));
        assert!(peak.is_finite() && peak < 4.0, "peak {peak}");
    }

    #[test]
    fn zero_feedback_gives_a_single_repeat() {
        let fs = 48_000.0;
        let mut d = StereoDelay::new(fs, 1.0);
        d.set_times_ms(5.0, 5.0);
        d.snap_times();
        let (l, _) = run(&mut d, 48_000);
        let step = (0.005 * fs) as usize;
        assert!(l[step].abs() > 0.9);
        assert!(l[step * 2].abs() < 1e-6, "unexpected second repeat");
    }

    /// Modulation must actually sweep the read pointer by about +/- the set depth,
    /// which is what a flanger's moving notch depends on.
    #[test]
    fn modulation_sweeps_the_read_pointer() {
        let fs = 48_000.0;
        let mut d = StereoDelay::new(fs, 1.0);
        d.set_times_ms(5.0, 5.0);
        d.snap_times();
        // 2 ms depth at 2 Hz: one full cycle in 24 000 samples.
        d.set_modulation(2.0, 2.0, LfoShape::Sine, 0.0);
        let expected_depth = 2.0 * 1e-3 * fs;

        let silence = [0.0f32; 32];
        let mut ol = [0.0f32; 32];
        let mut or_ = [0.0f32; 32];
        let (mut lo, mut hi) = (f32::INFINITY, f32::NEG_INFINITY);
        for _ in 0..(24_000 / 32) {
            d.process(&silence, &silence, &mut ol, &mut or_);
            let read = d.last_delays()[0];
            lo = lo.min(read);
            hi = hi.max(read);
        }
        let span = hi - lo;
        assert!(
            (span - 2.0 * expected_depth).abs() < expected_depth * 0.05,
            "swept {span} samples, expected ~{}",
            2.0 * expected_depth
        );
    }

    #[test]
    fn unmodulated_read_pointer_is_static() {
        let mut d = StereoDelay::new(48_000.0, 1.0);
        d.set_times_ms(5.0, 5.0);
        d.snap_times();
        let silence = [0.0f32; 32];
        let mut ol = [0.0f32; 32];
        let mut or_ = [0.0f32; 32];
        d.process(&silence, &silence, &mut ol, &mut or_);
        let first = d.last_delays();
        for _ in 0..100 {
            d.process(&silence, &silence, &mut ol, &mut or_);
        }
        assert_eq!(first, d.last_delays());
    }

    /// A flanger is a short modulated delay summed with dry and fed back. That corner
    /// must stay bounded, including where the sweep bottoms out against zero delay.
    #[test]
    fn flanger_settings_stay_stable() {
        let fs = 48_000.0;
        let mut d = StereoDelay::new(fs, 1.0);
        d.set_times_ms(1.0, 1.0);
        d.set_feedback(0.9);
        d.set_crossfeed(0.3);
        d.set_damping_hz(20_000.0);
        d.set_modulation(3.0, 0.5, LfoShape::Triangle, 0.5);
        d.snap_times();
        let mut ol = [0.0f32; 64];
        let mut or_ = [0.0f32; 64];
        let mut peak = 0.0f32;
        let mut seed = 0x9E37_79B9u32;
        for _ in 0..(48_000 * 4 / 64) {
            let noise: Vec<f32> = (0..64)
                .map(|_| {
                    seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                    ((seed >> 8) as f32 / 8_388_608.0 - 1.0) * 0.25
                })
                .collect();
            d.process(&noise, &noise, &mut ol, &mut or_);
            // The flanger sums dry with wet; check that sum, not the wet alone.
            for k in 0..64 {
                peak = peak
                    .max((noise[k] + ol[k]).abs())
                    .max((noise[k] + or_[k]).abs());
            }
        }
        assert!(peak.is_finite() && peak < 8.0, "peak {peak}");
    }

    /// The cross-feed matrix is `[[1-c, c], [c, 1-c]]`: symmetric, with eigenvalue 1 for
    /// the mid direction `[1, 1]` and `1 - 2c` for the side direction `[1, -1]`. It is
    /// therefore orthogonal only at `c = 0` and `c = 1`. At `c = 0.5` the side eigenvalue
    /// is zero, so the difference component of the feedback is annihilated outright.
    ///
    /// Because the matrix is applied on *every* pass and not just the first, this is not
    /// a one-off level change: mid and side get genuinely different decay times.
    #[test]
    fn crossfeed_gives_mid_and_side_different_decays() {
        let fs = 48_000.0;
        let step = (0.010 * fs) as usize;

        let run = |cf: f32, l0: f32, r0: f32| -> Vec<f32> {
            let mut d = StereoDelay::new(fs, 1.0);
            d.set_times_ms(10.0, 10.0);
            d.set_feedback(0.8);
            d.set_crossfeed(cf);
            d.set_damping_hz(20_000.0);
            d.snap_times();
            let mut in_l = vec![0.0f32; step * 5];
            let mut in_r = vec![0.0f32; step * 5];
            in_l[0] = l0;
            in_r[0] = r0;
            let mut out = Vec::with_capacity(in_l.len());
            let mut ol = [0.0f32; 32];
            let mut or_ = [0.0f32; 32];
            for (cl, cr) in in_l.chunks(32).zip(in_r.chunks(32)) {
                let n = cl.len();
                d.process(cl, cr, &mut ol[..n], &mut or_[..n]);
                out.extend_from_slice(&ol[..n]);
            }
            out
        };
        // Peak magnitude in a small window around the k-th repeat.
        let at = |v: &Vec<f32>, k: usize| -> f32 {
            v[step * k - 3..step * k + 4]
                .iter()
                .fold(0.0f32, |m, x| m.max(x.abs()))
        };
        let ratio = |v: &Vec<f32>| at(v, 2) / at(v, 1);

        let mid_0 = run(0.0, 1.0, 1.0);
        let side_0 = run(0.0, 1.0, -1.0);
        let mid_half = run(0.5, 1.0, 1.0);
        let side_half = run(0.5, 1.0, -1.0);
        let mid_full = run(1.0, 1.0, 1.0);
        let side_full = run(1.0, 1.0, -1.0);

        println!("repeat-to-repeat ratio (feedback = 0.8)");
        println!(
            "  c=0.0  mid {:.4}  side {:.4}",
            ratio(&mid_0),
            ratio(&side_0)
        );
        println!(
            "  c=0.5  mid {:.4}  side {:.4}",
            ratio(&mid_half),
            ratio(&side_half)
        );
        println!(
            "  c=1.0  mid {:.4}  side {:.4}",
            ratio(&mid_full),
            ratio(&side_full)
        );

        // With no cross-feed the channels are independent, so mid and side are alike.
        assert!(
            (ratio(&mid_0) - ratio(&side_0)).abs() < 0.01,
            "c=0 should be symmetric: {} vs {}",
            ratio(&mid_0),
            ratio(&side_0)
        );
        // Mid is untouched by cross-feed: its eigenvalue is 1 for every c.
        assert!(
            (ratio(&mid_half) - ratio(&mid_0)).abs() < 0.01,
            "mid decay moved with cross-feed: {} vs {}",
            ratio(&mid_half),
            ratio(&mid_0)
        );
        // Side is destroyed at c = 0.5: one repeat, then nothing.
        assert!(at(&side_half, 1) > 0.9, "first side repeat missing");
        assert!(
            ratio(&side_half) < 1e-3,
            "side survived c=0.5: ratio {}",
            ratio(&side_half)
        );
        // At c = 1 the matrix is a permutation, hence orthogonal again, and the side
        // component decays at the same rate as mid once more.
        assert!(
            (ratio(&side_full) - ratio(&mid_full)).abs() < 0.01,
            "c=1 should be lossless: {} vs {}",
            ratio(&side_full),
            ratio(&mid_full)
        );
    }

    /// One side may keep its own train while the other only echoes it.
    ///
    /// What the pair buys that a scalar cannot reach. Each row of the matrix sums to one, so
    /// no setting makes a signal leave and vanish — that is the stability property, not a
    /// limitation to work around. What the sides *can* do is disagree about where their
    /// feedback comes from: at `(0, 1)` the left is written from its own repeats and the
    /// right from the left's, so the left circulates and the right is a copy one lap behind
    /// it with no train of its own. Symmetric cross-feed has no such setting: it either
    /// keeps the sides apart or swaps them.
    #[test]
    fn crossfeed_may_be_asymmetric_so_one_side_only_echoes_the_other() {
        let fs = 48_000.0;
        let run = |cf: (f32, f32)| -> (Vec<f32>, Vec<f32>) {
            let mut d = StereoDelay::new(fs, 1.0);
            d.set_times_ms(100.0, 100.0);
            d.set_feedback(0.8);
            d.set_crossfeed_lr(cf.0, cf.1);
            d.snap_times();
            let n = (fs * 0.45) as usize;
            let (mut il, ir) = (vec![0.0f32; n], vec![0.0f32; n]);
            il[0] = 1.0;
            let (mut ol, mut or_) = (vec![0.0f32; n], vec![0.0f32; n]);
            d.process(&il, &ir, &mut ol, &mut or_);
            (ol, or_)
        };
        let peak = |v: &[f32], around_ms: f32| {
            let c = (around_ms * 1e-3 * fs) as usize;
            let (lo, hi) = (c.saturating_sub(64), (c + 64).min(v.len()));
            v[lo..hi].iter().fold(0.0f32, |a, &x| a.max(x.abs()))
        };

        // The input is written to the left line, so the first arrival is on the left
        // whatever the cross-feed is: it acts on what goes *back*, not on the way in.
        // Symmetric and full, the train then alternates.
        let (bl, br) = run((1.0, 1.0));
        assert!(
            peak(&bl, 100.0) > peak(&br, 100.0),
            "the input did not land left"
        );
        assert!(
            peak(&br, 200.0) > peak(&bl, 200.0),
            "the train did not cross"
        );
        assert!(peak(&bl, 300.0) > peak(&br, 300.0), "it did not come back");

        // The left written from itself and the right from the left: the left keeps its own
        // train and the right carries the same train a lap later, so from the second
        // arrival on, both sides have it and neither alternates.
        let (ol, or_) = run((0.0, 1.0));
        assert!(peak(&or_, 100.0) < 1e-6, "the right led the left");
        for ms in [200.0f32, 300.0] {
            let (l, r) = (peak(&ol, ms), peak(&or_, ms));
            assert!(l > 1e-3 && r > 1e-3, "at {ms} ms: left {l}, right {r}");
            assert!(
                (l - r).abs() < l * 0.1,
                "at {ms} ms the sides disagree: {l} against {r}"
            );
        }
    }

    /// An asymmetric pair is as stable as a symmetric one.
    ///
    /// The whole of the generalisation's safety argument: each side's written gain is still
    /// `(1 - c) + c == 1` times its own feedback, so the criterion is per side and a pair
    /// cannot reach past what one side alone could.
    #[test]
    fn an_asymmetric_crossfeed_is_as_stable_as_a_symmetric_one() {
        let fs = 48_000.0;
        for cf in [(0.0, 1.0), (1.0, 0.0), (0.2, 0.9), (1.0, 1.0)] {
            let mut d = StereoDelay::new(fs, 1.0);
            d.set_times_ms(37.0, 53.0);
            d.set_feedback(0.95);
            d.set_crossfeed_lr(cf.0, cf.1);
            d.snap_times();
            let n = (fs * 6.0) as usize;
            let (mut il, mut ir) = (vec![0.0f32; n], vec![0.0f32; n]);
            il[0] = 1.0;
            ir[0] = 1.0;
            let (mut ol, mut or_) = (vec![0.0f32; n], vec![0.0f32; n]);
            d.process(&il, &ir, &mut ol, &mut or_);

            let sixth = n / 6;
            let early = ol[..sixth].iter().fold(0.0f32, |a, &x| a.max(x.abs()));
            let late = ol[n - sixth..].iter().fold(0.0f32, |a, &x| a.max(x.abs()));
            assert!(late.is_finite(), "{cf:?} diverged");
            assert!(late <= early, "{cf:?} grew: {early} early, {late} late");
        }
    }

    /// With equal delay times and one channel's output tap offset by half the delay,
    /// the two channels interleave and stay interleaved, because the offset is outside
    /// the feedback loop and so does not change the repeat spacing.
    #[test]
    fn output_offset_interleaves_repeats_without_crossfeed() {
        let fs = 48_000.0;
        let time_ms = 20.0;
        let step = (time_ms * 1e-3 * fs) as usize;
        let mut d = StereoDelay::new(fs, 1.0);
        d.set_times_ms(time_ms, time_ms);
        d.set_offsets_ms(0.0, time_ms / 2.0);
        d.set_feedback(0.7);
        d.set_crossfeed(0.0);
        d.set_damping_hz(20_000.0);
        d.snap_times();

        let mut input = vec![0.0f32; step * 8];
        input[0] = 1.0;
        let (mut left, mut right) = (Vec::new(), Vec::new());
        let mut ol = [0.0f32; 32];
        let mut or_ = [0.0f32; 32];
        for chunk in input.chunks(32) {
            let n = chunk.len();
            d.process(chunk, chunk, &mut ol[..n], &mut or_[..n]);
            left.extend_from_slice(&ol[..n]);
            right.extend_from_slice(&or_[..n]);
        }
        let peak_near = |v: &Vec<f32>, centre: usize| -> f32 {
            v[centre - 3..centre + 4]
                .iter()
                .fold(0.0f32, |m, x| m.max(x.abs()))
        };

        // Left repeats land on multiples of the delay time.
        for k in 1..=3 {
            assert!(peak_near(&left, step * k) > 0.2, "left repeat {k} missing");
            // ...and the left channel is quiet halfway between them.
            assert!(
                peak_near(&left, step * k + step / 2) < 0.02,
                "left has energy at the half-step after repeat {k}"
            );
        }
        // Right repeats land halfway between the left ones, and keep the same spacing
        // for the whole train rather than drifting.
        for k in 1..=3 {
            assert!(
                peak_near(&right, step * k + step / 2) > 0.2,
                "right repeat {k} missing at the half-step"
            );
            assert!(
                peak_near(&right, step * k) < 0.02,
                "right has energy on left's repeat {k}"
            );
        }
    }

    #[test]
    fn zero_offset_leaves_the_channels_aligned() {
        let fs = 48_000.0;
        let mut d = StereoDelay::new(fs, 1.0);
        d.set_times_ms(10.0, 10.0);
        d.set_offsets_ms(0.0, 0.0);
        d.set_feedback(0.5);
        d.snap_times();
        let (l, r) = run(&mut d, 20_000);
        for k in 0..l.len() {
            assert!((l[k] - r[k]).abs() < 1e-6, "channels diverged at {k}");
        }
    }

    #[test]
    fn a_ping_pong_alternates_sides_and_needs_all_three_conditions() {
        // A ping-pong delay is three things at once: a mono source, feedback that goes
        // across rather than to itself, and the signal entering ONE side to begin with.
        // Drop any one and it stops alternating, so each is checked.
        let sr = 48_000.0;
        let taps = |focus: f32, crossfeed: f32| -> Vec<(f32, char)> {
            let mut d = StereoDelay::new(sr, 2.0);
            d.set_times_ms(300.0, 300.0);
            d.set_feedback(0.8);
            d.set_crossfeed(crossfeed);
            d.set_damping_hz(18_000.0);
            let n = (sr * 1.6) as usize;
            // A mono source, then routed by the focus control the plugin applies.
            let mono = 1.0f32;
            let mut in_l = vec![0.0f32; n];
            let mut in_r = vec![0.0f32; n];
            in_l[0] = (1.0 - focus) * mono + focus * mono;
            in_r[0] = (1.0 - focus) * mono;
            let (mut ol, mut or_) = (vec![0.0f32; n], vec![0.0f32; n]);
            d.process(&in_l, &in_r, &mut ol, &mut or_);
            let peak = ol
                .iter()
                .chain(or_.iter())
                .fold(0.0f32, |m, &x| m.max(x.abs()));
            let mut out = Vec::new();
            let mut last = 0usize;
            for k in 0..n {
                let (l, r) = (ol[k].abs(), or_[k].abs());
                if l.max(r) > peak * 0.15 && k > last + 2_400 {
                    out.push((k as f32 / sr * 1e3, if l > r { 'L' } else { 'R' }));
                    last = k;
                }
            }
            out
        };

        let proper = taps(1.0, 1.0);
        println!("  focus 1, crossfeed 1 (ping-pong):");
        for (ms, side) in &proper {
            println!("    {ms:7.1} ms  {side}");
        }
        assert!(
            proper.len() >= 4,
            "expected several repeats, got {proper:?}"
        );
        // The defining property: consecutive repeats land on opposite sides.
        for w in proper.windows(2) {
            assert_ne!(
                w[0].1, w[1].1,
                "repeats at {:.1} and {:.1} ms are on the same side; not alternating",
                w[0].0, w[1].0
            );
        }
        // And they are spaced one delay apart, not two.
        let gap = proper[1].0 - proper[0].0;
        assert!(
            (gap - 300.0).abs() < 15.0,
            "repeats should be one delay apart, got {gap:.1} ms"
        );

        // Without the input focus both lines are fed equally, so both sides sound at
        // once and there is nothing to alternate.
        let unfocused = taps(0.0, 1.0);
        println!("  focus 0, crossfeed 1 (both sides fed):");
        for (ms, side) in unfocused.iter().take(4) {
            println!("    {ms:7.1} ms  {side}");
        }
        let same_side = unfocused.windows(2).all(|w| w[0].1 == w[1].1);
        assert!(
            same_side,
            "with both lines fed equally the output is symmetric, so one side cannot lead"
        );
    }

    #[test]
    fn per_line_feedback_can_match_the_tails_of_unequal_delays() {
        // A quarter note against a dotted eighth: the right line is 0.75 as long, so it
        // repeats more often and would die sooner at equal feedback. The exponent rule
        // should bring both to -60 dB at the same moment.
        let sr = 48_000.0;
        let (tau_l, tau_r) = (500.0f32, 375.0f32);
        let g_l = 0.6f32;
        let g_r = g_l.powf(tau_r / tau_l);

        let decay_to_60db = |fb_l: f32, fb_r: f32| -> (f32, f32) {
            let mut d = StereoDelay::new(sr, 2.0);
            d.set_times_ms(tau_l, tau_r);
            d.set_feedback_lr(fb_l, fb_r);
            d.set_crossfeed(0.0);
            d.set_damping_hz(20_000.0);
            let n = (sr * 20.0) as usize;
            let mut in_l = vec![0.0f32; n];
            let mut in_r = vec![0.0f32; n];
            in_l[0] = 1.0;
            in_r[0] = 1.0;
            let (mut ol, mut or_) = (vec![0.0f32; n], vec![0.0f32; n]);
            d.process(&in_l, &in_r, &mut ol, &mut or_);
            let last_above = |v: &[f32]| {
                let peak = v.iter().fold(0.0f32, |m, &x| m.max(x.abs()));
                let floor = peak * 0.001;
                v.iter()
                    .enumerate()
                    .filter(|(_, &x)| x.abs() > floor)
                    .map(|(k, _)| k as f32 / sr)
                    .fold(0.0f32, f32::max)
            };
            (last_above(&ol), last_above(&or_))
        };

        let (ml, mr) = decay_to_60db(g_l, g_r);
        println!("  matched   : L {ml:.3} s  R {mr:.3} s");
        let ratio = (ml / mr).max(mr / ml);
        assert!(
            ratio < 1.08,
            "matched feedback still gave tails {ml:.3} s and {mr:.3} s ({ratio:.3}x apart)"
        );

        // And without the correction the shorter line plainly dies first, so the test
        // cannot pass by the delays being too similar to tell apart.
        let (ul, ur) = decay_to_60db(g_l, g_l);
        println!("  unmatched : L {ul:.3} s  R {ur:.3} s");
        assert!(
            ur < ul * 0.85,
            "equal feedback should leave the shorter line's tail shorter: {ul:.3} vs {ur:.3}"
        );
    }

    #[test]
    fn grain_in_the_loop_cannot_be_faked_outside_it() {
        // `../controls/character/README.md` claims quantisation inside the loop is what
        // gives an early digital rack
        // its grainy decaying tail, and that an output quantiser cannot imitate it. This
        // is that claim as a measurement.
        //
        // The distinguishing quantity is the *absolute* noise energy per repeat, not the
        // noise-to-signal ratio: both placements see their ratio rise as the tail decays,
        // which proves nothing. A post quantiser's error is bounded by half a step
        // whatever the signal does, so its noise energy is flat from the first repeat. An
        // in-loop quantiser writes each pass's error into the delay, where it is read
        // back, re-quantised and added to the next one, so the noise accumulates towards
        // a plateau of 1/(1 - g^2) above a single pass's worth.
        let sr = 48_000.0;
        let bits = 8.0;
        let feedback = 0.8f32;
        let run = |placement: Option<Placement>| -> Vec<f32> {
            let mut d = StereoDelay::new(sr, 1.0);
            d.set_times_ms(100.0, 100.0);
            d.snap_times();
            d.set_feedback(feedback);
            d.set_crossfeed(0.0);
            d.set_damping_hz(20_000.0);
            if let Some(p) = placement {
                d.set_placement(p);
                d.character_mut().set_bits(bits);
            }
            // A short noise burst: broadband, so it exercises the quantiser properly,
            // and deterministic, so the three runs differ only in the quantiser.
            let total = (sr * 1.0) as usize;
            let mut seed = 0x12345678u32;
            let mut input = vec![0.0f32; total];
            for v in input.iter_mut().take((sr * 0.05) as usize) {
                seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                *v = ((seed >> 8) as f32 / 8388608.0 - 1.0) * 0.5;
            }
            let block = 256usize;
            let mut out = Vec::with_capacity(total);
            let mut ol = vec![0.0f32; block];
            let mut or_ = vec![0.0f32; block];
            for chunk in input.chunks(block) {
                let n = chunk.len();
                d.process(chunk, chunk, &mut ol[..n], &mut or_[..n]);
                out.extend_from_slice(&ol[..n]);
            }
            out
        };

        let clean = run(None);
        let looped = run(Some(Placement::InLoop));
        let posted = run(Some(Placement::Post));

        let noise_in_repeat = |q: &[f32], k: usize| -> f32 {
            let from = (sr * 0.1 * k as f32) as usize;
            let to = from + (sr * 0.05) as usize;
            q[from..to]
                .iter()
                .zip(&clean[from..to])
                .map(|(a, b)| (a - b) * (a - b))
                .sum::<f32>()
        };

        // The in-loop quantiser sits in the feedback path, so repeat 1 — the input read
        // straight back out — never passes through it and is bit-for-bit clean. That is
        // a real characteristic of the placement and audible as such, but it makes a
        // ramp measured from repeat 1 infinite and the comparison vacuous. Repeat 2 is
        // the first one both placements have touched.
        println!("  repeat   in-loop noise   post noise   difference");
        let mut loop_first = 0.0f32;
        let mut loop_last = 0.0f32;
        let mut post_first = 0.0f32;
        let mut post_last = 0.0f32;
        for k in 1..=6 {
            let l = noise_in_repeat(&looped, k);
            let p = noise_in_repeat(&posted, k);
            println!(
                "  {k:>6}   {l:13.3e}   {p:10.3e}   {:+6.2} dB",
                10.0 * (l / p).max(1e-30).log10()
            );
            if k == 2 {
                loop_first = l;
                post_first = p;
            }
            loop_last = l;
            post_last = p;
        }

        assert_eq!(
            noise_in_repeat(&looped, 1),
            0.0,
            "the first repeat never enters the feedback path, so it must be untouched"
        );
        assert!(
            noise_in_repeat(&posted, 1) > 0.0,
            "a post quantiser shapes every repeat including the first"
        );

        let loop_ramp = 10.0 * (loop_last / loop_first).max(1e-30).log10();
        let post_ramp = 10.0 * (post_last / post_first).max(1e-30).log10();
        println!("  ramp from repeat 2 to 6: in-loop {loop_ramp:+.2} dB, post {post_ramp:+.2} dB");

        assert!(
            post_ramp.abs() < 3.0,
            "a post quantiser's noise should be flat across repeats, but it moved \
             {post_ramp:+.2} dB; the measurement is not isolating what it claims"
        );
        assert!(
            loop_ramp > post_ramp + 3.0,
            "in-loop noise ramped {loop_ramp:+.2} dB against post's {post_ramp:+.2} dB. \
             The accumulation is the claim; without it placement would not matter."
        );
    }

    #[test]
    fn a_quantised_loop_still_dies() {
        // Quantisation in a feedback path is how limit cycles happen: an error that
        // quantises back to itself sustains forever, and in an audio loop that is a tone
        // that never stops. Mid-tread rounding is what prevents it, since anything below
        // half a step goes to exact zero.
        let sr = 48_000.0;
        for (bits, fb) in [(4.0f32, 0.9f32), (8.0, 0.95), (2.0, 0.99), (12.0, 0.999)] {
            let mut d = StereoDelay::new(sr, 1.0);
            d.set_times_ms(50.0, 50.0);
            d.snap_times();
            d.set_feedback(fb);
            d.set_damping_hz(20_000.0);
            d.character_mut().set_bits(bits);
            d.character_mut().set_drive(4.0);
            let block = 256usize;
            let mut l = vec![0.0f32; block];
            let mut r = vec![0.0f32; block];
            let mut ol = vec![0.0f32; block];
            let mut or_ = vec![0.0f32; block];
            l[0] = 1.0;
            r[0] = 1.0;
            d.process(&l, &r, &mut ol, &mut or_);
            l[0] = 0.0;
            r[0] = 0.0;
            // Long enough that any genuine decay is finished many times over.
            let mut peak = 0.0f32;
            let blocks = (sr * 120.0) as usize / block;
            for b in 0..blocks {
                d.process(&l, &r, &mut ol, &mut or_);
                if b > blocks / 2 {
                    for v in &ol {
                        peak = peak.max(v.abs());
                    }
                }
            }
            assert!(
                peak == 0.0,
                "{bits} bits at feedback {fb} left {peak:e} circulating after two \
                 minutes: the quantiser has a limit cycle"
            );
        }
    }

    #[test]
    fn an_in_loop_saturator_earns_feedback_past_unity() {
        // Why MAX_FEEDBACK exists. A nonlinearity inside the feedback path cuts the loop
        // gain it is inside as level rises, so the loop finds a level and sits there.
        // Without one the ceiling has to stay below unity, and the engine holds it there
        // even when a higher figure is asked for.
        let sr = 48_000.0;
        let ms = 150.0f32;
        let secs = 6.0f32;
        let repeats = secs / (ms * 1e-3);
        let run = |in_loop: bool, drive: f32, fb: f32| -> f32 {
            let mut d = StereoDelay::new(sr, 2.0);
            d.set_times_ms(ms, ms);
            d.snap_times();
            d.set_feedback(fb);
            d.set_crossfeed(0.0);
            d.set_damping_hz(20_000.0);
            d.set_placement(if in_loop {
                Placement::InLoop
            } else {
                Placement::Post
            });
            d.character_mut().set_drive(drive);
            let block = 256usize;
            let burst = (sr * 0.08) as usize;
            let total = (sr * secs) as usize;
            let mut input = vec![0.0f32; total];
            for (k, v) in input.iter_mut().enumerate().take(burst) {
                let env = (std::f32::consts::PI * k as f32 / burst as f32).sin();
                *v = (std::f32::consts::TAU * 500.0 * k as f32 / sr).sin() * env * 0.8;
            }
            let mut ol = vec![0.0f32; block];
            let mut or_ = vec![0.0f32; block];
            let mut peak = 0.0f32;
            for chunk in input.chunks(block) {
                let n = chunk.len();
                d.process(chunk, chunk, &mut ol[..n], &mut or_[..n]);
                for v in &ol[..n] {
                    peak = peak.max(v.abs());
                }
            }
            peak
        };

        // What a linear loop would do over the same span, for scale.
        let unbounded = 1.5f32.powf(repeats);
        assert!(
            unbounded > 1e6,
            "the comparison should be stark: {unbounded:e}"
        );

        let saturated = run(true, 0.9, 1.5);
        assert!(
            saturated.is_finite() && saturated < 4.0,
            "an in-loop saturator at feedback 1.5 reached {saturated}, against a linear \
             loop's {unbounded:e}; it is supposed to bound the loop"
        );

        // Past unity must still build *something*, or the ceiling is pointless.
        let modest = run(true, 0.9, 1.0);
        assert!(
            saturated > modest,
            "feedback 1.5 ({saturated}) should exceed 1.0 ({modest})"
        );

        // After the delay, the saturator bounds the output and not the loop, so the
        // engine must hold the feedback below unity whatever is asked for.
        let posted_high = run(false, 0.9, 1.5);
        let posted_safe = run(false, 0.9, 0.995);
        assert!(
            (posted_high - posted_safe).abs() < 1e-3,
            "post placement at 1.5 gave {posted_high} and at 0.995 gave {posted_safe}; \
             the lower ceiling is supposed to still apply"
        );

        // And with no saturator at all, likewise.
        let clean_high = run(true, 0.0, 1.5);
        let clean_safe = run(true, 0.0, 0.995);
        assert!(
            (clean_high - clean_safe).abs() < 1e-3,
            "no saturator, but 1.5 gave {clean_high} and 0.995 gave {clean_safe}"
        );
    }
    /// Taps are outside the loop, and this is the test that says so.
    ///
    /// Four taps stacked at the same position must be exactly four times one tap, sample
    /// for sample, right through a long feedback tail. If any of them fed back, the two
    /// would diverge on the second repeat and keep diverging; four times the energy
    /// going round a loop at 0.7 is a different decay, not a louder one.
    #[test]
    fn stacked_taps_are_louder_and_change_nothing_in_the_loop() {
        let sr = 48_000.0;
        let make = |count: usize| {
            let mut d = StereoDelay::new(sr, 1.0);
            d.set_times_ms(50.0, 50.0);
            d.set_feedback(0.7);
            d.set_crossfeed(0.0);
            d.set_taps(&vec![Tap::default(); count]);
            d
        };
        let mut one = make(1);
        let mut four = make(4);

        let n = (sr * 0.6) as usize;
        let mut input = vec![0.0f32; n];
        input[0] = 1.0;
        let silence = vec![0.0f32; n];
        let (mut a_l, mut a_r) = (vec![0.0; n], vec![0.0; n]);
        let (mut b_l, mut b_r) = (vec![0.0; n], vec![0.0; n]);
        one.process(&input, &silence, &mut a_l, &mut a_r);
        four.process(&input, &silence, &mut b_l, &mut b_r);

        let mut worst = 0.0f32;
        for k in 0..n {
            worst = worst.max((b_l[k] - 4.0 * a_l[k]).abs());
        }
        assert!(
            worst < 1e-5,
            "four stacked taps differed from four times one by {worst}"
        );
    }

    /// The train lands where the spacing says, in multiples of the base time.
    ///
    /// Feedback is zero so the only thing in the output is the taps themselves; with
    /// feedback the repeats would land on top of them and the peaks would not be
    /// attributable.
    #[test]
    fn taps_land_at_multiples_of_the_base_time() {
        let sr = 48_000.0;
        let base_ms = 40.0;
        let spacing = 0.5;
        let mut d = StereoDelay::new(sr, 1.0);
        d.set_times_ms(base_ms, base_ms);
        d.set_feedback(0.0);
        d.set_crossfeed(0.0);
        d.set_taps(&TapSpine::new(4, spacing, 0.0).taps());

        // Let the time glide settle before measuring, or the first tap is still on its
        // way to the base time and every position below is read against the wrong base.
        let warm = (sr * 0.4) as usize;
        let quiet = vec![0.0f32; warm];
        let (mut wl, mut wr) = (vec![0.0; warm], vec![0.0; warm]);
        d.process(&quiet, &quiet, &mut wl, &mut wr);

        let n = (sr * 0.5) as usize;
        let mut input = vec![0.0f32; n];
        input[0] = 1.0;
        let silence = vec![0.0f32; n];
        let (mut out_l, mut out_r) = (vec![0.0; n], vec![0.0; n]);
        d.process(&input, &silence, &mut out_l, &mut out_r);

        let peak_at = |around: f32| {
            let centre = (around * 1e-3 * sr) as usize;
            let span = (2e-3 * sr) as usize;
            let lo = centre.saturating_sub(span);
            let hi = (centre + span).min(n - 1);
            let mut best = (lo, 0.0f32);
            for (i, v) in out_l.iter().enumerate().take(hi).skip(lo) {
                if v.abs() > best.1 {
                    best = (i, v.abs());
                }
            }
            best
        };

        for k in 0..4 {
            let expected = base_ms * (1.0 + k as f32 * spacing);
            let (_, level) = peak_at(expected);
            assert!(
                level > 0.5,
                "no tap found near {expected} ms, the strongest was {level}"
            );
        }
        // And nothing between them: 1.25 base times is halfway between taps 0 and 1.
        let (_, between) = peak_at(base_ms * 1.25);
        assert!(
            between < 0.1,
            "something sits between the taps at {between}"
        );
    }

    /// Spread crossfades the image from the channels to the taps.
    ///
    /// With a left-only input and no cross-feed, a spread of zero must leave the right
    /// output silent — that is the delay as it always was. Turning spread up has to put
    /// the odd taps on the right, because their pan says so, and that is the only way a
    /// mono source can be given a moving train.
    #[test]
    fn spread_moves_the_odd_taps_across_and_zero_leaves_the_channels_alone() {
        let sr = 48_000.0;
        let run = |spread: f32| {
            let mut d = StereoDelay::new(sr, 1.0);
            d.set_times_ms(40.0, 40.0);
            d.set_feedback(0.0);
            d.set_crossfeed(0.0);
            d.set_taps(&TapSpine::new(2, 1.0, 0.0).taps());
            d.set_tap_spread(spread);

            let n = (sr * 0.3) as usize;
            let mut input = vec![0.0f32; n];
            input[0] = 1.0;
            let silence = vec![0.0f32; n];
            let (mut l, mut r) = (vec![0.0; n], vec![0.0; n]);
            d.process(&input, &silence, &mut l, &mut r);
            let energy = |v: &[f32]| v.iter().map(|x| x * x).sum::<f32>();
            (energy(&l), energy(&r))
        };

        let (left_only, right_at_zero) = run(0.0);
        assert!(left_only > 0.1, "the left output was empty");
        assert!(
            right_at_zero < 1e-9,
            "a spread of zero leaked {right_at_zero} into the right channel"
        );

        let (_, right_at_full) = run(1.0);
        assert!(
            right_at_full > 0.1,
            "a full spread left only {right_at_full} on the right"
        );
    }
    /// Balance of the arrivals at multiples of `base_ms`, +1 right and -1 left, by the
    /// signed area over a window around each — the reasoning is in `taps` and
    /// `../primitives/README.md`.
    fn arrival_balances(d: &mut StereoDelay, base_ms: f32, sr: f32, count: usize) -> Vec<f32> {
        let step = (base_ms * 1e-3 * sr) as usize;
        let (l, r) = run(d, step * (count + 2));
        let guard = (1e-3 * sr) as usize;
        (1..=count)
            .map(|k| {
                let at = k * step;
                let (mut sum_l, mut sum_r) = (0.0f32, 0.0f32);
                for i in at.saturating_sub(guard)..(at + guard).min(l.len() - 1) {
                    sum_l += l[i];
                    sum_r += r[i];
                }
                let (al, ar) = (sum_l.abs(), sum_r.abs());
                if al + ar > 1e-9 {
                    (ar - al) / (ar + al)
                } else {
                    0.0
                }
            })
            .collect()
    }

    /// The property every other claim about sends rests on: a pattern that sends nothing
    /// is the delay as it was, and a send that tends to zero tends to that.
    #[test]
    fn a_pattern_that_sends_nothing_is_the_loop_as_it_always_was() {
        let sr = 48_000.0;
        let make = |send: f32| {
            let mut d = StereoDelay::new(sr, 1.0);
            d.set_times_ms(37.0, 37.0);
            d.snap_times();
            d.set_feedback(0.8);
            d.set_crossfeed(0.0);
            let mut taps = TapSpine::new(3, 1.0, 3.0).taps();
            taps[1].send = send;
            d.set_taps(&taps[..3]);
            d
        };
        let (plain_l, _) = run(&mut make(0.0), (sr * 0.4) as usize);
        let (zero_l, _) = run(&mut make(0.0), (sr * 0.4) as usize);
        assert_eq!(plain_l, zero_l, "two identical delays differed");

        // A vanishing send takes the sending path, so this is the normalisation being
        // continuous at zero and not the branch being skipped. Were the shares divided
        // by the tap count rather than weighed against a pinned base, this would be 6 dB
        // out rather than within a whisker.
        let (tiny_l, _) = run(&mut make(1e-6), (sr * 0.4) as usize);
        let worst = plain_l
            .iter()
            .zip(tiny_l.iter())
            .map(|(a, b)| (a - b).abs())
            .fold(0.0f32, f32::max);
        assert!(worst < 1e-4, "a vanishing send moved the output by {worst}");
    }

    /// Sends are shares of the feedback gain, not additions to it, so no pattern of them
    /// can make the loop grow. This is the whole stability argument
    /// (`../primitives/README.md`).
    #[test]
    fn the_sends_share_the_feedback_gain_rather_than_adding_to_it() {
        let sr = 48_000.0;
        let mut d = StereoDelay::new(sr, 1.0);
        d.set_times_ms(23.0, 29.0);
        d.snap_times();
        d.set_feedback(0.95);
        d.set_crossfeed(0.5);
        let mut taps = [Tap::default(); MAX_TAPS];
        for (k, tap) in taps.iter_mut().enumerate() {
            tap.spacing = k as f32;
            tap.send = 1.0;
        }
        d.set_taps(&taps);

        let (l, r) = run(&mut d, (sr * 4.0) as usize);
        let peak_in = |v: &[f32], from: f32, to: f32| {
            let (a, b) = ((from * sr) as usize, (to * sr) as usize);
            v[a..b].iter().fold(0.0f32, |m, x| m.max(x.abs()))
        };
        let early = peak_in(&l, 0.2, 0.4).max(peak_in(&r, 0.2, 0.4));
        let late = peak_in(&l, 3.6, 3.9).max(peak_in(&r, 3.6, 3.9));
        assert!(
            late < early,
            "four taps sending at feedback 0.95 grew: {early} early, {late} late"
        );
        assert!(
            late.is_finite() && late < 10.0,
            "the loop ran away to {late}"
        );
    }

    /// A send measures from the feedback tap, so moving the output tap cannot move the
    /// loop length. The repeats stay on the grid the base time sets.
    #[test]
    fn a_send_reads_from_the_feedback_tap_and_not_the_output_offset() {
        let sr = 48_000.0;
        let make = |offset_ms: f32| {
            let mut d = StereoDelay::new(sr, 1.0);
            d.set_times_ms(40.0, 40.0);
            d.snap_times();
            d.set_feedback(0.7);
            d.set_crossfeed(0.0);
            d.set_offsets_ms(offset_ms, offset_ms);
            let mut taps = [Tap::default(); 2];
            taps[1].spacing = 1.0;
            taps[1].send = 1.0;
            d.set_taps(&taps);
            d
        };
        // The output offset shifts the whole train and changes nothing else, so the
        // shifted response is the plain one delayed by exactly the offset. A send that
        // read from the output tap instead would lengthen the loop by the offset, and
        // the train would not merely move — its spacing would change with it.
        let (plain, _) = run(&mut make(0.0), (sr * 0.5) as usize);
        let (shifted, _) = run(&mut make(7.0), (sr * 0.5) as usize);
        let shift = (7e-3 * sr) as usize;
        let mut worst = 0.0f32;
        for k in 0..plain.len() - shift {
            worst = worst.max((plain[k] - shifted[k + shift]).abs());
        }
        assert!(
            // A thousandth: the two runs read the same positions but not the same
            // fractional parts of them, and the cubic kernel leaves a residue of about
            // a ten-thousandth. A loop that had moved with the offset would be out by
            // order one, not by this.
            worst < 1e-3,
            "offsetting the output tap changed the train by {worst}, so the loop length \
             moved with it"
        );
    }

    /// R72's preset, and it needs no sends at all: put the base read at the end of the
    /// pattern and the earlier arrivals at negative spacings — shorter reads on the same
    /// line, which is causal — and what recirculates is the whole pattern, so the pattern
    /// repeats. Right, left, centre, right, left, centre, for as long as it decays.
    #[test]
    fn a_cluster_that_is_the_loop_repeats_its_pattern_instead_of_averaging_it() {
        let sr = 48_000.0;
        let base = 90.0;
        let mut d = StereoDelay::new(sr, 1.0);
        d.set_times_ms(base, base);
        d.snap_times();
        d.set_feedback(0.5);
        d.set_crossfeed(0.0);
        d.set_tap_spread(1.0);
        d.set_taps(&[
            Tap {
                spacing: 0.0,
                pan: 0.0,
                ..Tap::default()
            },
            Tap {
                spacing: -2.0 / 3.0,
                pan: 1.0,
                ..Tap::default()
            },
            Tap {
                spacing: -1.0 / 3.0,
                pan: -1.0,
                ..Tap::default()
            },
        ]);

        let third = base / 3.0;
        let balances = arrival_balances(&mut d, third, sr, 6);
        for (k, b) in balances.iter().enumerate() {
            let want = match k % 3 {
                0 => 1.0,
                1 => -1.0,
                _ => 0.0,
            };
            assert!(
                (b - want).abs() < 0.1,
                "arrival {k} read {b} where the pattern wants {want}: {balances:?}"
            );
        }
    }

    /// A voice with no depth stays where it is put while the rest of the sweep carries
    /// on, which is the whole of what a per-tap depth has to deliver.
    ///
    /// Checked as an identity rather than a tolerance: a tap at zero depth computes
    /// `centre + 0 * m`, and an unmodulated delay computes `centre + 0 * m`, so the two
    /// are the same arithmetic and the outputs may be compared bit for bit. A tolerance
    /// here would pass for a tap that merely moved a little.
    #[test]
    fn a_voice_with_no_depth_does_not_move_while_the_others_sweep() {
        let still = {
            let mut d = StereoDelay::new(48_000.0, 0.2);
            d.set_times_ms(14.0, 14.0);
            d.snap_times();
            d.set_modulation(2.0, 1.0, LfoShape::Sine, 0.0);
            d.set_taps(&[Tap {
                depth_scale: 0.0,
                ..Tap::default()
            }]);
            run(&mut d, 4_096)
        };
        let unmodulated = {
            let mut d = StereoDelay::new(48_000.0, 0.2);
            d.set_times_ms(14.0, 14.0);
            d.snap_times();
            d.set_modulation(0.0, 1.0, LfoShape::Sine, 0.0);
            run(&mut d, 4_096)
        };
        assert_eq!(
            still.0, unmodulated.0,
            "a tap at zero depth moved with the sweep"
        );

        // And the delay really was sweeping, or the claim is vacuous: the base read is
        // what the loop follows, and it is not the tap.
        let mut sweeping = StereoDelay::new(48_000.0, 0.2);
        sweeping.set_times_ms(14.0, 14.0);
        sweeping.snap_times();
        sweeping.set_modulation(2.0, 1.0, LfoShape::Sine, 0.0);
        sweeping.set_taps(&[Tap {
            depth_scale: 0.0,
            ..Tap::default()
        }]);
        let centre = 14.0 * 1e-3 * 48_000.0;
        let mut base_moved = 0.0f32;
        let mut tap_moved = 0.0f32;
        for _ in 0..64 {
            let (mut ol, mut or_) = ([0.0f32; 32], [0.0f32; 32]);
            sweeping.process(&[0.0; 32], &[0.0; 32], &mut ol, &mut or_);
            base_moved = base_moved.max((sweeping.last_delays()[0] - centre).abs());
            tap_moved = tap_moved.max((sweeping.last_tap_delays()[0][0] - centre).abs());
        }
        assert!(
            base_moved > 1.0,
            "the base read did not sweep: {base_moved}"
        );
        assert!(tap_moved < 1e-3, "the tap swept after all: {tap_moved}");
    }

    /// Two voices half a turn apart sit on opposite sides of the centre, which is the
    /// Dimension relationship and the one a shared sweep could never produce.
    #[test]
    fn voices_half_a_turn_apart_straddle_the_centre() {
        let mut d = StereoDelay::new(48_000.0, 0.2);
        d.set_times_ms(14.0, 14.0);
        d.snap_times();
        d.set_modulation(2.0, 1.0, LfoShape::Sine, 0.0);
        d.set_taps(&[
            Tap::default(),
            Tap {
                phase_turns: 0.5,
                ..Tap::default()
            },
        ]);
        let centre = 14.0 * 1e-3 * 48_000.0;

        // Far enough into the cycle that both are well off the centre, and checked at
        // several points so the claim is not a coincidence of one instant.
        let mut checked = 0;
        for _ in 0..64 {
            let (mut ol, mut or_) = ([0.0f32; 64], [0.0f32; 64]);
            d.process(&[0.0; 64], &[0.0; 64], &mut ol, &mut or_);
            let taps = d.last_tap_delays()[0];
            let (a, b) = (taps[0] - centre, taps[1] - centre);
            if a.abs() > 1.0 {
                assert!(
                    a * b < 0.0,
                    "both voices are the same side of centre: {a} and {b}"
                );
                // Opposed, so they are as far apart as the sweep is wide.
                assert!((a + b).abs() < 1e-2, "{a} and {b} are not opposed");
                checked += 1;
            }
        }
        assert!(checked > 8, "the sweep never left the centre");
    }

    /// Three voices a third of a turn apart, which is what a tri-chorus is described by
    /// and what the line count could not reach. Each with its own depth, because that is
    /// the control the hardware has.
    #[test]
    fn three_voices_can_differ_in_depth_and_still_be_evenly_spread() {
        let mut d = StereoDelay::new(48_000.0, 0.2);
        d.set_times_ms(14.0, 14.0);
        d.snap_times();
        d.set_modulation(3.0, 4.0, LfoShape::Sine, 0.0);
        d.set_taps(&[
            Tap {
                depth_scale: 1.0,
                pan: -1.0,
                ..Tap::default()
            },
            Tap {
                phase_turns: 1.0 / 3.0,
                depth_scale: 0.6,
                pan: 0.0,
                ..Tap::default()
            },
            Tap {
                phase_turns: 2.0 / 3.0,
                depth_scale: 0.3,
                pan: 1.0,
                ..Tap::default()
            },
        ]);
        let centre = 14.0 * 1e-3 * 48_000.0;

        let mut reach = [0.0f32; 3];
        // Several full cycles at this rate: the oscillator is read at block edges, so a
        // run shorter than a cycle reads a voice before it has reached its own peak and
        // reports the depth it had got to rather than the depth it has.
        for _ in 0..400 {
            let (mut ol, mut or_) = ([0.0f32; 64], [0.0f32; 64]);
            d.process(&[0.0; 64], &[0.0; 64], &mut ol, &mut or_);
            let taps = d.last_tap_delays()[0];
            for (r, t) in reach.iter_mut().zip(taps.iter()) {
                *r = r.max((t - centre).abs());
            }
        }

        // Each voice reaches its own share of the depth, in the proportion it was given.
        let depth_samples = 3.0 * 1e-3 * 48_000.0;
        for (k, (got, want)) in reach.iter().zip([1.0f32, 0.6, 0.3].iter()).enumerate() {
            let expected = want * depth_samples;
            assert!(
                (got - expected).abs() < 0.05 * depth_samples,
                "voice {k} reached {got} samples where its depth asks for {expected}"
            );
        }
    }

    /// `set_modulation` takes a landmark and therefore writes the shape, so a caller with
    /// a shape *knob* has to set the axis after it. Pinned because the two calls look
    /// independent and are not: swapped, the knob is silently replaced by whichever
    /// landmark the preset path happened to pass, and nothing about the sound says which
    /// of the two is being heard.
    #[test]
    fn the_shape_axis_has_to_be_set_after_the_call_that_takes_a_landmark() {
        let mut delay = StereoDelay::new(48_000.0, 0.5);

        delay.set_modulation(1.0, 1.0, LfoShape::Sine, 0.0);
        delay.set_mod_shape_axis(-0.4);
        assert_eq!(
            delay.mod_shape_axis(),
            -0.4,
            "the axis the caller asked for"
        );

        // The other order is the trap, and it is a quiet one: no error, no discontinuity,
        // just the landmark back.
        delay.set_mod_shape_axis(-0.4);
        delay.set_modulation(1.0, 1.0, LfoShape::Sine, 0.0);
        assert_eq!(
            delay.mod_shape_axis(),
            LfoShape::Sine.position(),
            "the landmark overwrote the axis, which is why the order is fixed"
        );
    }
    /// With nothing circulating, an in-loop character block is inaudible.
    ///
    /// The output taps are summed and written before the feedback path is filtered and
    /// coloured, so at `Placement::InLoop` the blocks only ever touch what goes back on
    /// the line. Set the feedback to zero and nothing goes back, so the blocks touch
    /// nothing at all. A chorus is exactly that case, which is why a front end whose
    /// Flavour control is wired to the in-loop blocks has a Flavour control that does
    /// nothing until the feedback comes up.
    #[test]
    fn in_loop_character_is_silent_when_nothing_circulates() {
        let sr = 48_000.0;
        let run = |bits: f32, placement: Placement| -> Vec<f32> {
            let mut d = StereoDelay::new(sr, 1.0);
            d.set_times_ms(8.0, 8.0);
            d.snap_times();
            d.set_feedback(0.0);
            d.set_crossfeed(0.0);
            d.set_damping_hz(2_000.0);
            d.set_placement(placement);
            if bits > 0.0 {
                d.character_mut().set_bits(bits);
                d.character_mut().set_drive(0.8);
            }
            let total = (sr * 0.1) as usize;
            let mut seed = 0x12345678u32;
            let mut input = vec![0.0f32; total];
            for v in input.iter_mut() {
                seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                *v = ((seed >> 8) as f32 / 8388608.0 - 1.0) * 0.5;
            }
            let mut out = Vec::with_capacity(total);
            let (mut ol, mut or_) = (vec![0.0f32; 256], vec![0.0f32; 256]);
            for chunk in input.chunks(256) {
                let n = chunk.len();
                d.process(chunk, chunk, &mut ol[..n], &mut or_[..n]);
                out.extend_from_slice(&ol[..n]);
            }
            out
        };

        let clean = run(0.0, Placement::InLoop);
        let looped = run(4.0, Placement::InLoop);
        let posted = run(4.0, Placement::Post);

        let diff = |a: &[f32], b: &[f32]| -> f32 {
            a.iter()
                .zip(b)
                .map(|(x, y)| (x - y).abs())
                .fold(0.0, f32::max)
        };
        assert_eq!(
            diff(&clean, &looped),
            0.0,
            "an in-loop block changed the output with the feedback at zero"
        );
        assert!(
            diff(&clean, &posted) > 0.01,
            "a post block changed nothing either, so this test proves nothing"
        );
    }

    /// The claim [`StereoDelay::feedback_lead`] exists to make, and the one that decides
    /// whether a delay may diffuse at all: a dotted eighth stays a dotted eighth at every
    /// diffusion amount.
    ///
    /// Four allpasses in the feedback path lengthen the loop by their summed lengths, so
    /// without the correction the repeats walk later and later as the amount comes up.
    /// Measured by energy centroid rather than by peak, because a diffused repeat is a
    /// smear tens of milliseconds wide and its brightest sample wanders inside it — the
    /// centroid is what the correction holds and what the ear times.
    ///
    /// The first repeat is checked separately and held to a tighter bound, because it is
    /// read from the line and not from the loop: if it moves, the correction has been
    /// taken off the base time instead of off the feedback read, which would put the
    /// whole train early while leaving its spacing right.
    #[test]
    fn diffusion_leaves_the_repeats_where_the_time_knob_put_them() {
        let fs = 48_000.0;
        const T: f32 = 300.0;

        let centroid = |x: &[f32], from_ms: f32, to_ms: f32| {
            let a = (from_ms * 1e-3 * fs) as usize;
            let b = ((to_ms * 1e-3 * fs) as usize).min(x.len());
            let energy: f32 = x[a..b].iter().map(|v| v * v).sum();
            assert!(energy > 0.0, "no energy between {from_ms} and {to_ms} ms");
            x[a..b]
                .iter()
                .enumerate()
                .map(|(i, v)| ((a + i) as f32 / fs * 1000.0) * v * v)
                .sum::<f32>()
                / energy
        };

        for amount in [0.0f32, 0.25, 0.5, 0.75, 1.0] {
            let mut d = StereoDelay::new(fs, 3.0);
            d.set_times_ms(T, T);
            d.set_feedback(0.75);
            d.set_crossfeed(0.0);
            d.set_damping_hz(18_000.0);
            d.set_diffusion(amount);
            d.clear();

            let n = (fs * 1.1) as usize;
            let (mut il, silence) = (vec![0.0f32; n], vec![0.0f32; n]);
            il[0] = 1.0;
            let (mut ol, mut or_) = (vec![0.0f32; n], vec![0.0f32; n]);
            d.process(&il, &silence, &mut ol, &mut or_);

            let first = centroid(&ol, T * 0.5, T * 1.5);
            assert!(
                (first - T).abs() < 1.0,
                "at diffusion {amount} the first repeat is at {first:.1} ms, not {T}: the \
                 correction has been taken off the base time rather than the feedback read"
            );

            for k in 2..=3 {
                let want = T * k as f32;
                let got = centroid(&ol, want - T * 0.5, want + T * 0.5);
                assert!(
                    (got - want).abs() < T * 0.04,
                    "at diffusion {amount} repeat {k} is at {got:.1} ms, not {want:.1}: the \
                     loop is the diffuser chain's length out"
                );
            }
        }
    }

    /// Zero amount takes the chain out, and the bypass has to agree with the path it
    /// stands in for or it is itself the artefact.
    ///
    /// `../primitives/allpass/README.md` forbids bypassing a diffuser chain whose stages
    /// are at full length. The
    /// same arithmetic permits it here: the lengths scale from the interpolation floor, so
    /// at zero the chain has already shrunk to four two-sample stages, and what the bypass
    /// skips is a tenth of a millisecond rather than the thirty the input chain would
    /// lose. The loop length is the part that must match exactly, since that is what the
    /// correction is holding, and it does: both paths put the repeat at the same place.
    #[test]
    fn taking_the_chain_out_at_zero_does_not_move_the_loop() {
        let fs = 48_000.0;
        let run = |amount: f32| {
            let mut d = StereoDelay::new(fs, 3.0);
            d.set_times_ms(250.0, 250.0);
            d.set_feedback(0.7);
            d.set_damping_hz(18_000.0);
            d.set_diffusion(amount);
            d.clear();
            let n = (fs * 0.8) as usize;
            let (mut il, silence) = (vec![0.0f32; n], vec![0.0f32; n]);
            il[0] = 1.0;
            let (mut ol, mut or_) = (vec![0.0f32; n], vec![0.0f32; n]);
            d.process(&il, &silence, &mut ol, &mut or_);
            ol
        };

        let off = run(0.0);
        assert_eq!(
            StereoDelay::new(fs, 3.0).feedback_lead(),
            [0.0; 2],
            "the chain is out at zero, so there is nothing to correct for"
        );

        // The second repeat, which is the first one the loop produced rather than the line.
        let peak_near = |x: &[f32], ms: f32| {
            let a = ((ms - 20.0) * 1e-3 * fs) as usize;
            let b = (((ms + 20.0) * 1e-3 * fs) as usize).min(x.len());
            x[a..b]
                .iter()
                .enumerate()
                .max_by(|p, q| p.1.abs().partial_cmp(&q.1.abs()).unwrap())
                .map(|(i, _)| (a + i) as f32 / fs * 1000.0)
                .unwrap()
        };
        assert!(
            (peak_near(&off, 500.0) - 500.0).abs() < 0.1,
            "the undiffused loop does not close at the time it was asked for, so the rest \
             of this test has no reference"
        );

        // And a faint amount, where the chain is present but barely, lands in the same place.
        let faint = run(0.02);
        assert!(
            (peak_near(&faint, 500.0) - 500.0).abs() < 1.0,
            "the loop steps as the amount leaves zero, which is the boundary the allpass \
             about and the one the floor-scaled lengths were supposed to remove"
        );
    }

    /// A chain longer than the delay it is in cannot be corrected for, so it is not
    /// allowed to happen.
    ///
    /// The lengths are stated in milliseconds, which is right for the delay times a delay
    /// is used at and impossible at slapback ones: 42 ms of diffuser does not fit in a
    /// 20 ms repeat, and a correction bigger than the delay would read the feedback tap
    /// through the write pointer. `MAX_DIFFUSER_SHARE` caps the chain against the time
    /// instead of special-casing the short end, so the smear stays proportionate to the
    /// repeat all the way down.
    #[test]
    fn the_diffuser_chain_never_outgrows_the_delay_it_sits_in() {
        let fs = 48_000.0;
        let nominal = DIFFUSER_MS.iter().sum::<f32>() * 1e-3 * fs;
        for ms in [5.0f32, 10.0, 20.0, 50.0, 120.0, 400.0, 1_500.0] {
            let mut d = StereoDelay::new(fs, 3.0);
            d.set_times_ms(ms, ms);
            d.set_diffusion(1.0);
            let lead = d.feedback_lead();
            let samples = ms * 1e-3 * fs;
            for (line, &l) in lead.iter().enumerate() {
                // Half, not `MAX_DIFFUSER_SHARE`. Reading the constant under test back out
                // of the code is how the first version of this passed with the cap removed:
                // the bound moved with the thing it was bounding. Half the delay is the
                // criterion the cap exists to satisfy and is true of any cap worth having.
                assert!(
                    l <= samples * 0.5,
                    "at {ms} ms line {line} wants {l:.1} samples of diffuser against a \
                     {samples:.1}-sample delay, which cannot be corrected for"
                );
                assert!(l > 0.0, "at {ms} ms line {line} has no chain at all");
            }
            // And the cap has to be what is doing it: below the point where the nominal
            // chain stops fitting, the chain must actually be shorter than nominal.
            if samples * 0.5 < nominal {
                assert!(
                    lead[0] < nominal,
                    "at {ms} ms the chain is still its full {nominal:.0} samples, so it is \
                     fitting by luck rather than by the cap"
                );
            }
        }

        // Different times per line, which is the only way the cap's own choice is visible:
        // it is taken against the SHORTER of the two, so both sides get one chain. Against
        // each line's own time they would differ, and a diffuser that is a different
        // length on each side of a short delay is heard as a width rather than a smear.
        let mut d = StereoDelay::new(fs, 3.0);
        d.set_times_ms(20.0, 900.0);
        d.set_diffusion(1.0);
        let lead = d.feedback_lead();
        assert!(
            (lead[0] - lead[1]).abs() < 1.0,
            "a 20 ms line got {:.1} samples of diffuser and a 900 ms line {:.1}, so the cap \
             is per line and audible as a width",
            lead[0],
            lead[1]
        );
    }
}

#[cfg(test)]
mod first_block_tests {
    use super::*;

    /// A delay that has never processed audio arrives at its time rather than gliding to it.
    ///
    /// A fresh `StereoDelay` rests at one sample, and the glide is a one-pole with a
    /// `TIME_GLIDE_SECS` constant. That is right for a hand on the Time knob and wrong for
    /// the first block of a patch, where it sweeps every read from one sample up to the
    /// patch's time — and with taps, every tap position with it, since a tap reads at
    /// `base + spacing * time`. What is heard is a zip into the patch on the first sound.
    ///
    /// Host order is what exposes it: `activate` and `reset` both run before the plugin has
    /// seen a single parameter, so the time is still the constructor's when the delay is
    /// cleared, and the real one arrives on the first `process`.
    #[test]
    fn a_delay_that_has_not_run_yet_arrives_at_its_time_instead_of_sweeping_up_to_it() {
        let mut d = StereoDelay::new(48_000.0, 2.0);
        d.clear();

        // What a plugin's first `configure` does, after `activate` and `reset`.
        d.set_times_ms(400.0, 400.0);
        let want = 0.4 * 48_000.0;
        assert!(
            (d.times_samples()[0] - want).abs() < 1.0,
            "the time was still gliding before a block ran: {} samples, not {want}",
            d.times_samples()[0]
        );

        // And once audio has run, the knob glides again rather than jumping.
        let mut out = ([0.0f32; 64], [0.0f32; 64]);
        d.process(&[0.0; 64], &[0.0; 64], &mut out.0, &mut out.1);
        d.set_times_ms(50.0, 50.0);
        assert!(
            d.times_samples()[0] > want * 0.9,
            "the time jumped mid-audio instead of gliding: {} samples",
            d.times_samples()[0]
        );
    }
}
