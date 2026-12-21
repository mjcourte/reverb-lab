//! Which bands are ringing above their neighbours, and by how much.

use crate::primitives::bank::BinBank;
use crate::primitives::envelope::coefficient;

/// The widest neighbourhood a bin's reference may be taken over, as a half-width in bins.
///
/// The median runs over a fixed array of this size so that nothing allocates inside
/// `process`. Thirty-two either side is already most of the spectrum at a low sharpness,
/// which is far wider than the setting is useful at.
pub const MAX_SPAN: usize = 32;

/// How far a bin's prominence must fall below the threshold before it is let go, in
/// decibels.
///
/// Fixed rather than exposed, as the gate's is and for the gate's reason: a bin sitting on
/// the threshold with no hysteresis chatters, and nobody has a use for choosing how much.
pub const HYSTERESIS_DB: f32 = 3.0;

/// How a detector is set up. Everything here is fixed at [`ResonanceDetector::new`].
///
/// Split from the dials that move because the span and the sharpness decide how many bins
/// there are, and a bin count cannot change while audio runs.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Analysis {
    /// The band to look in, in hertz.
    pub span_hz: (f32, f32),
    /// Bins to the auditory bandwidth. See [`BinBank::new`].
    pub sharpness: f32,
    /// Sections each bin cascades, which steepens its skirts.
    pub order: usize,
    /// The per-bin level's integration time, floored per bin by the bank.
    pub window_secs: f32,
}

impl Default for Analysis {
    /// The span a resonance is worth hunting in, at a sharpness near what `--bin ringing`
    /// measures ringing with, for about eighty bins.
    ///
    /// Below 40 Hz a bin is wider than the distance to DC and above 16 kHz there is
    /// nothing a narrow cut would be asked to fix.
    fn default() -> Self {
        Self {
            span_hz: (40.0, 16_000.0),
            sharpness: 3.0,
            order: 2,
            window_secs: 0.02,
        }
    }
}

/// The dials. Every one of these may move between blocks.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sensitivity {
    /// Half-width of the neighbourhood a bin is judged against, in auditory bandwidths.
    ///
    /// Wide and the reference is the broad shape of the spectrum, so a narrow peak stands
    /// out and a broad hump does not. Narrow and the reference follows the peak itself,
    /// and nothing stands out at all.
    ///
    /// In bandwidths rather than in bins, so that it stays orthogonal to the two settings
    /// it would otherwise be tangled with. The bank spaces its centres by a bin's own
    /// bandwidth, so a span in bins is already the same width in auditory terms at 100 Hz
    /// as at 10 kHz; but it is `sharpness` bins to the bandwidth, so a span in bins would
    /// also shrink in hertz every time the bank was sharpened. One unit, fixed in both.
    ///
    /// The bin count it works out to is clamped to [`MAX_SPAN`].
    pub span_erb: f32,
    /// How far above its neighbourhood a bin must stand to be flagged, in decibels.
    pub threshold_db: f32,
    /// How long a bin must hold its excess before the figure follows it, in seconds.
    ///
    /// The specificity dial. A resonance rings and a transient does not, so a long
    /// persistence rejects drum hits without the threshold having to be raised past the
    /// resonances that matter.
    ///
    /// Symmetric, which is not what a dynamics detector would do and is deliberate. A
    /// band's excess fluctuates, the more so the sharper the bank, because a level read
    /// over a window `T` from a bandwidth `B` has only about `2 B T` independent samples
    /// in it. A hold that rises slowly and falls quickly settles toward the *minimum* of
    /// that fluctuation rather than its mean, so it reads a resonance several decibels
    /// low, and worse the sharper the bank: the bias cancels the resolution the
    /// sharpening bought. One time constant both ways settles on the mean.
    ///
    /// Nothing is lost by being slow to let go, *as long as what reads it knows which
    /// figure is which*. A detector still naming a resonance 150 ms after it stopped has
    /// cost nothing, because the verdict is the only thing the hold is for. Anything
    /// wanting the amount rather than the verdict reads
    /// [`ResonanceDetector::excess_db`], which has no hold on it: a gain driven from the
    /// held figure cannot come off faster than this dial whatever its own release says,
    /// which is the trap `Suppressor::drive` is written the way it is to avoid.
    pub persistence_secs: f32,
    /// The band within which a bin may be flagged, in hertz. Everything by default.
    ///
    /// For working on a trouble band and leaving the rest alone: low mud, a harsh upper
    /// middle, a sibilant top. Distinct from [`Analysis::span_hz`], which is what gets
    /// *analysed*, and the distinction matters. A bin is judged against its neighbours, so
    /// narrowing the analysis span takes away the neighbours the new edge bins would have
    /// been judged against, and the weakest judgement in the band ends up at exactly the
    /// frequency the band was narrowed to. Narrowing the focus costs nothing and nothing
    /// in the reference changes: every bin is still judged against the whole spectrum, and
    /// only the verdict is restricted.
    ///
    /// So narrow this to choose what to act on, and narrow the span only to stop paying
    /// for bins nothing will ever act on.
    pub focus_hz: (f32, f32),
}

impl Default for Sensitivity {
    fn default() -> Self {
        Self {
            span_erb: 2.5,
            threshold_db: 6.0,
            persistence_secs: 0.15,
            focus_hz: (0.0, f32::INFINITY),
        }
    }
}

/// Per-bin prominence: how far each band stands above its own neighbourhood, held over
/// time.
///
/// Four stages, in order. The bank gives a level curve; a running median across it gives
/// the local spectral envelope; the difference is prominence rather than level, so a quiet
/// passage and a loud one read the same; and a one-pole on the difference is what
/// separates a resonance from a transient. `README.md` is why each is what it is.
///
/// The bank runs per sample because it is a filter. Everything after it runs once a block,
/// a judgement about a spectrum having nothing to say at audio rate, which is the same
/// reason the swell is set per block (`../README.md`).
#[derive(Clone, Debug)]
pub struct ResonanceDetector {
    bank: BinBank,
    dials: Sensitivity,
    /// Bins to the auditory bandwidth, as the bank settled on it. What turns
    /// [`Sensitivity::span_erb`] into a count of bins.
    bins_per_erb: f32,
    sample_rate: f32,
    /// The local spectral envelope, in decibels.
    envelope_db: Vec<f32>,
    /// The persistent excess over that envelope, in decibels. The output.
    prominence_db: Vec<f32>,
    /// The same excess before the hold, in decibels.
    ///
    /// Kept because the held figure cannot fall faster than the hold, so anything that
    /// wants to follow a resonance *stopping* has to read what the bank is saying now.
    excess_db: Vec<f32>,
    flagged: Vec<bool>,
    /// Sorting space for one median window. Never allocated inside `process`.
    window: [f32; 2 * MAX_SPAN + 1],
}

impl ResonanceDetector {
    /// Allocates, so this is `prepare` and not `process`.
    pub fn new(analysis: Analysis, dials: Sensitivity, sample_rate: f32) -> Self {
        let bank = BinBank::new(
            analysis.span_hz,
            analysis.sharpness,
            analysis.order,
            analysis.window_secs,
            sample_rate,
        );
        let n = bank.len();
        // What the bank settled on, which is not always what was asked for: it lowers the
        // sharpness to come in under its own bin bound.
        let bins_per_erb = bank
            .centres()
            .first()
            .map(|&f| bank.q()[0] * crate::primitives::bank::erb_hz(f) / f)
            .unwrap_or(1.0);
        Self {
            bank,
            dials,
            bins_per_erb,
            sample_rate,
            envelope_db: vec![0.0; n],
            prominence_db: vec![0.0; n],
            excess_db: vec![0.0; n],
            flagged: vec![false; n],
            window: [0.0; 2 * MAX_SPAN + 1],
        }
    }

    /// Change the dials. Real-time safe: none of these moves a bin.
    pub fn set_sensitivity(&mut self, dials: Sensitivity) {
        self.dials = dials;
    }

    pub fn sensitivity(&self) -> Sensitivity {
        self.dials
    }

    /// The bin centres the figures below are indexed by, in hertz.
    pub fn centres(&self) -> &[f32] {
        self.bank.centres()
    }

    /// The effective Q of each bin. What the searchlights were built to, for a tool that
    /// draws the bank or works out what a figure means.
    pub fn q(&self) -> &[f32] {
        self.bank.q()
    }

    pub fn len(&self) -> usize {
        self.bank.len()
    }

    /// The bank the figures are read from, for a reader that wants the levels themselves
    /// or a bin's own reading of the sinusoid in it.
    pub fn bank(&self) -> &BinBank {
        &self.bank
    }

    pub fn is_empty(&self) -> bool {
        self.bank.is_empty()
    }

    /// Analyse one block of a stereo pair.
    ///
    /// Detection is linked: one bank on the mono sum, which is the precedent the gate sets
    /// and for its reason. Two banks would be two judgements, and the suppressor this
    /// feeds would move one channel's band and not the other's, which lurches the image.
    ///
    /// The two slices must have equal length. Nothing here allocates, and there is no
    /// block bound to prepare against: the sum goes into the bank a sample at a time
    /// rather than through a buffer.
    pub fn process(&mut self, left: &[f32], right: &[f32]) {
        let n = left.len().min(right.len());
        for (&l, &r) in left[..n].iter().zip(&right[..n]) {
            self.bank.push(0.5 * (l + r));
        }
        self.bank.refresh_levels();
        self.judge(n);
    }

    /// Analyse one block of a mono signal.
    pub fn process_mono(&mut self, block: &[f32]) {
        self.bank.process(block);
        self.judge(block.len());
    }

    /// The three stages after the bank, run once for a block of `samples`.
    fn judge(&mut self, samples: usize) {
        if samples == 0 || self.bank.is_empty() {
            return;
        }
        self.local_envelope();

        // The persistence one-pole steps once a block, so its coefficient is in blocks and
        // follows the block length the host happens to send.
        let blocks_per_sec = self.sample_rate / samples as f32;
        let hold = coefficient(self.dials.persistence_secs, blocks_per_sec);
        let (on, off) = (
            self.dials.threshold_db,
            self.dials.threshold_db - HYSTERESIS_DB,
        );

        let focus = self.dials.focus_hz;
        let levels = self.bank.levels_db();
        for ((now, &level), &floor) in self.excess_db.iter_mut().zip(levels).zip(&self.envelope_db)
        {
            *now = (level - floor).max(0.0);
        }

        for (((held, flagged), &excess), &hz) in self
            .prominence_db
            .iter_mut()
            .zip(&mut self.flagged)
            .zip(&self.excess_db)
            .zip(self.bank.centres())
        {
            *held += (excess - *held) * hold;
            // Prominence is held for every bin whatever the focus, so a display still
            // shows the whole spectrum and only the verdict is narrowed.
            *flagged =
                hz >= focus.0 && hz <= focus.1 && if *flagged { *held > off } else { *held > on };
        }
    }

    /// The running median of the level curve, into `envelope_db`.
    ///
    /// A median and not a mean because the bin being judged is inside its own window: a
    /// mean lets a peak raise the reference it is measured against, so a tall enough
    /// resonance hides itself. A median cannot be moved by one member of its window, which
    /// is the property being bought, and it is the method `--bin ringing` already removes
    /// the damping tilt with.
    ///
    /// The span is given in auditory bandwidths and turned into bins here, so sharpening
    /// the bank widens the window in bins and leaves it where it was in hertz.
    ///
    /// The window shrinks at the ends of the span rather than reflecting, so the outermost
    /// bins are judged against what there is. Insertion sort over a fixed array, which for
    /// a window of tens is faster than anything cleverer and allocates nothing.
    fn local_envelope(&mut self) {
        let levels = self.bank.levels_db();
        let n = levels.len();
        let span = ((self.dials.span_erb.max(0.0) * self.bins_per_erb) as usize).clamp(1, MAX_SPAN);
        for k in 0..n {
            let lo = k.saturating_sub(span);
            let hi = (k + span + 1).min(n);
            let mut count = 0usize;
            for &v in &levels[lo..hi] {
                // Insert in place, which keeps the array sorted as it fills.
                let mut i = count;
                while i > 0 && self.window[i - 1] > v {
                    self.window[i] = self.window[i - 1];
                    i -= 1;
                }
                self.window[i] = v;
                count += 1;
            }
            self.envelope_db[k] = self.window[count / 2];
        }
    }

    /// How far each bin stands above its neighbourhood, in decibels, held over time.
    ///
    /// Prominence and not level: a figure here does not move when the whole signal gets
    /// louder. Zero means a bin level with its neighbours, which is what most of a
    /// spectrum is.
    pub fn prominence_db(&self) -> &[f32] {
        &self.prominence_db
    }

    /// How far each bin stands above its neighbourhood right now, before the hold.
    ///
    /// [`ResonanceDetector::prominence_db`] is this smoothed by
    /// [`Sensitivity::persistence_secs`], which is what makes it steady enough to decide
    /// on. It is also what stops it falling quickly, so this is the figure to read when
    /// following a resonance that has stopped rather than deciding whether one is there.
    pub fn excess_db(&self) -> &[f32] {
        &self.excess_db
    }

    /// Which bins are past the threshold and inside [`Sensitivity::focus_hz`], with
    /// [`HYSTERESIS_DB`] of hysteresis.
    pub fn flagged(&self) -> &[bool] {
        &self.flagged
    }

    /// The local spectral envelope each bin is judged against, in decibels.
    ///
    /// The reference rather than the verdict. Worth reading when a figure is surprising,
    /// because a detector that has found nothing and one whose reference has risen to meet
    /// the peak look identical from [`ResonanceDetector::prominence_db`] alone.
    pub fn envelope_db(&self) -> &[f32] {
        &self.envelope_db
    }

    /// The most prominent flagged bin, as (hertz, decibels above its neighbourhood).
    ///
    /// Flagged, so a focus band narrows what this can return.
    ///
    /// `None` when nothing is flagged, which is the common case and not a failure.
    pub fn strongest(&self) -> Option<(f32, f32)> {
        self.prominence_db
            .iter()
            .enumerate()
            .filter(|&(k, _)| self.flagged.get(k).copied().unwrap_or(false))
            .max_by(|a, b| a.1.total_cmp(b.1))
            .map(|(k, &db)| (self.bank.centres().get(k).copied().unwrap_or(0.0), db))
    }

    pub fn reset(&mut self) {
        self.bank.reset();
        self.envelope_db.fill(0.0);
        self.prominence_db.fill(0.0);
        self.flagged.fill(false);
    }
}
