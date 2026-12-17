//! Where a ring modulator puts its sidebands, and what it folds back.
//!
//! Three questions, in the order they have to be asked.
//!
//! Are the sidebands where multiplication says they are? A tone times a sine carrier is
//! energy at the sum and the difference and nowhere else, each at half the amplitude of the
//! product, so the first table is the instrument agreeing with the arithmetic. It also says
//! what [`dsp_core::RingMod::set_depth`] does to the input tone
//! (`dsp-core/src/effects/README.md`).
//!
//! Do the three names measure apart? Tremolo, AM and ring modulation are regions of one
//! control, and a region is worth naming only if it measures differently from its
//! neighbours, the same bar `--bin regions` holds the network's rooms to.
//!
//! What folds? Multiplying puts energy at the sum of every pair of partials, and a sum
//! above Nyquist comes back as something unrelated to either. Nothing here band-limits the
//! product, so the question is at what settings and how loudly.
//!
//! The fold is measured by difference against an oversampled render of the same settings,
//! rather than by predicting where each image should land. The reference runs at
//! [`OVERSAMPLE`] times the rate with a window [`OVERSAMPLE`] times as long, so the two
//! spectra share a bin spacing and subtract bin by bin, and whatever the base render has
//! below Nyquist that the reference does not is energy that folded. The figure then does
//! not depend on a list of expected images, which a wrong carrier model would get wrong
//! without saying so.

use dsp_core::{ring_region, LfoShape, RingMod, RingRegion};
use dsp_measure::{levels, Levels, SAMPLE_RATE};

/// How much faster the reference render runs. Four is enough: the carrier's harmonics are
/// 18 dB/octave down by the third, so what folds past four times Nyquist is below the
/// instrument's own floor.
const OVERSAMPLE: usize = 4;

/// The base render's window, and so its length. 0.68 s at 48 kHz, with a 1.5 Hz bin.
const WINDOW: usize = 1 << 15;

/// The level a folded partial has to reach before it is worth calling out, in dB below the
/// input tone. Not a threshold of hearing: roughly where a partial stops being maskable by
/// the material that produced it, which is a judgement.
const NOTABLE_DB: f32 = -60.0;

/// One render's spectrum, at whatever rate it was taken.
fn render(tone_hz: f32, carrier_hz: f32, depth: f32, shape: f32, rate_multiple: usize) -> Levels {
    let sample_rate = SAMPLE_RATE * rate_multiple as f32;
    let window = WINDOW * rate_multiple;

    let mut ring = RingMod::new(sample_rate);
    ring.set_carrier_hz(carrier_hz);
    ring.set_depth(depth);
    ring.set_shape_axis(shape);

    // Phase wrapped in double, not `sin(TAU * f * k / fs)`, whose argument reaches four
    // million radians over the reference render: an `f32` has no fraction left there and
    // the tone comes out as noise, which reads as folded energy.
    let mut phase = 0.0f64;
    let step = tone_hz as f64 / sample_rate as f64;
    let mut l: Vec<f32> = Vec::with_capacity(window);
    for _ in 0..window {
        l.push((std::f64::consts::TAU * phase).sin() as f32);
        phase = (phase + step).fract();
    }
    let mut r = l.clone();
    ring.process_in_place(&mut l, &mut r);

    levels(&l, sample_rate, window)
}

/// What a render has below Nyquist, where nothing belongs, that an oversampled render of
/// it does not.
struct Fold {
    /// The loudest folded partial, in dB against the input tone.
    worst_db: f32,
    /// Where it landed.
    worst_hz: f32,
    /// Everything that folded, summed, in dB against the input tone.
    total_db: f32,
    /// What share of the band below Nyquist was empty enough in the reference to read a
    /// fold in at all. A row with little of it is a row that says little.
    readable: f32,
}

/// How far below the input tone a reference bin has to sit before it counts as empty, in
/// dB.
///
/// The difference is readable only where the reference has nothing. Two renders of the
/// same settings agree on a strong partial to about six thousandths of a decibel, which on
/// a partial 6 dB down is a difference of -38 dB, so subtracting at a partial measures the
/// arithmetic. In an empty bin they agree to about -110 dB, which is the headroom this
/// needs. What it gives up is a fold landing on a partial, which that partial masks.
const EMPTY_DB: f32 = -80.0;

fn fold(tone_hz: f32, carrier_hz: f32, depth: f32, shape: f32) -> Fold {
    let base = render(tone_hz, carrier_hz, depth, shape, 1);
    let reference = render(tone_hz, carrier_hz, depth, shape, OVERSAMPLE);

    let power = |db: f32| {
        let lin = 10.0f32.powf(db / 20.0);
        lin * lin
    };

    // Only up to the base render's own Nyquist: above that it has no bins, and the
    // reference's are the partials that stayed where they belonged.
    let bins = base.db.len();
    let excess: Vec<f32> = (0..bins)
        .map(|k| {
            if reference.db[k] >= EMPTY_DB {
                return 0.0;
            }
            (power(base.db[k]) - power(reference.db[k])).max(0.0)
        })
        .collect();

    // A full-scale sine's main lobe sums to this much power on this scaling, so dividing
    // by it puts "as loud as the input tone" at 0 dB.
    const UNIT: f32 = 1.5;
    let total: f32 = excess.iter().sum();

    let mut peak = (0usize, 0.0f32);
    for (k, &p) in excess.iter().enumerate() {
        if p > peak.1 {
            peak = (k, p);
        }
    }
    // The lobe around the peak rather than its single bin, for the same reason
    // `Levels::partial_at` gathers one: a fold between two bins is not one bin's worth.
    let lo = peak.0.saturating_sub(2);
    let hi = (peak.0 + 2).min(bins - 1);
    let lobe: f32 = excess[lo..=hi].iter().sum();

    let empty = reference.db[..bins]
        .iter()
        .filter(|db| **db < EMPTY_DB)
        .count();

    Fold {
        worst_db: 10.0 * (lobe / UNIT + 1e-24).log10(),
        worst_hz: peak.0 as f32 * base.bin_hz,
        total_db: 10.0 * (total / UNIT + 1e-24).log10(),
        readable: empty as f32 / bins as f32 * 100.0,
    }
}

/// The shape axis as a word, for a table that has to say which carrier it used.
fn shape_name(axis: f32) -> String {
    let nearest = LfoShape::nearest(axis);
    if (axis - nearest.position()).abs() < 1e-3 {
        format!("{nearest:?}")
    } else {
        format!("{axis:+.2}")
    }
}

fn where_the_sidebands_land() {
    println!("Where the sidebands land. A {TONE_HZ:.0} Hz tone, sine carrier, levels in dB");
    println!("against the input tone. Multiplication says the pair sit at the sum and the");
    println!(
        "difference at -6 dB each, and that the tone itself survives at 20 log (1 - depth).\n"
    );
    println!("    carrier  depth  region      tone     f-c      f+c    tone wanted");
    for carrier_hz in [100.0f32, 400.0, 1_500.0] {
        for depth in [0.25f32, 0.5, 0.75, 1.0] {
            let l = render(TONE_HZ, carrier_hz, depth, 0.0, 1);
            let wanted = 20.0 * (1.0 - depth).max(1e-12).log10();
            println!(
                "    {carrier_hz:6.0}   {depth:4.2}   {:9}  {:+7.2} {:+7.2} {:+7.2}   {:+7.2}",
                ring_region(carrier_hz, depth).label(),
                l.partial_at(TONE_HZ),
                l.partial_at((TONE_HZ - carrier_hz).abs()),
                l.partial_at(TONE_HZ + carrier_hz),
                wanted,
            );
        }
    }
    println!("\n  The tone column tracks the last one to a hundredth until it runs out of");
    println!("  arithmetic at depth 1, where what is left is the floor of the instrument.");
}

/// How far the gain travels over a cycle, as a share of its mean, and how far the two
/// sidebands sit from the tone. One number each for the two things a region claims.
fn how_the_regions_differ() {
    println!("\nDo the three names measure apart? One setting from each region, and the two");
    println!("figures a region is named for: how much of the input tone survives, and how far");
    println!("the nearer sideband sits from it.\n");
    println!("    region      carrier  depth     tone   sideband   separation");
    let settings = [(5.0f32, 0.4f32), (400.0, 0.4), (400.0, 1.0)];
    let mut seen: Vec<RingRegion> = Vec::new();
    for (carrier_hz, depth) in settings {
        let l = render(TONE_HZ, carrier_hz, depth, 0.0, 1);
        let region = ring_region(carrier_hz, depth);
        seen.push(region);
        println!(
            "    {:9}  {carrier_hz:7.0}   {depth:4.2}  {:+7.2}   {:+7.2}   {carrier_hz:7.0} Hz",
            region.label(),
            l.partial_at(TONE_HZ),
            l.partial_at(TONE_HZ + carrier_hz),
        );
    }
    println!("\n  Tremolo and AM differ in the separation alone, which is the point: the same");
    println!("  gain, and only the rate decides whether the pair is heard as partials or as");
    println!("  the level moving. AM and ring differ in the tone and not in the separation.");
    assert_eq!(
        seen,
        vec![RingRegion::Tremolo, RingRegion::Amplitude, RingRegion::Ring],
        "the three settings above no longer stand in three different regions"
    );
}

fn what_folds() {
    println!(
        "\nWhat folds. Energy the 48 kHz render has below Nyquist that a {OVERSAMPLE}x render"
    );
    println!("of the same settings does not, in dB against the input tone. Depth 1 throughout,");
    println!("which is the worst case: the carrier is at full excursion.\n");

    // The floor, which every row below is read against. A sine carrier at 500 Hz on a
    // 1 kHz tone puts its highest partial at 1.5 kHz, so nothing it produces can reach
    // Nyquist and what the difference reports is the method's own noise.
    let floor = fold(1_000.0, 500.0, 1.0, 0.0);
    println!(
        "    floor: a sine carrier with nothing above Nyquist to fold reads {:+.2} dB,",
        floor.total_db
    );
    println!("    which is this method's noise and not a fold.\n");

    // Incommensurate with 48 kHz on purpose. 48 kHz is twelve times 4 kHz, so with a
    // 4 kHz carrier every image folds back onto a partial already there and the row reads
    // as though nothing folded. That masking is real, but it is a property of the carrier
    // setting rather than of the block.
    println!("    shape      tone   carrier    worst     at        all of it  readable");
    for shape in [0.0f32, 1.0] {
        for tone_hz in [980.0f32, 5_170.0, 11_030.0] {
            for carrier_hz in [310.0f32, 1_730.0, 3_770.0] {
                row(shape, tone_hz, carrier_hz);
            }
        }
    }

    println!("\nThe shape axis at the worst corner, since the carrier's own harmonics are what");
    println!("reach Nyquist first and the axis is what decides how many there are.\n");
    println!("    shape      tone   carrier    worst     at        all of it  readable");
    for shape in [-1.0f32, -0.75, -0.5, -0.25, 0.0, 0.25, 0.5, 0.75, 1.0] {
        row(shape, 11_030.0, 3_770.0);
    }

    println!("\nThe carrier swept at the square end, which is the one axis that can be read as");
    println!("advice: where this crosses the line is where the top of the carrier's range stops");
    println!("being usable with a hard carrier on bright material.\n");
    println!("    shape      tone   carrier    worst     at        all of it  readable");
    for carrier_hz in [310.0f32, 730.0, 1_130.0, 1_730.0, 2_330.0, 2_930.0, 3_770.0] {
        row(1.0, 11_030.0, carrier_hz);
    }
}

/// One row of the fold tables.
fn row(shape: f32, tone_hz: f32, carrier_hz: f32) {
    let f = fold(tone_hz, carrier_hz, 1.0, shape);
    println!(
        "    {:9} {tone_hz:6.0}   {carrier_hz:6.0}   {:+7.2}  {:7.0} Hz  {:+7.2}   {:5.1} %",
        shape_name(shape),
        f.worst_db,
        f.worst_hz,
        f.total_db,
        f.readable
    );
}

fn what_it_costs() {
    println!("\nWhat the carrier costs, ns/sample, stereo, over a 512-sample block. The carrier");
    println!(
        "is read once a sample and the shape axis decides how many transcendentals that is.\n"
    );
    println!("    shape      stereo offset   ns/sample");
    for shape in [-1.0f32, 0.0, 1.0] {
        for offset in [0.0f32, 0.25] {
            let mut ring = RingMod::new(SAMPLE_RATE);
            ring.set_carrier_hz(1_000.0);
            ring.set_depth(1.0);
            ring.set_shape_axis(shape);
            ring.set_stereo_phase(offset);
            let block = 512usize;
            let blocks = 20_000usize;
            let mut l = vec![0.5f32; block];
            let mut r = vec![0.5f32; block];
            // Warm the caches and the branch predictor, so the figure is the steady state
            // rather than the first pass through it.
            for _ in 0..200 {
                ring.process_in_place(&mut l, &mut r);
            }
            let start = std::time::Instant::now();
            for _ in 0..blocks {
                ring.process_in_place(&mut l, &mut r);
            }
            let ns = start.elapsed().as_nanos() as f64 / (blocks * block) as f64;
            println!("    {:9}  {offset:12.2}   {ns:9.2}", shape_name(shape));
            // Keep the buffers from being optimised away, and from drifting to zero.
            for (a, b) in l.iter_mut().zip(r.iter_mut()) {
                *a = 0.5;
                *b = 0.5;
            }
        }
    }
}

/// The tone every table is taken with, where one is not swept.
const TONE_HZ: f32 = 1_000.0;

fn main() {
    where_the_sidebands_land();
    how_the_regions_differ();
    what_folds();
    what_it_costs();
    println!(
        "\n  {NOTABLE_DB:.0} dB is where a folded partial stops being covered by the material that\n  \
         produced it, and it is a judgement rather than a threshold of hearing. Two things\n  \
         in those tables are not judgements. A sine carrier folds nothing at any setting\n  \
         this offers, anywhere in the grid, because the highest partial it can make is the\n  \
         carrier's ceiling above the input and that does not reach Nyquist. And everything\n  \
         that does fold comes from the carrier's own harmonics rather than from the\n  \
         product, which is why the shape axis moves the figure by seventy decibels and the\n  \
         input frequency barely moves it at all."
    );
}
