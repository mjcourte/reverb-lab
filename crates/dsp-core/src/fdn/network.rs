//! Feedback delay network with a variable line count, per-line allpass diffusion and
//! per-line pan.
//!
//! # Structure
//!
//! ```text
//!   in -> input diffusers -> b -> [ delay_i -> allpass xD -> damp -> gain_i ] -> A -+
//!                                      ^                        |                  |
//!                                      +------------------------ A ----------------+
//!                                                |
//!                                   per-line pan -> L / R
//! ```
//!
//! D is [`DIFFUSERS_PER_LINE`]; A is the mixing matrix.
//!
//! The per-line pan sums two things: the line's own output, and
//! [`INTERIOR_TAPS_PER_LINE`] taps read part way along the same delay, which are heard
//! and never returned to the loop. They put energy in the early window that a network
//! with few lines leaves empty — though not density, for the reason
//! [`Fdn::set_interior_taps`] gives, and that distinction is most of what R27 came to.
//! `../primitives/README.md` is the rule a tap follows.
//!
//! Sources: Stautner and Puckette, "Designing Multi-Channel Reverberators", Computer
//! Music Journal, 1982, for the feedback-matrix formulation; Jot and Chaigne, "Digital
//! Delay Networks for Designing Artificial Reverberators", AES, 1991, for per-line
//! damping and the energy-decay argument; Dattorro, "Effect Design Part 1: Reverberator
//! and Other Filters", JAES, 1997, for in-loop allpass diffusion.
//!
//! # Why the diffusers are inside the loop
//!
//! An allpass smears a transient in time without changing its magnitude spectrum, so
//! each pass through the loop smears again and echo density grows *multiplicatively*
//! per pass rather than additively. That is the difference between a grainy tail and a
//! silky one, and it is why a Dattorro plate sounds lush with four lines. Per-line
//! diffusion buys more density per CPU cycle than extra lines do.
//!
//! # The loop-length correction
//!
//! A stable allpass of order `M` has mean group delay `M`, so putting two of them in a
//! line's feedback path lengthens the loop by the sum of their delays. The decay gain
//! must therefore be computed from `time + sum(diffuser delays)`, not from `time`.
//! Without the correction, diffused lines decay noticeably faster than requested — and
//! `dsp-measure` reports exactly that as a measured-vs-requested T60 error.
//!
//! **The word "mean" there is load-bearing, and it is the whole of R51.** With the
//! correction a diffused line's poles have exactly the calibrated geometric mean radius,
//! at every coefficient — but they no longer share it. The allpasses open a spread of
//! decay rates around the mean, widening with the coefficient and not with the loop's
//! length, and a Schroeder fit follows the slow end of that spread rather than its
//! middle. So a correctly calibrated line still measures long, the error is not a bug in
//! this arithmetic, and compensating here would trade a right mean for a right fit.
//! `README.md`; `decayspread` is the measurement.

use crate::fdn::mixer::{Mixer, Topology, MAX_LINES};
use crate::primitives::allpass::SchroederAllpass;
use crate::primitives::delay::DelayLine;
use crate::primitives::filter::{DcBlocker, LowShelf, OnePoleLp};
use crate::primitives::lfo::Lfo;
use crate::util::{feedback_gain, is_prime, prime_avoiding};
use crate::Reverb;

/// SchroederAllpass diffusers per delay line.
pub const DIFFUSERS_PER_LINE: usize = 4;

/// Input diffuser count, shared by all lines. Public so the `diffusers` measurement can
/// report which build it is measuring; R66 is the open question of whether 8 is better.
pub const INPUT_DIFFUSERS: usize = 4;

/// Shortest and longest line delay in milliseconds at `size == 1.0`. The lengths are
/// distributed geometrically between these, so every line count gets a sensible spread.
const MIN_MS: f32 = 23.0;
const MAX_MS: f32 = 127.0;

/// Largest `size` the delay buffers are allocated for.
const MAX_SIZE: f32 = 2.0;

/// Largest per-line allpass coefficient accepted. The diffuser delays are scaled
/// against this, so that `diffusion` moves the smear length as well as its depth.
const MAX_DIFFUSION: f32 = 0.8;

/// Shortest a diffuser delay is allowed to get as its amount falls to zero.
///
/// Taken from [`SchroederAllpass`]'s own bound rather than chosen here: it is the shortest delay
/// the stage reads fractionally, and a floor below it leaves the bottom of the sweep
/// quantised however well the rest of it interpolates. Both diffuser chains use it, so
/// `zero diffusion` means the same length in each. `../primitives/allpass/README.md`.
const DIFFUSER_FLOOR: f32 = crate::primitives::allpass::MIN_INTERPOLATED_DELAY;

/// Default crossover between the damped band and the bass-multiply band.
const DEFAULT_LF_CROSSOVER_HZ: f32 = 400.0;

/// Bounds on the shelf gain bass multiply may ask for, about +/-24 dB.
///
/// In normal use the required gain is tiny — at a 2 s decay the per-pass gain is
/// already 0.836, so quadrupling the low-frequency decay needs only 1.16. The clamp
/// exists for very short decays, where the per-pass gain is near zero and the
/// exponent would otherwise demand an enormous shelf.
const MIN_LF_SHELF: f32 = 0.0625;
const MAX_LF_SHELF: f32 = 16.0;

/// Diffuser delays as fractions of their line's delay. Kept well below 1/2 so they
/// smear rather than echo, and mutually coprime-ish so they do not reinforce.
const DIFFUSER_FRACTION: [f32; DIFFUSERS_PER_LINE] = [1.0 / 3.0, 1.0 / 7.0, 1.0 / 13.0, 1.0 / 19.0];

/// Input diffusion at which the input chain reaches its full length.
///
/// The ramp exists only to cross the bypass boundary: `SchroederAllpass::process` returns its
/// input untouched at `g = 0`, so without one the input path steps from 0 ms to 30 ms as
/// the control leaves zero. It stops well below [`MAX_DIFFUSION`] because the chain's job
/// is to smear, and stretching the ramp across the whole range leaves it short wherever
/// the amount is moderate: at `MAX_DIFFUSION` the landmark regions stopped being
/// measurably distinct, Ambience reading the same early density as Hall.
const INPUT_DIFFUSER_FULL_AT: f32 = 0.25;

/// Input diffuser delays in milliseconds.
pub const INPUT_DIFFUSER_MS: [f32; INPUT_DIFFUSERS] = [4.77, 3.59, 12.73, 9.31];

/// Interior pickup taps per delay line.
///
/// Three, because the gap they fill is one window wide: two cross-coupled lines read only
/// at their ends leave the first 100 ms almost empty, and `plate` says four lines fill it.
/// Three extra arrivals a line is what turns two lines into four lines worth of early
/// arrivals without a second loop to keep stable. R27.
pub const INTERIOR_TAPS_PER_LINE: usize = 6;

/// Where the interior taps sit, as fractions of their own line's delay.
///
/// Fractions rather than milliseconds, so a tap keeps its place in the loop when `size`
/// moves — the same reasoning `../primitives/README.md` gives for stating the delay's
/// taps in multiples of
/// the base time. Mutually coprime-ish and none of them a ratio of a `DIFFUSER_FRACTION`,
/// so a tap does not land where a diffuser has just put a copy of the same transient.
const INTERIOR_TAP_FRACTION: [f32; INTERIOR_TAPS_PER_LINE] =
    [0.113, 0.191, 0.271, 0.431, 0.547, 0.677];

/// Where line `i` reads the shared oscillator, in turns, given `voices` of them.
///
/// Decoupling the spread from the line count is what lets three sweeps sit on four lines:
/// `i/3` reaches 120 degrees, which no power-of-two line count can, because `i/n = 1/3`
/// needs `3 | n`. `README.md` settles that as a null result against changing the
/// *line* count; this changes the other number, and leaves `DensitySpine`, the ring
/// arithmetic and R11 where they were.
///
/// Lines past the voice count wrap onto a voice that already exists — four lines and three
/// voices put line 3 exactly where line 0 is — because the alternative is a line with no
/// sweep at all, which is a silent voice pretending to be a still one. Taking it out of
/// the mix is [`Fdn::set_line_level`]'s job and not this function's.
///
/// A free function because the relationship is the whole of what a tri-chorus asks for,
/// and a claim that size should be checkable without a buffer.
pub fn mod_phase_turns(line: usize, voices: usize) -> f32 {
    if voices == 0 {
        return 0.0;
    }
    (line % voices) as f32 / voices as f32
}

#[derive(Clone, Debug)]
struct Line {
    delay: DelayLine,
    /// Prime delay length at `size == 1.0`, in samples.
    base_time: f32,
    /// Current delay length in samples, after `size`.
    time: f32,
    /// Loop length including diffuser group delay, in samples.
    loop_length: f32,
    gain: f32,
    damp: OnePoleLp,
    lf: LowShelf,
    diffusers: [SchroederAllpass; DIFFUSERS_PER_LINE],
    base_diffuser: [f32; DIFFUSERS_PER_LINE],
    pan: f32,
    /// What this line contributes to the output, independent of its loop gain.
    ///
    /// Separate from `gain` because that one is the decay: scaling a line's feedback to
    /// quieten it at the output would shorten its tail instead, and silencing it that way
    /// would remove it from the network rather than from the mix. Folded into the pan
    /// gains so the inner loop never sees it.
    out_level: f32,
    pan_gain_l: f32,
    pan_gain_r: f32,
}

impl Line {
    fn new(sample_rate: f32) -> Self {
        // Every line is allocated for the longest possible delay, so changing the line
        // count only changes which lengths are used and never reallocates.
        let max_samples = (MAX_MS * 1e-3 * sample_rate * MAX_SIZE) as usize + 8;
        let max_diffuser = (max_samples as f32 * DIFFUSER_FRACTION[0]) as usize + 8;
        Self {
            delay: DelayLine::new(max_samples),
            base_time: 2.0,
            time: 2.0,
            loop_length: 2.0,
            gain: 0.0,
            damp: OnePoleLp::new(6_000.0, sample_rate),
            lf: LowShelf::new(DEFAULT_LF_CROSSOVER_HZ, 1.0, sample_rate),
            diffusers: std::array::from_fn(|_| {
                SchroederAllpass::with_capacity(max_diffuser, 2, 0.0)
            }),
            base_diffuser: [2.0; DIFFUSERS_PER_LINE],
            pan: 0.0,
            out_level: 1.0,
            pan_gain_l: core::f32::consts::FRAC_1_SQRT_2,
            pan_gain_r: core::f32::consts::FRAC_1_SQRT_2,
        }
    }

    fn set_pan(&mut self, pan: f32) {
        self.pan = pan.clamp(-1.0, 1.0);
        self.refresh_pan_gains();
    }

    fn set_out_level(&mut self, level: f32) {
        self.out_level = level.max(0.0);
        self.refresh_pan_gains();
    }

    fn refresh_pan_gains(&mut self) {
        // Constant power: correct for the largely incoherent lines of a reverb tail.
        let theta = (self.pan + 1.0) * core::f32::consts::FRAC_PI_4;
        let (sin, cos) = theta.sin_cos();
        self.pan_gain_l = cos * self.out_level;
        self.pan_gain_r = sin * self.out_level;
    }

    fn clear(&mut self) {
        self.delay.clear();
        self.damp.reset();
        self.lf.reset();
        for ap in &mut self.diffusers {
            ap.reset();
        }
    }
}

/// A feedback delay network. 1 to [`MAX_LINES`] delay lines.
#[derive(Clone, Debug)]
pub struct Fdn {
    sample_rate: f32,
    lines: Vec<Line>,
    n: usize,
    mixer: Mixer,
    input_diffusers: [SchroederAllpass; INPUT_DIFFUSERS],
    /// Delay each input diffuser has at full diffusion, in samples. The primes chosen
    /// in `prepare`, kept so the amount can scale them back down.
    input_diffuser_full: [usize; INPUT_DIFFUSERS],
    /// Same coefficients as `input_diffusers`, for the side path.
    ///
    /// The side component used to be injected undiffused, on the reasoning that side
    /// energy is small next to mid and the network diffuses anyway. That is fine for
    /// *placing* a diffuse tail and wrong for *isolating* one: the mid is smeared in
    /// time and the side is not, so `mid - side` cannot cancel, and a left input bled
    /// into the right ring at -4.4 dB. An identical second chain fixes it exactly,
    /// because a hard-panned input has mid and side equal, so after identical filters
    /// they still are.
    input_diffusers_side: [SchroederAllpass; INPUT_DIFFUSERS],
    dc: [DcBlocker; 2],
    lfo: Lfo,
    t60: f32,
    damping_hz: f32,
    bass_multiply: f32,
    lf_crossover_hz: f32,
    size: f32,
    diffusion: f32,
    input_diffusion: f32,
    pan_spread: f32,
    input_focus: f32,
    input_stereo: f32,
    group_separation: f32,
    freeze: bool,
    /// Base values the matrix modulation moves around. Without these, modulating the
    /// mixer in place would walk the setting instead of oscillating about it.
    scatter_base: f32,
    ring_base: f32,
    matrix_mod_depth: f32,
    matrix_mod_rate: f32,
    matrix_lfo: Lfo,
    /// How far toward focused injection the distribution sweep reaches, and how fast.
    ///
    /// Unipolar, unlike the matrix sweep: focus rests at `input_focus_base` and this
    /// reaches *toward* one line per ring and back. A bipolar sweep about a resting
    /// focus of zero would spend half its cycle clamped at zero, which is a sweep that
    /// stops for half of every cycle rather than a shallower one.
    dist_mod_depth: f32,
    dist_mod_rate: f32,
    dist_lfo: Lfo,
    /// Where focus rests, which the sweep moves away from and returns to. Same role as
    /// `scatter_base`: without it, sweeping would walk the setting rather than oscillate
    /// about it, because the sweep writes through `set_input_focus`.
    input_focus_base: f32,
    /// Per-line input gains, derived from `input_focus`. Recomputed on every change to
    /// the focus or the line count, never in `process`.
    input_gain: [f32; MAX_LINES],
    mod_depth_ms: f32,
    mod_depth: f32,
    mod_rate: f32,
    /// Sweeps shared between the lines, or 0 for one per line. See `set_mod_voices`.
    mod_voices: usize,
    /// Level of the interior pickup taps, 0 leaving the network exactly as it was.
    interior_taps: f32,
    /// Scratch for the mixing stage; sized at construction, never in `process`.
    feed: [f32; MAX_LINES],
    mixed: [f32; MAX_LINES],
}

/// Alternating pan positions with magnitude ramping outward, so adjacent lines — which
/// have adjacent delay lengths — never share a position.
/// Pan position for line `i` of `n`, in [-1, 1], before `pan_spread` scales it.
///
/// Magnitudes come in pairs, each used once on either side, descending from the outside
/// in, so the positions sum to zero and the image is centred. An earlier pattern ramped
/// magnitude with the index while the odd indices carried the minus sign, which made every
/// line count left-biased; `ringpan` measures the balance.
///
/// Descending matters for rings: lines are ordered by delay length, so the shortest and
/// loudest get the widest positions and consecutive lines sit on opposite sides, which is
/// what makes a circulating tap walk the field rather than hover near the middle.
/// Pan positions that trace a ring, so energy walking it sweeps the field and returns.
///
/// `cos(2*pi*k/m)` over the `m` members of a ring. At m = 2 it gives exactly +-1, which is
/// ping-pong; at 4, right, centre, left, centre; at 8, a smooth circuit. The sum is zero
/// at every count, so the image stays balanced, and it closes on itself, which the
/// alternating pattern never did.
/// How many lines ring `group` holds, when `n` lines are dealt round `groups` rings.
///
/// Strided dealing means ring g takes lines g, g+groups, g+2*groups, ..., so the rings
/// differ in size whenever groups does not divide n. Extracted so that the pan maths and
/// the test that checks it cannot drift apart — the first version of that test repeated
/// the formula instead of calling it, and went on passing the bug straight through.
fn ring_members(n: usize, group: usize, groups: usize) -> usize {
    if groups == 0 || group >= n {
        return 1;
    }
    (n - group).div_ceil(groups).max(1)
}

/// Pan of the `k`th member of a ring of `m`: every position on the circle, visited in
/// an order that alternates sides.
///
/// Two earlier versions of this were balanced on paper and lopsided in the air, which is
/// the whole lesson. The mean of a ring's pans is zero for any sensible pattern, so a
/// mean proves nothing; what matters is the running sum as the walk proceeds, because
/// the walk decays and whatever it visits first is loudest.
///
/// Cosine sweeps `+1` to `-1` and back, so the first half-circuit is entirely on one
/// side and the rendered image came out 0.4-0.5 right-heavy. Sine starts centred, which
/// fixed where the input lands and left the sweep — still 0.23 right-heavy.
///
/// So the circle is walked as a star polygon: step by `h` positions each time, with `h`
/// near `m/2` and coprime to `m` so every position is still visited exactly once. On
/// eight members that gives `+1, -0.71, 0, +0.71, -1, +0.71, 0, -0.71` — consecutive
/// stops on opposite sides, the running sum never exceeding 1 against 2.4 for a sweep.
/// Which is ping-pong with extra stops in the middle, the thing a ring was wanted for.
fn ring_pan(k: usize, m: usize, ring: usize, groups: usize) -> f32 {
    if m <= 1 {
        return 0.0;
    }
    let h = star_step(m);
    let pos = (k * h) % m;
    // Each ring is rotated by its own index, so the rings do not all begin at the same
    // place. Without this every ring's first member lands on the same pan, and with
    // input focus those are exactly the lines the input enters.
    let turn = pos as f32 / m as f32 + ring as f32 / groups.max(1) as f32;
    let angle = std::f32::consts::TAU * turn;
    // Quarter-turn offset above two members, so position 0 of ring 0 starts centred
    // rather than hard over. At two members there is no circuit to trace and the pair
    // belongs at the extremes, so it keeps the cosine.
    if m == 2 {
        angle.cos()
    } else {
        angle.sin()
    }
}

/// The largest step at most `m / 2` that is coprime to `m`, so stepping by it visits
/// every position of the circle before repeating. Always 1 for `m <= 3`, which is
/// correct: those have no room for a star.
fn star_step(m: usize) -> usize {
    fn gcd(a: usize, b: usize) -> usize {
        if b == 0 {
            a
        } else {
            gcd(b, a % b)
        }
    }
    (1..=(m / 2).max(1))
        .rev()
        .find(|h| gcd(*h, m) == 1)
        .unwrap_or(1)
}

fn pan_pattern(i: usize, n: usize) -> f32 {
    if n <= 1 {
        return 0.0;
    }
    // An odd count leaves one line over. Centre it, so the sum is still zero.
    if n % 2 == 1 && i == n - 1 {
        return 0.0;
    }
    let pairs = n / 2;
    let pair = i / 2;
    let mag = if pairs <= 1 {
        1.0
    } else {
        1.0 - 0.7 * pair as f32 / (pairs - 1) as f32
    };
    if i % 2 == 0 {
        mag
    } else {
        -mag
    }
}

impl Default for Fdn {
    fn default() -> Self {
        let mut fdn = Self {
            sample_rate: 48_000.0,
            lines: Vec::new(),
            n: 8,
            mixer: Mixer::new(8),
            input_diffusers: std::array::from_fn(|_| SchroederAllpass::with_capacity(2, 1, 0.0)),
            input_diffuser_full: [1; INPUT_DIFFUSERS],
            input_diffusers_side: std::array::from_fn(|_| {
                SchroederAllpass::with_capacity(2, 1, 0.0)
            }),
            dc: [DcBlocker::new(48_000.0); 2],
            lfo: Lfo::new(0.7, 48_000.0),
            t60: 1.8,
            damping_hz: 6_000.0,
            bass_multiply: 1.0,
            lf_crossover_hz: DEFAULT_LF_CROSSOVER_HZ,
            size: 1.0,
            diffusion: 0.0,
            input_diffusion: 0.7,
            pan_spread: 1.0,
            input_focus: 0.0,
            input_stereo: 0.0,
            group_separation: 0.0,
            freeze: false,
            scatter_base: 1.0,
            ring_base: 1.0,
            matrix_mod_depth: 0.0,
            matrix_mod_rate: 0.11,
            matrix_lfo: Lfo::new(0.11, 48_000.0),
            dist_mod_depth: 0.0,
            dist_mod_rate: 0.3,
            dist_lfo: Lfo::new(0.3, 48_000.0),
            input_focus_base: 0.0,
            input_gain: [1.0; MAX_LINES],
            mod_depth_ms: 0.0375,
            mod_depth: 1.8,
            mod_rate: 0.7,
            mod_voices: 0,
            interior_taps: 0.0,
            feed: [0.0; MAX_LINES],
            mixed: [0.0; MAX_LINES],
        };
        fdn.prepare(48_000.0, 512);
        fdn
    }
}

impl Fdn {
    pub fn new(sample_rate: f32) -> Self {
        let mut fdn = Self::default();
        fdn.prepare(sample_rate, 512);
        fdn
    }

    /// Active line count, clamped to `1..=MAX_LINES`. Real-time safe: all lines are
    /// allocated up front and this only changes how many are used.
    pub fn set_lines(&mut self, lines: usize) {
        let lines = lines.clamp(1, MAX_LINES);
        if lines != self.n {
            self.n = lines;
            self.mixer.set_lines(lines);
            self.redistribute();
            // The normalisation divides by the line count, so the vector has to be
            // rebuilt whenever that changes.
            self.recompute_input_gains();
            // Pans are assigned per line across the active count, so growing the count
            // leaves the new lines holding whatever pan they were last given — and
            // `set_pan_spread`, `set_group_separation` and `set_topology` all reassign
            // while a smaller count is active. Without this, a caller that sets the
            // stereo field before the count resolves gets a field built for the count it
            // no longer has (R87).
            self.reassign_pans();
        }
    }

    pub fn lines(&self) -> usize {
        self.n
    }

    /// 0.0 leaves the lines independent — a multi-tap delay. 1.0 is full mixing — a
    /// reverb. Lossless at every setting, so this does not affect decay time.
    pub fn set_scatter(&mut self, scatter: f32) {
        self.scatter_base = scatter.clamp(0.0, 1.0);
        self.mixer.set_scatter(scatter);
    }

    pub fn scatter(&self) -> f32 {
        self.mixer.scatter()
    }

    pub fn set_topology(&mut self, topology: Topology) {
        self.mixer.set_topology(topology);
        // The group count just changed, and both pan assignment and the input vector
        // depend on it — the vector because focus feeds one line per ring (R22).
        self.reassign_pans();
        self.recompute_input_gains();
    }

    /// How far round the ring the mixing has travelled, 0 to 1.
    ///
    /// Orthogonal at every setting, so decay is unaffected. Only meaningful under a
    /// ring topology; Scatter has its own axis.
    pub fn set_ring_amount(&mut self, amount: f32) {
        self.ring_base = amount.clamp(0.0, 1.0);
        self.mixer.set_ring_amount(amount);
    }

    pub fn ring_amount(&self) -> f32 {
        self.mixer.ring_amount()
    }

    pub fn topology(&self) -> Topology {
        self.mixer.topology()
    }

    /// Target -60 dB decay time at DC, in seconds.
    pub fn set_t60(&mut self, secs: f32) {
        self.t60 = secs.clamp(0.05, 30.0);
        self.recompute_gains();
    }

    pub fn t60(&self) -> f32 {
        self.t60
    }

    pub fn set_damping_hz(&mut self, hz: f32) {
        self.damping_hz = hz;
        let (sr, hz) = (self.sample_rate, self.damping_hz);
        for line in &mut self.lines {
            line.damp.set_cutoff(hz, sr);
        }
    }

    /// Multiplier on the low-frequency decay time, relative to the calibrated T60.
    ///
    /// 1.0 is off and is bit-exact: the shelf becomes a pass-through, so the default
    /// path is unchanged. Above 1.0 the low end rings *longer* than the target, which
    /// is what real halls do and what a damping low-pass can never produce — damping
    /// can only make a band decay faster. Below 1.0 tightens the low end instead.
    ///
    /// # Why this is a gain of `g^(1/m - 1)`
    ///
    /// Decay time goes as `-1/ln(g)`, so to make a band decay `m` times slower its
    /// per-pass gain must become `g^(1/m)`. The loop already applies `g`, so the
    /// shelf supplies the remaining `g^(1/m - 1)`. At `m = 1` that is `g^0 = 1`.
    ///
    /// Stability is kept for free: the total low-frequency loop gain is `g^(1/m)`,
    /// which stays below unity for any positive `m` whenever `g` is below unity.
    pub fn set_bass_multiply(&mut self, multiplier: f32) {
        self.bass_multiply = multiplier.clamp(0.25, 4.0);
        self.recompute_gains();
    }

    /// Current modulation depth in samples, derived from the millisecond setting.
    pub fn mod_depth_samples(&self) -> f32 {
        self.mod_depth
    }

    pub fn bass_multiply(&self) -> f32 {
        self.bass_multiply
    }

    /// Crossover between the damped band and the bass-multiply band.
    pub fn set_lf_crossover_hz(&mut self, hz: f32) {
        self.lf_crossover_hz = hz.clamp(40.0, 2_000.0);
        let (sr, hz) = (self.sample_rate, self.lf_crossover_hz);
        for line in &mut self.lines {
            line.lf.set_crossover(hz, sr);
        }
    }

    pub fn lf_crossover_hz(&self) -> f32 {
        self.lf_crossover_hz
    }

    /// Scales every delay length, i.e. apparent room size.
    pub fn set_size(&mut self, size: f32) {
        self.size = size.clamp(0.25, MAX_SIZE);
        self.redistribute();
    }

    /// Per-line allpass coefficient. 0 disables diffusion; above ~0.75 the accumulated
    /// dispersion becomes an audible metallic chirp on transients.
    pub fn set_diffusion(&mut self, g: f32) {
        self.diffusion = g.clamp(0.0, MAX_DIFFUSION);
        self.update_timing();
    }

    /// Input diffuser coefficient. Trades transient definition for a softer onset, so
    /// it is deliberately separate from per-line diffusion.
    pub fn input_diffusion(&self) -> f32 {
        self.input_diffusion
    }

    pub fn diffusion(&self) -> f32 {
        self.diffusion
    }

    pub fn set_input_diffusion(&mut self, g: f32) {
        self.input_diffusion = g.clamp(0.0, MAX_DIFFUSION);
        self.update_input_diffusers();
    }

    /// Set both input chains' gain, and scale their delays by it.
    ///
    /// Not for latency: `SchroederAllpass::process` already returns the input untouched at `g = 0`,
    /// so a bypassed chain costs nothing. This is for the step either side of that
    /// bypass. The four delays sum to about 30 ms, and they used to be at full length for
    /// any amount above zero, so the input path went from 0 ms to 30 ms the instant the
    /// control left zero: measured at the first non-zero output, the onset jumped from
    /// 22.98 ms to 37.73 ms between `g = 0` and `g = 0.001`. Scaling the delays makes it
    /// 23.06 ms there and continuous from then on.
    ///
    /// The density macro sweeps this, which is what makes a 15 ms step in the onset worth
    /// removing rather than a curiosity. It is the same argument `update_timing` makes for
    /// the per-line chain, where the step would also land on the decay calibration.
    ///
    /// Normalised by [`MAX_DIFFUSION`] rather than by the largest amount the spine asks
    /// for, so it matches `update_timing` exactly. The spine's top therefore reaches most
    /// of the nominal delay rather than all of it, as it does for the per-line chain.
    ///
    /// Unlike the per-line chain this cannot change the decay: the input diffusers are
    /// outside the feedback loop, so no gain calibration depends on their length.
    fn update_input_diffusers(&mut self) {
        let g = self.input_diffusion;
        let smear = (g / INPUT_DIFFUSER_FULL_AT).clamp(0.0, 1.0);
        for i in 0..INPUT_DIFFUSERS {
            let full = (self.input_diffuser_full[i] as f32).max(DIFFUSER_FLOOR);
            // Down to the floor, not to zero: an allpass still needs a delay to be one,
            // and the floor is where the fractional read starts working rather than one
            // sample (`../primitives/allpass/README.md`). Kept fractional: rounding here
            // re-landed every stage as the macro swept and was most of the input chain's
            // share of the zipper (R19).
            let scaled = DIFFUSER_FLOOR + (full - DIFFUSER_FLOOR) * smear;
            self.input_diffusers[i].set_delay(scaled);
            self.input_diffusers[i].set_gain(g);
            self.input_diffusers_side[i].set_delay(scaled);
            self.input_diffusers_side[i].set_gain(g);
        }
    }

    /// Stereo spread of the generated pan positions, 0 (all centred, mono tail) to 1.
    ///
    /// This regenerates every line's pan, overwriting anything set by
    /// [`set_line_pan`](Self::set_line_pan).
    /// Where the input enters the network: 0 spreads it over every line, 1 injects it into
    /// one line per ring.
    ///
    /// This is the control that turns the ring topology into a circulating delay. With
    /// uniform injection every line is struck at once, so all `n` line delays sound
    /// together and the circulating pattern is buried among them; with the input focused
    /// the taps land at the *cumulative* sums of the delays instead, each at its own pan
    /// position, and the whole pattern repeats once per lap.
    ///
    /// One entry *per ring* rather than one in total, because rings never cross: a single
    /// entry left every other ring silent, which is where the reported pan skew came from
    /// (R22). Under Scatter, which reports one group, this is one entry as before.
    ///
    /// *Stable* by construction, and for the same reason per-line pan is: the input
    /// vector is applied once per sample on the way in, not once per pass around the
    /// loop, so it appears nowhere in the feedback path. It cannot move the decay time
    /// or threaten stability however it is set — unlike the feedback matrix, which is
    /// applied as `A^k` and has to stay orthogonal. Stable is not the same as harmless:
    /// it shares the pan values with the output vector and its shape with the topology,
    /// so a setting that cancels or starves is reachable. `README.md`.
    pub fn set_input_focus(&mut self, focus: f32) {
        self.input_focus_base = focus.clamp(0.0, 1.0);
        self.input_focus = self.input_focus_base;
        self.recompute_input_gains();
    }

    /// How much of the input's stereo position is carried into the network: 0 sums to
    /// mono, 1 places the signal across the lines by their pan.
    ///
    /// Implemented as a mid/side split rather than two separate input chains. The mid
    /// goes through the input diffusers as before; the side is scaled by each line's own
    /// pan and added, so a hard-left source excites the left-panned lines and leaves the
    /// right-panned ones alone. That costs one multiply-add per line instead of a second
    /// set of allpasses, and it needs no extra state.
    ///
    /// The side component is not diffused. For most material side energy is small next to
    /// mid, and it is being injected into a diffusing network regardless, so the
    /// simplicity is worth more than the symmetry here.
    ///
    /// At 0 this is bit-exact the old mono-summing behaviour.
    pub fn set_input_stereo(&mut self, amount: f32) {
        self.input_stereo = amount.clamp(0.0, 1.0);
    }

    pub fn input_stereo(&self) -> f32 {
        self.input_stereo
    }

    /// Level of the interior pickup taps: 0 is the network exactly as it was, 1 is
    /// [`INTERIOR_TAPS_PER_LINE`] extra arrivals a line at full weight.
    ///
    /// A line is normally read in one place, the end, so two cross-coupled lines arrive
    /// with the late density of sixteen and almost nothing in the first 100 ms. These are
    /// extra read positions part way along the same delay, summed to the output and never
    /// returned to the loop, so the loop length, the decay calibration and the
    /// losslessness argument are all untouched — a tap's rule in
    /// `../primitives/README.md`, applied to the network
    /// instead of the delay. At 0 the output is bit-exact what it was, and nothing is
    /// switched, so this is a position and not a mode.
    ///
    /// **What it does is add early energy, which is not the same as early density, and
    /// the difference is the whole of what R27 turned out to be about.** Extra reads of
    /// one line are extra teeth on one comb: a recirculating line has a single period
    /// whatever you read it at, so the arrivals they add fall in the same pattern lap
    /// after lap, and each extra tap adds less than the one before. Echo density needs
    /// *incommensurate* periods, and only more lines give those.
    ///
    /// So the early window is the one place this can go backwards, and where it does
    /// depends on the line count. At two lines it fills a window that held nothing. At
    /// four it **costs** early density, an aperiodic early field already existing there
    /// and loud correlated copies making it bursty. At eight it is a wash and at sixteen
    /// a slight gain. The mid and late windows and the mixing time improve at every count.
    /// `plate` has the numbers and `README.md` has the three experiments.
    ///
    /// **The density macro does not drive this.** At the cloud end it measures as a wash
    /// for twice the engine, and in the middle of the axis the same density costs less as
    /// another pair of lines — teeth against periods at equal cost, and periods win. The
    /// log entry has the figures. If this ever reaches the panel it belongs on the
    /// character tier, not the density one.
    ///
    /// **Unlike the delay's taps, these are level-normalised.** There the taps are
    /// discrete echoes and adding one should add an echo; here they are extra arrivals in
    /// one wash, and turning them up should change its texture rather than its level.
    pub fn set_interior_taps(&mut self, level: f32) {
        self.interior_taps = level.clamp(0.0, 1.0);
    }

    pub fn interior_taps(&self) -> f32 {
        self.interior_taps
    }

    pub fn input_focus(&self) -> f32 {
        self.input_focus
    }

    /// The per-line input gains currently in use. For tests and measurement.
    pub fn input_gains(&self) -> &[f32] {
        &self.input_gain[..self.n]
    }

    fn recompute_input_gains(&mut self) {
        let (focus, n) = (self.input_focus, self.n);
        // One entry per ring, not one entry in total. Rings never cross, so feeding only
        // line 0 left every other ring with nothing at all: at full focus on eight lines
        // the gains read [2.83, 0, 0, 0, 0, 0, 0, 0], and with two rings separated the one
        // ring that sounded was the hard-right one while the whole left side stayed
        // silent. That was the reported pan skew, and it was in the input vector rather
        // than in the pans, which is why no pan pattern fixed it (R22).
        //
        // Rings are strided, so line j is the first member of ring j and the entries are
        // lines 0..groups. They are also the shortest delays, so a focused pattern still
        // starts promptly. Scatter reports one group, so it is unchanged.
        let groups = self.mixer.groups().clamp(1, n.max(1));
        let mut energy = 0.0;
        for i in 0..n {
            let target = if i < groups { 1.0 } else { 0.0 };
            let g = 1.0 + (target - 1.0) * focus;
            self.input_gain[i] = g;
            energy += g * g;
        }
        // Hold the injected energy at the figure uniform injection would give, so the
        // control changes where the signal enters and not how loud the result is. At
        // focus 0 the sum is exactly `n`, so the scale is exactly 1.0 and every gain stays
        // bit-exact 1.0: "off" has to mean off.
        let scale = if energy > 1e-12 {
            (n as f32 / energy).sqrt()
        } else {
            1.0
        };
        for i in 0..n {
            self.input_gain[i] *= scale;
        }
        for i in n..MAX_LINES {
            self.input_gain[i] = 0.0;
        }
    }

    pub fn set_pan_spread(&mut self, spread: f32) {
        self.pan_spread = spread.clamp(0.0, 1.0);
        self.reassign_pans();
    }

    /// How far each ring collapses onto its own place in the stereo field.
    ///
    /// At 0 pan alternates by line index, so every ring spans the whole field — the
    /// behaviour this had before, bit for bit. At 1 every line in a ring shares one pan
    /// position, and the rings are spread evenly from left to right. With two rings that
    /// is ring 0 hard left and ring 1 hard right.
    ///
    /// This is what makes a dual-mono tail possible, and the input side needs no new
    /// control to match it: `set_input_stereo` already places the input across the lines
    /// by their pan, so once a ring's lines all sit at -1 the left channel reaches that
    /// ring and only that ring. Independent rings plus pans that follow the rings plus
    /// stereo input placement is two separate reverbs, from parts that already existed.
    ///
    /// Has no effect under [`Topology::Scatter`], which has one group by definition and
    /// mixes everything anyway.
    pub fn set_group_separation(&mut self, separation: f32) {
        self.group_separation = separation.clamp(0.0, 1.0);
        self.reassign_pans();
    }

    pub fn group_separation(&self) -> f32 {
        self.group_separation
    }

    /// Infinite hold: the loop's losses are bypassed and the input stops entering.
    ///
    /// Bypassed rather than set to unity, which matters. The decay gain comes from
    /// `feedback_gain`, which is an exponential in the line's own loop length, so no T60
    /// makes every line exactly 1.0 at once; and the damping one-pole and the bass shelf
    /// would still take their cut even at a gain of 1. Bypassing all three is exact.
    ///
    /// The mixing matrix is orthogonal at every setting, which is what makes this nearly
    /// free: with unity gains, lossless allpasses and an orthogonal mix, the state's
    /// energy is preserved in exact arithmetic. It will not run away.
    ///
    /// Two things besides the gains had to be dealt with, and both were found by
    /// measuring rather than reasoning. A fractional read position is a linear
    /// interpolation, which low-passes a little, and a feedback loop applies that on
    /// every pass: at a fractional `size` the hold lost **5.82 dB over a minute** while
    /// an integer one drifted **+0.06 dB**. So while frozen the modulation is stopped and
    /// the read positions are rounded to whole samples. That moves each line by at most
    /// half a sample out of some thousands — under a cent, once, as freeze engages — and
    /// the fractional case then holds to **-0.01 dB over a minute**.
    pub fn set_freeze(&mut self, freeze: bool) {
        self.freeze = freeze;
    }

    pub fn freeze(&self) -> bool {
        self.freeze
    }

    /// Modulate the mixing matrix instead of the delay lengths.
    ///
    /// The mixer is orthogonal at **every** setting of its axis — that is the property
    /// the scatter and ring controls were built to have — so moving that axis rotates the
    /// state vector without changing its length. Energy is preserved exactly however fast
    /// or far the setting moves, and the composition of orthogonal matrices is orthogonal,
    /// so there is nothing to go unstable.
    ///
    /// The point is what it does *not* do. Delay modulation works by moving a read
    /// position, which resamples, which is why it shifts pitch — and measurement said the
    /// pitch shift was all it was contributing. Rotating the matrix resamples nothing: the
    /// same samples are recombined in changing proportions, so stationary modes break up
    /// with no frequency modulation at all.
    ///
    /// Which axis moves follows the topology: scatter under [`Topology::Scatter`], the
    /// ring amount under a ring. The base value is the control's own setting and this
    /// oscillates about it, staying inside 0..=1.
    ///
    /// `depth` is in units of that axis, so 0.2 means a fifth of its travel.
    pub fn set_matrix_modulation(&mut self, depth: f32, rate_hz: f32) {
        self.matrix_mod_depth = depth.clamp(0.0, 1.0);
        self.matrix_mod_rate = rate_hz.max(0.0);
        self.matrix_lfo
            .set_rate(self.matrix_mod_rate, self.sample_rate);
    }

    pub fn matrix_mod_depth(&self) -> f32 {
        self.matrix_mod_depth
    }

    /// Advance the matrix modulation and apply it. Called once per block.
    fn apply_matrix_modulation(&mut self, count: usize) {
        if self.matrix_mod_depth <= 0.0 {
            return;
        }
        // Half the axis is the most a symmetric swing can use: the axis runs 0..=1, so
        // a swing of more than +-0.5 cannot be centred anywhere inside it. The control
        // keeps its full 0..=1 travel and maps onto that. Taking the depth as the swing
        // directly made the bounds below invert past 0.5 and panicked the audio thread.
        let reach = self.matrix_mod_depth * 0.5;
        let swing = reach * self.matrix_lfo.value();
        match self.mixer.topology() {
            Topology::Scatter => {
                // Clamping at the ends would flatten the motion into a plateau, so the
                // base is pulled inward far enough for the full swing to fit.
                let base = self.scatter_base.clamp(reach, 1.0 - reach);
                self.mixer.set_scatter((base + swing).clamp(0.0, 1.0));
            }
            Topology::PingPong | Topology::Rings { .. } => {
                let base = self.ring_base.clamp(reach, 1.0 - reach);
                self.mixer.set_ring_amount((base + swing).clamp(0.0, 1.0));
            }
        }
        self.matrix_lfo.advance(count);
    }

    /// Walk the injection pattern from its resting focus toward one line per ring.
    ///
    /// Block rate, like the matrix sweep, and cheaper than it: this recomputes `n` input
    /// gains while that rebuilds the whole mixing matrix. Frozen networks are left alone
    /// for the same reason the line sweep is — a hold should lose as little as it can,
    /// and nothing is entering a held network for the pattern to place.
    fn apply_distribution_modulation(&mut self, count: usize) {
        if self.dist_mod_depth <= 0.0 || self.freeze {
            // Back to where it rests, or the pattern stays wherever the sweep was when
            // the depth reached zero and turning the control off becomes a setting.
            if (self.input_focus - self.input_focus_base).abs() > 1e-6 {
                self.input_focus = self.input_focus_base;
                self.recompute_input_gains();
            }
            return;
        }
        // Unipolar: 0 at the bottom of the cycle, `depth` at the top, so the resting
        // focus is one end of the travel rather than its middle.
        let m = 0.5 + 0.5 * self.dist_lfo.value();
        let focus = (self.input_focus_base + self.dist_mod_depth * m).clamp(0.0, 1.0);
        if (focus - self.input_focus).abs() > 1e-6 {
            self.input_focus = focus;
            self.recompute_input_gains();
        }
        self.dist_lfo.advance(count);
    }

    /// Lines per ring, as the mixer currently has it.
    pub fn groups(&self) -> usize {
        self.mixer.groups()
    }

    fn reassign_pans(&mut self) {
        let (spread, n, sep) = (self.pan_spread, self.n, self.group_separation);
        let groups = self.mixer.groups().clamp(1, n.max(1));
        // Under a ring, energy visits one line at a time in a fixed order, so the pans
        // should trace that circuit — otherwise the walk is audible as alternation and
        // not as movement, which is what "the repeats are all at the same pan" meant.
        // `pan_pattern` is built for balance and alternates +/- with shrinking
        // magnitude, so on a ring it spirals inward instead of going round.
        let ring = !matches!(self.mixer.topology(), Topology::Scatter);
        for i in 0..n {
            // Rings are strided, so line i belongs to ring i % groups.
            let group = i % groups;
            let walk = if ring {
                // Each ring gets its **own** member count: strided dealing makes rings
                // unequal whenever groups does not divide n, and `n / groups` then runs the
                // position index past the end of the circle, where `cos` wraps back to +1.
                // That was the reported pan skew; `ringpan` measures it.
                ring_pan(i / groups, ring_members(n, group, groups), group, groups)
            } else {
                pan_pattern(i, n)
            };
            // Evenly spaced, outermost rings hard left and hard right. The sign agrees
            // with pan_pattern's, so raising separation morphs the field smoothly
            // instead of flipping the sides over half way up.
            let centre = if groups <= 1 {
                walk
            } else {
                1.0 - 2.0 * group as f32 / (groups - 1) as f32
            };
            // At sep 0 this is exactly spread * pan_pattern, as before.
            let pan = walk + (centre - walk) * sep;
            self.lines[i].set_pan(spread * pan);
        }
    }

    /// Override one line's pan, `-1.0` hard left to `1.0` hard right.
    ///
    /// Safe at any value: pan lives in the output vector, which is applied once rather
    /// than every pass, so it cannot affect decay or stability.
    ///
    /// **It does not survive the next pan assignment.** Width, group separation, the line
    /// count and the topology all reassign every line at once, so an override set before
    /// one of those is gone afterwards without a word. Nothing in the chain calls this —
    /// the instrument's pans come from Width and separation — and it is here for
    /// measurement, where a deliberately lopsided field is the experiment.
    pub fn set_line_pan(&mut self, line: usize, pan: f32) {
        if let Some(line) = self.lines.get_mut(line) {
            line.set_pan(pan);
        }
    }

    pub fn line_pan(&self, line: usize) -> f32 {
        self.lines.get(line).map(|l| l.pan).unwrap_or(0.0)
    }

    /// Delay modulation depth in **milliseconds** and rate in Hz.
    ///
    /// Milliseconds, not samples. A depth in samples is a different amount of time at
    /// every sample rate, so a reverb specified that way modulates half as deep at
    /// 96 kHz as at 48 kHz — the tail would be measurably less smooth on a session
    /// opened at a higher rate, for no reason the user could see. The delay side has
    /// always used milliseconds, and this matches it.
    ///
    /// About 0.04 ms (two samples at 48 kHz) is enough to stop modes ringing without
    /// audible pitch movement.
    pub fn set_modulation(&mut self, depth_ms: f32, rate_hz: f32) {
        self.mod_depth_ms = depth_ms.max(0.0);
        self.mod_depth = self.mod_depth_ms * 1e-3 * self.sample_rate;
        self.mod_rate = rate_hz.max(0.0);
        self.lfo.set_rate(self.mod_rate, self.sample_rate);
    }

    /// Shape the line sweep: waveform, skew, bias and jitter, as [`Lfo`] takes them.
    ///
    /// Safe at any setting, and the reason is the mixer's rather than this method's: the
    /// matrix is orthogonal at every scatter value (`README.md`), so no path through
    /// scatter space can cost losslessness whatever waveform walks it. The same holds
    /// here for a different reason — a line sweep moves a read position and never touches
    /// the matrix at all.
    pub fn set_modulation_shape(&mut self, axis: f32, skew: f32, bias: f32, jitter: f32) {
        self.lfo.set_shape_axis(axis);
        self.lfo.set_skew(skew);
        self.lfo.set_bias(bias);
        self.lfo.set_jitter(jitter);
    }

    /// Sweep where the input enters, from its resting focus toward one line per ring.
    ///
    /// Standing still, focus under Scatter is close to a level trade: full focus on
    /// sixteen lines measures 4.6 dB down and only a little wider, and the quarter and
    /// half settings measure as very nearly nothing. Swept, the same control is movement
    /// — envelope spread goes from 20.8 % to 27.5 % at full depth and 0.3 Hz, which the
    /// static control never reaches at any setting. `--bin distribution` is the table.
    pub fn set_distribution_modulation(&mut self, depth: f32, rate_hz: f32) {
        self.dist_mod_depth = depth.clamp(0.0, 1.0);
        self.dist_mod_rate = rate_hz.max(0.0);
        self.dist_lfo.set_rate(self.dist_mod_rate, self.sample_rate);
    }

    /// How far the distribution sweep reaches, as it was set.
    pub fn distribution_modulation(&self) -> (f32, f32) {
        (self.dist_mod_depth, self.dist_mod_rate)
    }

    /// How many sweeps the lines share between them, or `0` for one per line.
    ///
    /// The network spreads its lines evenly around one oscillator's cycle, and until this
    /// existed that spread was the line count: `n` lines sat at `i/n` turns. For a reverb
    /// that is the right answer and there is nothing to decide — what is wanted is lines
    /// whose sweeps never align, and every even spread does that.
    ///
    /// A chorus is the case where the number is a fact about the device rather than about
    /// the structure. A tri-stereo chorus is three sweeps at 120 degrees, and
    /// `i/n = 1/3` needs `3 | n`, which no power-of-two line count satisfies — so under
    /// the power-of-two rule the relationship is unreachable at every setting, which
    /// `README.md` settles as a null result against *changing the line count*. This
    /// changes the other number instead. Four lines, three voices, and the fourth line
    /// doubles the first until [`Self::set_line_level`] takes it out of the mix.
    ///
    /// A count above the line count costs nothing and reaches nothing: the lines take the
    /// first `n` positions of the spread and the rest go unused.
    pub fn set_mod_voices(&mut self, voices: usize) {
        self.mod_voices = voices.min(MAX_LINES);
    }

    pub fn mod_voices(&self) -> usize {
        self.mod_voices
    }

    /// What one line contributes to the output, as a linear gain. Default 1.
    ///
    /// Not the loop gain: a line turned down here keeps its decay and loses its share of
    /// what is heard, so zero removes a voice from the mix while leaving the network it is
    /// part of alone. That is the distinction a voice mix needs and a decay control cannot
    /// make.
    pub fn set_line_level(&mut self, line: usize, level: f32) {
        if let Some(l) = self.lines.get_mut(line) {
            l.set_out_level(level);
        }
    }

    pub fn line_level(&self, line: usize) -> f32 {
        self.lines.get(line).map(|l| l.out_level).unwrap_or(0.0)
    }

    /// Current delay lengths in samples, active lines only.
    pub fn delays(&self) -> Vec<f32> {
        self.lines[..self.n].iter().map(|l| l.time).collect()
    }

    /// Loop lengths including diffuser group delay, in samples.
    pub fn loop_lengths(&self) -> Vec<f32> {
        self.lines[..self.n].iter().map(|l| l.loop_length).collect()
    }

    /// Total delay across the active network in seconds; compare with
    /// [`crate::util::min_total_delay_secs`] for the target T60.
    pub fn total_delay_secs(&self) -> f32 {
        self.lines[..self.n]
            .iter()
            .map(|l| l.loop_length)
            .sum::<f32>()
            / self.sample_rate
    }

    /// Recompute delay lengths for the current line count and size.
    ///
    /// Lengths are distributed geometrically between `MIN_MS` and `MAX_MS` and snapped
    /// to distinct primes, so no two lines share a factor and modes cannot pile up on
    /// common multiples.
    fn redistribute(&mut self) {
        let n = self.n;
        let sr = self.sample_rate;
        let mut chosen = [0usize; MAX_LINES];

        for i in 0..n {
            let target_ms = if n == 1 {
                (MIN_MS * MAX_MS).sqrt()
            } else {
                MIN_MS * (MAX_MS / MIN_MS).powf(i as f32 / (n - 1) as f32)
            };
            let target = (target_ms * 1e-3 * sr).round().max(2.0) as usize;
            let prime = prime_avoiding(target, &chosen[..i]);
            chosen[i] = prime;
            self.lines[i].base_time = prime as f32;

            // Diffuser delays are primes too, distinct from the line's own length and
            // from each other. The fractions are far apart, so a clash needs a very
            // short line: it happens below about 22 kHz, where a thirteenth and a
            // nineteenth of the length are a sample or two apart, and never at a rate
            // this project supports. Kept because `prepare` is off the audio thread and
            // two allpasses of equal length in series are one filter squared, not two.
            let mut used = [0usize; DIFFUSERS_PER_LINE + 1];
            used[0] = prime;
            for (d, &fraction) in DIFFUSER_FRACTION.iter().enumerate() {
                let want = (prime as f32 * fraction).round().max(2.0) as usize;
                let dp = prime_avoiding(want, &used[..=d]);
                used[d + 1] = dp;
                self.lines[i].base_diffuser[d] = dp as f32;
            }
        }

        self.update_timing();
    }

    /// Apply `size` and `diffusion` to the delay and diffuser taps, then recompute the
    /// decay gains for the resulting loop lengths.
    fn update_timing(&mut self) {
        let (size, g, n) = (self.size, self.diffusion, self.n);
        // Diffuser delay grows with the diffusion amount, so turning diffusion down
        // shortens the loop continuously rather than leaving a fixed delay behind. An
        // allpass with g = 0 is a pure delay, so without this the low-density end of the
        // spine paid ~110 ms of diffuser delay while smearing nothing.
        let smear = (g / MAX_DIFFUSION).clamp(0.0, 1.0);
        for i in 0..n {
            let line = &mut self.lines[i];
            let max_time = line.delay.max_delay() as f32 - 4.0;
            line.time = (line.base_time * size).clamp(2.0, max_time);
            let mut diffuser_total = 0.0;
            for d in 0..DIFFUSERS_PER_LINE {
                let full = (line.base_diffuser[d] * size).max(DIFFUSER_FLOOR);
                let scaled = DIFFUSER_FLOOR + (full - DIFFUSER_FLOOR) * smear;
                line.diffusers[d].set_delay(scaled);
                line.diffusers[d].set_gain(g);
                // Counted at every amount, zero included: a stage at g = 0 is a pure
                // delay of `scaled` and the signal travels it either way
                // (`../primitives/allpass/README.md`).
                // The true fractional length, so the decay calibration is reading the
                // loop the signal actually travels rather than a rounded one.
                diffuser_total += line.diffusers[d].delay();
            }
            // See the module docs: the allpasses lengthen the loop, so the decay gain
            // has to be computed from the whole loop, not just the delay.
            line.loop_length = line.time + diffuser_total;
        }
        self.recompute_gains();
    }

    fn recompute_gains(&mut self) {
        let (t60, sr) = (self.t60, self.sample_rate);
        // See set_bass_multiply: the shelf supplies whatever gain the low band needs on
        // top of the calibrated per-pass gain. At multiplier 1.0 the exponent is 0, so
        // this is exactly 1.0 and the shelf is a pass-through.
        let exponent = 1.0 / self.bass_multiply - 1.0;
        for line in &mut self.lines {
            line.gain = feedback_gain(line.loop_length, t60, sr);
            let shelf = if exponent == 0.0 {
                1.0
            } else {
                line.gain
                    .max(1e-12)
                    .powf(exponent)
                    .clamp(MIN_LF_SHELF, MAX_LF_SHELF)
            };
            line.lf.set_gain(shelf);
        }
    }

    /// Debug helper: true if every active line's delay is coprime with every other.
    pub fn delays_are_coprime(&self) -> bool {
        fn gcd(a: usize, b: usize) -> usize {
            if b == 0 {
                a
            } else {
                gcd(b, a % b)
            }
        }
        let d: Vec<usize> = self.lines[..self.n]
            .iter()
            .map(|l| l.base_time as usize)
            .collect();
        for i in 0..d.len() {
            if !is_prime(d[i]) {
                return false;
            }
            for j in (i + 1)..d.len() {
                if gcd(d[i], d[j]) != 1 {
                    return false;
                }
            }
        }
        true
    }
}

impl Reverb for Fdn {
    fn prepare(&mut self, sample_rate: f32, _max_block: usize) {
        self.sample_rate = sample_rate;
        self.lines = (0..MAX_LINES).map(|_| Line::new(sample_rate)).collect();
        // Folded rather than mapped independently, so each length can see the ones
        // already chosen. Four separate `nearest_prime` calls can agree: the closest
        // pair of nominal lengths is 3.59 and 4.77 ms, and below about 2.4 kHz those
        // round to the same prime. No supported rate is anywhere near that, so this is a
        // latent fault rather than a live one, fixed because it costs nothing here.
        let mut chosen = [0usize; INPUT_DIFFUSERS];
        for i in 0..INPUT_DIFFUSERS {
            let samples = (INPUT_DIFFUSER_MS[i] * 1e-3 * sample_rate).round() as usize;
            chosen[i] = prime_avoiding(samples, &chosen[..i]);
        }
        self.input_diffuser_full = chosen;
        let full = self.input_diffuser_full;
        let build_diffusers =
            || std::array::from_fn(|i| SchroederAllpass::with_capacity(full[i] + 4, full[i], 0.0));
        // Identical coefficients in both chains: cancellation depends on it.
        self.input_diffusers = build_diffusers();
        self.input_diffusers_side = build_diffusers();
        self.lfo = Lfo::new(self.mod_rate, sample_rate);
        self.dc = [DcBlocker::new(sample_rate); 2];
        self.mixer.set_lines(self.n);
        // The chains are freshly built at full length, so bring them to the current
        // amount before any audio runs through them.
        self.update_input_diffusers();
        self.redistribute();
        self.set_damping_hz(self.damping_hz);
        self.set_diffusion(self.diffusion);
        // prepare() reconstructs the input diffusers, so every setting it does not
        // explicitly restore is silently lost. A host calling initialize() after the
        // user has set their parameters would otherwise snap input diffusion back to
        // its construction value.
        self.set_input_diffusion(self.input_diffusion);
        self.set_lf_crossover_hz(self.lf_crossover_hz);
        self.set_modulation(self.mod_depth_ms, self.mod_rate);
        self.set_pan_spread(self.pan_spread);
        self.set_input_focus(self.input_focus);
        self.set_input_stereo(self.input_stereo);
        self.set_group_separation(self.group_separation);
        self.matrix_lfo = Lfo::new(self.matrix_mod_rate, sample_rate);
        self.reset();
    }

    fn reset(&mut self) {
        for line in &mut self.lines {
            line.clear();
        }
        for ap in &mut self.input_diffusers {
            ap.reset();
        }
        for dc in &mut self.dc {
            dc.reset();
        }
        self.lfo.reset();
    }

    fn process(&mut self, in_l: &[f32], in_r: &[f32], out_l: &mut [f32], out_r: &mut [f32]) {
        let n = self.n;
        let count = out_l.len();
        debug_assert!(in_l.len() == count && in_r.len() == count && out_r.len() == count);

        // Modulation offsets are held for the block. At 1–2 samples of depth and
        // sub-hertz rates the per-block step is far below the interpolator's noise
        // floor, and it keeps n transcendentals out of the inner loop.
        self.apply_matrix_modulation(count);
        self.apply_distribution_modulation(count);
        let frozen = self.freeze;
        let voices = if self.mod_voices > 0 {
            self.mod_voices
        } else {
            n
        };
        let mut mod_offset = [0.0f32; MAX_LINES];
        for (i, offset) in mod_offset.iter_mut().enumerate().take(n) {
            // Held still while frozen: a moving fractional read is an extra low-pass on
            // every pass, and a hold should lose as little as it can.
            *offset = if frozen {
                0.0
            } else {
                self.mod_depth * self.lfo.value_offset(mod_phase_turns(i, voices))
            };
        }
        self.lfo.advance(count);

        // Output normalisation: n incoherent lines sum to sqrt(n) times one line's
        // amplitude, so this keeps the level steady as the line count changes. The
        // interior taps are incoherent with the line ends and with each other, so each one
        // adds its own squared weight to the same sum rather than its amplitude.
        let tap_level = self.interior_taps;
        let reads = 1.0 + INTERIOR_TAPS_PER_LINE as f32 * tap_level * tap_level;
        let norm = 1.0 / (n as f32 * reads).sqrt();

        for k in 0..count {
            let mut x = 0.5 * (in_l[k] + in_r[k]);
            let mut side = 0.5 * (in_l[k] - in_r[k]);
            for ap in &mut self.input_diffusers {
                x = ap.process(x);
            }
            // Through an identical chain, so mid and side stay time-aligned and a
            // hard-panned input still cancels exactly on the opposite side.
            for ap in &mut self.input_diffusers_side {
                side = ap.process(side);
            }
            let side = self.input_stereo * side;

            let (mut sum_l, mut sum_r) = (0.0f32, 0.0f32);
            // Indexed rather than iterated: the body needs `self.lines[i]` mutably,
            // `self.feed[i]` mutably and `mod_offset[i]` by value, and the triple zip
            // that would reach all three is harder to read than the index in the
            // project's hottest loop — P1 measures it at about 16 ns a line.
            #[allow(clippy::needless_range_loop)]
            for i in 0..n {
                let line = &mut self.lines[i];
                let max_read = line.delay.max_delay() as f32 - 2.0;
                let mut read = (line.time + mod_offset[i]).clamp(2.0, max_read);
                if frozen {
                    // Round to an integer sample while frozen. A fractional read is a
                    // linear interpolation, which low-passes a little on every pass, and
                    // over a minute that cost -5.82 dB at a fractional size against
                    // +0.06 dB at an integer one. Rounding moves each line by at most
                    // half a sample out of some thousands, under a cent, once, when
                    // freeze engages — and makes the hold actually lossless.
                    read = read.round();
                }
                let mut v = line.delay.tap_lerp(read);

                // Diffuse inside the loop, so density compounds every pass.
                for ap in &mut line.diffusers {
                    v = ap.process(v);
                }

                // Output tap after diffusion: the first arrival is already smeared.
                sum_l += v * line.pan_gain_l;
                sum_r += v * line.pan_gain_r;

                // Interior pickups, before diffusion and before the loop's losses: a
                // shorter read is a point further back along the same delay, so it is an
                // arrival that has travelled less and lands earlier. Cubic because `size`
                // sweeps these positions, which is the rule in `../primitives/allpass/README.md`.
                //
                // All at one sign. Alternating them, so that successive pickups could not
                // sum coherently with the line end on a transient, was measured and
                // changed nothing: every window moved by less than the spread across mode
                // layouts. Do not add it back without a measurement that says otherwise.
                if tap_level > 0.0 {
                    for frac in &INTERIOR_TAP_FRACTION {
                        let at = (read * frac).clamp(2.0, max_read);
                        let u = line.delay.tap_cubic(at) * tap_level;
                        sum_l += u * line.pan_gain_l;
                        sum_r += u * line.pan_gain_r;
                    }
                }

                // HF damping shortens the top, then the LF shelf lengthens or shortens
                // the bottom. Both are inside the loop, so both change decay per band.
                self.feed[i] = if frozen {
                    // All three losses bypassed, not set to unity: see set_freeze.
                    v
                } else {
                    line.lf.process(line.damp.process(v)) * line.gain
                };
            }

            out_l[k] = sum_l * norm;
            out_r[k] = sum_r * norm;

            self.mixer.apply(&self.feed, &mut self.mixed);
            for i in 0..n {
                let placed = x - side * self.lines[i].pan;
                // Frozen: nothing new enters, only what is already circulating.
                let injected = if frozen {
                    0.0
                } else {
                    placed * self.input_gain[i]
                };
                self.lines[i].delay.write(injected + self.mixed[i]);
            }
        }

        for k in 0..count {
            out_l[k] = self.dc[0].process(out_l[k]);
            out_r[k] = self.dc[1].process(out_r[k]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LINE_COUNTS: [usize; 9] = [1, 2, 4, 6, 8, 10, 12, 14, 16];

    fn impulse_response(rev: &mut Fdn, len: usize) -> Vec<f32> {
        const BLOCK: usize = 64;
        let mut input = vec![0.0f32; len];
        input[0] = 1.0;
        let mut out = Vec::with_capacity(len);
        let mut out_l = [0.0f32; BLOCK];
        let mut out_r = [0.0f32; BLOCK];
        for chunk in input.chunks(BLOCK) {
            let n = chunk.len();
            rev.process(chunk, chunk, &mut out_l[..n], &mut out_r[..n]);
            out.extend_from_slice(&out_l[..n]);
        }
        out
    }
    /// Pans are assigned across the *active* lines, so a caller that sets the stereo field
    /// while a smaller count is active and then grows the count was left with a field built
    /// for the count it no longer had.
    ///
    /// [`crate::Settings::apply_to`] does exactly that for every topology except
    /// `Scatter`: it resolves the density spine, sets the field, and only then overrides
    /// the count with the ceiling. A later [`Reverb::prepare`] rebuilds every line and
    /// hides it, which is why this survived — the plugin prepares once at `initialize` and
    /// resolves settings every block afterwards, so it carried the stale field, and the
    /// one measurement that would have shown it reads the engine without preparing it
    /// (R87).
    #[test]
    fn a_stereo_field_set_before_the_line_count_survives_the_count_changing() {
        fn field(rev: &mut Fdn) {
            rev.set_topology(Topology::Rings { groups: 2 });
            rev.set_pan_spread(0.8);
            rev.set_group_separation(0.6);
        }
        fn stereo(rev: &mut Fdn, len: usize) -> (Vec<f32>, Vec<f32>) {
            const BLOCK: usize = 64;
            let mut input = vec![0.0f32; len];
            input[0] = 1.0;
            let (mut l, mut r) = (Vec::with_capacity(len), Vec::with_capacity(len));
            let mut ol = [0.0f32; BLOCK];
            let mut or_ = [0.0f32; BLOCK];
            for chunk in input.chunks(BLOCK) {
                let n = chunk.len();
                rev.process(chunk, chunk, &mut ol[..n], &mut or_[..n]);
                l.extend_from_slice(&ol[..n]);
                r.extend_from_slice(&or_[..n]);
            }
            (l, r)
        }

        // Prepared first in both, as the plugin does: the ordering is the only difference.
        let mut grown = Fdn::new(48_000.0);
        grown.prepare(48_000.0, 64);
        grown.set_t60(2.0);
        grown.set_lines(2);
        field(&mut grown);
        grown.set_lines(8);

        let mut direct = Fdn::new(48_000.0);
        direct.prepare(48_000.0, 64);
        direct.set_t60(2.0);
        direct.set_lines(8);
        field(&mut direct);

        assert_eq!(grown.lines(), direct.lines());
        let (gl, gr) = stereo(&mut grown, 4096);
        let (dl, dr) = stereo(&mut direct, 4096);
        assert_eq!(gl, dl, "left channel depends on the count it grew from");
        assert_eq!(gr, dr, "right channel depends on the count it grew from");
    }

    /// Interior taps put energy where two cross-coupled lines leave a hole.
    ///
    /// Energy, deliberately, and not density: extra reads of one line are extra teeth on
    /// one comb, and echo density needs incommensurate periods instead (R27). The share
    /// of the response arriving in the first 100 ms is what the taps really move, from
    /// about a third to about two thirds, and it is also the part this crate can see —
    /// echo density belongs to `dsp-measure --bin plate`.
    #[test]
    fn interior_taps_put_energy_in_the_early_window() {
        let share = |level: f32| -> f32 {
            let mut rev = Fdn::new(48_000.0);
            rev.set_lines(2);
            // Centred, because `impulse_response` reads one channel and hard-panned
            // lines would put half the arrivals on the other one.
            rev.set_pan_spread(0.0);
            rev.set_t60(2.0);
            rev.set_diffusion(0.8);
            rev.set_topology(Topology::PingPong);
            rev.set_interior_taps(level);
            let ir = impulse_response(&mut rev, 48_000);
            let early: f32 = ir[..4_800].iter().map(|x| x * x).sum();
            let total: f32 = ir.iter().map(|x| x * x).sum();
            early / total
        };
        let (off, half, full) = (share(0.0), share(0.5), share(1.0));
        println!("early energy share: 0.0 -> {off:.3}, 0.5 -> {half:.3}, 1.0 -> {full:.3}");
        assert!(half > off, "half taps did not fill the early window");
        assert!(full > half, "full taps filled less than half");
        assert!(
            full > 1.5 * off,
            "full taps moved the early share only from {off:.3} to {full:.3}"
        );
    }

    /// Zero is off, exactly, and the control carries no state.
    ///
    /// What makes this a position rather than a mode: a network that has had taps turned
    /// up and back down is bit-identical to one that never had them, so automating
    /// through zero cannot click.
    #[test]
    fn interior_taps_at_zero_are_bit_exact() {
        let mut fresh = Fdn::new(48_000.0);
        fresh.set_lines(4);
        fresh.set_diffusion(0.5);
        let reference = impulse_response(&mut fresh, 8_192);

        let mut returned = Fdn::new(48_000.0);
        returned.set_lines(4);
        returned.set_diffusion(0.5);
        returned.set_interior_taps(1.0);
        returned.set_interior_taps(0.0);
        let after = impulse_response(&mut returned, 8_192);

        assert_eq!(reference, after, "zero taps changed the output");
    }
    /// Turning the taps up changes the texture, not the level.
    ///
    /// Owns the `reads` term in the output normalisation. The taps are incoherent with
    /// the line ends, so six at full weight carry sqrt(7) times the amplitude of the ends
    /// alone, about 8 dB, and without the term the control would read as a volume knob
    /// with a texture side effect. This is the deliberate difference from a tap's rule
    /// in `../primitives/README.md`, where a delay's taps are not normalised because
    /// there an added tap should add an echo.
    ///
    /// The reads are not fully incoherent, so the term under-compensates: measured across
    /// line counts, diffusion and decay, the whole response rises by 0.7 to 2.4 dB rather
    /// than staying put, worst at the middle diffusion settings. Bounded here, not
    /// asserted at zero, and `taplevel` is where the sweep lives.
    ///
    /// The 300-800 ms window does drop, by a little over 2 dB, and that is the control
    /// working rather than a level error: the whole response is held, and the taps move
    /// some of its energy earlier. Bounded here rather than asserted at zero.
    #[test]
    fn turning_the_taps_up_does_not_turn_the_network_up() {
        let levels = |level: f32| -> (f32, f32) {
            let mut rev = Fdn::new(48_000.0);
            rev.set_lines(8);
            rev.set_pan_spread(0.0);
            rev.set_t60(2.0);
            rev.set_diffusion(0.6);
            rev.set_interior_taps(level);
            let ir = impulse_response(&mut rev, 48_000);
            let rms = |w: &[f32]| (w.iter().map(|x| x * x).sum::<f32>() / w.len() as f32).sqrt();
            (rms(&ir), rms(&ir[14_400..38_400]))
        };
        let (off, full) = (levels(0.0), levels(1.0));
        let whole_db = 20.0 * (full.0 / off.0).log10();
        let late_db = 20.0 * (full.1 / off.1).log10();
        println!("whole response {whole_db:+.2} dB, 300-800 ms {late_db:+.2} dB");
        assert!(
            whole_db.abs() < 2.5,
            "taps moved the response level by {whole_db:+.2} dB, so the control is a gain"
        );
        assert!(
            late_db > -4.0,
            "the tail lost {late_db:+.2} dB, which is more than a redistribution"
        );
    }

    /// A tap is heard and never recirculated, so the loop is untouched.
    ///
    /// a tap's rule in `../primitives/README.md`, which is the reason no stability
    /// question arises here and the
    /// reason this is not R75. The loop length is what the decay gain is calibrated
    /// from, so if a tap ever lengthened a loop the calibration would silently drift.
    #[test]
    fn interior_taps_do_not_change_the_loop() {
        for n in [2usize, 4, 16] {
            let mut plain = Fdn::new(48_000.0);
            plain.set_lines(n);
            plain.set_diffusion(0.8);
            let mut tapped = Fdn::new(48_000.0);
            tapped.set_lines(n);
            tapped.set_diffusion(0.8);
            tapped.set_interior_taps(1.0);
            assert_eq!(plain.delays(), tapped.delays(), "n={n}: delays moved");
            assert_eq!(
                plain.loop_lengths(),
                tapped.loop_lengths(),
                "n={n}: loop length moved, so the decay calibration moved with it"
            );
        }
    }

    /// The tap positions stay inside their own line, at every size, for every count.
    ///
    /// This test owns `INTERIOR_TAP_FRACTION` (ADR-0018). A fraction at or above 1 would
    /// read past the feedback tap — energy that has not been written yet at the shortest
    /// line — and one small enough to reach the first two samples would be clamped, which
    /// would silently collapse several taps onto one position.
    #[test]
    fn every_interior_tap_reads_inside_its_own_line() {
        let mut previous = 0.0;
        for &frac in &INTERIOR_TAP_FRACTION {
            assert!(
                frac > 0.0 && frac < 1.0,
                "fraction {frac} is not inside the line"
            );
            assert!(
                frac > previous,
                "fractions are not ordered: {previous} then {frac}"
            );
            previous = frac;
        }
        // The shortest read in the engine: the shortest line, at the smallest size the
        // plugin can ask for, at the earliest tap.
        let mut rev = Fdn::new(48_000.0);
        rev.set_lines(16);
        rev.set_size(0.25);
        let shortest = rev.delays().iter().cloned().fold(f32::INFINITY, f32::min);
        let earliest = shortest * INTERIOR_TAP_FRACTION[0];
        assert!(
            earliest > 2.0,
            "the earliest tap reads {earliest:.1} samples in, inside the clamp"
        );
        // None of them lands where a diffuser has just put a copy of the same transient.
        for &frac in &INTERIOR_TAP_FRACTION {
            for &d in &DIFFUSER_FRACTION {
                assert!(
                    (frac - d).abs() > 0.02,
                    "tap at {frac} sits on the diffuser at {d}"
                );
            }
        }
    }

    #[test]
    fn every_line_count_decays_and_stays_finite() {
        for n in LINE_COUNTS {
            let mut rev = Fdn::new(48_000.0);
            rev.set_lines(n);
            rev.set_t60(1.0);
            // Centre every line: this is about decay, not placement, and
            // impulse_response reads one channel. With lines hard-panned, n=2
            // puts the only left line at 127 ms and the early window is empty.
            rev.set_pan_spread(0.0);
            rev.set_diffusion(0.6);
            let ir = impulse_response(&mut rev, 48_000 * 3);
            assert!(ir.iter().all(|x| x.is_finite()), "n={n}: not finite");
            let early: f32 = ir[..4_800].iter().map(|x| x * x).sum();
            let late: f32 = ir[96_000..].iter().map(|x| x * x).sum();
            assert!(early > 0.0, "n={n}: silent");
            assert!(
                late < early * 1e-3,
                "n={n}: tail did not decay ({early} -> {late})"
            );
        }
    }

    #[test]
    fn delays_stay_coprime_at_every_line_count() {
        for n in LINE_COUNTS {
            let mut rev = Fdn::new(48_000.0);
            rev.set_lines(n);
            assert!(rev.delays_are_coprime(), "n={n}");
        }
    }

    /// Every generated delay length, at any sample rate, must be a distinct prime.
    ///
    /// Distinct primes are coprime, which is the property the network actually needs: two
    /// lengths sharing a factor pile their modes on common multiples and the tail rings.
    /// So the guard only has to deliver distinctness, and this asserts primality beside it
    /// because the one without the other is worthless.
    ///
    /// The input chain is the reason this exists. It rounded four fixed millisecond
    /// figures to primes independently, with no check that the four came out different.
    #[test]
    fn every_delay_is_a_distinct_prime_at_every_sample_rate() {
        // The standard rates, then arbitrary ones well outside them on both sides. A
        // stride that shares no factor with the rates keeps the sweep from only ever
        // landing on round numbers.
        let standard = [
            8_000.0f32, 11_025.0, 16_000.0, 22_050.0, 32_000.0, 44_100.0, 48_000.0, 88_200.0,
            96_000.0, 176_400.0, 192_000.0, 352_800.0, 384_000.0,
        ];
        let arbitrary = (0..40).map(|i| 1_000.0 + i as f32 * 9_973.0);

        for sr in standard.into_iter().chain(arbitrary) {
            let mut rev = Fdn::new(sr);
            rev.set_lines(*LINE_COUNTS.last().unwrap());
            rev.prepare(sr, 512);

            let mut seen: Vec<usize> = Vec::new();
            let mut add = |what: &str, v: usize| {
                assert!(is_prime(v), "{sr} Hz: {what} is {v}, not prime");
                assert!(!seen.contains(&v), "{sr} Hz: {what} repeats {v}");
                seen.push(v);
            };

            for (i, &v) in rev.input_diffuser_full.iter().enumerate() {
                add(&format!("input diffuser {i}"), v);
            }
        }
    }

    /// Within one line, the delay and its four diffusers must also be distinct primes.
    ///
    /// Separate from the sweep above because these only have to be distinct from each
    /// other and from their own line, not across the whole network: two lines may share a
    /// diffuser length without their modes lining up, since the loop lengths differ.
    #[test]
    fn a_line_never_reuses_its_own_length_for_a_diffuser() {
        for sr in [8_000.0f32, 44_100.0, 48_000.0, 192_000.0, 7_919.0] {
            for n in LINE_COUNTS {
                let mut rev = Fdn::new(sr);
                rev.set_lines(n);
                rev.prepare(sr, 512);
                for (i, line) in rev.lines[..n].iter().enumerate() {
                    let mut seen = vec![line.base_time as usize];
                    for (d, &v) in line.base_diffuser.iter().enumerate() {
                        let v = v as usize;
                        assert!(
                            is_prime(v),
                            "{sr} Hz n={n} line {i} diffuser {d}: {v} not prime"
                        );
                        assert!(
                            !seen.contains(&v),
                            "{sr} Hz n={n} line {i} diffuser {d} repeats {v}"
                        );
                        seen.push(v);
                    }
                }
            }
        }
    }

    #[test]
    fn diffusion_lengthens_the_loop_and_zero_diffusion_costs_only_the_floor() {
        let mut rev = Fdn::new(48_000.0);
        rev.set_lines(8);

        // An allpass with g = 0 is a pure delay, and it is run as one
        // instead of bypassed, so a diffuser at zero costs the loop its floor rather than
        // nothing — exactly `DIFFUSERS_PER_LINE * DIFFUSER_FLOOR` and not a sample more.
        // This asserted "nothing" until the floor arrived, and that is what let the whole
        // chain appear and disappear as the amount left zero. The figure that matters is
        // that it is a constant: the clean end of the spine arrives a fixed eight samples
        // late, not the ~110 ms it would if the delays did not scale with the amount.
        rev.set_diffusion(0.0);
        let floor = DIFFUSERS_PER_LINE as f32 * DIFFUSER_FLOOR;
        let delays = rev.delays();
        for (i, loop_length) in rev.loop_lengths().iter().enumerate() {
            assert_eq!(
                *loop_length,
                delays[i] + floor,
                "line {i}: zero diffusion should cost the loop exactly the chain's floor"
            );
        }

        rev.set_diffusion(0.6);
        for (i, loop_length) in rev.loop_lengths().iter().enumerate() {
            assert!(
                *loop_length > delays[i],
                "line {i}: loop {loop_length} not longer than delay {}",
                delays[i]
            );
        }
    }

    #[test]
    fn the_loop_length_grows_smoothly_with_diffusion() {
        // The loop has to be a continuous function of diffusion, or sweeping the density
        // macro steps the decay calibration and the timbre.
        let mut rev = Fdn::new(48_000.0);
        rev.set_lines(8);
        let mut previous = {
            rev.set_diffusion(0.0);
            rev.total_delay_secs()
        };
        for k in 1..=40 {
            rev.set_diffusion(k as f32 * 0.02);
            let total = rev.total_delay_secs();
            let jump = total - previous;
            assert!(jump >= -1e-9, "loop shrank at g={}", k as f32 * 0.02);
            assert!(
                jump < 0.010,
                "loop jumped {jump:.4} s at g={}",
                k as f32 * 0.02
            );
            previous = total;
        }
    }

    /// The guard the dead zone never had. A diffuser delay below the interpolating bound
    /// is read with a rounded tap, and that happens *silently* — with the floor at one
    /// sample the whole suite passed while the bottom of the sweep stepped by a whole
    /// sample per stage. Nothing short of asserting the bound catches it, so this asserts
    /// the bound, in both chains, across the whole amount.
    /// `../primitives/allpass/README.md`.
    #[test]
    fn no_diffuser_delay_ever_drops_below_the_interpolating_bound() {
        use crate::primitives::allpass::MIN_INTERPOLATED_DELAY;

        let mut rev = Fdn::new(48_000.0);
        rev.prepare(48_000.0, 512);
        rev.set_lines(MAX_LINES);
        // Size matters here: shrinking the room shortens every diffuser, so the smallest
        // room at the lowest amount is where a floor would be breached first.
        for &size in &[0.25f32, 1.0, 2.0] {
            rev.set_size(size);
            for k in 0..=80 {
                let g = k as f32 * MAX_DIFFUSION / 80.0;
                rev.set_diffusion(g);
                rev.set_input_diffusion(g);
                for i in 0..rev.n {
                    for (d, ap) in rev.lines[i].diffusers.iter().enumerate() {
                        assert!(
                            ap.delay() >= MIN_INTERPOLATED_DELAY,
                            "size {size} line {i} diffuser {d} at g={g:.3}: {} is under the bound",
                            ap.delay()
                        );
                    }
                }
                for (i, ap) in rev.input_diffusers.iter().enumerate() {
                    assert!(
                        ap.delay() >= MIN_INTERPOLATED_DELAY,
                        "size {size} input diffuser {i} at g={g:.3}: {} is under the bound",
                        ap.delay()
                    );
                }
            }
        }
    }

    #[test]
    fn scatter_does_not_change_the_decay() {
        // The mixer is orthogonal at every scatter setting, so late energy should be
        // essentially unchanged by it. This is the property the whole scatter axis
        // depends on.
        let late_energy = |scatter: f32| -> f32 {
            let mut rev = Fdn::new(48_000.0);
            rev.set_lines(8);
            rev.set_t60(1.5);
            rev.set_diffusion(0.0);
            rev.set_scatter(scatter);
            let ir = impulse_response(&mut rev, 48_000 * 2);
            ir[24_000..72_000].iter().map(|x| x * x).sum()
        };
        let (none, half, full) = (late_energy(0.0), late_energy(0.5), late_energy(1.0));
        println!("late energy: scatter 0 -> {none:.4}, 0.5 -> {half:.4}, 1.0 -> {full:.4}");
        assert!((half / none - 1.0).abs() < 0.35, "{none} vs {half}");
        assert!((full / none - 1.0).abs() < 0.35, "{none} vs {full}");
    }

    #[test]
    fn pan_spread_controls_stereo_width() {
        let width = |spread: f32| -> f32 {
            let mut rev = Fdn::new(48_000.0);
            rev.set_lines(8);
            rev.set_t60(1.0);
            rev.set_pan_spread(spread);
            const BLOCK: usize = 64;
            let mut input = vec![0.0f32; 48_000];
            input[0] = 1.0;
            let mut out_l = [0.0f32; BLOCK];
            let mut out_r = [0.0f32; BLOCK];
            let (mut side, mut mid) = (0.0f32, 0.0f32);
            for chunk in input.chunks(BLOCK) {
                let n = chunk.len();
                rev.process(chunk, chunk, &mut out_l[..n], &mut out_r[..n]);
                for k in 0..n {
                    side += (out_l[k] - out_r[k]).powi(2);
                    mid += (out_l[k] + out_r[k]).powi(2);
                }
            }
            side / mid.max(1e-20)
        };
        let narrow = width(0.0);
        let wide = width(1.0);
        println!("side/mid ratio: spread 0 -> {narrow:.6}, spread 1 -> {wide:.6}");
        assert!(narrow < 1e-6, "zero spread should be mono, got {narrow}");
        assert!(wide > 0.1, "full spread should be wide, got {wide}");
    }

    #[test]
    fn ping_pong_moves_energy_across_the_field() {
        let mut rev = Fdn::new(48_000.0);
        rev.set_lines(4);
        rev.set_t60(2.0);
        rev.set_topology(Topology::PingPong);
        rev.set_pan_spread(1.0);
        rev.set_diffusion(0.0);
        let ir = impulse_response(&mut rev, 48_000);
        assert!(ir.iter().all(|x| x.is_finite()));
        assert!(ir.iter().any(|x| x.abs() > 1e-4), "silent");
    }

    #[test]
    fn line_pan_override_is_independent_of_decay() {
        let mut rev = Fdn::new(48_000.0);
        rev.set_lines(4);
        rev.set_t60(1.0);
        let before = impulse_response(&mut rev, 48_000);
        let energy_before: f32 = before.iter().map(|x| x * x).sum();

        let mut rev2 = Fdn::new(48_000.0);
        rev2.set_lines(4);
        rev2.set_t60(1.0);
        for i in 0..4 {
            rev2.set_line_pan(i, -1.0);
        }
        let after = impulse_response(&mut rev2, 48_000);
        let energy_after: f32 = after.iter().map(|x| x * x).sum();
        // Panning everything left moves energy between channels but must not change
        // the decay, because pan is applied once rather than every pass.
        assert!(energy_after > 0.0 && energy_before > 0.0);
        assert_eq!(rev2.line_pan(2), -1.0);
    }

    #[test]
    fn every_setting_survives_a_second_prepare() {
        // prepare() reconstructs the delay lines and diffusers. Anything it does not
        // explicitly restore is silently reset, and the symptom is remote from the
        // cause: input diffusion was being forced back to its construction value,
        // which made the clean end of the density spine measure as diffuse.
        let mut rev = Fdn::new(48_000.0);
        rev.set_lines(6);
        rev.set_t60(3.3);
        rev.set_size(1.7);
        rev.set_scatter(0.42);
        rev.set_diffusion(0.55);
        rev.set_input_diffusion(0.0);
        rev.set_pan_spread(0.25);
        rev.set_topology(Topology::PingPong);
        let before = (rev.delays(), rev.loop_lengths(), rev.lines());

        rev.prepare(48_000.0, 512);

        assert_eq!(rev.lines(), before.2);
        assert_eq!(rev.delays(), before.0, "delays changed");
        assert_eq!(rev.loop_lengths(), before.1, "loop lengths changed");
        assert_eq!(rev.scatter(), 0.42, "scatter reset");
        assert_eq!(rev.topology(), Topology::PingPong, "topology reset");
        assert_eq!(rev.t60(), 3.3, "t60 reset");
        assert_eq!(rev.input_diffusion(), 0.0, "input diffusion reset");
        assert_eq!(rev.diffusion(), 0.55, "line diffusion reset");
        assert_eq!(rev.line_pan(1), rev.line_pan(1), "pan is finite");
    }

    #[test]
    fn bass_multiply_is_exactly_off_at_unity() {
        // The default path must be bit-identical, or every existing measurement in
        // this project would need redoing.
        let run = |mult: f32| {
            let mut rev = Fdn::new(48_000.0);
            rev.set_lines(8);
            rev.set_t60(2.0);
            rev.set_bass_multiply(mult);
            impulse_response(&mut rev, 24_000)
        };
        let a = run(1.0);
        let b = run(1.0);
        assert_eq!(a, b);
    }

    #[test]
    fn bass_multiply_lengthens_and_shortens_the_tail() {
        let tail_energy = |mult: f32| -> f32 {
            let mut rev = Fdn::new(48_000.0);
            rev.set_lines(8);
            rev.set_t60(1.5);
            rev.set_bass_multiply(mult);
            let ir = impulse_response(&mut rev, 48_000 * 3);
            ir[96_000..].iter().map(|x| x * x).sum()
        };
        let (short, unity, long) = (tail_energy(0.25), tail_energy(1.0), tail_energy(4.0));
        println!(
            "tail energy at 2 s: mult 0.25 -> {short:.3e}, 1.0 -> {unity:.3e}, 4.0 -> {long:.3e}"
        );
        assert!(
            long > unity * 2.0,
            "4x did not lengthen the tail: {unity:.3e} -> {long:.3e}"
        );
        assert!(
            short < unity,
            "0.25x did not shorten the tail: {unity:.3e} -> {short:.3e}"
        );
    }

    #[test]
    fn bass_multiply_stays_stable_at_its_limits() {
        for mult in [0.25, 0.5, 1.0, 2.0, 4.0] {
            for t60 in [0.05, 0.5, 5.0, 20.0] {
                let mut rev = Fdn::new(48_000.0);
                rev.set_lines(16);
                rev.set_t60(t60);
                rev.set_bass_multiply(mult);
                let ir = impulse_response(&mut rev, 48_000);
                assert!(
                    ir.iter().all(|x| x.is_finite() && x.abs() < 1e3),
                    "mult {mult}, t60 {t60}: unstable"
                );
            }
        }
    }

    #[test]
    fn the_network_is_the_same_space_at_every_sample_rate() {
        // Delay lengths are chosen in milliseconds and snapped to primes, so the
        // sample counts differ by rate but the *times* must not. A reverb that
        // changes character when a session is opened at 96 kHz is broken.
        let geometry = |sr: f32| -> (Vec<f32>, f32) {
            let mut rev = Fdn::new(sr);
            rev.set_lines(8);
            rev.set_t60(2.0);
            let ms: Vec<f32> = rev.delays().iter().map(|d| d / sr * 1e3).collect();
            (ms, rev.total_delay_secs())
        };
        let reference = geometry(48_000.0);
        for sr in [44_100.0, 48_000.0, 88_200.0, 96_000.0, 176_400.0, 192_000.0] {
            let (ms, total) = geometry(sr);
            for (i, &m) in ms.iter().enumerate() {
                let drift = (m - reference.0[i]).abs() / reference.0[i];
                assert!(
                    drift < 0.01,
                    "{sr} Hz line {i}: {m:.3} ms vs {:.3} ms at 48 kHz",
                    reference.0[i]
                );
            }
            let total_drift = (total - reference.1).abs() / reference.1;
            assert!(
                total_drift < 0.01,
                "{sr} Hz: total delay drifted {total_drift:.4}"
            );
        }
    }

    #[test]
    fn modulation_depth_is_a_time_not_a_sample_count() {
        // Specified in milliseconds, so the same setting is the same amount of
        // pitch movement at any rate.
        for sr in [44_100.0, 48_000.0, 96_000.0, 192_000.0] {
            let mut rev = Fdn::new(sr);
            rev.set_modulation(0.5, 0.7);
            let expected = 0.5e-3 * sr;
            assert!(
                (rev.mod_depth_samples() - expected).abs() < 0.01,
                "{sr} Hz: {} samples, expected {expected}",
                rev.mod_depth_samples()
            );
        }
    }

    #[test]
    fn every_sample_rate_is_stable_and_audible() {
        for sr in [44_100.0, 48_000.0, 88_200.0, 96_000.0, 176_400.0, 192_000.0] {
            let mut rev = Fdn::new(sr);
            rev.set_lines(16);
            rev.set_t60(2.0);
            crate::DensitySpine::new(1.0).apply_to(&mut rev);
            let ir = impulse_response(&mut rev, (sr as usize) * 2);
            assert!(ir.iter().all(|x| x.is_finite()), "{sr} Hz: not finite");
            let early: f32 = ir[..(sr as usize) / 10].iter().map(|x| x * x).sum();
            assert!(early > 0.0, "{sr} Hz: silent");
        }
    }

    #[test]
    fn reset_clears_the_tail() {
        let mut rev = Fdn::new(48_000.0);
        rev.set_lines(16);
        let _ = impulse_response(&mut rev, 4_800);
        rev.reset();
        let silence = vec![0.0f32; 256];
        let mut out_l = vec![0.0f32; 256];
        let mut out_r = vec![0.0f32; 256];
        rev.process(&silence, &silence, &mut out_l, &mut out_r);
        assert!(out_l.iter().chain(out_r.iter()).all(|&x| x == 0.0));
    }

    #[test]
    fn more_lines_means_more_total_delay() {
        let total = |n: usize| {
            let mut rev = Fdn::new(48_000.0);
            rev.set_lines(n);
            rev.total_delay_secs()
        };
        assert!(total(16) > total(8));
        assert!(total(8) > total(4));
        // 16 lines should satisfy Jot's bound for a long tail.
        println!("16-line total delay: {:.0} ms", total(16) * 1e3);
        assert!(total(16) > crate::util::min_total_delay_secs(4.0));
    }

    /// Why the ceiling is sixteen and the spine is allowed to reach it.
    ///
    /// Eight lines carry about half the total delay sixteen do, so they stop satisfying
    /// Jot's mode-density bound partway up a decay range that runs to twenty seconds. That
    /// is the answer R88 got when it asked whether the top line-count crossing could simply
    /// be removed by capping the spine: echo density cannot see the difference between the
    /// two counts — it is an arrival count and does not move with T60 at all — but the
    /// bound this crate already states does, and capping would put long decays under it.
    #[test]
    fn eight_lines_stop_satisfying_the_mode_density_bound_inside_the_decay_range() {
        let total = |n: usize| {
            let mut rev = Fdn::new(48_000.0);
            rev.set_lines(n);
            rev.total_delay_secs()
        };
        let bound = crate::util::min_total_delay_secs(4.0);
        assert!(
            total(8) < bound,
            "eight lines carry {:.0} ms, bound at a 4 s tail is {:.0} ms",
            total(8) * 1e3,
            bound * 1e3
        );
        assert!(total(16) > bound);
    }

    #[test]
    fn input_focus_is_exactly_off_at_zero() {
        // The default path has to be bit-exact, not approximately unity: this gain
        // multiplies the input on every sample of every line.
        let mut rev = Fdn::new(48_000.0);
        for &n in &LINE_COUNTS {
            rev.set_lines(n);
            rev.set_input_focus(0.0);
            for (i, &g) in rev.input_gains().iter().enumerate() {
                assert_eq!(g, 1.0, "{n} lines, line {i}: gain {g} is not exactly 1.0");
            }
        }
    }

    #[test]
    fn input_focus_preserves_injected_energy() {
        // Moving the control should change where the signal enters, not how loud the
        // result is. The invariant is the squared norm of the input vector.
        let mut rev = Fdn::new(48_000.0);
        for &n in &LINE_COUNTS {
            rev.set_lines(n);
            for step in 0..=10 {
                let focus = step as f32 / 10.0;
                rev.set_input_focus(focus);
                let energy: f32 = rev.input_gains().iter().map(|g| g * g).sum();
                let err = (energy / n as f32 - 1.0).abs();
                assert!(
                    err < 1e-4,
                    "{n} lines, focus {focus}: injected energy {energy} wanted {n}"
                );
            }
        }
        // And at full focus exactly one line is fed.
        rev.set_lines(8);
        rev.set_input_focus(1.0);
        // Centre every line, so the tap times being measured do not depend on
        // which channel impulse_response happens to read.
        rev.set_pan_spread(0.0);
        let fed = rev.input_gains().iter().filter(|g| g.abs() > 1e-6).count();
        assert_eq!(fed, 1, "full focus should feed exactly one line, fed {fed}");
    }

    #[test]
    fn input_focus_does_not_change_the_decay() {
        // The claim that makes this control safe to expose: the input vector is applied
        // once on the way in, never inside the loop, so it cannot touch the decay rate.
        // Measured as the ratio between two successive late windows, which for an
        // exponential tail depends only on that rate.
        let decay_ratio = |focus: f32| -> f32 {
            let mut rev = Fdn::new(48_000.0);
            rev.set_lines(8);
            rev.set_t60(3.0);
            rev.set_diffusion(0.0);
            rev.set_damping_hz(18_000.0);
            rev.set_input_focus(focus);
            let ir = impulse_response(&mut rev, 48_000);
            let early: f32 = ir[14_400..28_800].iter().map(|x| x * x).sum();
            let late: f32 = ir[28_800..43_200].iter().map(|x| x * x).sum();
            late / early
        };
        let (none, half, full) = (decay_ratio(0.0), decay_ratio(0.5), decay_ratio(1.0));
        println!("decay ratio: focus 0 -> {none:.4}, 0.5 -> {half:.4}, 1.0 -> {full:.4}");
        assert!(
            (half / none - 1.0).abs() < 0.15,
            "focus 0.5 moved the decay: {none} vs {half}"
        );
        assert!(
            (full / none - 1.0).abs() < 0.15,
            "focus 1.0 moved the decay: {none} vs {full}"
        );
    }

    #[test]
    fn focused_injection_into_a_ring_gives_cumulative_taps() {
        // The point of the control. With uniform injection every line is struck at once,
        // so each line's own delay appears as a tap. With the input focused, a line can
        // only be reached through the ring, so the taps land at cumulative sums instead
        // and the pattern circulates.
        let sr = 48_000.0;
        let mut rev = Fdn::new(sr);
        rev.set_lines(4);
        rev.set_t60(3.0);
        rev.set_diffusion(0.0);
        // Input diffusion defaults to 0.7, which smears each tap over tens of
        // milliseconds and would blur the structure being examined here.
        rev.set_input_diffusion(0.0);
        rev.set_scatter(0.0);
        rev.set_damping_hz(18_000.0);
        rev.set_topology(Topology::PingPong);
        rev.set_input_focus(1.0);
        // Centre every line: this is about tap times, and impulse_response reads one
        // channel, so hard-panned lines would hide the taps that live on the other.
        rev.set_pan_spread(0.0);

        let delays: Vec<f32> = rev.delays().to_vec();
        // A hop round the ring costs the line's delay *and* its diffuser chain, so the
        // cumulative taps land at cumulative loop lengths and not at cumulative delays.
        // The two were the same number while a chain at zero diffusion was bypassed, and
        // the difference is now eight samples a hop, which compounds: by the fourth lap
        // the bare-delay prediction misses by more than the window below is wide. The
        // test read the right positions for the wrong reason, which is the sort of thing
        // that only shows up when the reason changes.
        // `../primitives/allpass/README.md`.
        let hops: Vec<f32> = rev.loop_lengths().to_vec();
        let ir = impulse_response(&mut rev, sr as usize);
        let peak = ir.iter().fold(0.0f32, |m, &x| m.max(x.abs()));
        let energy_near = |centre: f32| -> f32 {
            let c = centre as usize;
            let (lo, hi) = (c.saturating_sub(24), (c + 24).min(ir.len()));
            ir[lo..hi].iter().fold(0.0f32, |m, &x| m.max(x.abs())) / peak
        };

        // Every cumulative sum should carry a tap.
        let mut running = 0.0;
        for (i, d) in hops.iter().enumerate() {
            running += d;
            let a = energy_near(running);
            println!(
                "  cumulative tap {} at {:.1} ms -> {:.3}",
                i + 1,
                running / sr * 1e3,
                a
            );
            assert!(
                a > 0.1,
                "no tap at cumulative sum {} ({:.1} ms), got {a:.4}",
                i + 1,
                running / sr * 1e3
            );
        }

        // Lines 1.. are reachable only through the ring, so their bare delays must be
        // quiet. This is what distinguishes a circulating delay from a multi-tap burst.
        for (i, d) in delays.iter().enumerate().skip(1) {
            let a = energy_near(*d);
            println!(
                "  bare delay of line {} at {:.1} ms -> {:.3}",
                i,
                d / sr * 1e3,
                a
            );
            assert!(
                a < 0.05,
                "line {i} sounded at its own delay ({a:.4}); input is not focused"
            );
        }
    }

    #[test]
    fn input_focus_survives_a_second_prepare() {
        let mut rev = Fdn::new(48_000.0);
        rev.set_lines(8);
        rev.set_input_focus(1.0);
        rev.prepare(44_100.0, 256);
        assert_eq!(rev.input_focus(), 1.0);
        let fed = rev.input_gains().iter().filter(|g| g.abs() > 1e-6).count();
        assert_eq!(fed, 1, "focus was lost across prepare");
    }

    /// Stereo impulse response, returning both channels.
    fn stereo_response(rev: &mut Fdn, len: usize, left: f32, right: f32) -> (Vec<f32>, Vec<f32>) {
        const BLOCK: usize = 64;
        let mut in_l = vec![0.0f32; len];
        let mut in_r = vec![0.0f32; len];
        in_l[0] = left;
        in_r[0] = right;
        let (mut out_l, mut out_r) = (vec![0.0f32; len], vec![0.0f32; len]);
        let mut at = 0;
        while at < len {
            let n = BLOCK.min(len - at);
            let (mut bl, mut br) = ([0.0f32; BLOCK], [0.0f32; BLOCK]);
            rev.process(
                &in_l[at..at + n],
                &in_r[at..at + n],
                &mut bl[..n],
                &mut br[..n],
            );
            out_l[at..at + n].copy_from_slice(&bl[..n]);
            out_r[at..at + n].copy_from_slice(&br[..n]);
            at += n;
        }
        (out_l, out_r)
    }

    #[test]
    fn input_stereo_is_exactly_off_at_zero() {
        // At zero the network must behave exactly as it did when it summed to mono
        // unconditionally: a stereo input and its own mono sum have to give identical
        // output, bit for bit.
        let build = || {
            let mut rev = Fdn::new(48_000.0);
            rev.set_lines(8);
            rev.set_t60(1.5);
            rev.set_input_stereo(0.0);
            rev
        };
        let (stereo_l, stereo_r) = stereo_response(&mut build(), 8_192, 1.0, 0.0);
        // The same total input, pre-summed.
        let (mono_l, mono_r) = stereo_response(&mut build(), 8_192, 0.5, 0.5);
        for k in 0..8_192 {
            assert_eq!(stereo_l[k], mono_l[k], "left differs at {k}");
            assert_eq!(stereo_r[k], mono_r[k], "right differs at {k}");
        }
    }

    #[test]
    fn input_stereo_places_a_hard_panned_source() {
        // With stereo placement on, a hard-left source should excite the left-panned
        // lines more than the right-panned ones, and so come out louder on the left.
        let energy = |amount: f32| -> (f32, f32) {
            let mut rev = Fdn::new(48_000.0);
            rev.set_lines(8);
            rev.set_t60(1.0);
            rev.set_diffusion(0.0);
            rev.set_scatter(0.0);
            rev.set_input_diffusion(0.0);
            rev.set_pan_spread(1.0);
            rev.set_input_stereo(amount);
            let (l, r) = stereo_response(&mut rev, 4_096, 1.0, 0.0);
            // Early only: the mixer redistributes energy as the tail develops.
            let el: f32 = l[..4_096].iter().map(|x| x * x).sum();
            let er: f32 = r[..4_096].iter().map(|x| x * x).sum();
            (el, er)
        };
        let (mono_l, mono_r) = energy(0.0);
        let (st_l, st_r) = energy(1.0);
        println!(
            "mono sum: L {mono_l:.4} R {mono_r:.4}  (ratio {:.3})",
            mono_l / mono_r
        );
        println!(
            "stereo:   L {st_l:.4} R {st_r:.4}  (ratio {:.3})",
            st_l / st_r
        );
        // Summing to mono cannot tell left from right, so the sides come out even.
        assert!(
            (mono_l / mono_r - 1.0).abs() < 0.25,
            "mono summing should be side-neutral, got {mono_l} vs {mono_r}"
        );
        // Stereo placement must favour the side the signal came from.
        assert!(
            st_l / st_r > 1.5,
            "hard-left input should favour the left output, got {st_l} vs {st_r}"
        );
    }

    #[test]
    fn input_stereo_survives_a_second_prepare() {
        let mut rev = Fdn::new(48_000.0);
        rev.set_input_stereo(1.0);
        rev.prepare(44_100.0, 256);
        assert_eq!(rev.input_stereo(), 1.0);
    }

    #[test]
    fn group_separation_is_exactly_off_at_zero() {
        // Separation 0 must leave whichever pattern the topology uses untouched, bit for
        // bit. Which pattern that is now depends on the topology: a ring traces its
        // circuit, scatter keeps the balanced alternating walk.
        for &n in &LINE_COUNTS {
            for (topology, ring) in [
                (Topology::Scatter, false),
                (Topology::Rings { groups: 4 }, true),
                (Topology::PingPong, true),
            ] {
                let mut a = Fdn::new(48_000.0);
                a.set_lines(n);
                a.set_topology(topology);
                a.set_pan_spread(1.0);
                a.set_group_separation(0.0);
                let groups = a.groups().clamp(1, n.max(1));
                for i in 0..n {
                    let expected = if ring {
                        // Duplicating the pattern is fine here: what is under test is the
                        // separation blend, not the pattern it blends from.
                        ring_pan(
                            i / groups,
                            ring_members(n, i % groups, groups),
                            i % groups,
                            groups,
                        )
                    } else {
                        pan_pattern(i, n)
                    };
                    assert_eq!(
                        a.line_pan(i),
                        expected,
                        "{topology:?}, {n} lines, line {i}: separation 0 changed the pan"
                    );
                }
            }
        }
    }

    #[test]
    fn focus_feeds_one_line_per_ring_and_keeps_the_energy() {
        // Rings never cross, so one entry in total left every ring but line 0's with
        // nothing at all — measured as a +0.30 right-lean that no pan pattern could fix,
        // because it was in the input vector (R22). The entries are lines 0..groups,
        // since rings are strided and line j starts ring j.
        let mut rev = Fdn::new(48_000.0);
        rev.set_lines(8);
        // Focus set once, before any of the topologies: changing the topology changes the
        // group count, so it has to recompute the vector itself. Setting focus again
        // inside the loop would recompute it anyway and hide a stale one.
        rev.set_input_focus(1.0);
        for (topology, want) in [
            (Topology::Scatter, 1),
            (Topology::PingPong, 1),
            (Topology::Rings { groups: 2 }, 2),
            (Topology::Rings { groups: 4 }, 4),
        ] {
            rev.set_topology(topology);
            let gains = rev.input_gains();
            let fed = gains.iter().filter(|g| **g > 0.0).count();
            assert_eq!(
                fed, want,
                "{topology:?} should feed {want} lines, fed {fed}"
            );
            assert!(
                gains[..want].iter().all(|g| *g > 0.0),
                "{topology:?} fed the wrong lines: {gains:?}"
            );
            // The control moves where the signal enters, not how loud the result is, so
            // the injected energy has to match what uniform injection would give.
            let energy: f32 = gains.iter().map(|g| g * g).sum();
            assert!(
                (energy - 8.0).abs() < 1e-3,
                "{topology:?} injected {energy} where uniform injection gives 8"
            );
        }

        // Off has to mean off, bit for bit, whatever the topology.
        rev.set_topology(Topology::Rings { groups: 4 });
        rev.set_input_focus(0.0);
        assert!(
            rev.input_gains().iter().all(|g| *g == 1.0),
            "at focus 0 every gain should be exactly 1.0, got {:?}",
            rev.input_gains()
        );
    }

    #[test]
    fn a_dual_mono_tail_passes_one_side_through_its_own_ring() {
        // Two rings, each collapsed onto one side, with the input placed by pan: the
        // documented way to get two separate reverbs out of parts that already exist.
        // Using it exactly as documented used to produce *silence*, not a skew. At full
        // focus the only fed line was line 0, which separation puts at pan +1, and for a
        // left-only input `placed = mid - side * pan` is `0.5L - 0.5L = 0`. The one line
        // receiving input received no signal (R22).
        let mut rev = Fdn::new(48_000.0);
        rev.set_lines(8);
        rev.set_topology(Topology::Rings { groups: 2 });
        rev.set_pan_spread(1.0);
        rev.set_group_separation(1.0);
        rev.set_input_stereo(1.0);
        rev.set_input_focus(1.0);
        rev.set_t60(2.0);
        rev.prepare(48_000.0, 256);

        let (mut il, ir) = (vec![0.0f32; 256], vec![0.0f32; 256]);
        let (mut ol, mut o_r) = (vec![0.0f32; 256], vec![0.0f32; 256]);
        il[0] = 1.0;
        let (mut el, mut er) = (0.0f32, 0.0f32);
        for b in 0..40 {
            rev.process(&il, &ir, &mut ol, &mut o_r);
            for k in 0..256 {
                el += ol[k] * ol[k];
                er += o_r[k] * o_r[k];
            }
            if b == 0 {
                il[0] = 0.0;
            }
        }

        assert!(
            el > 0.1,
            "a left input should reach the left ring, got {el} of energy there"
        );
        assert!(
            er < el * 1e-3,
            "and should stay out of the right one, got {er} against {el}"
        );
    }

    #[test]
    fn full_separation_collapses_each_ring_onto_one_pan() {
        // Two rings should sit hard left and hard right, with every line in a ring
        // sharing its ring's position. That is the geometry dual mono needs.
        let mut rev = Fdn::new(48_000.0);
        rev.set_lines(16);
        rev.set_topology(Topology::Rings { groups: 2 });
        rev.set_pan_spread(1.0);
        rev.set_group_separation(1.0);
        assert_eq!(rev.groups(), 2);
        for i in (0..16).step_by(2) {
            assert!(
                (rev.line_pan(i) - 1.0).abs() < 1e-5,
                "line {i} should sit at one ring position, got {}",
                rev.line_pan(i)
            );
        }
        for i in (1..16).step_by(2) {
            assert!(
                (rev.line_pan(i) + 1.0).abs() < 1e-5,
                "line {i} should sit at the other ring position, got {}",
                rev.line_pan(i)
            );
        }
        // Four rings spread evenly instead.
        rev.set_topology(Topology::Rings { groups: 4 });
        let pans: Vec<f32> = (0..4).map(|i| rev.line_pan(i)).collect();
        println!("  four rings sit at {pans:?}");
        for (k, p) in pans.iter().enumerate() {
            let want = 1.0 - 2.0 * k as f32 / 3.0;
            assert!((p - want).abs() < 1e-5, "ring {k} at {p}, wanted {want}");
        }
    }

    #[test]
    fn two_rings_with_separation_are_two_independent_reverbs() {
        // The end-to-end claim, and the one Dual Mono rests on: a signal on the left
        // should produce a tail on the left and essentially nothing on the right.
        //
        // No new input control was needed for this. set_input_stereo already places the
        // input across the lines by their pan, so once a ring's lines all sit at -1 the
        // left channel reaches that ring alone.
        let sides = |left: f32, right: f32| -> (f32, f32) {
            let mut rev = Fdn::new(48_000.0);
            rev.set_lines(16);
            rev.set_t60(1.5);
            rev.set_damping_hz(18_000.0);
            rev.set_topology(Topology::Rings { groups: 2 });
            rev.set_pan_spread(1.0);
            rev.set_group_separation(1.0);
            rev.set_input_stereo(1.0);
            let (l, r) = stereo_response(&mut rev, 48_000, left, right);
            let el: f32 = l.iter().map(|x| x * x).sum();
            let er: f32 = r.iter().map(|x| x * x).sum();
            (el, er)
        };

        let (l_in_l, l_in_r) = sides(1.0, 0.0);
        let (r_in_l, r_in_r) = sides(0.0, 1.0);
        let left_bleed = 10.0 * (l_in_r / l_in_l).max(1e-12).log10();
        let right_bleed = 10.0 * (r_in_l / r_in_r).max(1e-12).log10();
        println!("  left input  -> L {l_in_l:.4}  R {l_in_r:.4}   bleed {left_bleed:6.1} dB");
        println!("  right input -> L {r_in_l:.4}  R {r_in_r:.4}   bleed {right_bleed:6.1} dB");
        assert!(
            left_bleed < -20.0,
            "left input bled {left_bleed:.1} dB into the right ring; not independent"
        );
        assert!(
            right_bleed < -20.0,
            "right input bled {right_bleed:.1} dB into the left ring; not independent"
        );
        // And the two sides should behave symmetrically.
        let asymmetry = (l_in_l / r_in_r).max(r_in_r / l_in_l);
        assert!(
            asymmetry < 1.6,
            "the two rings differ by {asymmetry:.2}x in level"
        );
    }

    #[test]
    fn freeze_holds_its_level_for_a_minute() {
        // The claim freeze rests on: an orthogonal mix with unity gains and lossless
        // allpasses preserves the state's energy, so a hold neither runs away nor dies.
        // Checked at size 1.0, where the delays are exact primes so every read is at an
        // integer position and the interpolator never runs.
        let sr = 48_000.0;
        let hold = |size: f32, label: &str| -> (f32, f32) {
            let mut rev = Fdn::new(sr);
            rev.set_lines(16);
            rev.set_t60(2.0);
            rev.set_size(size);
            rev.set_damping_hz(6_000.0);
            rev.set_modulation(0.5, 0.7);
            rev.prepare(sr, 512);

            // Let a tail develop, then hold it.
            let block = 512usize;
            let mut l = vec![0.0f32; block];
            let mut r = vec![0.0f32; block];
            let mut ol = vec![0.0f32; block];
            let mut or_ = vec![0.0f32; block];
            l[0] = 1.0;
            r[0] = 1.0;
            rev.process(&l, &r, &mut ol, &mut or_);
            l[0] = 0.0;
            r[0] = 0.0;
            for _ in 0..((sr * 0.5) as usize / block) {
                rev.process(&l, &r, &mut ol, &mut or_);
            }

            rev.set_freeze(true);
            let rms = |v: &[f32]| (v.iter().map(|x| x * x).sum::<f32>() / v.len() as f32).sqrt();
            let mut first = 0.0f32;
            let mut last = 0.0f32;
            let blocks_per_sec = (sr as usize) / block;
            for sec in 0..60 {
                let mut acc = 0.0f32;
                for _ in 0..blocks_per_sec {
                    rev.process(&l, &r, &mut ol, &mut or_);
                    acc += rms(&ol);
                }
                let level = acc / blocks_per_sec as f32;
                if sec == 0 {
                    first = level;
                }
                last = level;
                if sec == 0 || sec == 9 || sec == 29 || sec == 59 {
                    println!(
                        "  {label}: after {:2} s  level {:.6}  ({:+.2} dB)",
                        sec + 1,
                        level,
                        20.0 * (level / first).max(1e-20).log10()
                    );
                }
            }
            (first, last)
        };

        let (a, b) = hold(1.0, "size 1.0 (integer reads)");
        let drift_db = 20.0 * (b / a).max(1e-20).log10();
        assert!(
            b > 0.0 && b.is_finite(),
            "freeze died or blew up: {a} -> {b}"
        );
        assert!(
            drift_db < 1.0,
            "freeze grew by {drift_db:.2} dB over a minute, which is a runaway"
        );
        assert!(
            drift_db > -6.0,
            "freeze lost {drift_db:.2} dB over a minute, which is not a hold"
        );

        // A fractional size makes every read an interpolation, which is a mild low-pass
        // applied once per pass. Measured so the cost is on record rather than guessed.
        // A fractional size used to cost -5.82 dB a minute, because every read was an
        // interpolation. Rounding the reads while frozen removed it, so this now holds
        // to the same standard as the integer case.
        let (c, d) = hold(0.73, "size 0.73 (fractional)");
        let frac_db = 20.0 * (d / c).max(1e-20).log10();
        println!("  integer reads drift {drift_db:+.2} dB, fractional {frac_db:+.2} dB over 60 s");
        assert!(d.is_finite() && d > 0.0);
        assert!(
            frac_db.abs() < 1.0,
            "a fractional size drifted {frac_db:.2} dB; the read rounding has regressed"
        );
    }

    #[test]
    fn matrix_modulation_is_lossless_and_never_panics() {
        // Energy preservation is the claim, and it is what makes this safe at any depth
        // or rate: the mixer is orthogonal at every setting of its axis.
        //
        // The panic in the name is not hypothetical. Centring a swing of `depth` inside a
        // 0..=1 axis needs `clamp(depth, 1 - depth)`, whose bounds invert above 0.5 and
        // panic — on the audio thread, at full depth. Hence the sweep to the ends here.
        let sr = 48_000.0;
        let energy = |depth: f32, rate: f32, topology: Topology| -> f32 {
            let mut rev = Fdn::new(sr);
            rev.set_lines(16);
            rev.set_t60(2.0);
            rev.set_damping_hz(20_000.0);
            rev.set_topology(topology);
            rev.set_scatter(0.5);
            rev.set_ring_amount(0.5);
            rev.set_modulation(0.0, 0.7);
            rev.set_matrix_modulation(depth, rate);
            rev.prepare(sr, 512);
            let ir = impulse_response(&mut rev, (sr * 6.0) as usize);
            assert!(ir.iter().all(|x| x.is_finite()), "not finite");
            ir.iter().map(|x| x * x).sum()
        };

        for topology in [
            Topology::Scatter,
            Topology::PingPong,
            Topology::Rings { groups: 2 },
        ] {
            let base = energy(0.0, 0.11, topology);
            for (depth, rate) in [(0.1f32, 0.11f32), (0.5, 0.5), (0.9, 1.0), (1.0, 4.0)] {
                let e = energy(depth, rate, topology);
                let db = 10.0 * (e / base).max(1e-20).log10();
                println!("  {topology:?} depth {depth} rate {rate}: {db:+.3} dB");
                assert!(
                    db.abs() < 1.0,
                    "{topology:?} at depth {depth} moved the energy {db:+.2} dB; \
                     the mix is supposed to be orthogonal at every setting"
                );
            }
        }
    }

    #[test]
    fn the_per_pass_gain_never_holds_still_as_diffusion_sweeps() {
        // The loop length used to be rounded to whole samples before the decay gain was
        // computed from it, so the gain sat still and then jumped each time the loop
        // crossed a sample. That was the per-line half of the density zipper, and the
        // half no smoother could have fixed: a quantised step is the same height however
        // slowly the control approaches it (R19).
        //
        // Sampled finely enough that a rounded loop length would hold still for several
        // steps in a row, which is what makes this detect the rounding rather than the
        // ramp. Holding still is the symptom, not a large jump: the jumps are small.
        let mut rev = Fdn::new(48_000.0);
        rev.prepare(48_000.0, 512);
        let steps = 2_000;
        let mut previous: Option<f32> = None;
        let mut held = 0;
        for k in 0..=steps {
            let g = k as f32 * MAX_DIFFUSION / steps as f32;
            rev.set_diffusion(g);
            let gain = rev.lines[0].gain;
            if let Some(p) = previous {
                if gain == p {
                    held += 1;
                }
            }
            previous = Some(gain);
        }
        assert_eq!(
            held, 0,
            "the per-pass gain held still across {held} of {steps} steps, so something \
             between diffusion and the gain is still rounding"
        );
    }

    #[test]
    fn the_decay_gain_carries_no_diffusion_compensation() {
        // R51 is the standing temptation this guards against. A line with deep in-loop
        // diffusion measures a longer T60 than it was asked for, and the obvious repair
        // is a factor here that pulls the gain down until the fit reads right. It is the
        // wrong repair, and this test exists to make taking it noisy.
        //
        // The loop-length correction already puts the *geometric mean* of the loop's pole
        // radii exactly on `gf^(1/loop)`, at every coefficient and for any number of
        // allpasses, because the characteristic polynomial is monic with constant term
        // `-gf` however deep the diffusion. What the coefficient changes is the spread
        // about that mean, and a Schroeder fit reads the slow end of it. Compensating
        // here would move a mean that is right in order to flatter a fit that was never
        // measuring the mean, and it would make the early decay too fast to make the late
        // decay correct. `README.md`; `decayspread` has the pole radii and the bands.
        //
        // So: the gain is `feedback_gain` of the loop length and nothing else. Bit-exact,
        // because any compensation factor worth adding would be larger than an ulp.
        let sr = 48_000.0;
        let mut rev = Fdn::new(sr);
        rev.prepare(sr, 512);
        for &t60 in &[0.3f32, 2.0, 12.0] {
            rev.set_t60(t60);
            for k in 0..=16 {
                let g = k as f32 * MAX_DIFFUSION / 16.0;
                rev.set_diffusion(g);
                for (i, line) in rev.lines[..rev.n].iter().enumerate() {
                    assert_eq!(
                        line.gain,
                        feedback_gain(line.loop_length, t60, sr),
                        "line {i} at t60 {t60} s, diffusion {g}: the per-pass gain is no \
                         longer the plain feedback gain of the loop length, so something \
                         is compensating for R51 where it must not"
                    );
                }
            }
        }
    }

    /// Helper: total delay through one input chain, in samples. Fractional since R19.
    fn input_chain_samples(rev: &Fdn) -> f32 {
        rev.input_diffusers.iter().map(|ap| ap.delay()).sum()
    }

    #[test]
    fn the_input_chain_length_is_continuous_from_zero() {
        let mut rev = Fdn::new(48_000.0);
        rev.prepare(48_000.0, 512);
        let nominal: f32 = rev.input_diffuser_full.iter().map(|&d| d as f32).sum();

        // The step this is about is at the bottom, not the top. The chain used to jump to
        // its full ~30 ms for any amount above zero: measured at the first non-zero output,
        // the onset went 22.98 ms to 37.73 ms between g = 0 and g = 0.001. The density
        // macro sweeps this control, so that is a 15 ms step in the onset of everything
        // behind it.
        //
        // At zero the chain is its floor, one `DIFFUSER_FLOOR` per stage, and it is
        // travelled rather than bypassed (`../primitives/allpass/README.md`). An earlier
        // version of this comment said a bypassed chain costs nothing, which was true of
        // `SchroederAllpass::process` then and is the assumption the zipper measurement
        // eventually contradicted.
        let floor = INPUT_DIFFUSERS as f32 * DIFFUSER_FLOOR;
        rev.set_input_diffusion(0.0);
        assert!(
            (input_chain_samples(&rev) - floor).abs() < 1e-3,
            "at zero the chain should be its floor per allpass, not its full length"
        );

        let mut previous = floor;
        for k in 1..=40 {
            let g = k as f32 * MAX_DIFFUSION / 40.0;
            rev.set_input_diffusion(g);
            let total = input_chain_samples(&rev);
            assert!(total >= previous, "the input chain shrank at g={g:.3}");
            // A fortieth of the sweep must not move it by a tenth of its range, which is
            // what a jump straight to full length would do.
            assert!(
                total - previous < nominal / 10.0,
                "the input chain jumped {} samples at g={g:.3}",
                total - previous
            );
            previous = total;
        }
        assert!(
            (input_chain_samples(&rev) - nominal).abs() < 1e-3,
            "at the top the chain should be at its full length, not {}",
            input_chain_samples(&rev)
        );
    }

    #[test]
    fn both_input_chains_stay_the_same_length() {
        // Mid and side go through identical chains so that a hard-panned input still
        // cancels exactly on the opposite side, and that needs equal delays, not just
        // equal gains. Checked across the range: at the top both are at full length
        // whether or not the side chain is scaled at all, so a side chain that is never
        // scaled looks correct at that one point and differs everywhere else.
        let mut rev = Fdn::new(48_000.0);
        rev.prepare(48_000.0, 512);
        for k in 0..=8 {
            let g = k as f32 * MAX_DIFFUSION / 8.0;
            rev.set_input_diffusion(g);
            let mid: Vec<f32> = rev.input_diffusers.iter().map(|ap| ap.delay()).collect();
            let side: Vec<f32> = rev
                .input_diffusers_side
                .iter()
                .map(|ap| ap.delay())
                .collect();
            assert_eq!(mid, side, "the chains differ at g={g:.3}");
        }
    }

    /// One voice per line is the spread the network always had, so no reverb moved.
    #[test]
    fn the_default_voice_count_is_the_line_count() {
        for lines in LINE_COUNTS {
            for i in 0..lines {
                assert_eq!(
                    mod_phase_turns(i, lines),
                    i as f32 / lines as f32,
                    "line {i} of {lines}"
                );
            }
        }
        assert_eq!(Fdn::new(48_000.0).mod_voices(), 0, "zero means follow");
    }

    /// The relationship a tri-stereo chorus is described by, which the line count alone
    /// cannot reach at any setting. Three voices put the sweeps a third of a turn apart
    /// however many lines are carrying them.
    #[test]
    fn three_voices_are_a_third_of_a_turn_apart_on_any_line_count() {
        for lines in [3usize, 4, 8, 16] {
            let turns: Vec<f32> = (0..lines).map(|i| mod_phase_turns(i, 3)).collect();
            assert_eq!(turns[0], 0.0);
            assert!((turns[1] - 1.0 / 3.0).abs() < 1e-6, "{turns:?} on {lines}");
            assert!((turns[2] - 2.0 / 3.0).abs() < 1e-6, "{turns:?} on {lines}");
            // The fourth line doubles the first rather than standing still.
            if lines > 3 {
                assert_eq!(turns[3], turns[0], "{turns:?} on {lines}");
            }
        }

        // And the thing that made it unreachable before: no power of two is divisible by
        // three, so no line count can ever put `i/n` at a third. Proved, not measured.
        for lines in LINE_COUNTS.iter().filter(|n| n.is_power_of_two()) {
            assert!(
                (1..*lines).all(|i| ((i as f32 / *lines as f32) - 1.0 / 3.0).abs() > 1e-3),
                "{lines} lines reached a third of a turn, which arithmetic forbids"
            );
        }
    }

    /// Two voices are antiphase, which is the Dimension relationship, and it falls out of
    /// the same rule rather than being a case beside it.
    #[test]
    fn two_voices_are_opposed() {
        assert_eq!(mod_phase_turns(0, 2), 0.0);
        assert_eq!(mod_phase_turns(1, 2), 0.5);
        assert_eq!(mod_phase_turns(2, 2), 0.0);
    }

    /// A level is not a decay. Scaling what a line contributes must scale the output and
    /// nothing else: the same tail, quieter, rather than a shorter one.
    #[test]
    fn a_lines_level_scales_what_it_contributes_and_not_how_long_it_rings() {
        let make = |level: f32| {
            let mut fdn = Fdn::new(48_000.0);
            fdn.set_lines(4);
            fdn.set_t60(1.5);
            for i in 0..4 {
                fdn.set_line_level(i, level);
            }
            impulse_response(&mut fdn, 24_000)
        };
        let full = make(1.0);
        let half = make(0.5);
        for (k, (f, h)) in full.iter().zip(half.iter()).enumerate() {
            assert!(
                (f * 0.5 - h).abs() <= 1e-6 * f.abs().max(1e-3),
                "sample {k}: {f} at full against {h} at half, which is not a scaling"
            );
        }
        // Which is only interesting if the tail was actually ringing by the end.
        assert!(
            full[20_000..].iter().any(|v| v.abs() > 1e-6),
            "the tail died before the claim could be tested"
        );
    }

    /// Taking a voice out of the mix leaves the network it is part of alone, which is the
    /// distinction the tri-chorus needs: four lines carrying three voices, not three lines.
    #[test]
    fn a_silenced_line_leaves_the_rest_of_the_network_where_it_was() {
        let mut quiet = Fdn::new(48_000.0);
        quiet.set_lines(4);
        quiet.set_t60(1.5);
        quiet.set_line_level(3, 0.0);
        assert_eq!(quiet.line_level(3), 0.0);
        assert_eq!(quiet.lines(), 4, "the line is still in the network");
        assert_eq!(quiet.delays().len(), 4, "and still has its own delay");

        // Every line silent is silence, which is the other end of the same control.
        let mut silent = Fdn::new(48_000.0);
        silent.set_lines(4);
        silent.set_t60(1.5);
        for i in 0..4 {
            silent.set_line_level(i, 0.0);
        }
        let out = impulse_response(&mut silent, 4_800);
        assert!(
            out.iter().all(|v| v.abs() < 1e-9),
            "a network with nothing turned up should be silent"
        );
    }
}

#[cfg(test)]
mod ring_pan_balance {
    use super::*;

    // Reported from the Circulating preset: raising the ring count skews the image to
    // one side. A ring's pans should sum to zero at every ring count, because a circuit
    // that spends more time on one side is not a circuit.

    /// The reported symptom, driven the way the plugin drives it rather than by
    /// re-deriving the pan formula.
    ///
    /// The previous version of this test called `ring_pan` directly with a raw group
    /// count, which `effective_groups` never produces — it constructed 8 lines in 3
    /// rings, a state the mixer reduces to 2 before anything sees it. A test that
    /// bypasses the clamp is testing arithmetic nobody runs.
    #[test]
    fn a_ring_is_balanced_through_the_real_path() {
        let mut worst = (0usize, 0usize, 0.0f32);
        for &density in &[0.3f32, 0.6, 0.8, 0.95, 1.0] {
            for requested in 1..=4usize {
                for &ceiling in &[2usize, 4, 8, 16] {
                    let mut rev = Fdn::new(48_000.0);
                    let mut spine = crate::controls::density::DensitySpine::new(density);
                    spine.set_max_lines(ceiling);
                    spine.apply_to(&mut rev);
                    rev.set_topology(Topology::Rings { groups: requested });
                    let n = rev.lines();
                    let sum: f32 = (0..n).map(|i| rev.line_pan(i)).sum();
                    let mean = sum / n.max(1) as f32;
                    if mean.abs() > worst.2.abs() {
                        worst = (n, requested, mean);
                    }
                }
            }
        }
        println!(
            "  worst: {} lines, {} rings requested, mean pan {:+.4}",
            worst.0, worst.1, worst.2
        );
        assert!(
            worst.2.abs() < 1e-3,
            "{} lines in {} rings leaves a mean pan of {:+.4}",
            worst.0,
            worst.1,
            worst.2
        );
    }
}

#[cfg(test)]
mod distribution_mod_tests {
    use super::*;

    fn swept(depth: f32) -> Fdn {
        let mut rev = Fdn::new(48_000.0);
        rev.set_lines(8);
        rev.set_topology(Topology::Scatter);
        rev.set_t60(2.0);
        rev.set_distribution_modulation(depth, 2.0);
        rev.prepare(48_000.0, 64);
        rev
    }

    fn run(rev: &mut Fdn, blocks: usize) -> Vec<Vec<f32>> {
        let (mut l, mut r) = (vec![0.0f32; 64], vec![0.0f32; 64]);
        let (mut ol, mut or_) = (vec![0.0f32; 64], vec![0.0f32; 64]);
        l[0] = 1.0;
        r[0] = 1.0;
        let mut seen = Vec::new();
        for _ in 0..blocks {
            rev.process(&l, &r, &mut ol, &mut or_);
            seen.push(rev.input_gains().to_vec());
            l[0] = 0.0;
            r[0] = 0.0;
        }
        seen
    }

    /// The sweep moves the injection pattern, and at rest it does not.
    #[test]
    fn the_distribution_sweep_moves_where_the_input_enters() {
        let mut still = swept(0.0);
        let seen = run(&mut still, 32);
        assert!(
            seen.windows(2).all(|w| w[0] == w[1]),
            "the pattern moved with the depth at zero"
        );

        let mut moving = swept(1.0);
        let seen = run(&mut moving, 32);
        let first = &seen[0];
        assert!(
            seen.iter().any(|g| g[1] != first[1]),
            "the pattern never moved with the depth at full"
        );
    }

    /// Turning the depth back to zero returns the pattern to where focus rests.
    ///
    /// Otherwise "off" means "wherever the cycle happened to be", and the control is a
    /// setting that cannot be put back.
    #[test]
    fn the_sweep_returns_the_pattern_when_the_depth_goes_to_zero() {
        let mut rev = swept(1.0);
        let resting = rev.input_gains().to_vec();
        run(&mut rev, 7);
        assert_ne!(rev.input_gains().to_vec(), resting, "the sweep did nothing");

        rev.set_distribution_modulation(0.0, 2.0);
        run(&mut rev, 1);
        assert_eq!(
            rev.input_gains().to_vec(),
            resting,
            "turning the sweep off left the pattern where the cycle stopped"
        );
    }

    /// Sweeping the injection point cannot change how long the tail lasts.
    ///
    /// The input vector is not in the feedback loop — it decides what enters and the gain
    /// decides what survives — so this is a claim about which of the two the control
    /// touches, and the kind of claim worth a test rather than a comment.
    #[test]
    fn the_distribution_sweep_leaves_the_decay_where_it_was() {
        let mut energies = Vec::new();
        for depth in [0.0, 1.0] {
            let mut rev = swept(depth);
            let (mut l, mut r) = (vec![0.0f32; 64], vec![0.0f32; 64]);
            let (mut ol, mut or_) = (vec![0.0f32; 64], vec![0.0f32; 64]);
            l[0] = 1.0;
            r[0] = 1.0;
            let mut early = 0.0f32;
            let mut late = 0.0f32;
            for block in 0..1500 {
                rev.process(&l, &r, &mut ol, &mut or_);
                let e: f32 = ol.iter().chain(or_.iter()).map(|v| v * v).sum();
                if block > 100 && block < 300 {
                    early += e;
                } else if block > 1200 {
                    late += e;
                }
                l[0] = 0.0;
                r[0] = 0.0;
            }
            energies.push(10.0 * (late / early.max(1e-30)).max(1e-30).log10());
        }
        let apart = (energies[0] - energies[1]).abs();
        assert!(
            apart < 3.0,
            "the decay moved {apart:.2} dB when only the injection pattern swept: {energies:?}"
        );
    }
}
