//! Pulling down the bands the detector named, which is the half that acts.

use super::detector::{Analysis, ResonanceDetector};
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
/// the band rings, so a gain that moved faster would be following its sidechain's
/// variance and not the music. Read off the **bell's** Q, because the sidechain that
/// drives the gain is one bell wide and that is the width the level is read over.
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

/// How long the sidechain's reference takes to follow a band's usual loudness, seconds.
///
/// Long against anything being followed, because it is a yardstick and not a follower,
/// and it is the fall alone that takes this long. The rise is immediate: a yardstick has
/// to be set by the note that is sounding and not by the one before it, and one that
/// climbed on its own time constant added 40 ms to the onset. Falling slowly is what
/// carries it across the gaps in a figure.
const FAST_REF_SECS: f32 = 1.0;

/// What a band keeps of the depth once it counts as sustained.
///
/// A resonance suppressor is at its most destructive on a note that is held: taking the
/// full cut out of one hollows the instrument, where the same cut on a palm mute passes
/// unnoticed because nothing is there long enough to miss. So depth is spent on what is
/// brief and withheld from what is not, and this is how much is withheld.
///
/// It is a decision and not a side effect. The same number arose by accident from the
/// sidechain's reference sitting above its own scatter, which left a steady tone reading
/// nine tenths present and nobody watching the figure.
pub const SUSTAINED_DEPTH: f32 = 0.5;

/// How long a band must keep sounding before it is cut at [`SUSTAINED_DEPTH`], seconds.
///
/// Long against a note and short against a drone. Below this a band is still being given
/// the benefit of the doubt, which is what a palm-muted figure needs.
const SUSTAIN_SECS: f32 = 0.5;

/// How quickly a band stops counting as sustained once it goes quiet, seconds.
///
/// Much shorter than the rise, and that asymmetry is the point. A figure of short notes
/// energises its band again and again, so a symmetric measure accumulates through the
/// gaps and reads a palm-muted riff as a drone: measured, it left only 1.6 dB between
/// held and brief where the law asks for the difference between full depth and half.
const SUSTAIN_FORGET_SECS: f32 = 0.08;

/// How present a band must read before it counts towards being sustained.
///
/// Low, because what it has to distinguish is sounding from silent and not loud from
/// quiet. The sidechain scatters by several decibels on material that is not changing,
/// so a gate near the middle reads a held tone as intermittent and the quick forget
/// above then stops it ever counting as sustained: at 0.3 a held resonance kept 8.8 dB
/// of a 12 dB ceiling where the law asks for 6.
const SUSTAIN_ON: f32 = 0.2;

/// What share of its usual prominence a band must still show to read as fully present.
///
/// A level read over a window `T` from a bandwidth `B` has about `2BT` independent
/// samples in it, which at the sidechain's width is close to one, so its reading scatters
/// by several decibels on material that is not changing at all. Full presence has to sit
/// below the reference by about that much or a steady resonance never reaches full depth:
/// at parity it measured 10.6 dB of cut against a ceiling of 12. Set so that a steady
/// band reads *fully* present: presence answers whether a band is sounding, and how deep
/// to cut a band that keeps sounding is [`SUSTAINED_DEPTH`]'s business and not its.
const PRESENT_FRACTION: f32 = 0.45;

/// The quietest reference worth measuring against, in decibels of prominence.
///
/// Below this the band has nothing in it and the comparison would be noise against noise.
const FAST_REF_FLOOR_DB: f32 = 1.0;

/// Blocks a second, for the one-poles that step once a block.
fn blocks_per_sec_of(sample_rate: f32, samples: usize) -> f32 {
    sample_rate / samples as f32
}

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
    /// The shortest a bell's gain may take to move, in seconds, from the bell's own ring
    /// time at that frequency.
    floor_secs: Vec<f32>,
    /// The detector bins inside each bell, as a half-open range.
    bins: Vec<(usize, usize)>,
    /// A second detector at one bin to the auditory bandwidth, which is the bells' own
    /// width, feeding the amount.
    ///
    /// The sharp bank is what can tell a resonance from its neighbours, and a bin that
    /// narrow cannot be read quickly: its window is floored at two of its ring times,
    /// 39 ms at 220 Hz against the bell's 13. So the sharp bank says *which* bells are
    /// resonant and this one says *when*, which is the same split `drive` already makes
    /// between the verdict and the amount, one level further down.
    fast: ResonanceDetector,
    /// What the sidechain reads when the band is fully present, in decibels.
    ///
    /// A peak follower with a slow decay, so `presence` is a ratio against the bell's own
    /// recent loudest rather than against a decibel figure chosen here. A bell-wide bin
    /// cannot say how prominent a narrow resonance is, only whether its band is sounding,
    /// so what it is asked for is a shape between zero and one and never a depth.
    fast_ref: Vec<f32>,
    /// How sustained each band is, from zero at its onset to one once it has been
    /// sounding for [`SUSTAIN_SECS`].
    sustain: Vec<f32>,
    /// The fast detector's bins inside each bell, as `bins` is for the sharp one.
    fast_bins: Vec<(usize, usize)>,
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
                // The bell's own ring time and not the sharp bin's. The gain is driven
                // by a sidechain at this bandwidth, so this is the width the level is
                // actually read over: 6.6 ms at 220 Hz against the sharp bin's 20.
                let q = bandwidth_q(f, erb_hz(f), sample_rate);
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

        // Sharpness one puts a bin on each auditory bandwidth, which is where the bells
        // are, so the two grids line up without either being told about the other. The
        // window asked for is under every per-bin floor, so what binds is the bin's own
        // ring time and the sidechain is as quick as its bandwidth allows.
        let fast = ResonanceDetector::new(
            Analysis {
                span_hz: (low, high),
                sharpness: 1.0,
                // One section. Order steepens a bin's skirts, which is how the sharp bank
                // tells a resonance from its neighbours; this one is only reading the
                // level of a band already judged, so the steepness buys nothing and the
                // sections would be paid for every sample.
                order: 1,
                // Above the per-bin floor on purpose. At the floor a bin holds about one
                // independent sample, so its reading scatters by several decibels and a
                // steady resonance reached only 10.7 dB of a 12 dB ceiling. This is the
                // shortest window that still reads full depth.
                window_secs: 0.020,
            },
            detector.sensitivity(),
            sample_rate,
        );
        let fast_centres = fast.centres();
        let fast_bins = centres
            .iter()
            .map(|&f| {
                let half = 0.5 * erb_hz(f);
                let lo = fast_centres.partition_point(|&c| c < f - half);
                let hi = fast_centres.partition_point(|&c| c <= f + half);
                if hi > lo {
                    (lo, hi)
                } else {
                    let k = nearest_bin(fast_centres, f);
                    (k, (k + 1).min(fast_centres.len()))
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
            fast_ref: vec![0.0; n],
            sustain: vec![0.0; n],
            fast,
            fast_bins,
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
    pub fn drive(&mut self, detector: &ResonanceDetector, left: &[f32], right: &[f32]) {
        let samples = left.len().min(right.len());
        if samples == 0 {
            return;
        }
        self.fast.process(&left[..samples], &right[..samples]);
        let threshold = detector.sensitivity().threshold_db;
        let prominence = detector.excess_db();
        let quick = self.fast.excess_db();
        let flagged = detector.flagged();
        let per_sec = blocks_per_sec_of(self.sample_rate, samples);
        let forget = coefficient(FAST_REF_SECS, per_sec);
        let settling = coefficient(SUSTAIN_SECS, per_sec);
        let forgetting = coefficient(SUSTAIN_FORGET_SECS, per_sec);
        let depth = self.depth_db();
        let trim = SPEED_RANGE.powf(-self.speed);
        let attack = between(ATTACK_SECS, self.amount) * trim;
        let release = between(RELEASE_SECS, self.amount) * trim;

        self.engaged = false;
        for k in 0..self.centres.len() {
            // Armed by the sharp bank, which is the only thing that can tell a resonance
            // from the band around it, and that judgement carries its persistence and its
            // hysteresis. A bell nothing has armed is not cut however loud it gets.
            let (lo, hi) = self.bins[k];
            let armed = flagged[lo..hi].iter().any(|&f| f);

            // Then the amount, from the sidechain at the bell's own width. Max and not
            // mean for the reason the sharp path took the max: a bell holds more than one
            // reading only where the grids do not line up, and the bell is the thing that
            // has to cut whatever is loudest in it.
            let mut peak = f32::NEG_INFINITY;
            if armed {
                for (&p, &f) in prominence[lo..hi].iter().zip(&flagged[lo..hi]) {
                    if f {
                        peak = peak.max(p);
                    }
                }
            }

            // How present the band is right now, as a share of its own recent loudest.
            // The sidechain is one bell wide, so it answers quickly and says nothing
            // about depth; the ratio turns it into the shape the cut follows.
            let (flo, fhi) = self.fast_bins[k];
            let now = quick[flo..fhi].iter().copied().fold(0.0f32, f32::max);
            let reference = &mut self.fast_ref[k];
            // Up at once and down slowly. The yardstick has to be established by the note
            // that is sounding, not by the one before it: a reference that rises on its
            // own time constant is a gate that opens late, which measured as 40 ms added
            // to the onset. Falling slowly is what makes it survive the gaps.
            *reference = if now > *reference {
                now
            } else {
                *reference + (now - *reference) * forget
            };
            let presence = if *reference > FAST_REF_FLOOR_DB {
                (now / (*reference * PRESENT_FRACTION)).clamp(0.0, 1.0)
            } else {
                0.0
            };
            // How long it has been going on, and so how much of the depth it is allowed.
            // Slow to accumulate and quick to forget, so that a run of short notes keeps
            // its full depth and only something that really does not stop loses any.
            let sounding = f32::from(presence > SUSTAIN_ON);
            let settled = &mut self.sustain[k];
            let rate = if sounding > *settled {
                settling
            } else {
                forgetting
            };
            *settled += (sounding - *settled) * rate;
            let allowed = 1.0 - *settled * (1.0 - SUSTAINED_DEPTH);

            let over = ((peak - threshold) / KNEE_DB).clamp(0.0, 1.0);
            let target = -depth * self.weight[k] * over * presence * allowed;

            let cut = &mut self.cut_db[k];
            let wanted = if target < *cut { attack } else { release };
            *cut += (target - *cut) * coefficient(wanted.max(self.floor_secs[k]), per_sec);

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

    /// Work the gains out from one block of a mono signal, as [`Suppressor::drive`] does
    /// from a stereo pair.
    pub fn drive_mono(&mut self, detector: &ResonanceDetector, block: &[f32]) {
        self.drive(detector, block, block);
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
