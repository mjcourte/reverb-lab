//! What the detector must do, asked from outside it.
//!
//! Every test here drives signals through [`ResonanceDetector::process_mono`] and reads
//! the figures it gives out. None of them reaches into a stage, because the stages are
//! where the next change will be and the envelope is what has to keep holding.
//!
//! The signals are built here rather than borrowed, a test owning its table (ADR-0018).
//! A resonance is noise through a high-Q peak rather than a tone in noise, because a tone
//! is narrower than any bin and so is the easy case: what a detector has to find is a
//! band of noise that rings.

use super::detector::{Analysis, ResonanceDetector, Sensitivity};
use crate::primitives::magnitude::Biquad;

const SR: f32 = 48_000.0;
const BLOCK: usize = 128;

/// An xorshift, so a figure read once is the figure read again.
struct Rng(u32);

impl Rng {
    fn bipolar(&mut self) -> f32 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.0 = x;
        ((x >> 8) as f32 / 8_388_608.0) - 1.0
    }
}

fn noise(secs: f32, seed: u32) -> Vec<f32> {
    let mut rng = Rng(seed);
    (0..(secs * SR) as usize)
        .map(|_| 0.1 * rng.bipolar())
        .collect()
}

/// Noise with a resonance at `hz`, as a second-order peak of `gain_db` at `q`.
///
/// A resonant bandpass summed back into the signal, which is what a peaking equaliser is
/// and what a room mode does: the band is still noise, it is merely louder and longer.
fn with_resonance(signal: &[f32], hz: f32, q: f32, gain_db: f32) -> Vec<f32> {
    let mut bp = Biquad::bandpass(hz, q, SR);
    let gain = crate::util::db_to_lin(gain_db) - 1.0;
    signal.iter().map(|&x| x + gain * bp.process(x)).collect()
}

/// Run a signal through a detector and hand back the detector, settled.
fn run(signal: &[f32], analysis: Analysis, dials: Sensitivity) -> ResonanceDetector {
    let mut d = ResonanceDetector::new(analysis, dials, SR);
    for block in signal.chunks(BLOCK) {
        d.process_mono(block);
    }
    d
}

fn settled(signal: &[f32]) -> ResonanceDetector {
    run(signal, Analysis::default(), Sensitivity::default())
}

/// The largest prominence reported within 5 % of `hz`.
///
/// A peak and not the bin nearest the frequency. A sharp bank's bins are narrower than
/// the gap between a resonance and the nearest centre, so reading one fixed bin measures
/// where the centres happened to fall and penalises exactly the settings that resolve
/// best. This is the question the detector is actually being asked: is something standing
/// up around here, and by how much.
fn at(d: &ResonanceDetector, hz: f32) -> f32 {
    d.centres()
        .iter()
        .zip(d.prominence_db())
        .filter(|(&c, _)| (c / hz).ln().abs() < 0.05)
        .map(|(_, &db)| db)
        .fold(0.0f32, f32::max)
}

/// A resonance put at a known frequency is found there.
///
/// The one test everything else rests on. Four frequencies across the span, because a
/// detector that works at 1 kHz and nowhere else has found the bank's middle rather than
/// a resonance.
#[test]
fn a_resonance_is_found_at_the_frequency_it_was_put_at() {
    for &hz in &[120.0f32, 500.0, 2_000.0, 8_000.0] {
        let signal = with_resonance(&noise(2.0, 0x1234_5678), hz, 20.0, 18.0);
        let d = settled(&signal);
        let (found, db) = d
            .strongest()
            .unwrap_or_else(|| panic!("an 18 dB resonance at {hz} Hz was not flagged"));
        assert!(
            (found / hz).ln().abs() < 0.08,
            "a resonance at {hz} Hz was reported at {found} Hz"
        );
        assert!(db > 6.0, "it was reported at only {db} dB of prominence");
    }
}

/// Noise on its own is flat, so nothing stands above its neighbours.
///
/// The other half of the test above, and the one that says the detector is measuring the
/// signal rather than the bank: a bank whose bins did not agree on their own gain would
/// read its own ripple as resonances here.
#[test]
fn flat_noise_holds_no_resonance_at_any_frequency() {
    for seed in [0x1234_5678u32, 0x90ab_cdef, 0x0bad_f00d] {
        let d = settled(&noise(2.0, seed));
        assert!(
            d.strongest().is_none(),
            "flat noise was read as a resonance at {:?}",
            d.strongest()
        );
        let worst = d.prominence_db().iter().copied().fold(0.0f32, f32::max);
        assert!(worst < 6.0, "flat noise reached {worst} dB of prominence");
    }
}

/// Prominence reads a depth: a deeper resonance reads as a bigger figure.
///
/// Monotonic rather than calibrated. What the figure *equals* for a given peak gain is a
/// measurement and lives in `--bin resonance`, because it depends on the bin's bandwidth
/// against the resonance's and cannot be asserted from the design alone.
#[test]
fn a_deeper_resonance_reads_as_a_larger_prominence() {
    let mut seen = Vec::new();
    for gain_db in [6.0f32, 12.0, 18.0, 24.0] {
        let signal = with_resonance(&noise(2.0, 0x1234_5678), 1_000.0, 20.0, gain_db);
        seen.push(at(&settled(&signal), 1_000.0));
    }
    for pair in seen.windows(2) {
        assert!(
            pair[1] > pair[0] + 1.0,
            "the prominence did not follow the depth: {seen:?} dB"
        );
    }
}

/// The figure does not move when the whole signal does, which is what makes it a
/// prominence and not a level.
///
/// A detector failing this would need its threshold reset for every passage, which is the
/// thing a resonance suppressor exists not to need.
#[test]
fn the_prominence_of_a_resonance_does_not_depend_on_how_loud_the_signal_is() {
    let base = with_resonance(&noise(2.0, 0x1234_5678), 1_000.0, 20.0, 18.0);
    let mut seen = Vec::new();
    for gain in [0.01f32, 0.1, 1.0] {
        let scaled: Vec<f32> = base.iter().map(|x| x * gain).collect();
        seen.push(at(&settled(&scaled), 1_000.0));
    }
    let spread = seen.iter().copied().fold(f32::MIN, f32::max)
        - seen.iter().copied().fold(f32::MAX, f32::min);
    assert!(
        spread < 1.0,
        "the same resonance 40 dB apart in level read as {seen:?} dB"
    );
}

/// A broad tilt is not a resonance, however steep.
///
/// The commonest false positive there is: dark material, or a reverb's own damping, is a
/// smooth slope across the whole spectrum. If the median reference could not follow a
/// slope, every dull signal would read as resonant everywhere.
#[test]
fn a_broad_spectral_tilt_is_not_a_resonance() {
    for cutoff in [500.0f32, 2_000.0] {
        let mut lp = Biquad::lowpass(cutoff, 0.707, SR);
        let tilted: Vec<f32> = noise(2.0, 0x1234_5678)
            .iter()
            .map(|&x| lp.process(x))
            .collect();
        let d = settled(&tilted);
        assert!(
            d.strongest().is_none(),
            "a tilt from {cutoff} Hz was read as a resonance at {:?}",
            d.strongest()
        );
    }
}

/// A short-lived peak reads lower than a sustained one, and persistence opens the gap.
///
/// The specificity dial, measured rather than asserted. A pitched transient puts a narrow
/// peak in the spectrum exactly as a room mode does, and the only thing that tells them
/// apart is that one of them is still there a moment later. Persistence buys that
/// distinction and pays for it in response time, which is the whole of the trade.
///
/// Note what this does *not* claim. A resonance excited in bursts is an easier case rather
/// than a harder one: between the bursts the resonant band rings on while its neighbours
/// fall away, so its prominence goes up, not down. Gated noise through a resonance is
/// therefore not a transient test, which is the mistake this test was written to replace.
#[test]
fn a_short_lived_peak_reads_lower_than_a_sustained_one_as_persistence_rises() {
    let resonance = |signal: &[f32]| with_resonance(signal, 1_000.0, 20.0, 18.0);
    let sustained = resonance(&noise(2.0, 0x1234_5678));
    // The same resonance arriving only for the last 50 ms, flat noise before it.
    let brief = {
        let flat = noise(2.0, 0x1234_5678);
        let cut = flat.len() - (0.05 * SR) as usize;
        let mut v = flat[..cut].to_vec();
        v.extend_from_slice(&resonance(&flat)[cut..]);
        v
    };

    let mut gaps = Vec::new();
    for persistence_secs in [0.01f32, 0.1, 0.5] {
        let dials = Sensitivity {
            persistence_secs,
            ..Sensitivity::default()
        };
        let long = at(&run(&sustained, Analysis::default(), dials), 1_000.0);
        let short = at(&run(&brief, Analysis::default(), dials), 1_000.0);
        assert!(
            long >= short,
            "at {persistence_secs} s the 50 ms peak read {short} dB against {long}"
        );
        gaps.push(long - short);
    }
    assert!(
        gaps[0] < gaps[1] && gaps[1] < gaps[2],
        "persistence did not separate the two: gaps of {gaps:?} dB"
    );
}

/// A wider neighbourhood finds a narrow peak that a narrow one is blind to.
///
/// The span dial's direction, which the README states and this is what says is true. A
/// span of a fraction of a bandwidth judges a bin against its immediate neighbours, which
/// the resonance has already raised with it, so the reference rises to meet the peak and
/// the peak vanishes into it.
#[test]
fn a_wider_neighbourhood_finds_a_narrow_peak_a_narrow_one_misses() {
    let signal = with_resonance(&noise(2.0, 0x1234_5678), 1_000.0, 20.0, 18.0);
    let mut seen = Vec::new();
    for span_erb in [0.2f32, 1.0, 4.0] {
        let dials = Sensitivity {
            span_erb,
            ..Sensitivity::default()
        };
        seen.push(at(&run(&signal, Analysis::default(), dials), 1_000.0));
    }
    for pair in seen.windows(2) {
        assert!(
            pair[1] > pair[0],
            "widening the span did not raise the figure: {seen:?} dB"
        );
    }
}

/// The mean peak prominence of a resonance of this Q, over eight placements.
///
/// Eight, because one placement is one draw: whether a resonance lands on a centre or
/// between two of them is luck, and a single reading moves by about 2 dB for no change in
/// setting (ADR-0012, and `--bin ringing` says the same of its own figures). The
/// placements walk an octave in eighths, so each one falls differently against the
/// centres.
fn mean_prominence(sharpness: f32, resonance_q: f32) -> f32 {
    let analysis = Analysis {
        sharpness,
        ..Analysis::default()
    };
    let seen: Vec<f32> = (0..8)
        .map(|step| {
            let hz = 700.0 * 2f32.powf(step as f32 / 8.0);
            let signal = with_resonance(&noise(2.0, 0x1234_5678), hz, resonance_q, 18.0);
            at(&run(&signal, analysis, Sensitivity::default()), hz)
        })
        .collect();
    seen.iter().sum::<f32>() / seen.len() as f32
}

/// Sharpening the bank raises what it reads for a resonance narrower than its bins.
///
/// The sensitivity dial's direction. A bank wider than the resonance averages the peak in
/// with the noise beside it and reads low, so narrowing the bins toward the peak's own
/// width recovers the height. What it costs is the next test.
#[test]
fn sharpening_the_bank_raises_what_it_reads_for_a_narrow_resonance() {
    let seen: Vec<f32> = [1.0f32, 2.0, 3.0, 5.0]
        .iter()
        .map(|&s| mean_prominence(s, 150.0))
        .collect();
    for pair in seen.windows(2) {
        assert!(
            pair[1] > pair[0] + 1.0,
            "sharpening did not raise the figure for a Q=150 resonance: {seen:?} dB"
        );
    }
}

/// A sharper bank is slower to report what it finds, and the delay is not a setting.
///
/// The other half of the dial, and the half that is physics. A bin's level cannot settle
/// faster than its own filter rings, so narrowing the bins lengthens the shortest window
/// that means anything, whatever integration time is asked for. A narrow searchlight and a
/// quick one are the same request made twice.
#[test]
fn a_sharper_bank_is_slower_to_report_what_it_finds() {
    // Flat noise for a second, then the resonance, for as long again.
    let flat = noise(1.0, 0x1234_5678);
    let late = with_resonance(&noise(1.0, 0x90ab_cdef), 1_000.0, 60.0, 24.0);

    let mut rise_ms = Vec::new();
    for sharpness in [2.0f32, 5.0, 12.0] {
        let analysis = Analysis {
            sharpness,
            ..Analysis::default()
        };
        // Persistence far shorter than any window here, so what is measured is the bank's
        // own settling and not the hold's.
        let dials = Sensitivity {
            persistence_secs: 0.001,
            ..Sensitivity::default()
        };
        let mut d = ResonanceDetector::new(analysis, dials, SR);
        for block in flat.chunks(BLOCK) {
            d.process_mono(block);
        }
        let curve: Vec<f32> = late
            .chunks(BLOCK)
            .map(|block| {
                d.process_mono(block);
                at(&d, 1_000.0)
            })
            .collect();
        // Time to half the settled figure, which is a rise time rather than a threshold
        // crossing and so does not depend on where the threshold sits.
        let settled = curve.last().copied().unwrap_or(0.0);
        let half = curve
            .iter()
            .position(|&db| db >= settled * 0.5)
            .unwrap_or(curve.len());
        rise_ms.push(half as f32 * BLOCK as f32 / SR * 1_000.0);
    }
    for pair in rise_ms.windows(2) {
        assert!(
            pair[1] > pair[0],
            "sharpening did not slow the detector down: {rise_ms:?} ms to half"
        );
    }
}

/// Detection is linked, so a resonance in one channel alone is still found.
#[test]
fn a_resonance_in_one_channel_is_found_by_the_linked_detector() {
    let left = with_resonance(&noise(2.0, 0x1234_5678), 1_000.0, 20.0, 24.0);
    let right = noise(2.0, 0x90ab_cdef);
    let mut d = ResonanceDetector::new(Analysis::default(), Sensitivity::default(), SR);
    for (l, r) in left.chunks(BLOCK).zip(right.chunks(BLOCK)) {
        d.process(l, r);
    }
    let (found, _) = d
        .strongest()
        .unwrap_or_else(|| panic!("a resonance in the left channel alone was not flagged"));
    assert!(
        (found / 1_000.0f32).ln().abs() < 0.08,
        "it was reported at {found} Hz"
    );
}

/// The figures stay finite at every rate, block length and setting worth trying, and
/// nothing on the way panics.
///
/// The crate's contract rather than this module's, and the slice indexing in the median is
/// exactly the kind no lint here covers.
#[test]
fn the_detector_holds_up_at_every_extreme_of_rate_block_and_setting() {
    for &rate in &[8_000.0f32, 44_100.0, 48_000.0, 192_000.0] {
        for &sharpness in &[0.0f32, 1.0, 1e6] {
            for &span_erb in &[0.0f32, 2.5, 1e6] {
                let analysis = Analysis {
                    sharpness,
                    ..Analysis::default()
                };
                let dials = Sensitivity {
                    span_erb,
                    threshold_db: 0.0,
                    persistence_secs: 0.0,
                    focus_hz: (f32::NAN, f32::NAN),
                };
                let mut d = ResonanceDetector::new(analysis, dials, rate);
                let signal = noise(0.2, 0x1234_5678);
                // Every block length from nothing to longer than the signal.
                for block in [0usize, 1, 7, 512, 100_000] {
                    let n = block.min(signal.len());
                    d.process_mono(&signal[..n]);
                    d.process(&signal[..n], &signal[..n]);
                }
                for (k, &db) in d.prominence_db().iter().enumerate() {
                    assert!(
                        db.is_finite(),
                        "rate {rate}, sharpness {sharpness}, span {span_erb}: bin {k} \
                         read {db}"
                    );
                }
            }
        }
    }
}

/// The focus band decides what is flagged and changes no figure.
///
/// Both halves matter. A resonance outside the band must not be reported, and the
/// prominence curve must still carry it, because a display shows the whole spectrum and
/// only the verdict is narrowed.
#[test]
fn the_focus_band_narrows_the_verdict_and_leaves_the_figures_alone() {
    let signal = with_resonance(&noise(2.0, 0x1234_5678), 4_000.0, 20.0, 24.0);
    let broad = settled(&signal);
    let (found, _) = broad
        .strongest()
        .unwrap_or_else(|| panic!("a 24 dB resonance at 4 kHz was not flagged"));
    assert!((found / 4_000.0f32).ln().abs() < 0.08);

    let dials = Sensitivity {
        focus_hz: (40.0, 500.0),
        ..Sensitivity::default()
    };
    let focused = run(&signal, Analysis::default(), dials);
    assert!(
        focused.strongest().is_none(),
        "a resonance at 4 kHz was flagged with the focus at 40 to 500 Hz: {:?}",
        focused.strongest()
    );
    assert!(
        (at(&focused, 4_000.0) - at(&broad, 4_000.0)).abs() < 0.01,
        "the focus band moved the figure at 4 kHz from {} to {} dB",
        at(&broad, 4_000.0),
        at(&focused, 4_000.0)
    );
}

/// A resonance inside a narrowed focus band is still found.
#[test]
fn a_resonance_inside_the_focus_band_is_still_found() {
    let signal = with_resonance(&noise(2.0, 0x1234_5678), 120.0, 20.0, 24.0);
    let dials = Sensitivity {
        focus_hz: (40.0, 500.0),
        ..Sensitivity::default()
    };
    let (found, _) = run(&signal, Analysis::default(), dials)
        .strongest()
        .unwrap_or_else(|| panic!("a resonance at 120 Hz was not flagged inside its band"));
    assert!(
        (found / 120.0f32).ln().abs() < 0.08,
        "it was reported at {found} Hz"
    );
}

/// A reset leaves nothing behind, so the next passage is judged on its own.
#[test]
fn a_reset_detector_reports_no_resonance() {
    let signal = with_resonance(&noise(2.0, 0x1234_5678), 1_000.0, 20.0, 24.0);
    let mut d = settled(&signal);
    assert!(d.strongest().is_some());
    d.reset();
    assert!(d.strongest().is_none(), "a reset left {:?}", d.strongest());
    assert!(d.prominence_db().iter().all(|&db| db == 0.0));
}
