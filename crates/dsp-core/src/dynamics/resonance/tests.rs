//! What the two halves must do, asked from outside them.
//!
//! The deciding half is driven through [`ResonanceDetector::process_mono`] and read from
//! the figures it gives out; the acting half is driven through both and read from **the
//! sound that came out**, never from a gain it reported, because what a suppressor has to
//! do is change a signal. None of them reaches into a stage, because the stages are where
//! the next change will be and the envelope is what has to keep holding.
//!
//! The signals are built here rather than borrowed, a test owning its table (ADR-0018).
//! A resonance is noise through a high-Q peak rather than a tone in noise, because a tone
//! is narrower than any bin and so is the easy case: what a detector has to find is a
//! band of noise that rings.

use super::detector::{Analysis, ResonanceDetector, Sensitivity};
use super::partials::{Partial, Partials};
use super::suppressor::{Suppressor, DEPTH_MAX_DB, SUSTAINED_DEPTH};
use crate::primitives::magnitude::Biquad;
use core::f32::consts::TAU;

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

// The acting half. Every test below reads the signal that came out rather than a gain the
// suppressor reported, because what a suppressor must do is change a sound.

/// A signal through the detector and the suppressor together, block by block.
///
/// The wiring a caller has to get right, written once: analyse, drive from what was just
/// analysed, then cut. Band `None` leaves it open across the whole span.
fn suppress(signal: &[f32], amount: f32, speed: f32, band: Option<(f32, f32)>) -> Vec<f32> {
    let mut d = ResonanceDetector::new(Analysis::default(), Sensitivity::default(), SR);
    let mut s = Suppressor::new(&d, SR);
    s.set_amount(amount);
    s.set_speed(speed);
    if let Some(band) = band {
        s.set_band(band);
    }
    let mut out = Vec::with_capacity(signal.len());
    for block in signal.chunks(BLOCK) {
        let mut work = block.to_vec();
        d.process_mono(block);
        s.drive_mono(&d, block);
        s.process_mono(&mut work);
        out.extend_from_slice(&work);
    }
    out
}

/// The level of one band of a signal, in decibels, over its second half.
///
/// The first half is thrown away because the detector has to hear a resonance before the
/// suppressor can act on it, so the start of any take here is the untreated sound.
fn band_db(signal: &[f32], hz: f32) -> f32 {
    let mut bp = Biquad::bandpass(hz, 12.0, SR);
    let mut sum = 0.0f64;
    let mut count = 0usize;
    for (k, &x) in signal.iter().enumerate() {
        let y = bp.process(x);
        if k >= signal.len() / 2 {
            sum += f64::from(y) * f64::from(y);
            count += 1;
        }
    }
    crate::util::lin_to_db((sum / count.max(1) as f64).sqrt() as f32)
}

/// How many decibels came out of one band, between a take and the same take suppressed.
fn cut_at(signal: &[f32], out: &[f32], hz: f32) -> f32 {
    band_db(signal, hz) - band_db(out, hz)
}

/// Amount at zero hands back the samples it was given, bit for bit.
///
/// Not "near enough": a plugin at rest has to be absent from the signal path. A flat bell
/// is not enough to get there, because a cascade of flat bells still rounds
/// (`primitives/magnitude.rs`), so the cascade is bypassed outright and this is what says
/// so.
#[test]
fn at_amount_zero_the_suppressor_returns_the_signal_it_was_given() {
    let signal = with_resonance(&noise(1.0, 0x1234_5678), 1_000.0, 20.0, 24.0);
    let out = suppress(&signal, 0.0, 0.0, None);
    assert_eq!(out.len(), signal.len());
    for (k, (&a, &b)) in signal.iter().zip(&out).enumerate() {
        assert_eq!(a, b, "sample {k} came back as {b} instead of {a}");
    }
}

/// A resonance is cut, and a higher Amount cuts more of it.
///
/// The claim the whole macro rests on. Monotonic rather than hitting a figure, because
/// what the dial promises is "more", and the decibels it comes to are a measurement that
/// `README.md` carries rather than a target to assert.
#[test]
fn a_resonance_is_cut_and_a_higher_amount_cuts_more_of_it() {
    let signal = with_resonance(&noise(3.0, 0x1234_5678), 1_000.0, 20.0, 24.0);
    let mut seen = Vec::new();
    for &amount in &[0.25f32, 0.5, 0.75, 1.0] {
        seen.push(cut_at(
            &signal,
            &suppress(&signal, amount, 0.0, None),
            1_000.0,
        ));
    }
    assert!(
        seen[0] > 1.0,
        "a quarter of the way up it cut {} dB",
        seen[0]
    );
    for pair in seen.windows(2) {
        assert!(
            pair[1] > pair[0] + 0.2,
            "the cut did not deepen with amount: {seen:?} dB"
        );
    }
    // And at the top of the dial a resonance this far past the threshold holds the knee
    // wide open, so what is left deciding the depth is how long it has been sounding.
    // This one never stops, so it is cut at `SUSTAINED_DEPTH` of the ceiling and not at
    // the ceiling. `a_held_resonance_is_cut_less_deeply_than_a_brief_one` is where that
    // is the claim rather than a bound.
    //
    // This is also the figure that pins the max-over-bins rule in `drive`: averaging the
    // flagged bins inside a bell instead of taking the deepest falls short of it, and
    // every other test in this file passes either way.
    let deepest = seen.last().copied().unwrap_or(0.0);
    let held = DEPTH_MAX_DB * SUSTAINED_DEPTH;
    assert!(
        deepest > held - 1.0,
        "amount at the top cut {deepest} dB where a held resonance should reach {held}"
    );
}

/// A resonance that keeps sounding is cut less deeply than one that comes and goes.
///
/// The decision `SUSTAINED_DEPTH` names. A suppressor is at its most destructive on a
/// held note, where the full cut hollows the instrument, and least noticeable on a brief
/// one, where nothing is there long enough to miss. So the depth is spent on what is
/// brief and withheld from what is not.
///
/// Both signals carry the same resonance at the same gain, and the only difference is
/// whether it stops. Mutate `SUSTAINED_DEPTH` to 1.0 and the two come out together.
#[test]
fn a_held_resonance_is_cut_less_deeply_than_a_brief_one() {
    let flat = noise(4.0, 0x1234_5678);
    let rung = with_resonance(&flat, 1_000.0, 20.0, 24.0);

    // The same material, once held throughout and once in 150 ms bursts.
    let span = (0.15 * SR) as usize;
    let mut bursts = flat.clone();
    let mut i = span;
    while i + span < flat.len() {
        bursts[i..i + span].copy_from_slice(&rung[i..i + span]);
        i += 2 * span;
    }

    // The deepest cut once the law has had time to act, which is the last second and not
    // the whole run: every signal starts brief, so a held one reaches the ceiling at its
    // own onset too and only settles back afterwards.
    let deepest = |signal: &[f32]| {
        let mut d = ResonanceDetector::new(Analysis::default(), Sensitivity::default(), SR);
        let mut s = Suppressor::new(&d, SR);
        s.set_amount(1.0);
        let late = signal.len().saturating_sub(SR as usize);
        let (mut worst, mut n) = (0.0f32, 0usize);
        for block in signal.chunks(BLOCK) {
            let mut work = block.to_vec();
            d.process_mono(block);
            s.drive_mono(&d, block);
            s.process_mono(&mut work);
            n += block.len();
            if n >= late {
                worst = worst.min(s.cut_db().iter().fold(0.0f32, |a, &b| a.min(b)));
            }
        }
        -worst
    };

    let brief = deepest(&bursts);
    let held = deepest(&rung);
    assert!(
        brief > held + 2.0,
        "a brief resonance was cut {brief} dB and a held one {held}"
    );
    assert!(
        brief > DEPTH_MAX_DB - 1.5,
        "a brief resonance reached only {brief} dB of a {DEPTH_MAX_DB} dB ceiling"
    );
}

/// Flat noise comes through a working suppressor very nearly untouched.
///
/// The specificity claim, and the one that decides whether the thing is usable: a
/// detector that finds nothing must leave a signal alone, so a mix with no resonance in
/// it should not be able to tell the plugin is there. Measured across the spectrum and
/// not at one frequency, because a cascade that cut nothing at 1 kHz and 2 dB at 8 kHz
/// would pass a narrower test.
#[test]
fn flat_noise_comes_through_a_mid_amount_untouched() {
    for seed in [0x1234_5678u32, 0x90ab_cdef, 0x0bad_f00d] {
        let signal = noise(3.0, seed);
        let out = suppress(&signal, 0.5, 0.0, None);
        for &hz in &[80.0f32, 250.0, 1_000.0, 4_000.0, 12_000.0] {
            let moved = cut_at(&signal, &out, hz).abs();
            assert!(moved < 0.5, "flat noise moved {moved} dB at {hz} Hz");
        }
    }
}

/// A resonance outside the band is left where it is, and the same one inside is cut.
///
/// Both halves in one test, because "it did nothing" passes the first half on its own.
#[test]
fn a_resonance_outside_the_band_is_left_alone() {
    let signal = with_resonance(&noise(3.0, 0x1234_5678), 1_000.0, 20.0, 24.0);
    let outside = cut_at(
        &signal,
        &suppress(&signal, 1.0, 0.0, Some((100.0, 300.0))),
        1_000.0,
    );
    let inside = cut_at(
        &signal,
        &suppress(&signal, 1.0, 0.0, Some((500.0, 2_000.0))),
        1_000.0,
    );
    assert!(
        outside.abs() < 0.5,
        "a band of 100 to 300 Hz cut {outside} dB at 1 kHz"
    );
    assert!(
        inside > 3.0,
        "a band of 500 Hz to 2 kHz cut only {inside} dB at 1 kHz"
    );
}

/// A band whose bounds are the wrong way round suppresses nothing at all.
///
/// Two dials with no coupling between them, so a player can put Low above High, and the
/// plugin has to mean something when they do. Every bell is then below one bound or above
/// the other, the shoulder clamps to zero everywhere, and the whole cascade is skipped.
/// An empty band is nothing to do, which is the one reading that needs no explaining; the
/// alternatives are to swap the bounds behind the player's back or to cut on both skirts
/// at once, and both of those answer a gesture with something nobody asked for.
#[test]
fn a_band_with_its_bounds_crossed_is_an_empty_band() {
    let signal = with_resonance(&noise(3.0, 0x1234_5678), 1_000.0, 20.0, 24.0);
    for band in [(2_000.0, 500.0), (1_000.0, 1_000.0), (16_000.0, 40.0)] {
        let cut = cut_at(&signal, &suppress(&signal, 1.0, 0.0, Some(band)), 1_000.0);
        assert!(
            cut.abs() < 0.01,
            "a band of {} to {} Hz cut {cut} dB at 1 kHz",
            band.0,
            band.1
        );
    }
}

/// Moving a bound across a resonance opens the cut continuously, with no step at the
/// edge.
///
/// What the raised-cosine shoulder is for. The detector's own focus band is a hard edge
/// on the verdict, so a bound built on that would hand full depth to a bell just inside
/// it and none to its neighbour, and a player dragging the dial would hear the sound jump
/// rather than open.
///
/// The claim is continuity, so it is tested the way continuity is: **refining the sweep
/// shrinks the largest single step in proportion.** A bound on the step at one resolution
/// would say nothing, because the shoulder is only one auditory bandwidth wide, which is
/// 29 Hz at 1 kHz, and any sweep coarser than that shows a jump however smooth the
/// shoulder underneath it is. A hard edge keeps its full-depth jump at every resolution
/// and fails here; this does not.
#[test]
fn moving_a_bound_across_a_resonance_opens_the_cut_without_a_step() {
    let signal = with_resonance(&noise(3.0, 0x1234_5678), 1_000.0, 20.0, 24.0);
    // From under the resonance to clear of it. A Q of 20 at 1 kHz is 50 Hz wide, which
    // is two bells either side of the centre, so the cut is not at full depth until the
    // bound is clear of the outermost of them: measured, about 190 Hz above.
    let (from, to) = (880.0f32, 1_280.0);
    let largest_step = |steps: usize| {
        let seen: Vec<f32> = (0..=steps)
            .map(|k| {
                let high = from + (to - from) * k as f32 / steps as f32;
                cut_at(
                    &signal,
                    &suppress(&signal, 1.0, 0.0, Some((200.0, high))),
                    1_000.0,
                )
            })
            .collect();
        let step = seen
            .windows(2)
            .map(|p| (p[1] - p[0]).abs())
            .fold(0.0f32, f32::max);
        (step, seen)
    };

    let (coarse, walk) = largest_step(4);
    let (fine, _) = largest_step(16);
    let depth = walk.last().copied().unwrap_or(0.0);
    assert!(
        walk[0].abs() < 0.5 && depth > 3.0,
        "the sweep did not cross the shoulder: {walk:?} dB"
    );
    assert!(
        fine < coarse * 0.6,
        "refining the sweep fourfold moved the largest step only from {coarse} to {fine} dB, \
         so the bound is a step and not a shoulder"
    );
}

/// A band's gain cannot move faster than that band rings, however fast it is asked to.
///
/// The time law. Asked for its quickest setting, Amount at the top and Speed at the top,
/// a bell still takes about a ring time to reach depth, and a ring time falls with
/// frequency, so the high bands really are faster. The detector's persistence is turned
/// down to a millisecond here so that what is being measured is the suppressor's floor
/// and not the detector's hold.
#[test]
fn a_bells_gain_cannot_move_faster_than_its_band_rings() {
    let mut seen = Vec::new();
    for &hz in &[200.0f32, 1_000.0, 8_000.0] {
        let dials = Sensitivity {
            persistence_secs: 0.001,
            ..Sensitivity::default()
        };
        let signal = with_resonance(&noise(1.0, 0x1234_5678), hz, 20.0, 24.0);
        let mut d = ResonanceDetector::new(Analysis::default(), dials, SR);
        let mut s = Suppressor::new(&d, SR);
        s.set_amount(1.0);
        s.set_speed(1.0);

        let bell = s
            .centres()
            .iter()
            .enumerate()
            .min_by(|a, b| (a.1 / hz).ln().abs().total_cmp(&(b.1 / hz).ln().abs()))
            .map(|(k, _)| k)
            .unwrap_or(0);
        // A gain moves once per block, so the block is the resolution of the answer. The
        // floor at 1 kHz is under three milliseconds and at 8 kHz under one, and both land
        // in the same block at the suite's usual size.
        const FINE: usize = 16;
        let mut blocks = 0usize;
        for block in signal.chunks(FINE) {
            let mut work = block.to_vec();
            d.process_mono(block);
            s.drive_mono(&d, block);
            s.process_mono(&mut work);
            blocks += 1;
            if s.cut_db()[bell] < -0.5 * s.depth_db() {
                break;
            }
        }
        seen.push(blocks as f32 * FINE as f32 / SR);
    }
    // The ring time of a detector bin falls with frequency, so each band is quicker than
    // the one below it.
    for pair in seen.windows(2) {
        assert!(
            pair[1] < pair[0],
            "a higher band was not quicker to reach depth: {seen:?} seconds"
        );
    }
    assert!(
        seen[0] > 0.02,
        "the 200 Hz band reached half depth in {} s, faster than it can be measured",
        seen[0]
    );
}

/// The cut lets go before the detector stops naming the resonance.
///
/// The claim the split in `drive` exists for, and it cannot be met by a gain driven from
/// `prominence_db`: that figure is the excess through the persistence hold, so it falls
/// on the hold's schedule and the flag it sets goes out later still. Reading `excess_db`
/// for the amount, and the flag only for whether to act at all, is what lets the release
/// govern its own edge. Mutate `drive` back to the held figure and the cut outlasts the
/// flag instead.
///
/// The bound is the analysis bank, not a preference. A level cannot be read faster than
/// its bin rings, so at the default sharpness a 220 Hz band cannot be let go of in much
/// under 200 ms however short the release.
#[test]
fn the_cut_lets_go_before_the_detector_does() {
    let flat = noise(2.0, 0x1234_5678);
    let half = flat.len() / 2;
    let mut signal = with_resonance(&flat, 220.0, 20.0, 24.0);
    signal[half..].copy_from_slice(&flat[half..]);

    let mut d = ResonanceDetector::new(Analysis::default(), Sensitivity::default(), SR);
    let mut s = Suppressor::new(&d, SR);
    s.set_amount(0.5);

    let k = d
        .centres()
        .iter()
        .enumerate()
        .min_by(|a, b| {
            (a.1 / 220.0)
                .ln()
                .abs()
                .total_cmp(&(b.1 / 220.0).ln().abs())
        })
        .map(|(i, _)| i)
        .expect("the bank has no bin near 220 Hz");

    let (mut deepest, mut cut_at, mut flag_at) = (0.0f32, None, None);
    let mut n = 0usize;
    for block in signal.chunks(BLOCK) {
        let mut work = block.to_vec();
        d.process_mono(block);
        s.drive_mono(&d, block);
        s.process_mono(&mut work);
        n += block.len();
        let since = (n.saturating_sub(half)) as f32 / SR * 1000.0;
        let cut = s.cut_db().iter().fold(0.0f32, |a, &b| a.min(b));
        if n <= half {
            deepest = deepest.min(cut);
        } else {
            if cut_at.is_none() && cut > 0.1 * deepest {
                cut_at = Some(since);
            }
            if flag_at.is_none() && !d.flagged()[k] {
                flag_at = Some(since);
            }
        }
    }

    assert!(deepest < -4.0, "the resonance was only cut {deepest} dB");
    let cut_at = cut_at.expect("the cut never let go");
    let flag_at = flag_at.expect("the detector never let go");
    assert!(
        cut_at < flag_at,
        "the cut let go after {cut_at} ms and the flag after {flag_at} ms"
    );
    assert!(
        cut_at < 280.0,
        "the cut took {cut_at} ms to let go, against a bank that needs about 200"
    );
}

// The partials. Tones here rather than resonances in noise, because a partial is what a
// tone is: the readings are judged against the frequency that was put there.

/// A sum of unit-ish sines, with a little noise under them so nothing is exactly silent.
fn tones(hz: &[f32], secs: f32) -> Vec<f32> {
    let floor = noise(secs, 0x2545_f491);
    floor
        .iter()
        .enumerate()
        .map(|(n, &x)| {
            let t = n as f32 / SR;
            0.05 * x + hz.iter().map(|&f| 0.3 * (TAU * f * t).sin()).sum::<f32>()
        })
        .collect()
}

/// Run `signal` through a detector and a follower, block by block, handing each block's
/// partials to `each` with the time at the block's end.
fn follow(signal: &[f32], mut each: impl FnMut(f32, &[Partial])) {
    let mut d = ResonanceDetector::new(Analysis::default(), Sensitivity::default(), SR);
    let mut p = Partials::new(SR);
    for (b, block) in signal.chunks(BLOCK).enumerate() {
        d.process_mono(block);
        p.update(&d, block.len());
        each(((b + 1) * BLOCK) as f32 / SR, p.partials());
    }
}

fn cents(found: f32, wanted: f32) -> f32 {
    1_200.0 * (found / wanted).log2()
}

/// A held tone is one partial at its own frequency, followed as one thing throughout.
///
/// Its skirts are flagged too, the detector judging bins and not peaks, so this is also
/// the test that a tone counts once.
#[test]
fn a_held_tone_is_one_partial_at_its_own_frequency_throughout() {
    for hz in [233.0f32, 733.0, 2_903.0] {
        let mut ids = Vec::new();
        follow(&tones(&[hz], 1.5), |t, now| {
            if t > 0.5 {
                assert_eq!(now.len(), 1, "{hz} Hz at {t:.2} s read as {now:?}");
                let c = cents(now[0].hz, hz);
                assert!(
                    c.abs() < 2.0,
                    "{hz} Hz read at {} Hz, {c:+.2} cents",
                    now[0].hz
                );
                ids.push(now[0].id);
            }
        });
        assert!(
            ids.windows(2).all(|w| w[0] == w[1]),
            "{hz} Hz changed identity"
        );
    }
}

/// A partial's level is the tone's, not what the bin it fell in happened to catch.
#[test]
fn a_partials_level_is_the_level_of_its_tone() {
    // 0.3 peak is -13.47 dB root mean square.
    let rms_db = 20.0 * (0.3f32 / 2f32.sqrt()).log10();
    for hz in [233.0f32, 1_210.0, 5_150.0] {
        let mut last = None;
        follow(&tones(&[hz], 1.0), |_, now| last = now.first().copied());
        let p = last.expect("a partial");
        assert!(
            (p.level_db - rms_db).abs() < 0.5,
            "{hz} Hz read {} dB, not {rms_db}",
            p.level_db
        );
    }
}

/// A chord is as many partials as it has notes, each at its own frequency.
///
/// A major triad, whose closest notes are four semitones apart, which the bank resolves.
#[test]
fn a_chord_is_as_many_partials_as_it_has_notes() {
    let chord = [440.0f32, 554.37, 659.26];
    let mut last = Vec::new();
    follow(&tones(&chord, 1.5), |_, now| last = now.to_vec());
    assert_eq!(last.len(), chord.len(), "{last:?}");
    for (p, &hz) in last.iter().zip(&chord) {
        let c = cents(p.hz, hz);
        assert!(c.abs() < 2.0, "{hz} Hz read at {} Hz, {c:+.2} cents", p.hz);
    }
}

/// A tone that glides keeps its identity, and a new note is a new partial.
///
/// The glide moves a semitone over a second, crossing several bins, so what carries it
/// is the follower and not one bin staying lit. The jump is an octave and a fifth,
/// further than any bin bandwidth.
#[test]
fn a_glide_is_one_partial_and_a_new_note_is_another() {
    let secs = 2.0;
    let n = (secs * SR) as usize;
    let floor = noise(secs, 0x2545_f491);
    let mut phase = 0.0f32;
    let signal: Vec<f32> = (0..n)
        .map(|k| {
            let t = k as f32 / SR;
            let hz = if t < 1.5 {
                500.0 * 2f32.powf((t - 0.5).max(0.0) / 12.0)
            } else {
                1_600.0
            };
            phase = (phase + hz / SR).fract();
            0.05 * floor[k] + 0.3 * (TAU * phase).sin()
        })
        .collect();
    let (mut glide, mut after) = (Vec::new(), Vec::new());
    follow(&signal, |t, now| {
        let ids = now.iter().map(|p| p.id);
        if (0.4..1.5).contains(&t) {
            glide.extend(ids);
        } else if t > 1.8 {
            after.extend(now.iter().filter(|p| p.hz > 1_000.0).map(|p| p.id));
        }
    });
    assert!(!glide.is_empty() && !after.is_empty());
    assert!(
        glide.windows(2).all(|w| w[0] == w[1]),
        "the glide was followed as {glide:?}"
    );
    assert!(
        after.iter().all(|&id| id != glide[0]),
        "the new note took the glide's identity"
    );
}

/// A tone that stops stops being a partial, and a reset follower holds none.
#[test]
fn a_tone_that_stops_is_let_go() {
    let mut signal = tones(&[880.0], 1.0);
    signal.extend(noise(1.0, 0x1234_5678).iter().map(|x| 0.5 * x));
    let mut last = vec![Partial {
        id: 0,
        hz: 0.0,
        level_db: 0.0,
        prominence_db: 0.0,
        age_secs: 0.0,
    }];
    follow(&signal, |_, now| last = now.to_vec());
    assert!(last.is_empty(), "a second after the tone: {last:?}");

    let mut d = ResonanceDetector::new(Analysis::default(), Sensitivity::default(), SR);
    let mut p = Partials::new(SR);
    for block in tones(&[880.0], 1.0).chunks(BLOCK) {
        d.process_mono(block);
        p.update(&d, block.len());
    }
    assert!(!p.partials().is_empty());
    p.reset();
    assert!(p.partials().is_empty());
}
