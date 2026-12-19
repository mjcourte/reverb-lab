//! Pulling down the bands the detector named, which is the half that acts.

use super::detector::ResonanceDetector;
use crate::primitives::bank::erb_hz;
use crate::primitives::envelope::coefficient;
use crate::primitives::magnitude::{bandwidth_q, Biquad};

/// The deepest cut Amount reaches, in decibels.
///
/// Chosen so that the whole dial does something. The band goes on getting flatter right
/// to the top, by about the same amount per step; at twice this the effect was four
/// fifths spent by Amount 0.6 and the rest of the travel only deepened a cut nobody
/// could hear deepen. `README.md` has both sweeps. What it gives up is headroom: a
/// resonance needing more than this wants a second instance, not a hotter dial.
pub const DEPTH_MAX_DB: f32 = 12.0;

/// How far past the threshold a band must stand for its cut to reach full depth, in
/// decibels.
///
/// The soft knee, and it is what stops a band snapping to full depth the moment the
/// detector flags it. Six decibels, which `README.md` measures as about the span between
/// a resonance that is just detectable and one that is plainly a problem.
pub const KNEE_DB: f32 = 6.0;

/// How far either end of the Speed trim scales the time constants.
pub const SPEED_RANGE: f32 = 4.0;

/// How many of a band's own ring times its gain takes to move, at the least.
///
/// The bound the whole time law rests on. A band's level cannot be measured faster than
/// the band rings, so a gain that moved faster would be following the detector's variance
/// and not the music. Read off the **detector's** Q rather than the bell's, because the
/// detector is the slower of the two and is therefore the one that binds.
const MIN_RING_TIMES: f32 = 1.0;

/// Attack at Amount zero and at Amount one, in seconds, before the ring-time floor.
const ATTACK_SECS: (f32, f32) = (0.080, 0.002);

/// Release at Amount zero and at Amount one, in seconds, before the floor.
///
/// Longer than the attack at both ends. The detector's hold is deliberately symmetric and
/// its `DEAD-ENDS.md` says the asymmetry belongs here instead: a suppressor that lets go
/// as fast as it takes hold chatters on a note that is merely loud.
///
/// The fast end is under every band's ring-time floor, so at the top of the dial it is
/// the floor that binds and the release is as quick as the band can be measured. Longer
/// than this and the figure here is what a player hears instead, which was the old fast
/// end of 30 ms: a cut that stayed on 344 ms after a 220 Hz resonance stopped, against
/// the 203 ms the analysis bank cannot do better than.
const RELEASE_SECS: (f32, f32) = (0.120, 0.008);

/// The shallowest cut a bell is run for at all, in decibels.
///
/// Below this a bell is left out of the cascade for the block. It is not a tolerance on
/// the sound, because a bell this flat changes nothing audible; it is what lets the cost
/// fall away when nothing is being cut. The state is **not** cleared when a bell drops
/// out: a flat bell holds `x1 == y1` and `x2 == y2`, and that equality is what makes it
/// transparent again when it comes back, however stale the numbers in it have become.
/// Zeroing them would break the equality and the bell would restart with a step.
const SILENT_CUT_DB: f32 = 0.01;

/// A cascade of bells over the bands the detector named, with one gain per bell.
///
/// The acting half. The detector decides and this moves gain, and the two are separate
/// because the decision is worth having on its own: `../README.md` is the case.
///
/// **One bell per auditory bandwidth**, parked across the detector's own span and never
/// moved. A bell that chased the flagged peak would be a notch sliding under the signal,
/// which zippers; a fixed grid has nothing to retarget, and its composite response is the
/// product of its sections, which [`Suppressor::response_db_at`] evaluates exactly.
///
/// Three calls a block, in this order:
///
/// ```text
///     detector.process(l, r)      the bank, the median, the hold
///     suppressor.drive(&detector) per-bell gains, from the prominence it just read
///     suppressor.process(l, r)    the cascade
/// ```
///
/// Driving before the detector has run uses the previous block's verdict, which is stale
/// by one block rather than wrong; driving not at all leaves the gains where they were.
#[derive(Clone, Debug)]
pub struct Suppressor {
    centres: Vec<f32>,
    q: Vec<f32>,
    /// The shortest a bell's gain may take to move, in seconds, from the detector's own
    /// ring time at that frequency.
    floor_secs: Vec<f32>,
    /// The detector bins inside each bell, as a half-open range.
    bins: Vec<(usize, usize)>,
    /// What the band bounds leave of each bell, from zero at a bound to one a bandwidth
    /// inside it.
    weight: Vec<f32>,
    /// The smoothed cut, in decibels and never positive.
    cut_db: Vec<f32>,
    /// Which bells are in the cascade this block.
    live: Vec<bool>,
    cascades: [Vec<Biquad>; 2],
    /// Set while any bell is live, so a resting suppressor costs one branch a block.
    engaged: bool,
    sample_rate: f32,
    amount: f32,
    speed: f32,
    band_hz: (f32, f32),
}

/// Between two times, geometrically, which is how a time constant is interpolated.
fn between(ends: (f32, f32), t: f32) -> f32 {
    ends.0 * (ends.1 / ends.0).powf(t.clamp(0.0, 1.0))
}

impl Suppressor {
    /// A cascade over the bands `detector` analyses. Allocates, so this is `prepare`.
    ///
    /// Starts at Amount zero, which is a bypass, with the band open across the whole
    /// span.
    pub fn new(detector: &ResonanceDetector, sample_rate: f32) -> Self {
        let bins = detector.centres();
        let (low, high) = match (bins.first(), bins.last()) {
            (Some(&l), Some(&h)) => (l, h),
            _ => (1.0, 1.0),
        };

        // Step by the bandwidth of the bell just placed, as `bank.rs` steps by its own.
        // Resolution comes from the filter's width, so the spacing is derived and is not
        // a caller's to set.
        let mut centres = Vec::new();
        let mut f = low;
        while f <= high {
            centres.push(f);
            f += erb_hz(f);
        }

        // Through `bandwidth_q` and not `f / erb_hz(f)`, which is the same number only
        // well below Nyquist. A bell asked for the latter comes out 17 % narrow at a
        // third of Nyquist and 59 % narrow at two thirds, so at 44.1 kHz the top of the
        // span would be a bell in name only. See `bandwidth_q`.
        let q: Vec<f32> = centres
            .iter()
            .map(|&f| bandwidth_q(f, erb_hz(f), sample_rate))
            .collect();
        let floor_secs = centres
            .iter()
            .map(|&f| {
                let nearest = nearest_bin(bins, f);
                let q = detector.q().get(nearest).copied().unwrap_or(1.0);
                MIN_RING_TIMES * q / (core::f32::consts::PI * f)
            })
            .collect();
        let spans = centres
            .iter()
            .map(|&f| {
                let half = 0.5 * erb_hz(f);
                let lo = bins.partition_point(|&c| c < f - half);
                let hi = bins.partition_point(|&c| c <= f + half);
                // A bell wider than the bin spacing always holds some; a bank sparser
                // than the bells does not, and then the nearest one speaks for it.
                if hi > lo {
                    (lo, hi)
                } else {
                    let k = nearest_bin(bins, f);
                    (k, (k + 1).min(bins.len()))
                }
            })
            .collect();

        let n = centres.len();
        let rest = vec![Biquad::peaking(1_000.0, 1.0, 0.0, sample_rate); n];
        let mut suppressor = Self {
            centres,
            q,
            floor_secs,
            bins: spans,
            weight: vec![0.0; n],
            cut_db: vec![0.0; n],
            live: vec![false; n],
            cascades: [rest.clone(), rest],
            engaged: false,
            sample_rate,
            amount: 0.0,
            speed: 0.0,
            band_hz: (low, high),
        };
        suppressor.set_band((low, high));
        suppressor
    }

    /// How hard and how fast, from zero to one. Zero is a bypass.
    ///
    /// The macro. It opens the depth and shortens both time constants together, so one
    /// dial runs from doing nothing to doing too much and the useful settings are in
    /// between. The times stay floored by the ring time whatever this asks for.
    pub fn set_amount(&mut self, amount: f32) {
        self.amount = amount.clamp(0.0, 1.0);
    }

    /// The trim over the macro's times, from -1 for slower to 1 for faster.
    ///
    /// Scales both time constants by up to [`SPEED_RANGE`] either way and touches the
    /// depth not at all, so a source that wants the Amount's depth at a different pace
    /// has somewhere to say so. Neutral at zero, which is where the macro's own coupling
    /// stands.
    pub fn set_speed(&mut self, speed: f32) {
        self.speed = speed.clamp(-1.0, 1.0);
    }

    /// The band to act in, in hertz, with a raised-cosine shoulder a bandwidth wide
    /// inside each bound.
    ///
    /// **Not** the detector's [`Sensitivity::focus_hz`](super::Sensitivity), which is a
    /// hard edge on the verdict: with that as the bound a bell just inside would take
    /// full depth and its neighbour just outside none, so dragging the dial would step
    /// the sound instead of sweeping it. The shoulder is what makes the bound a control
    /// rather than a switch, and the detector is left judging the whole spectrum.
    ///
    /// A bell whose shoulder is zero holds unity and stays out of the cascade, so the
    /// cost of the thing follows the width of the band.
    pub fn set_band(&mut self, band_hz: (f32, f32)) {
        self.band_hz = band_hz;
        let (low, high) = band_hz;
        for (w, &f) in self.weight.iter_mut().zip(&self.centres) {
            let bandwidth = erb_hz(f);
            let inside = ((f - low) / bandwidth).min((high - f) / bandwidth);
            let t = inside.clamp(0.0, 1.0);
            *w = 0.5 - 0.5 * (core::f32::consts::PI * t).cos();
        }
    }

    pub fn amount(&self) -> f32 {
        self.amount
    }

    pub fn speed(&self) -> f32 {
        self.speed
    }

    pub fn band_hz(&self) -> (f32, f32) {
        self.band_hz
    }

    /// The bell centres the cuts below are indexed by, in hertz.
    pub fn centres(&self) -> &[f32] {
        &self.centres
    }

    /// The Q each bell is designed at, which realises one auditory bandwidth.
    ///
    /// Not `centre / erb`, and further from it the higher the bell sits: see
    /// [`bandwidth_q`].
    pub fn q(&self) -> &[f32] {
        &self.q
    }

    /// What each bell is currently cutting, in decibels and never positive.
    pub fn cut_db(&self) -> &[f32] {
        &self.cut_db
    }

    /// The deepest cut the current Amount can reach, in decibels.
    pub fn depth_db(&self) -> f32 {
        self.amount * DEPTH_MAX_DB
    }

    pub fn len(&self) -> usize {
        self.centres.len()
    }

    pub fn is_empty(&self) -> bool {
        self.centres.is_empty()
    }

    /// The composite response of the whole cascade at one frequency, in decibels.
    ///
    /// Read off the coefficients rather than measured, so a display draws the curve the
    /// filters actually have and not a sum of what each was asked for. Exact, because a
    /// cascade's magnitude is the product of its sections'.
    pub fn response_db_at(&self, hz: f32) -> f32 {
        let product: f32 = self.cascades[0]
            .iter()
            .zip(&self.live)
            .filter(|&(_, &live)| live)
            .map(|(section, _)| section.magnitude_at(hz, self.sample_rate))
            .product();
        20.0 * product.max(1e-30).log10()
    }

    /// Work out each bell's gain from what the detector just read.
    ///
    /// `samples` is the block the detector was given, which is what puts the one-pole's
    /// coefficient in blocks: the gains step once a block, as the detector's own hold
    /// does, because a spectrum has nothing to say at audio rate.
    ///
    /// A bell takes the **maximum** excess over the detector bins inside it and not the
    /// mean. The bins are finer than the bells by the detector's sharpness, so a mean
    /// would dilute a narrow resonance against the quiet bins either side of it, and the
    /// bell is the thing that has to cut it.
    ///
    /// **Whether** to cut is the detector's held verdict, hysteresis and persistence and
    /// all. **How much** is the excess the bank is reading now. The two are split because
    /// the held figure cannot fall faster than the hold, so a gain driven by it lets go
    /// on the detector's schedule however short its own release: measured, the cut was
    /// still 90 % on 477 ms after a resonance stopped, of which the flag alone was 357.
    /// The verdict stays held because that is what it is for, and the hysteresis on it is
    /// what stops the amount chattering now that the amount can move quickly.
    pub fn drive(&mut self, detector: &ResonanceDetector, samples: usize) {
        if samples == 0 {
            return;
        }
        let threshold = detector.sensitivity().threshold_db;
        let prominence = detector.excess_db();
        let flagged = detector.flagged();
        let blocks_per_sec = self.sample_rate / samples as f32;
        let depth = self.depth_db();
        let trim = SPEED_RANGE.powf(-self.speed);
        let attack = between(ATTACK_SECS, self.amount) * trim;
        let release = between(RELEASE_SECS, self.amount) * trim;

        self.engaged = false;
        for k in 0..self.centres.len() {
            let (lo, hi) = self.bins[k];
            let mut peak = f32::NEG_INFINITY;
            for (&p, &f) in prominence[lo..hi].iter().zip(&flagged[lo..hi]) {
                if f {
                    peak = peak.max(p);
                }
            }
            let over = ((peak - threshold) / KNEE_DB).clamp(0.0, 1.0);
            let target = -depth * self.weight[k] * over;

            let cut = &mut self.cut_db[k];
            let wanted = if target < *cut { attack } else { release };
            *cut += (target - *cut) * coefficient(wanted.max(self.floor_secs[k]), blocks_per_sec);

            self.live[k] = *cut < -SILENT_CUT_DB;
            self.engaged |= self.live[k];
            if self.live[k] {
                let (f, q) = (self.centres[k], self.q[k]);
                for cascade in &mut self.cascades {
                    cascade[k].set_peaking(f, q, *cut, self.sample_rate);
                }
            } else {
                *cut = 0.0;
            }
        }
    }

    /// Cut one block of a stereo pair, in place.
    ///
    /// One set of gains for both channels, as detection is linked and for the gate's
    /// reason: one channel's band moved and not the other's lurches the image.
    ///
    /// Bell by bell over the whole block rather than sample by sample over the cascade.
    /// Within a block the coefficients are fixed, so a cascade is linear and time
    /// invariant and the two orders give the same output; this one costs a branch a bell
    /// a block instead of one a sample, which is what makes dropping a flat bell free.
    pub fn process(&mut self, left: &mut [f32], right: &mut [f32]) {
        if !self.engaged {
            return;
        }
        for (k, &live) in self.live.iter().enumerate() {
            if !live {
                continue;
            }
            for (cascade, channel) in self.cascades.iter_mut().zip([&mut *left, right]) {
                for x in channel.iter_mut() {
                    *x = cascade[k].process(*x);
                }
            }
        }
    }

    /// Cut one block of a mono signal, in place, through the first cascade.
    pub fn process_mono(&mut self, block: &mut [f32]) {
        if !self.engaged {
            return;
        }
        for (k, &live) in self.live.iter().enumerate() {
            if live {
                for x in block.iter_mut() {
                    *x = self.cascades[0][k].process(*x);
                }
            }
        }
    }

    pub fn reset(&mut self) {
        for cascade in &mut self.cascades {
            for section in cascade.iter_mut() {
                section.reset();
            }
        }
        self.cut_db.fill(0.0);
        self.live.fill(false);
        self.engaged = false;
    }
}

/// The bin whose centre is closest to `hz` in log frequency.
fn nearest_bin(centres: &[f32], hz: f32) -> usize {
    let mut best = (0usize, f32::MAX);
    for (k, &c) in centres.iter().enumerate() {
        let d = (c / hz).ln().abs();
        if d < best.1 {
            best = (k, d);
        }
    }
    best.0
}
