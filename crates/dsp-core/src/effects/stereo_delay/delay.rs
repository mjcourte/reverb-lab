//! The delay itself: lines, taps, cross-feed and the in-loop chain.

use crate::controls::character::{bbd_cutoff_hz, Character};
use crate::primitives::allpass::{SchroederAllpass, MIN_INTERPOLATED_DELAY};
use crate::primitives::delay::{swept_position, DelayLine, ModMapping};
use crate::primitives::lfo::{Lfo, LfoShape};
use crate::primitives::magnitude::OnePoleLp;
use crate::primitives::multitap::{pan_gains, Tap, MAX_TAPS};

/// Schroeder diffusers in each line's feedback path.
pub const DIFFUSERS_PER_LINE: usize = 4;

/// Diffuser lengths in milliseconds, at full amount.
///
/// Milliseconds rather than fractions of the delay time, where [`Fdn`](crate::Fdn)'s
/// per-line chain uses fractions: a third of a 23 ms line is a smear, a third of a 600 ms
/// delay is a second echo. `README.md`.
///
/// Mutually coprime-ish, so the four do not reinforce into one longer echo. The second
/// line reads them in reverse order, so the two sides smear differently without a second
/// table.
pub const DIFFUSER_MS: [f32; DIFFUSERS_PER_LINE] = [10.93, 7.31, 19.27, 4.79];

/// Largest allpass coefficient the diffusion control reaches.
///
/// A third of [`Fdn`](crate::Fdn)'s ceiling, because one delay line has nothing to bury
/// the chain's undelayed precursor behind. Lands it near -23 dB, where echo density is
/// already within noise of the best figure in the sweep. `README.md`; `--bin diffusers`.
const MAX_DIFFUSION: f32 = 0.25;

/// The most of the delay time the diffuser chain may occupy, summed.
///
/// A smear approaching the repeat spacing is the next repeat arriving early, and a chain
/// longer than the delay cannot be corrected for at all. One cap answers both, scaling
/// the whole chain down together rather than special-casing the short end.
const MAX_DIFFUSER_SHARE: f32 = 0.25;

/// Glide applied to delay-time changes, in seconds. Without this, moving a delay-time
/// knob steps the read pointer and the interpolator turns each step into a click.
const TIME_GLIDE_SECS: f32 = 0.05;

/// The most feedback a loop with nothing bounding it may have. Below unity, because a
/// linear loop at unity never decays and above it diverges.
const SAFE_FEEDBACK: f32 = 0.995;

/// The most it may have when an in-loop saturator *is* bounding it.
///
/// A nonlinearity inside the feedback path cuts the loop gain as level rises, so the loop
/// finds a level instead of diverging. In the loop only: a saturator *after* the delay
/// bounds what is heard and does nothing to the loop, so the lower ceiling holds.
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
    /// A host calls `activate` and `reset` before the plugin has seen a parameter, so the
    /// time is still the constructor's one sample when the delay is cleared. Gliding from
    /// there is heard as a zip into the first sound, and no audio is behind the delay yet
    /// for a jump to break.
    snap_pending: bool,
    /// Where it is heading.
    target: [f32; 2],
    glide: f32,
    damp: [OnePoleLp; 2],
    feedback: [f32; 2],
    /// Per side: how much of the *other* line's feedback is written into this one.
    ///
    /// Each side's own written gain is still `(1 - cf) + cf == 1` times its feedback, so
    /// the criterion is per side and unchanged (`README.md`).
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
    /// Separate values let two sides with different delay times decay over the same span,
    /// which needs `g_r = g_l^(tau_r / tau_l)` and holds exactly only while the sides are
    /// independent. `README.md`.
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
    /// `left` is what the left line is written from the right, so `(1, 0)` sends the left
    /// side's repeats into the right and never gets them back.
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
    /// Zero without diffusion. It comes off the **feedback** read and never off the base
    /// time, which is the whole of why the repeats survive it. `README.md` has the
    /// arithmetic; `diffusion_leaves_the_repeats_where_the_time_knob_put_them` is the
    /// test.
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
        // zero, for the reason in `../../primitives/allpass/README.md`: below two samples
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
            // either way. `../../primitives/allpass/README.md` forbids this where the stages
            // sit at full length; here the lengths scale from the interpolation floor, so
            // the bypass skips a tenth of a millisecond.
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
    /// Depth is in milliseconds rather than a fraction of the delay time, a percentage
    /// right for a 1 ms flanger sweep being absurd on a 1 s delay. The caller scales it
    /// to the delay range in use.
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

    /// Whether the sweep is added to the delay time or applied to the clock it is counted
    /// in. The depth is in milliseconds either way and means the same at the centre of the
    /// sweep; what changes is the excursion, clock space reaching further out than in.
    pub fn set_mod_mapping(&mut self, mapping: ModMapping) {
        self.mod_mapping = mapping;
    }

    pub fn mod_mapping(&self) -> ModMapping {
        self.mod_mapping
    }

    /// How asymmetric the sweep is, `-1.0` to `1.0`, zero being the plain shape.
    ///
    /// Separate from [`Self::set_modulation`] because it is the one modulation setting a
    /// preset may leave alone: zero is the plain shape, so a patch that says nothing about
    /// skew sounds as it reads.
    pub fn set_mod_skew(&mut self, skew: f32) {
        self.lfo.set_skew(skew);
    }

    /// Where the sweep sits on the shape axis: `-1` triangle, `0` sine, `+1` square.
    ///
    /// Set after [`Self::set_modulation`], which takes a landmark and writes the shape.
    /// The two agree at the landmarks.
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
    /// Shifts where the output is read from while the feedback tap stays at the base
    /// time, so the loop length is unchanged and the train keeps its spacing. At half the
    /// delay time on one channel it is a ping-pong with no cross-feed: `README.md`.
    ///
    /// Must be non-negative, a negative output tap being acausal. Offset the other
    /// channel instead.
    pub fn set_offsets_ms(&mut self, left_ms: f32, right_ms: f32) {
        let to_samples = |ms: f32| ms.max(0.0) * 1e-3 * self.sample_rate;
        self.offset_samples = [to_samples(left_ms), to_samples(right_ms)];
    }

    /// Replace the tap pattern. A count of one restores the single output tap.
    ///
    /// Taps beyond `count` are kept but not read, so a pattern can be set once and the
    /// count swept without rebuilding it.
    ///
    /// A tap with a non-zero `send` also goes back into the loop, as a **share** and not a
    /// gain: the base read is pinned at one and the sends are weighed against it, so a
    /// round trip sums to the Feedback value whatever they are
    /// (`../../primitives/multitap/README.md`). A send reads from the **feedback** tap and never from
    /// the output offset, the loop length being the one thing a tap may not change.
    pub fn set_taps(&mut self, taps: &[Tap]) {
        self.tap_count = taps.len().clamp(1, MAX_TAPS);
        for (slot, tap) in self.taps.iter_mut().zip(taps.iter()) {
            *slot = *tap;
        }
    }

    /// How much of the stereo image is made by the taps rather than by the two channels.
    ///
    /// At zero each channel's taps stay on its own side; at one each tap sits where its
    /// own `pan` says, the same place for both channels, so a mono source gets a panned
    /// train. `../../primitives/multitap/README.md` is why this is a crossfade and not a pan.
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

    /// Where each output tap last read, per channel, in samples.
    ///
    /// Only the first [`Self::tap_count`] entries mean anything. Beside
    /// [`Self::last_delays`], which is the base read and sets the loop length, where this
    /// is what each voice is doing and the loop never sees it.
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
    /// delay's taps routed away through [`Tap::cross`]. Two delays each handed the other's
    /// buffer are one two-line network, and the shares are normalised so that network's
    /// column sums are still Feedback (`../../primitives/multitap/README.md`).
    ///
    /// The caller owns the buffers, because `process` must not allocate and nothing here
    /// knows a maximum block size. They must be as long as the input.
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

        // Evaluated at the block edges and ramped across the block: held constant, the
        // read pointer steps once a block, which at flanger depths is an audible stair.
        // Per tap as well as per channel, because a tap may sweep on its own
        // (`multitap`). Sixteen evaluations a block at most, per block and not per
        // sample.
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

        // Shares of the feedback bus: the base read is pinned at one and the sending taps
        // are weighed against it, so the round trip is the Feedback value whatever the
        // sends are (`../../primitives/multitap/README.md`).
        //
        // The base read keeps the modulated base position whatever tap zero's spacing
        // says, moving it being the one thing a tap may not do.
        let mut shares = [0.0f32; MAX_TAPS];
        let mut total = 1.0f32;
        // A tap's cross share is weighed in the *same* sum as its send, so routing a tap
        // out takes from what stays rather than adding to it. The two-line matrix's column
        // sums are therefore still one and the pair cannot run away
        // (`../../primitives/multitap/README.md`).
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

            // Feedback taps at the base (modulated) position, which set the loop length
            // and so the repeat spacing. What leaves for the cross bus is read from here
            // like a send and never from the output tap: it is a share of the feedback
            // bus, and the output offset belongs to the output.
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
                // A sending tap adds its share to the bus, so what circulates is a
                // mixture of arrivals rather than one of them, re-panned on the way out.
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

            // Output taps, all heard here and outside the loop. A sending tap's share of
            // the bus is the separate read above, so a tap can be loud at the output and
            // silent into the loop or the other way round. They hit cache lines the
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
                    // At full spread both channels put tap k in the same place, so the
                    // left channel's train stays put and the right channel's crosses over
                    // it (`../../primitives/multitap/README.md`).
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
            // off it, which puts the chain between the read and the damping. The character
            // blocks are the electronics after the medium and stay after both
            // (`README.md`).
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
            // Whatever another delay routed here joins the *feedback*, not the input. It
            // is already a share of that delay's bus and arrives having been through its
            // gain, so in the input it would round the loop at full Feedback a second time
            // and the pair could grow without bound (`../../primitives/multitap/README.md`).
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
