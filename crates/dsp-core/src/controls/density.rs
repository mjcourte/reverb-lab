//! The density spine: one control from a clean delay to a lush cloud.
//!
//! Named for what it drives, because it is not the only spine: [`crate::controls::character`] has
//! one and [`crate::controls::tone`] is a macro of the same shape.
//!
//! The network has six structural controls — line count, scatter, per-line diffusion,
//! input diffusion, pan spread and modulation depth — and they are not independent in any
//! useful way. The settings that sound good form a one-dimensional curve through that
//! space. This module is that curve; `density` is the arc length along it. `README.md`.
//!
//! # The curves are staged, not parallel
//!
//! Ramping everything together gives a half-scattered mush in the middle that is neither
//! a delay nor a reverb. The knees are the point of the module. Measured, not drawn from
//! memory — regenerate with `--density-sweep`:
//!
//! ```text
//!  density     0        0.15         0.54                      1
//!  lines       1,2,4 ---- 8 ----------- 16 -------------------->
//!  scatter     0 --/ from 0.06, full by 0.70 /----------------- 1.0
//!  line diff   0 -------/ from 0.21 /------------------------- 0.65
//!  input dif   0 -----------/ from 0.36 /--------------------- 0.70
//!  pan       0.3 --/ from 0.10, full by 0.80 /----------------- 1.0
//!  mod depth   0 --------------------/ from 0.55 /--- MAX_MOD_DEPTH_MS
//! ```
//!
//! Scatter opens first because it is the delay-to-reverb axis: it turns independent taps
//! into a network. Diffusion follows, since smearing a still-isolated tap only makes one
//! blurry echo. Input diffusion is last of the three because it costs transient
//! definition, which is noticed first and forgiven least. Modulation arrives only once
//! the tail is dense enough for pitch movement to read as shimmer rather than wobble.
//!
//! # What is deliberately not on the spine
//!
//! Decay, size, damping, level and the character blocks: those are the deviations a user
//! makes to own the sound. Tone especially — a bright cloud and a dark cloud are equally
//! dense, so putting damping here would darken the reverb for no stated reason.

use crate::fdn::mixer::MAX_LINES;
use crate::fdn::network::Fdn;

/// Clamped linear ramp: 0 below `start`, 1 above `end`.
#[inline]
fn ramp(x: f32, start: f32, end: f32) -> f32 {
    ((x - start) / (end - start)).clamp(0.0, 1.0)
}

/// Largest per-line allpass coefficient the spine will ask for. Above roughly 0.75 the
/// accumulated dispersion becomes an audible metallic chirp on transients.
const MAX_LINE_DIFFUSION: f32 = 0.65;

/// Largest input diffusion the spine will ask for.
const MAX_INPUT_DIFFUSION: f32 = 0.7;

/// Largest delay modulation depth in milliseconds.
///
/// Expressed in time rather than samples so the tail is equally smooth at every sample
/// rate.
///
/// This was 0.0375 ms — about 1.8 samples at 48 kHz — on the stated reasoning that
/// "beyond a couple of samples the pitch movement stops being shimmer and starts being
/// vibrato". The arithmetic says otherwise. Peak pitch deviation is `2*pi*rate*depth`, so
/// at the 0.7 Hz modulation rate used here:
///
/// | depth | samples at 48 kHz | peak deviation |
/// | --- | --- | --- |
/// | 0.0375 ms | 1.8 | 0.29 cents |
/// | 0.5 ms | 24 | 3.8 cents |
/// | 0.7 ms | 34 | 5.3 cents |
/// | 1.5 ms | 72 | 11.4 cents |
///
/// 0.29 cents is inaudible: a pitch difference that small cannot be heard even in direct
/// comparison, so the modulation was doing nothing at all. Vibrato does not begin until
/// well past 11 cents. The old figure was conservative by a factor of twenty for no
/// reason that survives checking.
///
/// This matters because a static tail is heard as ringing even when it is spectrally
/// smooth, and measurement confirmed the tail here *is* smooth: at the 0.5 ms this value
/// replaced, late-band peakiness read 32.0 % with a scatter of 3.9 against 29.6 % for an
/// ideally diffuse reference — within the scatter, so the diffusion was never the problem. Modulation moves the modes, and
/// its effect is temporal, which is precisely what a spectral measure cannot see.
///
/// The 29.9 % recorded here before was a single capture. That metric moves about four
/// points on mode luck alone, so the `ringing` tool now averages over several sizes and
/// prints the scatter beside every figure. The conclusion is unchanged; the evidence for
/// it is no longer a single draw. `README.md`.
///
/// What the averaging also showed is that depth buys more than lowering peakiness: at
/// this value the scatter across mode layouts collapses to about a point, where the
/// previous 0.5 ms left it near four. Depth does not merely smooth the tail, it stops
/// mode layout mattering, so how smooth a given size sounds is no longer a lottery.
/// Higher is not monotonically better: 1.5 ms measures worse on both figures, so this
/// value sits at the best of those probed rather than at the top of a range that kept
/// improving. Its cost is its own row in the table, well inside the budget that
/// table's own reasoning allows, and a listening check agreed. `README.md`; R65 for the
/// ramp-start question the same measurement left open.
const MAX_MOD_DEPTH_MS: f32 = 0.7;

/// Maps a single `density` value to the network's six structural settings.
#[derive(Clone, Copy, Debug)]
pub struct DensitySpine {
    density: f32,
    max_lines: usize,
}

impl Default for DensitySpine {
    fn default() -> Self {
        Self {
            density: 1.0,
            max_lines: MAX_LINES,
        }
    }
}

impl DensitySpine {
    pub fn new(density: f32) -> Self {
        Self {
            density: density.clamp(0.0, 1.0),
            max_lines: MAX_LINES,
        }
    }

    pub fn set_density(&mut self, density: f32) {
        self.density = density.clamp(0.0, 1.0);
    }

    pub fn density(&self) -> f32 {
        self.density
    }

    /// Ceiling on the line count the spine may use.
    ///
    /// This is a CPU budget, not a sound-design control: the spine still walks the whole
    /// journey, it just does so within the budget. At a ceiling of 4 the full-density end
    /// is a 4-line reverb rather than a 16-line one, reached at the same density it would
    /// have been reached at under any other ceiling — see [`DensitySpine::lines`].
    ///
    /// The ceiling, floored to a power of two.
    ///
    /// Line counts are powers of two so that a ring count always divides the line count.
    /// Without that, `effective_groups` silently reduces a request nobody asked it to:
    /// six lines with four rings gives three rings, and the control lies.
    pub fn set_max_lines(&mut self, max_lines: usize) {
        let clamped = max_lines.clamp(1, MAX_LINES);
        self.max_lines = 1 << (usize::BITS - 1 - clamped.leading_zeros()) as usize;
    }

    pub fn max_lines(&self) -> usize {
        self.max_lines
    }

    /// Active line count: 1, or an even number up to the ceiling.
    ///
    /// The exponent below 1 front-loads this, because the step from 1 line to 4 is a far
    /// bigger perceptual change than the step from 12 to 16.
    ///
    /// The crossings are **absolute**: the span is [`MAX_LINES`] and not the ceiling, so a
    /// lower ceiling truncates the top of this journey rather than stretching the sparse
    /// end across the whole knob. Only that makes the ceiling a CPU budget rather than a
    /// voicing control, which is what `README.md` claims for it. The span was the ceiling
    /// until R19 measured what that did to the delay end.
    pub fn lines(&self) -> usize {
        let span = MAX_LINES as f32 - 1.0;
        let target = 1.0 + span * self.density.powf(0.6);
        // Snapped to a power of two, and rounded in **log** space because that is where
        // the steps are even: 4 to 8 is the same kind of change as 8 to 16, so nearest
        // by ratio is the honest nearest. Rounding the count first and then snapping
        // would bias every choice downward.
        let exponent = target.max(1.0).log2().round().max(0.0) as u32;
        let n = 1usize << exponent.min(MAX_LINES.ilog2());
        n.clamp(1, self.max_lines)
    }

    /// Feedback mixing amount. Opens first and finishes early, because this is the axis
    /// that turns a tap bank into a network.
    pub fn scatter(&self) -> f32 {
        ramp(self.density, 0.05, 0.70).powf(0.8)
    }

    /// Per-line allpass coefficient. Waits until scatter has something to smear.
    pub fn line_diffusion(&self) -> f32 {
        MAX_LINE_DIFFUSION * ramp(self.density, 0.20, 1.0).powf(0.9)
    }

    /// Input diffuser coefficient. Last of the three, because it is the one that costs
    /// transient definition.
    pub fn input_diffusion(&self) -> f32 {
        MAX_INPUT_DIFFUSION * ramp(self.density, 0.35, 1.0)
    }

    /// Stereo spread of the generated pan positions. Starts partly open: even a bare
    /// multi-tap wants some width.
    pub fn pan_spread(&self) -> f32 {
        0.3 + 0.7 * ramp(self.density, 0.10, 0.80)
    }

    /// Delay modulation depth in milliseconds. Arrives last.
    pub fn mod_depth(&self) -> f32 {
        MAX_MOD_DEPTH_MS * ramp(self.density, 0.55, 1.0)
    }

    /// Push every spine-driven setting into a network.
    ///
    /// Everything this touches is either applied once per pass through an orthogonal
    /// matrix or applied outside the loop entirely, so no value here can destabilise the
    /// network. That is what makes a single macro control safe.
    ///
    /// It used to say "or change its decay time" as well, and that was wrong.
    /// [`line_diffusion`](Self::line_diffusion) puts allpasses *inside* the loop, and
    /// while the calibration keeps the mean of the loop's decay rates on the requested
    /// value, the coefficient opens a spread around it that a Schroeder fit reads as a
    /// longer decay. The spine is nonetheless safe on this axis, and for a structural
    /// reason rather than a lucky one: scatter leads diffusion the whole way along, which
    /// `scatter_leads_diffusion_all_the_way_along` asserts, and mixing narrows the spread,
    /// so the one combination that measures badly — deep diffusion with an unmixed matrix
    /// — is not reachable from this control. Measured along the spine every band lands
    /// within a few per cent of the request at every density. R51, `../fdn/README.md`, and
    /// `decayspread` has the tables.
    pub fn apply_to(&self, fdn: &mut Fdn) {
        fdn.set_lines(self.lines());
        fdn.set_scatter(self.scatter());
        fdn.set_diffusion(self.line_diffusion());
        fdn.set_input_diffusion(self.input_diffusion());
        fdn.set_pan_spread(self.pan_spread());
        fdn.set_modulation(self.mod_depth(), 0.7);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_ends_are_a_delay_and_a_cloud() {
        let delay = DensitySpine::new(0.0);
        assert_eq!(delay.lines(), 1);
        assert_eq!(delay.scatter(), 0.0);
        assert_eq!(delay.line_diffusion(), 0.0);
        assert_eq!(delay.input_diffusion(), 0.0);
        assert_eq!(delay.mod_depth(), 0.0);

        let cloud = DensitySpine::new(1.0);
        assert_eq!(cloud.lines(), 16);
        assert_eq!(cloud.scatter(), 1.0);
        assert!(cloud.line_diffusion() > 0.6);
        assert!(cloud.input_diffusion() > 0.65);
        assert_eq!(cloud.pan_spread(), 1.0);
        assert!(cloud.mod_depth() > 0.037);
    }

    #[test]
    fn every_output_is_monotonic_in_density() {
        // A macro control that goes backwards anywhere is worse than no macro at all.
        use crate::controls::checks::{each_leg_moves_as_declared, Dir};
        each_leg_moves_as_declared(
            "density",
            400,
            &[
                ("lines", Dir::Up),
                ("scatter", Dir::Up),
                ("line_diffusion", Dir::Up),
                ("input_diffusion", Dir::Up),
                ("pan_spread", Dir::Up),
                ("mod_depth", Dir::Up),
            ],
            |amount| {
                let s = DensitySpine::new(amount);
                vec![
                    ("lines", s.lines() as f32),
                    ("scatter", s.scatter()),
                    ("line_diffusion", s.line_diffusion()),
                    ("input_diffusion", s.input_diffusion()),
                    ("pan_spread", s.pan_spread()),
                    ("mod_depth", s.mod_depth()),
                ]
            },
        );
    }

    #[test]
    fn scatter_leads_diffusion_all_the_way_along() {
        // The staging claim from the module docs, as an assertion: scatter is always
        // further along its journey than diffusion is along its own.
        for k in 1..100 {
            let s = DensitySpine::new(k as f32 / 100.0);
            let scatter_progress = s.scatter();
            let diffusion_progress = s.line_diffusion() / MAX_LINE_DIFFUSION;
            assert!(
                scatter_progress >= diffusion_progress - 1e-6,
                "at density {:.2}: scatter {scatter_progress:.3} behind diffusion {diffusion_progress:.3}",
                s.density()
            );
        }
    }

    #[test]
    fn input_diffusion_is_the_last_of_the_three_to_arrive() {
        let early = DensitySpine::new(0.30);
        assert!(early.line_diffusion() > 0.0);
        assert_eq!(early.input_diffusion(), 0.0);
    }

    #[test]
    fn the_line_ceiling_is_reached_at_full_density_whatever_it_is() {
        for ceiling in [1, 2, 4, 8, 16] {
            let mut s = DensitySpine::new(1.0);
            s.set_max_lines(ceiling);
            assert_eq!(s.lines(), ceiling, "ceiling {ceiling} not reached");
            // The full journey still happens, just within budget.
            let mut low = DensitySpine::new(0.0);
            low.set_max_lines(ceiling);
            assert_eq!(low.lines(), 1);
            assert_eq!(s.scatter(), 1.0);
        }
    }

    /// The ceiling is a CPU budget, so lowering it may only ever remove lines the spine
    /// would have asked for — never move the density at which a count arrives. When the
    /// span was the ceiling instead of [`MAX_LINES`], dropping it to 4 pushed the arrival
    /// of the fourth line more than an order of magnitude up the axis, which re-voiced the
    /// delay end of the instrument for what is meant to be a performance setting (R19).
    #[test]
    fn lowering_the_line_ceiling_truncates_the_count_and_never_moves_a_crossing() {
        for ceiling in [1usize, 2, 4, 8, 16] {
            for k in 0..=2000 {
                let density = k as f32 / 2000.0;
                let mut capped = DensitySpine::new(density);
                capped.set_max_lines(ceiling);
                let full = DensitySpine::new(density).lines();
                assert_eq!(
                    capped.lines(),
                    full.min(ceiling),
                    "density {density} at ceiling {ceiling}"
                );
            }
        }
    }

    #[test]
    fn lines_only_ever_take_allowed_values() {
        const ALLOWED: [usize; 9] = [1, 2, 4, 6, 8, 10, 12, 14, 16];
        for k in 0..=1000 {
            let s = DensitySpine::new(k as f32 / 1000.0);
            assert!(ALLOWED.contains(&s.lines()), "got {}", s.lines());
        }
    }

    #[test]
    fn applying_the_density_spine_leaves_the_network_stable() {
        use crate::Reverb;
        for k in 0..=10 {
            let density = k as f32 / 10.0;
            let mut fdn = Fdn::new(48_000.0);
            fdn.set_t60(2.0);
            DensitySpine::new(density).apply_to(&mut fdn);

            let mut input = vec![0.0f32; 48_000 * 2];
            input[0] = 1.0;
            let mut out_l = [0.0f32; 64];
            let mut out_r = [0.0f32; 64];
            let mut tail = 0.0f32;
            let mut early = 0.0f32;
            for (b, chunk) in input.chunks(64).enumerate() {
                let n = chunk.len();
                fdn.process(chunk, chunk, &mut out_l[..n], &mut out_r[..n]);
                let energy: f32 = out_l[..n].iter().map(|x| x * x).sum();
                assert!(energy.is_finite(), "density {density}: not finite");
                if b < 75 {
                    early += energy;
                } else if b > 1000 {
                    tail += energy;
                }
            }
            assert!(early > 0.0, "density {density}: silent");
            assert!(tail < early, "density {density}: grew ({early} -> {tail})");
        }
    }
}

#[cfg(test)]
mod power_of_two_lines {
    use super::*;
    use crate::fdn::mixer::Mixer;

    /// The point of powers of two, stated as the property it buys.
    ///
    /// `effective_groups` reduces a ring count that does not divide the line count, and
    /// it does so silently: six lines with four rings gave three rings, and the control
    /// lied about what it had done. With both counts powers of two, every request a user
    /// can express is one the network can honour exactly.
    #[test]
    fn a_ring_count_is_never_silently_reduced() {
        for &ceiling in &[1usize, 2, 4, 8, 16] {
            for step in 0..=20 {
                let density = step as f32 / 20.0;
                let mut spine = DensitySpine::new(density);
                spine.set_max_lines(ceiling);
                let n = spine.lines();
                assert!(
                    n.is_power_of_two(),
                    "density {density} with ceiling {ceiling} gave {n} lines"
                );
                for groups in [1usize, 2, 4, 8, 16] {
                    if groups > n {
                        continue;
                    }
                    let mut m = Mixer::new(n);
                    m.set_topology(crate::fdn::mixer::Topology::Rings { groups });
                    assert_eq!(
                        m.groups(),
                        groups,
                        "{n} lines asked for {groups} rings and got {}",
                        m.groups()
                    );
                }
            }
        }
    }

    /// A ceiling that is not a power of two is floored to one, rather than accepted and
    /// quietly breaking the invariant above.
    #[test]
    fn an_awkward_ceiling_is_floored_not_honoured() {
        for (asked, expect) in [(1usize, 1usize), (3, 2), (6, 4), (10, 8), (15, 8), (16, 16)] {
            let mut spine = DensitySpine::new(1.0);
            spine.set_max_lines(asked);
            assert_eq!(spine.max_lines(), expect, "ceiling {asked}");
        }
    }
}
