//! The network itself: its lines, every setting it takes, and what it does to a block.
//!
//! The `pub(super)` items are what the checks beside this file read back. The folder is
//! the whole of their reach: nothing outside it can see a line or a field.

use super::lengthen::{overlap, skirt_db_bound, Lengthening, Resonance, Slot, MAX_BELLS};
use super::pan::{pan_pattern, ring_members, ring_pan};
use crate::fdn::mixer::{Mixer, Topology, MAX_LINES};
use crate::primitives::allpass::SchroederAllpass;
use crate::primitives::delay::DelayLine;
use crate::primitives::lfo::Lfo;
use crate::primitives::magnitude::{bandwidth_q, Biquad, DcBlocker, LowShelf, OnePoleLp};
use crate::util::{feedback_gain, is_prime, prime_avoiding};
use crate::StereoProcessor;

/// SchroederAllpass diffusers per delay line.
pub const DIFFUSERS_PER_LINE: usize = 4;

/// Input diffuser count, shared by all lines. Public so the `diffusers` measurement
/// can report which build it is measuring.
pub const INPUT_DIFFUSERS: usize = 4;

/// Shortest and longest line delay in milliseconds at `size == 1.0`. The lengths are
/// distributed geometrically between these, so every line count gets a sensible spread.
const MIN_MS: f32 = 23.0;
const MAX_MS: f32 = 127.0;

/// Largest `size` the delay buffers are allocated for.
const MAX_SIZE: f32 = 2.0;

/// Largest per-line allpass coefficient accepted. The diffuser delays are scaled
/// against this, so that `diffusion` moves the smear length as well as its depth.
pub(super) const MAX_DIFFUSION: f32 = 0.8;

/// Shortest a diffuser delay is allowed to get as its amount falls to zero.
///
/// [`SchroederAllpass`]'s own bound: the shortest delay the stage reads fractionally. A
/// floor below it leaves the bottom of the sweep quantised however well the rest of it
/// interpolates. Both chains use it, so zero diffusion is the same length in each.
/// `../../primitives/allpass/README.md`.
pub(super) const DIFFUSER_FLOOR: f32 = crate::primitives::allpass::MIN_INTERPOLATED_DELAY;

/// Default crossover between the damped band and the bass-multiply band.
const DEFAULT_LF_CROSSOVER_HZ: f32 = 400.0;

/// Bounds on the shelf gain bass multiply may ask for, about +/-24 dB.
///
/// In normal use the gain required is tiny: at a 2 s decay the per-pass gain is already
/// 0.836, so quadrupling the low-frequency decay needs only 1.16. The clamp is for very
/// short decays, where the per-pass gain is near zero and the exponent would otherwise
/// demand an enormous shelf.
const MIN_LF_SHELF: f32 = 0.0625;
const MAX_LF_SHELF: f32 = 16.0;

/// Diffuser delays as fractions of their line's delay. Kept well below 1/2 so they
/// smear rather than echo, and mutually coprime-ish so they do not reinforce.
pub(super) const DIFFUSER_FRACTION: [f32; DIFFUSERS_PER_LINE] =
    [1.0 / 3.0, 1.0 / 7.0, 1.0 / 13.0, 1.0 / 19.0];

/// Input diffusion at which the input chain reaches its full length.
///
/// The ramp crosses the bypass boundary: without it the input path steps from 0 ms to
/// 30 ms as the control leaves zero. It stops well below [`MAX_DIFFUSION`] because
/// stretching the ramp across the whole range leaves the chain short wherever the amount
/// is moderate, and at [`MAX_DIFFUSION`] the landmark regions stop measuring distinctly,
/// Ambience reading the same early density as Hall.
const INPUT_DIFFUSER_FULL_AT: f32 = 0.25;

/// Input diffuser delays in milliseconds.
pub const INPUT_DIFFUSER_MS: [f32; INPUT_DIFFUSERS] = [4.77, 3.59, 12.73, 9.31];

/// Interior pickup taps per delay line.
///
/// The gap they fill is one window wide: two cross-coupled lines read only at their ends
/// leave the first 100 ms almost empty, and `--bin plate` says four lines fill it. Extra
/// arrivals on one line stand in for lines, without a second loop to keep stable.
/// `../DEAD-ENDS.md` has what they do and do not buy.
pub const INTERIOR_TAPS_PER_LINE: usize = 6;

/// Where the interior taps sit, as fractions of their own line's delay.
///
/// Fractions rather than milliseconds, so a tap keeps its place in the loop when `size`
/// moves, which is the reasoning `../../primitives/multitap/README.md` gives for stating the delay's
/// taps in multiples of the base time. Mutually coprime-ish, and none of them a ratio of
/// a `DIFFUSER_FRACTION`, so a tap does not land where a diffuser has just put a copy of
/// the same transient.
pub(super) const INTERIOR_TAP_FRACTION: [f32; INTERIOR_TAPS_PER_LINE] =
    [0.113, 0.191, 0.271, 0.431, 0.547, 0.677];

/// Where line `i` reads the shared oscillator, in turns, given `voices` of them.
///
/// Decoupling the spread from the line count is what lets three sweeps sit on four
/// lines: `i/3` reaches 120 degrees, which no power-of-two line count can, since
/// `i/n = 1/3` needs `3 | n` (`../DEAD-ENDS.md`).
///
/// Lines past the voice count wrap onto a voice that already exists, so four lines and
/// three voices put line 3 where line 0 is. The alternative is a line with no sweep at
/// all, which is a silent voice pretending to be a still one; taking it out of the mix
/// is [`Fdn::set_line_level`]'s job.
///
/// A free function, so the relationship is checkable without a buffer.
pub fn mod_phase_turns(line: usize, voices: usize) -> f32 {
    if voices == 0 {
        return 0.0;
    }
    (line % voices) as f32 / voices as f32
}

#[derive(Clone, Debug)]
pub(super) struct Line {
    delay: DelayLine,
    /// Prime delay length at `size == 1.0`, in samples.
    pub(super) base_time: f32,
    /// Current delay length in samples, after `size`.
    time: f32,
    /// Loop length including diffuser group delay, in samples.
    pub(super) loop_length: f32,
    pub(super) gain: f32,
    damp: OnePoleLp,
    lf: LowShelf,
    /// One section a lengthening slot, designed for this line's own loss. Only the live
    /// ones are run: `lengthen.rs`.
    bells: [Biquad; MAX_BELLS],
    /// What each bell adds on top of a wire at its centre, `G - 1`, so a bell is
    /// `x + (G - 1) bp(x)`.
    bell_gain: [f32; MAX_BELLS],
    pub(super) diffusers: [SchroederAllpass; DIFFUSERS_PER_LINE],
    pub(super) base_diffuser: [f32; DIFFUSERS_PER_LINE],
    pan: f32,
    /// How much further apart than its pan the line's two gains sit. 1.0 is the plain law.
    side: f32,
    /// What this line contributes to the output, independent of its loop gain.
    ///
    /// Separate from `gain`, which is the decay: scaling a line's feedback to quieten it
    /// shortens its tail instead, and silencing it that way removes it from the network
    /// rather than from the mix. Folded into the pan gains, so the inner loop never sees
    /// it.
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
            bells: [Biquad::bandpass(1_000.0, 1.0, sample_rate); MAX_BELLS],
            bell_gain: [0.0; MAX_BELLS],
            diffusers: std::array::from_fn(|_| {
                SchroederAllpass::with_capacity(max_diffuser, 2, 0.0)
            }),
            base_diffuser: [2.0; DIFFUSERS_PER_LINE],
            pan: 0.0,
            side: 1.0,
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
        let mut theta = (self.pan + 1.0) * core::f32::consts::FRAC_PI_4;
        if self.side > 1.0 {
            // The side raised against the mid, turned rather than scaled so the line keeps
            // its power. Past a hard pan the far channel takes the line inverted.
            let off_centre = theta - core::f32::consts::FRAC_PI_4;
            theta = core::f32::consts::FRAC_PI_4 + (self.side * off_centre.tan()).atan();
        }
        let (sin, cos) = theta.sin_cos();
        self.pan_gain_l = cos * self.out_level;
        self.pan_gain_r = sin * self.out_level;
    }

    fn clear(&mut self) {
        self.delay.clear();
        self.damp.reset();
        self.lf.reset();
        for bell in &mut self.bells {
            bell.reset();
        }
        for ap in &mut self.diffusers {
            ap.reset();
        }
    }
}

/// A feedback delay network. 1 to [`MAX_LINES`] delay lines.
#[derive(Clone, Debug)]
pub struct Fdn {
    sample_rate: f32,
    pub(super) lines: Vec<Line>,
    pub(super) n: usize,
    mixer: Mixer,
    pub(super) input_diffusers: [SchroederAllpass; INPUT_DIFFUSERS],
    /// Delay each input diffuser has at full diffusion, in samples. The primes chosen
    /// in `prepare`, kept so the amount can scale them back down.
    pub(super) input_diffuser_full: [usize; INPUT_DIFFUSERS],
    /// Same coefficients as `input_diffusers`, for the side path.
    ///
    /// The side must be smeared identically to the mid or `mid - side` cannot cancel: an
    /// undiffused side bled a left input into the right ring at -4.4 dB. A hard-panned
    /// input has mid and side equal, so after identical filters they still are.
    pub(super) input_diffusers_side: [SchroederAllpass; INPUT_DIFFUSERS],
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
    /// How far and how fast the distribution sweep reaches toward focused injection.
    ///
    /// Unipolar, unlike the matrix sweep: focus rests at `input_focus_base` and this
    /// reaches toward one line per ring and back. A bipolar sweep about a resting focus
    /// of zero spends half its cycle clamped there, which stops rather than shallows.
    dist_mod_depth: f32,
    dist_mod_rate: f32,
    dist_lfo: Lfo,
    /// Where focus rests, which the sweep moves away from and returns to. Same role as
    /// `scatter_base`: the sweep writes through `set_input_focus`, so without a base it
    /// would walk the setting rather than oscillate about it.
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
    /// The resonances being made to ring longer.
    lengthening: Lengthening,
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
            lengthening: Lengthening::default(),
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
            // leaves the new lines holding whatever pan they were last given, and
            // `set_pan_spread`, `set_group_separation` and `set_topology` all reassign
            // while a smaller count is active. Without this, setting the stereo field
            // before the count resolves gives a field built for a count that is gone.
            self.reassign_pans();
        }
    }

    pub fn lines(&self) -> usize {
        self.n
    }

    /// 0.0 leaves the lines independent, which is a multi-tap delay; 1.0 is full mixing,
    /// which is a reverb. Lossless at every setting, so it does not affect decay time.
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
        // depend on it, the vector because focus feeds one line per ring.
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
    /// 1.0 is off and bit-exact: the shelf becomes a pass-through. Above 1.0 the low end
    /// rings *longer* than the target, which is what real halls do and what a damping
    /// low-pass can never produce, since damping can only make a band decay faster.
    /// Below 1.0 tightens the low end instead.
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
        self.bass_multiply = multiplier.clamp(0.125, 4.0);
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
    /// The delays scale so the chain's 30 ms of onset arrives continuously instead of
    /// stepping in as the control leaves zero: 22.98 ms to 37.73 ms between `g = 0` and
    /// `g = 0.001` unscaled, 23.06 ms scaled. The density macro sweeps this, which is
    /// what makes the step worth removing. `../../primitives/allpass/README.md`.
    ///
    /// Normalised by [`MAX_DIFFUSION`] so it matches `update_timing` exactly, which
    /// leaves the spine's top reaching most of the nominal delay rather than all of it.
    /// Unlike the per-line chain this cannot change the decay, the input diffusers being
    /// outside the feedback loop.
    fn update_input_diffusers(&mut self) {
        let g = self.input_diffusion;
        let smear = (g / INPUT_DIFFUSER_FULL_AT).clamp(0.0, 1.0);
        for i in 0..INPUT_DIFFUSERS {
            let full = (self.input_diffuser_full[i] as f32).max(DIFFUSER_FLOOR);
            // Down to the floor, not to zero: an allpass still needs a delay to be one,
            // and the floor is where the fractional read starts working
            // (`../../primitives/allpass/README.md`). Fractional, because rounding here
            // re-lands every stage as the macro sweeps.
            let scaled = DIFFUSER_FLOOR + (full - DIFFUSER_FLOOR) * smear;
            self.input_diffusers[i].set_delay(scaled);
            self.input_diffusers[i].set_gain(g);
            self.input_diffusers_side[i].set_delay(scaled);
            self.input_diffusers_side[i].set_gain(g);
        }
    }

    /// Where the input enters the network: 0 spreads it over every line, 1 injects it
    /// into one line per ring.
    ///
    /// This is what turns the ring topology into a circulating delay. Under uniform
    /// injection every line is struck at once and the circulating pattern is buried among
    /// them; focused, the arrivals land at the *cumulative* sums of the delays, each at
    /// its own pan position, and the pattern repeats once per lap.
    ///
    /// One entry per ring rather than one in total, because rings never cross and a
    /// single entry leaves every other ring silent. Scatter reports one group, so there
    /// it is one entry.
    ///
    /// Stable at any setting, because the input vector is applied once per sample rather
    /// than once per pass and so appears nowhere in the feedback path. Stable is not
    /// harmless: it shares the pan values with the output vector and its shape with the
    /// topology, so a setting that cancels or starves is reachable. `../README.md`.
    pub fn set_input_focus(&mut self, focus: f32) {
        self.input_focus_base = focus.clamp(0.0, 1.0);
        self.input_focus = self.input_focus_base;
        self.recompute_input_gains();
    }

    /// How much of the input's stereo position is carried into the network: 0 sums to
    /// mono, 1 places the signal across the lines by their pan.
    ///
    /// A mid/side split rather than two sets of per-line input filters: the side is
    /// scaled by each line's own pan and added, so a hard-left source excites the
    /// left-panned lines alone, at one multiply-add a line and no extra state. Both
    /// components go through identical diffuser chains, for the reason
    /// `input_diffusers_side` gives. At 0 this sums to mono, bit-exact.
    pub fn set_input_stereo(&mut self, amount: f32) {
        self.input_stereo = amount.clamp(0.0, 1.0);
    }

    pub fn input_stereo(&self) -> f32 {
        self.input_stereo
    }

    /// Level of the interior pickup taps: 0 is the network exactly as it was, 1 is
    /// [`INTERIOR_TAPS_PER_LINE`] extra arrivals a line at full weight.
    ///
    /// Extra read positions part way along each delay, summed to the output and never
    /// returned to the loop, so the loop length, the decay calibration and the
    /// losslessness argument are untouched: a tap's rule in `../../primitives/multitap/README.md`,
    /// applied to the network. At 0 the output is bit-exact and nothing is switched, so
    /// this is a position and not a mode.
    ///
    /// It adds early energy, which is not early density, and the early window is the one
    /// place it can go backwards: at two lines it fills a window that held nothing, at
    /// four it costs, at eight it is a wash, at sixteen a slight gain. Mid, late and
    /// mixing time improve at every count. `../DEAD-ENDS.md` is why, and `--bin plate` has
    /// the numbers. The density macro does not drive it; if this reaches the panel it
    /// belongs on the character tier.
    ///
    /// Level-normalised, unlike the delay's taps, where an added tap should add an echo.
    /// Here they are extra arrivals in one wash, so the control changes its texture.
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
        // One entry per ring, not one in total. Rings never cross, so feeding only line 0
        // leaves every other ring with nothing: at full focus on eight lines the gains
        // read [2.83, 0, 0, 0, 0, 0, 0, 0] and only the hard-right ring sounds. A skew
        // built that way is in the input vector, which is why no pan pattern fixes it.
        //
        // Rings are strided, so line j starts ring j and the entries are lines 0..groups.
        // Those are also the shortest delays, so a focused pattern starts promptly.
        let groups = self.mixer.groups().clamp(1, n.max(1));
        let mut energy = 0.0;
        for (i, gain) in self.input_gain[..n].iter_mut().enumerate() {
            let target = if i < groups { 1.0 } else { 0.0 };
            let g = 1.0 + (target - 1.0) * focus;
            *gain = g;
            energy += g * g;
        }
        // Hold the injected energy at what uniform injection gives, so the control
        // changes where the signal enters and not how loud it comes out. At focus 0 the
        // sum is exactly `n`, so the scale is exactly 1.0 and off means off, bit-exact.
        let scale = if energy > 1e-12 {
            (n as f32 / energy).sqrt()
        } else {
            1.0
        };
        for gain in &mut self.input_gain[..n] {
            *gain *= scale;
        }
        self.input_gain[n..].fill(0.0);
    }

    /// Stereo spread of the generated pan positions, 0 (all centred, mono tail) to 2.
    ///
    /// Up to 1 the pans open to their own places. Past 1 they stay there and every line's
    /// side is raised against its mid by the figure, at the same power (`../README.md`).
    ///
    /// Regenerates every line's pan, overwriting anything set by
    /// [`set_line_pan`](Self::set_line_pan).
    pub fn set_pan_spread(&mut self, spread: f32) {
        self.pan_spread = spread.clamp(0.0, 2.0);
        self.reassign_pans();
    }

    /// How far each ring collapses onto its own place in the stereo field.
    ///
    /// At 0 every ring walks its own circuit of the whole field. At 1 every
    /// line in a ring shares one pan position and the rings are spread evenly left to
    /// right, so two rings put ring 0 hard left and ring 1 hard right.
    ///
    /// This is what makes a dual-mono tail possible, and the input side needs no control
    /// to match it: `set_input_stereo` places the input across the lines by their pan, so
    /// once a ring's lines all sit at -1 the left channel reaches that ring alone. No
    /// effect under [`Topology::Scatter`], which has one group and mixes everything.
    pub fn set_group_separation(&mut self, separation: f32) {
        self.group_separation = separation.clamp(0.0, 1.0);
        self.reassign_pans();
    }

    pub fn group_separation(&self) -> f32 {
        self.group_separation
    }

    /// Infinite hold: the loop's losses are bypassed and the input stops entering.
    ///
    /// Bypassed rather than set to unity. The decay gain is an exponential in the line's
    /// own loop length, so no T60 makes every line exactly 1.0 at once, and the damping
    /// pole and the bass shelf take their cut even at a gain of 1. Bypassing all three is
    /// exact, and with an orthogonal mix and lossless allpasses the state's energy is
    /// preserved in exact arithmetic, so it cannot run away.
    ///
    /// Modulation stops and the read positions round to whole samples while frozen. A
    /// fractional read is an interpolation, which low-passes on every pass: 5.82 dB lost
    /// over a minute against +0.06 dB at an integer size, and -0.01 dB once rounded.
    /// Rounding moves each line by at most half a sample out of some thousands.
    pub fn set_freeze(&mut self, freeze: bool) {
        self.freeze = freeze;
    }

    pub fn freeze(&self) -> bool {
        self.freeze
    }

    /// The resonances to make ring longer from the next block on, most important first.
    ///
    /// Each one gets a bell in every line's loop, sized so that band decays `factor` times
    /// slower than the rest, which nothing outside the network can do: a boost on the
    /// output makes a band louder and leaves its decay where it was. An id the network is
    /// already lengthening is followed to its new frequency; an id left out glides back to
    /// unity. Real-time safe. `lengthen.rs` has the rules a resonance is refused by, and
    /// `../README.md` the stability argument.
    ///
    /// Bypassed while frozen, with the rest of the loop's losses.
    pub fn set_resonances(&mut self, wanted: impl IntoIterator<Item = Resonance>) {
        self.lengthening.set(wanted);
    }

    /// How many bells are in the loop, held or gliding out. A resonance held at a factor
    /// of one is not one of them.
    pub fn resonances_live(&self) -> usize {
        self.lengthening.live_count
    }

    /// The live bells' centres, in slot order.
    pub fn resonance_centres(&self) -> impl Iterator<Item = f32> + '_ {
        let l = &self.lengthening;
        l.live[..l.live_count].iter().map(|&i| l.slots[i].hz)
    }

    /// What line `i` loses on one pass at `hz`, in dB, from its decay gain, its damping
    /// and its bass shelf, and not counting the bells.
    fn loss_db(&self, i: usize, hz: f32) -> f32 {
        let line = &self.lines[i];
        let sr = self.sample_rate;
        let kept = line.gain * line.damp.magnitude_at(hz, sr) * line.lf.magnitude_at(hz, sr);
        -20.0 * kept.max(1e-12).log10()
    }

    /// Line `i`'s whole per-pass magnitude at `hz`, the bells included: the figure that
    /// has to stay below one at every frequency for the loop to be stable, since the mixer
    /// is orthogonal and the allpasses lose nothing.
    #[cfg(test)]
    pub(super) fn loop_gain_at(&self, i: usize, hz: f32) -> f32 {
        let line = &self.lines[i];
        let sr = self.sample_rate;
        let bells: f64 = self.lengthening.live[..self.lengthening.live_count]
            .iter()
            .map(|&b| {
                let (re, im) = line.bells[b].response_at(hz, sr);
                let e = f64::from(line.bell_gain[b]);
                (1.0 + e * re).hypot(e * im)
            })
            .product();
        line.gain * line.damp.magnitude_at(hz, sr) * line.lf.magnitude_at(hz, sr) * bells as f32
    }

    /// Glide the bells one block on and redesign every live one for every line's loss.
    fn update_bells(&mut self, samples: usize) {
        let sr = self.sample_rate;
        self.lengthening.advance(samples, sr);
        let live = self.lengthening.live_count;
        if live == 0 {
            return;
        }
        let slots: [Slot; MAX_BELLS] =
            std::array::from_fn(|k| self.lengthening.slots[self.lengthening.live[k.min(live - 1)]]);
        let q: [f32; MAX_BELLS] =
            std::array::from_fn(|k| bandwidth_q(slots[k].hz, slots[k].bandwidth_hz, sr));
        // How far bell `k`'s centre sits down bell `j`'s skirt, which no line changes.
        let mut reach = [[0.0f32; MAX_BELLS]; MAX_BELLS];
        for k in 0..live {
            for j in 0..live {
                if j != k {
                    reach[k][j] = overlap(slots[j].hz, q[j], slots[k].hz, sr);
                }
            }
        }
        for i in 0..self.n {
            // Each bell's peak as if it stood alone: the share of the loss at its centre
            // that a factor of `m` hands back. Read at the centre only; `../README.md` has
            // why the loss changing across a bell does not need reading.
            let mut alone = [0.0f32; MAX_BELLS];
            for k in 0..live {
                let loss = self.loss_db(i, slots[k].hz).max(0.0);
                alone[k] = loss * (1.0 - (-slots[k].log_factor).exp());
            }
            for k in 0..live {
                // Less whatever the neighbours already add here, from their lone peaks,
                // which are at least what they will be, through a bound on the skirt that
                // is never below it: this can only err low.
                let crowd: f32 = (0..live)
                    .map(|j| skirt_db_bound(alone[j], reach[k][j]))
                    .sum();
                let peak_db = (alone[k] - crowd).max(0.0);
                let b = self.lengthening.live[k];
                let line = &mut self.lines[i];
                if slots[k].fresh {
                    line.bells[b].reset();
                }
                line.bells[b].set_bandpass(slots[k].hz, q[k], sr);
                line.bell_gain[b] = 10f32.powf(peak_db / 20.0) - 1.0;
            }
        }
        for k in 0..live {
            self.lengthening.slots[self.lengthening.live[k]].fresh = false;
        }
    }

    /// Modulate the mixing matrix instead of the delay lengths.
    ///
    /// The mixer is orthogonal at every setting of its axis, so moving that axis rotates
    /// the state vector without changing its length, and a composition of orthogonal
    /// matrices is orthogonal. Energy is preserved exactly however fast or far the
    /// setting moves, so there is nothing to go unstable.
    ///
    /// Rotating the matrix resamples nothing: the same samples are recombined in changing
    /// proportions, so stationary modes break up with no frequency modulation at all,
    /// where delay modulation moves a read position and shifts pitch. `../README.md`.
    ///
    /// Which axis moves follows the topology, scatter under [`Topology::Scatter`] and the
    /// ring amount under a ring, oscillating about the control's own setting inside
    /// 0..=1. `depth` is in units of that axis, so 0.2 is a fifth of its travel.
    pub fn set_matrix_modulation(&mut self, depth: f32, rate_hz: f32) {
        self.matrix_mod_depth = depth.clamp(0.0, 1.0);
        self.matrix_mod_rate = rate_hz.max(0.0);
        self.matrix_lfo
            .set_rate(self.matrix_mod_rate, self.sample_rate);
    }

    /// Shape the matrix sweep: waveform, skew, bias and jitter, as [`Lfo`] takes them.
    ///
    /// Safe at any setting: the oscillator stays inside ±1, so the swing still fits the
    /// reach the base is pulled in by, and the mixer is orthogonal wherever the axis sits.
    pub fn set_matrix_modulation_shape(&mut self, axis: f32, skew: f32, bias: f32, jitter: f32) {
        self.matrix_lfo.set_shape_axis(axis);
        self.matrix_lfo.set_skew(skew);
        self.matrix_lfo.set_bias(bias);
        self.matrix_lfo.set_jitter(jitter);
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
    /// Block rate, like the matrix sweep, and cheaper: this recomputes `n` input gains
    /// where that rebuilds the whole matrix. Frozen networks are left alone, since
    /// nothing is entering a held network for the pattern to place.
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
        let (spread, side) = (self.pan_spread.min(1.0), self.pan_spread.max(1.0));
        let (n, sep) = (self.n, self.group_separation);
        let groups = self.mixer.groups().clamp(1, n.max(1));
        // Under a ring, energy visits one line at a time in a fixed order, so the pans
        // trace that circuit: otherwise the walk is heard as alternation rather than as
        // movement. `pan_pattern` is built for balance and swaps sides with shrinking
        // magnitude, so on a ring it spirals inward instead of going round.
        let ring = !matches!(self.mixer.topology(), Topology::Scatter);
        for (i, line) in self.lines[..n].iter_mut().enumerate() {
            // Rings are strided, so line i belongs to ring i % groups.
            let group = i % groups;
            let walk = if ring {
                // Each ring gets its own member count: strided dealing makes rings
                // unequal whenever groups does not divide n, and `n / groups` then runs
                // the position index past the end of the circle, where it wraps back.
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
            line.side = side;
            line.set_pan(spread * pan);
        }
    }

    /// Override one line's pan, `-1.0` hard left to `1.0` hard right.
    ///
    /// Safe at any value: pan lives in the output vector, applied once rather than every
    /// pass, so it cannot affect decay or stability. It does not survive the next pan
    /// assignment, and width, group separation, the line count and the topology each
    /// reassign every line at once. Nothing in the chain calls it; it is for measurement,
    /// where a deliberately lopsided field is the experiment.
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
    /// every sample rate, so a reverb specified that way modulates half as deep at 96 kHz
    /// as at 48 kHz, and the tail measures less smooth for no reason the user can see.
    ///
    /// About 0.04 ms, two samples at 48 kHz, is enough to stop modes ringing without
    /// audible pitch movement.
    pub fn set_modulation(&mut self, depth_ms: f32, rate_hz: f32) {
        self.mod_depth_ms = depth_ms.max(0.0);
        self.mod_depth = self.mod_depth_ms * 1e-3 * self.sample_rate;
        self.mod_rate = rate_hz.max(0.0);
        self.lfo.set_rate(self.mod_rate, self.sample_rate);
    }

    /// Shape the line sweep: waveform, skew, bias and jitter, as [`Lfo`] takes them.
    ///
    /// Safe at any setting: a line sweep moves a read position and never touches the
    /// matrix, so no waveform can cost losslessness.
    pub fn set_modulation_shape(&mut self, axis: f32, skew: f32, bias: f32, jitter: f32) {
        self.lfo.set_shape_axis(axis);
        self.lfo.set_skew(skew);
        self.lfo.set_bias(bias);
        self.lfo.set_jitter(jitter);
    }

    /// Sweep where the input enters, from its resting focus toward one line per ring.
    ///
    /// Standing still, focus under Scatter is close to a level trade: full focus on
    /// sixteen lines measures 4.6 dB down and a little wider, the quarter and half
    /// settings nearly nothing. Swept it is movement, envelope spread going 20.8 % to
    /// 27.5 % at full depth and 0.3 Hz, which no static setting reaches.
    /// `--bin distribution`.
    pub fn set_distribution_modulation(&mut self, depth: f32, rate_hz: f32) {
        self.dist_mod_depth = depth.clamp(0.0, 1.0);
        self.dist_mod_rate = rate_hz.max(0.0);
        self.dist_lfo.set_rate(self.dist_mod_rate, self.sample_rate);
    }

    /// Shape the distribution sweep, as [`Lfo`] takes it. The oscillator stays inside ±1,
    /// so the focus it sets stays inside its range.
    pub fn set_distribution_modulation_shape(
        &mut self,
        axis: f32,
        skew: f32,
        bias: f32,
        jitter: f32,
    ) {
        self.dist_lfo.set_shape_axis(axis);
        self.dist_lfo.set_skew(skew);
        self.dist_lfo.set_bias(bias);
        self.dist_lfo.set_jitter(jitter);
    }

    /// How far the distribution sweep reaches, as it was set.
    pub fn distribution_modulation(&self) -> (f32, f32) {
        (self.dist_mod_depth, self.dist_mod_rate)
    }

    /// How many sweeps the lines share between them, or `0` for one per line.
    ///
    /// The lines are spread evenly around one oscillator's cycle. For a reverb the line
    /// count is the right spread, since what is wanted is sweeps that never align. A
    /// chorus is where the number is a fact about the device instead: three sweeps at 120
    /// degrees needs `3 | n`, which no power-of-two line count satisfies
    /// (`../DEAD-ENDS.md`), so the voice count is the number that moves. Four lines and
    /// three voices leave the fourth doubling the first until
    /// [`Self::set_line_level`] takes it out of the mix.
    ///
    /// A count above the line count reaches nothing: the lines take the first `n`
    /// positions and the rest go unused.
    pub fn set_mod_voices(&mut self, voices: usize) {
        self.mod_voices = voices.min(MAX_LINES);
    }

    pub fn mod_voices(&self) -> usize {
        self.mod_voices
    }

    /// What one line contributes to the output, as a linear gain. Default 1.
    ///
    /// Not the loop gain: a line turned down here keeps its decay and loses its share of
    /// what is heard, so zero takes a voice out of the mix while leaving the network it
    /// is part of alone.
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
            // from each other. Two allpasses of equal length in series are one filter
            // squared rather than two. A clash needs a very short line, below about
            // 22 kHz, which no supported rate reaches; the check stays because `prepare`
            // is off the audio thread.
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
        // Diffuser delay grows with the amount, so turning diffusion down shortens the
        // loop continuously. An allpass at g = 0 is a pure delay, so without this the
        // clean end of the spine pays ~110 ms of diffuser delay while smearing nothing.
        let smear = (g / MAX_DIFFUSION).clamp(0.0, 1.0);
        for line in &mut self.lines[..n] {
            let max_time = line.delay.max_delay() as f32 - 4.0;
            line.time = (line.base_time * size).clamp(2.0, max_time);
            let mut diffuser_total = 0.0;
            for d in 0..DIFFUSERS_PER_LINE {
                let full = (line.base_diffuser[d] * size).max(DIFFUSER_FLOOR);
                let scaled = DIFFUSER_FLOOR + (full - DIFFUSER_FLOOR) * smear;
                line.diffusers[d].set_delay(scaled);
                line.diffusers[d].set_gain(g);
                // Counted at every amount, zero included: a stage at g = 0 is a pure
                // delay of `scaled` and the signal travels it either way. Fractional, so
                // the calibration reads the loop the signal travels rather than a rounded
                // one (`../../primitives/allpass/README.md`).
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

impl StereoProcessor for Fdn {
    fn prepare(&mut self, sample_rate: f32, _max_block: usize) {
        self.sample_rate = sample_rate;
        self.lines = (0..MAX_LINES).map(|_| Line::new(sample_rate)).collect();
        // Folded rather than mapped independently, so each length sees the ones already
        // chosen: four separate `nearest_prime` calls can agree, the closest nominal pair
        // being 3.59 and 4.77 ms, which share a prime below about 2.4 kHz. Latent rather
        // than live at any supported rate, and avoiding it costs nothing here.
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
        // Re-rated and re-phased rather than rebuilt, so each keeps the wave it was given.
        self.lfo.set_rate(self.mod_rate, sample_rate);
        self.lfo.reset();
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
        self.matrix_lfo.set_rate(self.matrix_mod_rate, sample_rate);
        self.matrix_lfo.reset();
        self.reset();
    }

    fn reset(&mut self) {
        for line in &mut self.lines {
            line.clear();
        }
        self.lengthening.clear();
        for ap in self
            .input_diffusers
            .iter_mut()
            .chain(self.input_diffusers_side.iter_mut())
        {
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
        self.update_bells(count);
        let bells = self.lengthening.live;
        let bells = &bells[..self.lengthening.live_count];
        let frozen = self.freeze;
        let voices = if self.mod_voices > 0 {
            self.mod_voices
        } else {
            n
        };
        let mut mod_offset = [0.0f32; MAX_LINES];
        for (i, offset) in mod_offset.iter_mut().enumerate().take(n) {
            // Held still while frozen: see set_freeze.
            *offset = if frozen {
                0.0
            } else {
                self.mod_depth * self.lfo.value_offset(mod_phase_turns(i, voices))
            };
        }
        self.lfo.advance(count);

        // Output normalisation: n incoherent lines sum to sqrt(n) times one line's
        // amplitude, so the level holds as the count changes. The interior taps are
        // incoherent with the line ends and with each other, so each adds its own squared
        // weight to the same sum rather than its amplitude.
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
            // reaching all three reads worse in the project's hottest loop, which is
            // about 16 ns a line.
            #[allow(clippy::needless_range_loop)]
            for i in 0..n {
                let line = &mut self.lines[i];
                let max_read = line.delay.max_delay() as f32 - 2.0;
                let mut read = (line.time + mod_offset[i]).clamp(2.0, max_read);
                if frozen {
                    // Rounded while frozen, so the hold is lossless: see set_freeze.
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
                // shorter read is a point further back along the same delay, so it has
                // travelled less and lands earlier. Cubic because `size` sweeps these
                // positions (`../../primitives/allpass/README.md`).
                //
                // All at one sign. Alternating them moves every window by less than the
                // spread across mode layouts, so do not add it without a measurement.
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
                    let mut w = line.lf.process(line.damp.process(v));
                    // The lengthened bands, each handing back part of what the line
                    // above loses there: `lengthen.rs`.
                    for &b in bells {
                        w += line.bell_gain[b] * line.bells[b].process(w);
                    }
                    w * line.gain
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
