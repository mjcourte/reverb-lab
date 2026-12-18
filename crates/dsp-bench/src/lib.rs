//! What both benchmark targets share: the signal, the warm-up and the unit.
//!
//! Every figure is nanoseconds a **sample**, not a block, so rows at different block sizes
//! compare directly. `README.md` is how to read one and which comparisons to trust.

use criterion::measurement::WallTime;
use criterion::{BenchmarkGroup, Criterion};
use std::time::{Duration, Instant};

/// The `plugin` target reaches the front ends through here: a dependency cannot be both
/// optional and for benches only, and Cargo reports one the lib never names.
#[cfg(feature = "plugins")]
pub use dsp_plugins;

pub const SAMPLE_RATE: f32 = 48_000.0;

/// The block every row runs at unless its name says otherwise.
pub const BLOCK: usize = 512;

/// What a row is played.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Signal {
    /// Seeded noise throughout, so the row is timed with everything moving.
    Noise,
    /// Noise and then silence long enough for a tail to die, which is an idle track.
    Silence,
    /// Noise too quiet for a normal `f32`, which is what an upstream tail dies into.
    Denormal,
}

/// Audio run before timing starts, which fills the delay lines and settles the detectors.
const WARM_SECS: f32 = 4.0;

/// Silence run before an idle row is timed.
const DECAY_SECS: f32 = 30.0;

/// Two decorrelated channels of seeded noise, read a block at a time and looped.
///
/// A second of it rather than one block, so a branch predictor cannot learn the input.
struct Source {
    left: Vec<f32>,
    right: Vec<f32>,
    at: usize,
}

impl Source {
    /// Noise between plus and minus `peak`.
    fn noise(block: usize, peak: f32) -> Self {
        let mut seed = 0x9e37_79b9_u32;
        let mut next = || {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            ((seed >> 8) as f32 / (1u32 << 24) as f32 - 0.5) * 2.0 * peak
        };
        let len = (SAMPLE_RATE as usize).next_multiple_of(block);
        let (left, right) = (0..len).map(|_| (next(), next())).unzip();
        Self { left, right, at: 0 }
    }

    fn silence(block: usize) -> Self {
        Self {
            left: vec![0.0; block],
            right: vec![0.0; block],
            at: 0,
        }
    }

    fn next(&mut self, block: usize) -> (&[f32], &[f32]) {
        let from = self.at;
        self.at = (from + block) % self.left.len();
        (
            &self.left[from..from + block],
            &self.right[from..from + block],
        )
    }
}

fn blocks_in(secs: f32, block: usize) -> usize {
    (secs * SAMPLE_RATE) as usize / block
}

/// Time `step` over blocks of `signal`, once `setup` has been warmed up.
///
/// The set-up is inside the closure and kept, so a row the filter skips costs nothing.
pub fn row<S>(
    group: &mut BenchmarkGroup<'_, WallTime>,
    name: &str,
    block: usize,
    signal: Signal,
    setup: impl Fn() -> S,
    mut step: impl FnMut(&mut S, &[f32], &[f32]),
) {
    let mut warmed: Option<(S, Source)> = None;
    group.bench_function(name, |b| {
        let (state, source) = warmed.get_or_insert_with(|| {
            let mut state = setup();
            let peak = match signal {
                Signal::Denormal => f32::MIN_POSITIVE * 0.99,
                Signal::Noise | Signal::Silence => 0.25,
            };
            let mut source = Source::noise(block, peak);
            for _ in 0..blocks_in(WARM_SECS, block) {
                let (l, r) = source.next(block);
                step(&mut state, l, r);
            }
            if signal == Signal::Silence {
                source = Source::silence(block);
                for _ in 0..blocks_in(DECAY_SECS, block) {
                    let (l, r) = source.next(block);
                    step(&mut state, l, r);
                }
            }
            (state, source)
        });
        b.iter_custom(|blocks| {
            let start = Instant::now();
            for _ in 0..blocks {
                let (l, r) = source.next(block);
                step(state, l, r);
            }
            start.elapsed().div_f64(block as f64)
        });
    });
}

/// The settings both targets run at.
pub fn criterion() -> Criterion {
    Criterion::default()
        .sample_size(30)
        .warm_up_time(Duration::from_millis(500))
        .measurement_time(Duration::from_secs(1))
        .nresamples(10_000)
        .configure_from_args()
}
