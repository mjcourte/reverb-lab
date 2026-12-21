//! The tonal partials a signal holds, each placed, measured and followed from block to
//! block.
//!
//! A reader over [`ResonanceDetector`], not a second analyser. The detector decides which
//! bins stand proud of their neighbours and have held there; a partial is a flagged bin
//! that is also louder than both its neighbours, so a tone's skirts count once. Its
//! frequency is the bank's own reading of the one sinusoid that would give that bin and
//! its neighbours their levels, [`BinBank::sinusoid_hz`](crate::BinBank::sinusoid_hz),
//! which is precise where the bin's centre is not.
//!
//! What it cannot do is set out in `README.md`: two partials closer than a few bins read
//! as one between them, and the bottom octaves of a reverb tail have no steady pitch to
//! read on the time scale a bin sees.

use super::detector::ResonanceDetector;

/// The most partials followed at once. The least prominent are dropped past it.
///
/// Fixed so nothing allocates in [`Partials::update`]. A held chord flags a handful of
/// bins and its partials are fewer, so this is headroom rather than a limit anything
/// tonal reaches.
pub const MAX_PARTIALS: usize = 32;

/// One tonal partial, as read at the end of a block.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Partial {
    /// The same number for as long as the partial is followed, and never reused.
    pub id: u32,
    pub hz: f32,
    /// The sinusoid's own level, decibels root mean square: the bin's reading with the
    /// bin's response at `hz` taken back out.
    pub level_db: f32,
    /// How far the bin stands above its neighbourhood, from the detector.
    pub prominence_db: f32,
    /// How long the partial has been followed, in seconds. Zero in the block it appears.
    pub age_secs: f32,
}

/// The partials in the detector's last block, followed from the one before.
#[derive(Clone, Debug)]
pub struct Partials {
    now: Vec<Partial>,
    before: Vec<Partial>,
    next_id: u32,
    sample_rate: f32,
}

impl Partials {
    /// Allocates its two lists, so this is `prepare` and not `process`.
    pub fn new(sample_rate: f32) -> Self {
        Self {
            now: Vec::with_capacity(MAX_PARTIALS),
            before: Vec::with_capacity(MAX_PARTIALS),
            next_id: 0,
            sample_rate,
        }
    }

    /// Read the partials off a detector that has just analysed a block of `samples`.
    ///
    /// A partial in this block continues one from the last if it lies within one bin
    /// bandwidth of it, the nearest first and the most prominent choosing first. One
    /// bandwidth because that is what the bank can tell apart: anything nearer is the same
    /// partial as far as the bank can say, and anything further is a different one.
    pub fn update(&mut self, detector: &ResonanceDetector, samples: usize) {
        core::mem::swap(&mut self.now, &mut self.before);
        self.now.clear();
        self.find(detector);

        // Most prominent first, so two partials wanting one predecessor settle on the one
        // more likely to be what it was.
        sort_by(&mut self.now, |a, b| {
            b.prominence_db.total_cmp(&a.prominence_db)
        });
        let block_secs = samples as f32 / self.sample_rate.max(1.0);
        let mut claimed = [false; MAX_PARTIALS];
        let bank = detector.bank();
        for p in &mut self.now {
            let reach = bandwidth_hz(bank.centres(), bank.q(), p.hz);
            let mut best: Option<(usize, f32)> = None;
            for (i, old) in self.before.iter().enumerate() {
                let gap = (old.hz - p.hz).abs();
                if !claimed[i] && gap <= reach && best.is_none_or(|(_, g)| gap < g) {
                    best = Some((i, gap));
                }
            }
            match best {
                Some((i, _)) => {
                    claimed[i] = true;
                    p.id = self.before[i].id;
                    p.age_secs = self.before[i].age_secs + block_secs;
                }
                None => {
                    p.id = self.next_id;
                    self.next_id = self.next_id.wrapping_add(1);
                }
            }
        }
        sort_by(&mut self.now, |a, b| a.hz.total_cmp(&b.hz));
    }

    /// The candidates in this block, unidentified, the most prominent kept past
    /// [`MAX_PARTIALS`].
    fn find(&mut self, detector: &ResonanceDetector) {
        let bank = detector.bank();
        let levels = bank.levels_db();
        let flagged = detector.flagged();
        let prominence = detector.prominence_db();
        for k in 1..levels.len().saturating_sub(1) {
            let summit = levels[k] >= levels[k - 1] && levels[k] > levels[k + 1];
            if !(summit && flagged[k]) {
                continue;
            }
            let Some(hz) = bank.sinusoid_hz(k) else {
                continue;
            };
            let candidate = Partial {
                id: 0,
                hz,
                level_db: bank.sinusoid_level_db(k, hz),
                prominence_db: prominence[k],
                age_secs: 0.0,
            };
            if self.now.len() < MAX_PARTIALS {
                self.now.push(candidate);
            } else if let Some(weakest) = self
                .now
                .iter_mut()
                .min_by(|a, b| a.prominence_db.total_cmp(&b.prominence_db))
                .filter(|w| w.prominence_db < candidate.prominence_db)
            {
                *weakest = candidate;
            }
        }
    }

    /// The partials in the last block, rising in frequency.
    pub fn partials(&self) -> &[Partial] {
        &self.now
    }

    pub fn reset(&mut self) {
        self.now.clear();
        self.before.clear();
    }
}

/// One bin's bandwidth at `hz`, from the bin whose centre is nearest.
fn bandwidth_hz(centres: &[f32], q: &[f32], hz: f32) -> f32 {
    let k = centres
        .partition_point(|&c| c < hz)
        .min(centres.len().saturating_sub(1));
    centres
        .get(k)
        .zip(q.get(k))
        .map_or(0.0, |(&c, &q)| c / q.max(1e-3))
}

/// An insertion sort, which allocates nothing and is the quickest thing at this length.
fn sort_by(v: &mut [Partial], before: impl Fn(&Partial, &Partial) -> core::cmp::Ordering) {
    for i in 1..v.len() {
        let mut j = i;
        while j > 0 && before(&v[j], &v[j - 1]).is_lt() {
            v.swap(j, j - 1);
            j -= 1;
        }
    }
}
