//! What the audio thread tells a panel about the sound going past it.
//!
//! Two numbers, both in decibels: the level leaving the plugin, and the gain reduction its
//! dynamics are applying. Neither is a parameter. Nothing sets them, no host automates
//! them, and a saved patch does not carry them, so they travel beside the parameters in
//! an `Arc` of their own rather than inside them, the way the editor's own state does.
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

/// The two readings a panel draws, written by the audio thread and read by the editor.
///
/// Relaxed ordering throughout: each number stands alone, and nothing is published *with*
/// them, and a panel that drew a level from one block and a reduction from the next would
/// be showing what it would have shown a frame later anyway.
#[derive(Debug)]
pub struct Meters {
    level_db: AtomicU32,
    reduction_db: AtomicU32,
}

impl Default for Meters {
    fn default() -> Self {
        Self::new()
    }
}

impl Meters {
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

    /// Hand over one block: its peak amplitude, the reduction in force at the end of it,
    /// and how long it was.
    ///
    /// The peak is linear and the reduction is already decibels at or below zero, which is
    /// what [`dsp_core::Compressor::gain_reduction_db`] reports. Both rise at once and fall
    /// by the elapsed time, so a block of any length leaves the bars where a block of
    /// another length would have.
    pub fn feed(&self, peak: f32, reduction_db: f32, frames: usize, sample_rate: f32) {
        let seconds = if sample_rate > 0.0 {
            frames as f32 / sample_rate
        } else {
            0.0
        };

        let fallen = self.level_db() - FALL_DB_PER_SEC * seconds;
        let level = db(peak).max(fallen).clamp(METER_FLOOR_DB, METER_CEILING_DB);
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

    /// The level leaving the plugin, in decibels at or below [`METER_CEILING_DB`].
    pub fn level_db(&self) -> f32 {
        f32::from_bits(self.level_db.load(Ordering::Relaxed))
    }

    /// The gain reduction in force, in decibels at or below zero.
    pub fn reduction_db(&self) -> f32 {
        f32::from_bits(self.reduction_db.load(Ordering::Relaxed))
    }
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
        let m = Meters::new();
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
        let m = Meters::new();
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
        let m = Meters::new();
        for _ in 0..1_000 {
            m.feed(0.0, 0.0, FRAMES, SR);
        }
        assert_eq!(m.level_db(), METER_FLOOR_DB);
    }

    /// Clipping is visible rather than pinned out of sight.
    #[test]
    fn a_level_over_full_scale_still_reads_over() {
        let m = Meters::new();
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
        let m = Meters::new();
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
        let m = Meters::new();
        m.feed(1.0, 6.0, FRAMES, SR);
        assert_eq!(m.reduction_db(), 0.0);
    }

    /// Two short blocks leave the bar where one long one does.
    ///
    /// The host picks the block size, and a meter that emptied twice as fast at 256 frames
    /// as at 512 would be reporting the buffer setting.
    #[test]
    fn the_block_size_is_not_on_the_bar() {
        let long = Meters::new();
        long.feed(1.0, 0.0, FRAMES, SR);
        long.feed(0.0, 0.0, FRAMES, SR);

        let short = Meters::new();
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

    /// Reset is rest, not whatever was on the bar.
    #[test]
    fn reset_puts_both_bars_back() {
        let m = Meters::new();
        m.feed(1.0, -9.0, FRAMES, SR);
        m.reset();
        assert_eq!(m.level_db(), METER_FLOOR_DB);
        assert_eq!(m.reduction_db(), 0.0);
    }
}
