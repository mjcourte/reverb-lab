//! What the audio thread tells a panel about the sound going past it.
//!
//! Everything here is in decibels and none of it is a parameter. Nothing sets these,
//! no host automates them, and a saved patch does not carry them, so they travel beside
//! the parameters in an `Arc` of their own rather than inside them, the way the editor's
//! own state does.
//!
//! A [`Pair`] is a level and the reduction over it, which is the shape every device that
//! moves gain reports in: the compressor, the gate, the ducker. One implementation of the
//! ballistics, one per device in a [`Meters`], and [`editor::meter_pair`](crate::editor)
//! draws one. The level is the key the detector heard rather than a level leaving,
//! because the key is what the threshold is compared against.
//!
//! `editor/README.md` is why this is not a parameter, and why the ballistics are here.
//!
//! **The ballistics are here and not in the widget**, because the audio thread is the one
//! that knows how much time has passed. A panel falls at its frame rate, which is whatever
//! the host and the display between them decide, and a meter that emptied faster on a
//! 144 Hz screen than on a 60 Hz one would be reporting the screen. The widget draws the
//! number it is handed and nothing else.
//!
//! **Rise is instant and fall is slow**, which is what a meter is for: a peak that lasted
//! one block is a peak that happened, and a needle that averaged it away would be hiding
//! the thing being metered. The fall rates are the only invention in the file, and they are
//! the two constants below.
//!
//! The balance is a different kind of number and [`Balance`] is what makes it: not a
//! level but the difference between two of them, taken through the A-weighting curve on
//! both sides so that a wet signal is compared with the source the way it would be heard.
//! The window, the gate and the hold are inventions in the same sense the fall rates are,
//! and they sit here for the same reason.

use dsp_core::util::db_to_lin;
use dsp_core::{Loudness, DEPTH_MAX_DB};
use nice_plug::prelude::Buffer;
use std::sync::atomic::{AtomicU32, Ordering};

/// The quietest level a meter shows.
///
/// Sixty decibels down is far below anything a mix sits at and still inside what a fade
/// passes through, so a bar that has reached the bottom really is silent for the purpose of
/// looking at it.
pub const METER_FLOOR_DB: f32 = -60.0;

/// The loudest level a meter shows.
///
/// Above zero, because the one thing a level meter must not do is hide clipping by pinning
/// at full scale and staying there: six decibels of headroom in the picture is six decibels
/// of warning.
pub const METER_CEILING_DB: f32 = 6.0;

/// How fast the level falls when the sound stops, in decibels a second.
///
/// Slow enough to read a peak that lasted one block, fast enough that the bar is following
/// the music rather than trailing it.
const FALL_DB_PER_SEC: f32 = 24.0;

/// How deep a gain reduction bar reads before it pins.
///
/// Twenty-four decibels is the ducker's own Amount maximum, and it is past where a
/// compressor is being used as a compressor and into where it is being used as an effect,
/// so on either bar the floor is a statement rather than a scale that ran out. The gate
/// reads against [`METER_FLOOR_DB`] instead: its Range reaches 80 dB, and a window of
/// twenty-four would be pinned at the default forty.
pub const GR_FLOOR_DB: f32 = -24.0;

/// How far either way the balance bar reads before it pins.
///
/// Twelve decibels of correction is already a level set wrong rather than a patch that
/// needs trimming, so a bar on its end is a statement and not a scale that ran out.
pub const BALANCE_RANGE_DB: f32 = 12.0;

/// The window each side of the balance is measured over, in seconds.
///
/// Momentary loudness is measured over four hundred milliseconds and this is the same
/// span, as a one-pole time constant rather than a rectangular window. A single reading
/// takes several windows to arrive, but the balance is a *difference* of two of them that
/// fill together, so most of that error divides out: `dsp-measure --bin weighting` has the
/// figures, and a difference is within a few tenths of a decibel of where it settles
/// inside the first window.
const BALANCE_WINDOW_SECS: f32 = 0.4;

/// The input peak below which the balance stops being updated, in decibels.
///
/// A reverb tail ringing into silence has no source left to be compared against, and the
/// ratio runs away: the bar would read further and further over while the thing it is
/// reporting on was a tail decaying normally. Under the gate the last figure is held
/// instead, so what the player reads is the balance taken while the source was playing,
/// which is the one they would act on.
///
/// **The gate is the block's peak, not the window's level.** A window is four hundred
/// milliseconds wide and empties by about four decibels a time constant, so a gate on it
/// would take several seconds to notice that the source had stopped, and the bar would
/// climb through every one of them as the tail outlived the note. The peak notices in one
/// block. Far enough down that quiet playing is still measured and only silence is not.
const BALANCE_GATE_DB: f32 = -50.0;

/// How fast the gain reduction returns to nothing, in decibels a second.
///
/// Faster than the level falls, because this bar is reporting something the compressor is
/// doing right now: a release that has finished and a meter still showing reduction would
/// be a disagreement about the present rather than a slow picture of the past.
const RECOVER_DB_PER_SEC: f32 = 48.0;

/// Decibels from a linear amplitude, floored rather than allowed to reach negative
/// infinity, which no bar can draw and no `f32` comparison survives.
fn db(amplitude: f32) -> f32 {
    20.0 * amplitude.abs().max(1e-9).log10()
}

/// A level and the reduction over it, written by the audio thread and read by the editor.
///
/// Relaxed ordering: each number stands alone, nothing is published *with* it, and a panel
/// that drew a level from one block and a reduction from the next would be showing what it
/// would have shown a frame later anyway.
#[derive(Debug)]
pub struct Pair {
    level_db: AtomicU32,
    reduction_db: AtomicU32,
}

impl Default for Pair {
    fn default() -> Self {
        Self::new()
    }
}

impl Pair {
    /// At rest: silence, and nothing being taken off.
    pub fn new() -> Self {
        Self {
            level_db: AtomicU32::new(METER_FLOOR_DB.to_bits()),
            reduction_db: AtomicU32::new(0f32.to_bits()),
        }
    }

    /// Back to rest, for `reset` and for a plugin that has just been handed a new sample
    /// rate: the bars should not still be holding the last session's peak.
    pub fn reset(&self) {
        self.level_db
            .store(METER_FLOOR_DB.to_bits(), Ordering::Relaxed);
        self.reduction_db.store(0f32.to_bits(), Ordering::Relaxed);
    }

    /// Hand over one block: a linear amplitude, the reduction in force at the end of it,
    /// and how long it was.
    ///
    /// The amplitude is the detector's envelope, the key its threshold is compared against.
    /// The reduction is already decibels at or below zero, which is what
    /// [`dsp_core::Compressor::gain_reduction_db`] reports and what `lin_to_db` of a
    /// gate's gain comes to. Both rise at once and fall by the elapsed time, so a block of
    /// any length leaves the bars where a block of another length would have.
    pub fn feed(&self, amplitude: f32, reduction_db: f32, frames: usize, sample_rate: f32) {
        let seconds = if sample_rate > 0.0 {
            frames as f32 / sample_rate
        } else {
            0.0
        };

        let fallen = self.level_db() - FALL_DB_PER_SEC * seconds;
        let level = db(amplitude)
            .max(fallen)
            .clamp(METER_FLOOR_DB, METER_CEILING_DB);
        self.level_db.store(level.to_bits(), Ordering::Relaxed);

        // `min` because reduction is negative: deeper is further down, and recovery walks
        // back up towards nothing.
        let recovered = self.reduction_db() + RECOVER_DB_PER_SEC * seconds;
        let reduction = reduction_db
            .min(0.0)
            .min(recovered.min(0.0))
            .max(METER_FLOOR_DB);
        self.reduction_db
            .store(reduction.to_bits(), Ordering::Relaxed);
    }

    /// The level, in decibels at or below [`METER_CEILING_DB`].
    pub fn level_db(&self) -> f32 {
        f32::from_bits(self.level_db.load(Ordering::Relaxed))
    }

    /// The gain reduction in force, in decibels at or below zero.
    pub fn reduction_db(&self) -> f32 {
        f32::from_bits(self.reduction_db.load(Ordering::Relaxed))
    }
}

/// How many bands [`Bands`] can carry.
///
/// Named apart from the theme's own band bound, which counts the colours one control may
/// wear and has nothing to do with frequency.
///
/// A fixed array because the readings live in an `Arc` the editor holds, so the count
/// cannot change while a window is open. Sixty-four covers a bell every auditory
/// bandwidth from 40 Hz to Nyquist at any rate a host offers, which is 41 at 44.1 kHz and
/// 55 at 192 kHz.
pub const MAX_CUT_BANDS: usize = 64;

/// What a per-band device is taking off, band by band.
///
/// One bar a band rather than one number, because a suppressor's whole point is that it
/// moves a different gain at every frequency and a single figure for it would be the
/// average of the thing it exists to avoid doing.
///
/// Relaxed, as [`Pair`] is, and for a stronger version of its reason: nothing here is
/// published with anything else, and a panel drawing band 7 from this block and band 8
/// from the next is showing what it would have shown a frame later. The centres are
/// written once at `activate` and never again, so they need no ordering at all.
#[derive(Debug)]
pub struct Bands {
    cut_db: [AtomicU32; MAX_CUT_BANDS],
    centre_hz: [AtomicU32; MAX_CUT_BANDS],
    /// How many of the arrays are in use, which the audio thread sets at `activate`.
    live: AtomicU32,
}

impl Default for Bands {
    fn default() -> Self {
        Self::new()
    }
}

impl Bands {
    /// At rest: no bands, and nothing being taken off.
    pub fn new() -> Self {
        Self {
            cut_db: [const { AtomicU32::new(0) }; MAX_CUT_BANDS],
            centre_hz: [const { AtomicU32::new(0) }; MAX_CUT_BANDS],
            live: AtomicU32::new(0),
        }
    }

    /// Say where the bands sit. Called from `activate`, where the grid is decided.
    ///
    /// Anything past [`MAX_CUT_BANDS`] is dropped rather than wrapped, because a bar nobody
    /// can see is better than a bar drawn at the wrong frequency.
    pub fn set_centres(&self, centres: &[f32]) {
        let n = centres.len().min(MAX_CUT_BANDS);
        for (slot, &hz) in self.centre_hz.iter().zip(&centres[..n]) {
            slot.store(hz.to_bits(), Ordering::Relaxed);
        }
        self.live.store(n as u32, Ordering::Relaxed);
    }

    /// Back to rest, keeping the centres: the grid did not move, the gains did.
    pub fn reset(&self) {
        for slot in &self.cut_db {
            slot.store(0f32.to_bits(), Ordering::Relaxed);
        }
    }

    /// Hand over one block of cuts, in decibels at or below zero.
    ///
    /// Deepens at once and recovers by the elapsed time, which is [`Pair`]'s ballistics
    /// per band and for its reason: a cut that lasted one block is a cut that happened,
    /// and a bar that averaged it away would be hiding the thing being metered.
    /// Take a block's cuts, one a band, and hold each against its recovery.
    ///
    /// The floor is the suppressor's own depth ceiling rather than the compressors'
    /// `GR_FLOOR_DB`, so the strip is full scale when the dial is and stays that way if
    /// the ceiling moves. A reading can never be deeper than the dial can ask for.
    pub fn feed(&self, cut_db: &[f32], frames: usize, sample_rate: f32) {
        let seconds = if sample_rate > 0.0 {
            frames as f32 / sample_rate
        } else {
            0.0
        };
        let n = self.len();
        for (slot, &cut) in self.cut_db.iter().take(n).zip(cut_db) {
            let held = f32::from_bits(slot.load(Ordering::Relaxed));
            let recovered = held + RECOVER_DB_PER_SEC * seconds;
            let shown = cut.min(0.0).min(recovered.min(0.0)).max(-DEPTH_MAX_DB);
            slot.store(shown.to_bits(), Ordering::Relaxed);
        }
    }

    /// How many bands are in use.
    pub fn len(&self) -> usize {
        (self.live.load(Ordering::Relaxed) as usize).min(MAX_CUT_BANDS)
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Band `k`'s centre in hertz and the cut in force on it, in decibels.
    pub fn band(&self, k: usize) -> (f32, f32) {
        (
            f32::from_bits(self.centre_hz[k.min(MAX_CUT_BANDS - 1)].load(Ordering::Relaxed)),
            f32::from_bits(self.cut_db[k.min(MAX_CUT_BANDS - 1)].load(Ordering::Relaxed)),
        )
    }
}

/// Every reading one plugin instance publishes.
///
/// A pair per detector, a row of bands, and a difference. A front end draws whichever of
/// them its panel has a device for and leaves the rest at rest, which costs the atomics it
/// does not use and keeps one shape for every plugin in the suite.
#[derive(Debug)]
pub struct Meters {
    /// What the compressor's detector hears, and what it is taking off.
    pub comp: Pair,
    /// What the gate's detector hears, and how far the gate has shut.
    pub gate: Pair,
    /// What the ducker's detector hears, and how far the wet has stepped back.
    pub duck: Pair,
    /// What a per-band device is taking off, band by band.
    pub bands: Bands,
    balance_db: AtomicU32,
}

impl Default for Meters {
    fn default() -> Self {
        Self::new()
    }
}

impl Meters {
    /// At rest: silence, nothing being taken off, and no balance measured.
    ///
    /// The balance rests at NaN rather than at zero, because zero is a reading: it says
    /// the plugin is passing the level through, which nothing has yet established. The
    /// widget draws the absence as an empty bar.
    pub fn new() -> Self {
        Self {
            comp: Pair::new(),
            gate: Pair::new(),
            duck: Pair::new(),
            bands: Bands::new(),
            balance_db: AtomicU32::new(f32::NAN.to_bits()),
        }
    }

    /// Back to rest, every bar of it.
    pub fn reset(&self) {
        self.comp.reset();
        self.gate.reset();
        self.duck.reset();
        self.bands.reset();
        self.balance_db.store(f32::NAN.to_bits(), Ordering::Relaxed);
    }

    /// How far the level leaving sits from the level arriving, in decibels, or NaN while
    /// nothing has been measured. Written by [`Balance`] and by nothing else.
    pub fn balance_db(&self) -> f32 {
        f32::from_bits(self.balance_db.load(Ordering::Relaxed))
    }
}

/// The two weighted windows behind [`Meters::balance_db`], and the gate over them.
///
/// Lives beside the audio state rather than in the `Arc`, because a filter is mutable
/// state belonging to one thread and the readings are what the editor is allowed to see.
/// A front end observes what arrives before it processes and what leaves afterwards, which
/// is two short passes over the block: every one of them works in place, so by the time
/// the output exists the input is gone.
#[derive(Debug)]
pub struct Balance {
    arriving: Loudness,
    leaving: Loudness,
    /// The loudest sample that arrived in the block being measured, for the gate.
    input_peak: f32,
    /// Whether this block is being measured, as `observe_input` was told.
    watched: bool,
}

impl Default for Balance {
    fn default() -> Self {
        Self::new()
    }
}

impl Balance {
    /// At the rate a plugin assumes before the host states one, as `Meters` rests before
    /// anything has played.
    pub fn new() -> Self {
        Self {
            arriving: Loudness::new(BALANCE_WINDOW_SECS, DEFAULT_SAMPLE_RATE),
            leaving: Loudness::new(BALANCE_WINDOW_SECS, DEFAULT_SAMPLE_RATE),
            input_peak: 0.0,
            watched: false,
        }
    }

    /// Derive both windows for the rate the host activated at.
    pub fn prepare(&mut self, sample_rate: f32) {
        self.arriving.prepare(BALANCE_WINDOW_SECS, sample_rate);
        self.leaving.prepare(BALANCE_WINDOW_SECS, sample_rate);
    }

    pub fn reset(&mut self) {
        self.arriving.reset();
        self.leaving.reset();
        self.input_peak = 0.0;
    }

    /// What arrives, before the plugin has touched it.
    ///
    /// `watched` is whether the editor is open. With nobody to read the bar neither side is
    /// measured, because the two weighted passes can cost more than the plugin does
    /// (`dsp-bench/README.md`). It is taken once a block, here, so a window opening partway
    /// through cannot measure one side without the other.
    pub fn observe_input(&mut self, buffer: &Buffer, watched: bool) {
        if watched && !self.watched {
            // Both windows from empty, together, as they are when playback starts: what
            // they held is from before the editor was last closed.
            self.reset();
        }
        self.watched = watched;
        if watched {
            self.input_peak = observe(&mut self.arriving, buffer);
        }
    }

    /// What leaves, and the difference, published unless the input is under the gate.
    ///
    /// Unwatched, the reading goes back to none rather than holding, so an editor opened
    /// later does not draw a figure from before it was closed.
    pub fn observe_output(&mut self, buffer: &Buffer, meters: &Meters) {
        if !self.watched {
            meters
                .balance_db
                .store(f32::NAN.to_bits(), Ordering::Relaxed);
            return;
        }
        observe(&mut self.leaving, buffer);
        if self.input_peak >= db_to_lin(BALANCE_GATE_DB) {
            let balance = self.leaving.level_db() - self.arriving.level_db();
            meters
                .balance_db
                .store(balance.to_bits(), Ordering::Relaxed);
        }
    }
}

/// The rate assumed before `activate`, which is also what `dsp-core` assumes.
const DEFAULT_SAMPLE_RATE: f32 = 48_000.0;

/// Feed a block to one window, as a stereo pair, and return the block's peak.
///
/// A host that hands over one channel has it counted as both, so a mono layout reads the
/// level it plays rather than half of it.
fn observe(loudness: &mut Loudness, buffer: &Buffer) -> f32 {
    let channels = buffer.as_slice_immutable();
    let Some(left) = channels.first() else {
        return 0.0;
    };
    let right = channels.get(1).unwrap_or(left);
    let mut peak = 0.0f32;
    for k in 0..buffer.samples() {
        loudness.observe(left[k], right[k]);
        peak = peak.max(left[k].abs()).max(right[k].abs());
    }
    peak
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One block, at 48 kHz, that is a hundredth of a second long.
    const FRAMES: usize = 480;
    const SR: f32 = 48_000.0;

    /// A peak is on the bar in the block it happened in.
    ///
    /// The whole point of a meter: averaging in a transient over several blocks would draw
    /// a level the signal never reached, and the one reading anybody checks is the top.
    #[test]
    fn a_peak_arrives_whole() {
        let m = Pair::new();
        m.feed(1.0, 0.0, FRAMES, SR);
        assert!(
            (m.level_db() - 0.0).abs() < 0.01,
            "full scale read {}",
            m.level_db()
        );
    }

    /// Silence empties the bar at the stated rate rather than at once.
    #[test]
    fn the_level_falls_at_the_rate_it_claims() {
        let m = Pair::new();
        m.feed(1.0, 0.0, FRAMES, SR);
        // A tenth of a second of silence, ten blocks of it.
        for _ in 0..10 {
            m.feed(0.0, 0.0, FRAMES, SR);
        }
        let expected = -FALL_DB_PER_SEC * 0.1;
        assert!(
            (m.level_db() - expected).abs() < 0.1,
            "a tenth of a second of silence left {} where {expected} was due",
            m.level_db()
        );
    }

    /// The bar stops at the floor instead of running off down the number line.
    #[test]
    fn the_level_rests_on_the_floor() {
        let m = Pair::new();
        for _ in 0..1_000 {
            m.feed(0.0, 0.0, FRAMES, SR);
        }
        assert_eq!(m.level_db(), METER_FLOOR_DB);
    }

    /// Clipping is visible rather than pinned out of sight.
    #[test]
    fn a_level_over_full_scale_still_reads_over() {
        let m = Pair::new();
        m.feed(4.0, 0.0, FRAMES, SR);
        assert!(
            m.level_db() > 0.0,
            "twelve decibels over full scale read {}",
            m.level_db()
        );
        assert!(m.level_db() <= METER_CEILING_DB);
    }

    /// Reduction deepens at once and lets go over time, and never reads as a boost.
    #[test]
    fn reduction_deepens_at_once_and_lets_go_slowly() {
        let m = Pair::new();
        m.feed(0.5, -12.0, FRAMES, SR);
        assert!((m.reduction_db() + 12.0).abs() < 0.01);

        m.feed(0.5, 0.0, FRAMES, SR);
        assert!(
            m.reduction_db() < 0.0,
            "one block of no reduction emptied the bar outright: {}",
            m.reduction_db()
        );

        for _ in 0..100 {
            m.feed(0.5, 0.0, FRAMES, SR);
        }
        assert_eq!(m.reduction_db(), 0.0);
    }

    /// A positive reading is not a meter reading.
    ///
    /// Makeup gain is not negative reduction, and a bar that grew upwards for it would be
    /// claiming the compressor was adding gain at the detector, which it is not.
    #[test]
    fn reduction_never_reads_above_nothing() {
        let m = Pair::new();
        m.feed(1.0, 6.0, FRAMES, SR);
        assert_eq!(m.reduction_db(), 0.0);
    }

    /// Two short blocks leave the bar where one long one does.
    ///
    /// The host picks the block size, and a meter that emptied twice as fast at 256 frames
    /// as at 512 would be reporting the buffer setting.
    #[test]
    fn the_block_size_is_not_on_the_bar() {
        let long = Pair::new();
        long.feed(1.0, 0.0, FRAMES, SR);
        long.feed(0.0, 0.0, FRAMES, SR);

        let short = Pair::new();
        short.feed(1.0, 0.0, FRAMES, SR);
        short.feed(0.0, 0.0, FRAMES / 2, SR);
        short.feed(0.0, 0.0, FRAMES / 2, SR);

        assert!(
            (long.level_db() - short.level_db()).abs() < 0.01,
            "one block left {} and two left {}",
            long.level_db(),
            short.level_db()
        );
    }

    /// Reset is rest, on every bar a plugin has rather than on the one it draws first.
    #[test]
    fn reset_puts_every_bar_back() {
        let m = Meters::new();
        for pair in [&m.comp, &m.gate, &m.duck] {
            pair.feed(1.0, -9.0, FRAMES, SR);
        }
        m.reset();
        for pair in [&m.comp, &m.gate, &m.duck] {
            assert_eq!(pair.level_db(), METER_FLOOR_DB);
            assert_eq!(pair.reduction_db(), 0.0);
        }
        assert!(
            m.balance_db().is_nan(),
            "a reset meter has measured nothing"
        );
    }

    /// One device's bars are its own.
    ///
    /// Pairs of one type in one struct are so many chances to write the gate's
    /// reduction into the ducker's bar, and a panel drawing both would show the same
    /// picture twice without ever looking wrong.
    #[test]
    fn each_device_writes_only_its_own_pair() {
        let m = Meters::new();
        m.gate.feed(0.5, -9.0, FRAMES, SR);
        assert!((m.gate.reduction_db() + 9.0).abs() < 0.01);
        assert_eq!(m.duck.reduction_db(), 0.0, "the gate wrote the duck's bar");
        assert_eq!(
            m.comp.reduction_db(),
            0.0,
            "the gate wrote the compressor's"
        );
        assert_eq!(m.duck.level_db(), METER_FLOOR_DB);
        assert_eq!(m.comp.level_db(), METER_FLOOR_DB);
    }

    /// Nothing has played, so there is no balance to report.
    #[test]
    fn a_fresh_meter_reports_no_balance() {
        assert!(Meters::new().balance_db().is_nan());
    }

    /// Drive `blocks` of signal through a plugin that does `plugin` to it.
    ///
    /// The whole envelope: what a front end does is observe the input, process in place,
    /// then observe the output, and the figure that comes out is what the panel draws.
    /// Written against `Buffer` rather than against the windows directly, because the
    /// passes over the block are the part that could be wrong.
    fn drive_watched(
        balance: &mut Balance,
        meters: &Meters,
        blocks: usize,
        amplitude: f32,
        watched: bool,
        plugin: impl Fn(f32) -> f32,
    ) {
        let mut at = 0usize;
        for _ in 0..blocks {
            let mut l = [0.0f32; FRAMES];
            let mut r = [0.0f32; FRAMES];
            for k in 0..FRAMES {
                // A tone, so the weighting treats both sides of the plugin alike and what
                // is left in the reading is what the plugin did to the level.
                let x = amplitude * (std::f32::consts::TAU * 1_000.0 * (at + k) as f32 / SR).sin();
                l[k] = x;
                r[k] = x;
            }
            at += FRAMES;

            let mut buffer = Buffer::default();
            unsafe {
                buffer.set_slices(FRAMES, |slices| {
                    slices.clear();
                    slices.push(&mut l);
                    slices.push(&mut r);
                });
            }
            balance.observe_input(&buffer, watched);
            for channel in buffer.as_slice() {
                for sample in channel.iter_mut() {
                    *sample = plugin(*sample);
                }
            }
            balance.observe_output(&buffer, meters);
        }
    }

    /// The same with the editor open, which is when there is a bar to read.
    fn drive(
        balance: &mut Balance,
        meters: &Meters,
        blocks: usize,
        amplitude: f32,
        plugin: impl Fn(f32) -> f32,
    ) {
        drive_watched(balance, meters, blocks, amplitude, true, plugin);
    }

    /// Two seconds, which is five windows: long enough that neither side is still filling.
    const BLOCKS: usize = (SR * 2.0) as usize / FRAMES;

    /// A plugin that changes nothing reads as changing nothing.
    #[test]
    fn passing_the_signal_through_reads_no_change() {
        let m = Meters::new();
        let mut balance = Balance::new();
        drive(&mut balance, &m, BLOCKS, 0.5, |x| x);
        assert!(
            m.balance_db().abs() < 0.05,
            "a pass-through read {}",
            m.balance_db()
        );
    }

    /// A gain reads as that gain, which is the whole claim the bar makes.
    #[test]
    fn a_gain_reads_as_itself() {
        for want in [-12.0, -3.0, 6.0, 12.0] {
            let m = Meters::new();
            let mut balance = Balance::new();
            let gain = db_to_lin(want);
            drive(&mut balance, &m, BLOCKS, 0.25, |x| x * gain);
            assert!(
                (m.balance_db() - want).abs() < 0.05,
                "{want} dB of gain read {}",
                m.balance_db()
            );
        }
    }

    /// The reading survives the source stopping, rather than following the tail up.
    ///
    /// The case the gate exists for: a reverb goes on sounding after the note, so the
    /// level leaving stays up while the level arriving is gone, and an ungated ratio
    /// climbs for as long as the tail lasts. What the bar must show is the figure from
    /// while the source was playing.
    #[test]
    fn the_reading_holds_when_the_source_stops() {
        let m = Meters::new();
        let mut balance = Balance::new();
        drive(&mut balance, &m, BLOCKS, 0.5, |x| x);
        let while_playing = m.balance_db();

        // Silence in, and a tail still coming out: the plugin's own output, fed from
        // nothing. Several seconds of it, which is past where a window on the input would
        // have emptied far enough to notice.
        for _ in 0..(BLOCKS * 4) {
            let mut l = [0.0f32; FRAMES];
            let mut r = [0.0f32; FRAMES];
            let mut buffer = Buffer::default();
            unsafe {
                buffer.set_slices(FRAMES, |slices| {
                    slices.clear();
                    slices.push(&mut l);
                    slices.push(&mut r);
                });
            }
            balance.observe_input(&buffer, true);
            for channel in buffer.as_slice() {
                for sample in channel.iter_mut() {
                    *sample = 0.5;
                }
            }
            balance.observe_output(&buffer, &m);
        }
        assert_eq!(
            m.balance_db(),
            while_playing,
            "the tail moved a reading taken while the source was playing"
        );
    }

    /// A source quiet enough to be silence does not start a reading either.
    #[test]
    fn a_silent_source_never_publishes_one() {
        let m = Meters::new();
        let mut balance = Balance::new();
        drive(&mut balance, &m, BLOCKS, db_to_lin(-70.0), |x| x * 4.0);
        assert!(
            m.balance_db().is_nan(),
            "silence in produced a balance of {}",
            m.balance_db()
        );
    }

    /// Closing the editor empties the bar, and nothing is measured until it is open again.
    #[test]
    fn a_closed_editor_has_no_reading() {
        let m = Meters::new();
        let mut balance = Balance::new();
        drive(&mut balance, &m, BLOCKS, 0.5, |x| x);
        drive_watched(&mut balance, &m, 1, 0.5, false, |x| x);
        assert!(
            m.balance_db().is_nan(),
            "a closed editor left {} on the bar",
            m.balance_db()
        );
    }

    /// Reopening the editor reads what plays then, not what played before it closed.
    ///
    /// A loud boost, then a quiet cut while closed and after: windows still holding the
    /// boost would carry its sign into the first reading.
    #[test]
    fn a_reopened_editor_starts_from_what_is_playing() {
        let m = Meters::new();
        let mut balance = Balance::new();
        drive(&mut balance, &m, BLOCKS, 0.5, |x| x * 2.0);
        drive_watched(&mut balance, &m, BLOCKS, 0.05, false, |x| x * 0.5);
        // A tenth of a second, a quarter of one window.
        drive(&mut balance, &m, 10, 0.05, |x| x * 0.5);
        assert!(
            (m.balance_db() + 6.02).abs() < 0.3,
            "reopened onto a 6 dB cut and read {}",
            m.balance_db()
        );
    }
}
