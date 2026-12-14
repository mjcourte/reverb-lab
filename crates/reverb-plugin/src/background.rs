//! The editor's background, generated rather than painted.
//!
//! The artwork used to be two PNG files of a fixed size, and because the window is sized
//! to them, the picture decided how much room the layout had. That is backwards while the
//! layout is still moving: a column that outgrows the artwork is a layout fact, not an art
//! fact, and the only remedy was to redraw a picture nobody wanted to redraw. Generating
//! the background means the size is an argument, so the layout can ask for the height it
//! needs and get a background that fits it.
//!
//! Two bits, so four grey levels and no more. The levels are weighted 1:2:3:4 from
//! lightest to darkest, which is what keeps it reading as a dark panel rather than as
//! neutral grain: four tenths of the pixels are the darkest level and one tenth the
//! lightest. The weights are exact, not approximate, because the thresholds are taken as
//! quantiles of the actual field rather than as fixed cut points — a blurred field is not
//! uniformly distributed, and fixed cuts would miss the proportions by a long way.
//!
//! Clustered, not per-pixel independent. White noise quantised to four levels looks like
//! television static; blurring the field first makes neighbouring pixels agree more often
//! than chance, which is what gives it grain. The blur radius is the only knob on how
//! coarse that grain is, and `neighbours_agree_more_often_than_independent_noise_would`
//! is what stops the blur silently going away.
//!
//! Nothing here runs on the audio thread, or in the plugin at all: it is called by
//! `cargo xtask background` to write the files that `assets` then bakes in.

use crate::assets::Finish;

/// How coarse the grain is, in pixels. Chosen by eye at 1x; the test below only requires
/// that it clusters at all, so this can move without rewriting the claim.
const BLUR_RADIUS: usize = 2;

/// The four levels, lightest first, for each finish.
///
/// Evenly spaced, which is what "2-bit" means here — the levels carry no gamma curve, so
/// a reader can tell what the picture is from these four numbers.
const DARK_LEVELS: [u8; 4] = [58, 46, 34, 22];
const LIGHT_LEVELS: [u8; 4] = [210, 196, 182, 168];

/// Share of the image at each level, lightest first: the 1:2:3:4 weighting as fractions.
const WEIGHTS: [f32; 4] = [0.1, 0.2, 0.3, 0.4];

/// xorshift64*, written out rather than taken as a dependency: this needs a reproducible
/// stream and nothing else, and a build tool that generates art should not put a random
/// number generator into the plugin's dependency tree.
struct Rng(u64);

impl Rng {
    fn new(seed: u64) -> Self {
        // Zero is the one state xorshift cannot leave, so it is not allowed to be one.
        Self(seed | 1)
    }

    fn next_f32(&mut self) -> f32 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        // The top 24 bits, which is the most an f32 can hold without rounding.
        ((x.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 40) as f32) / (1u32 << 24) as f32
    }
}

/// A blurred noise field, one value per pixel, row-major.
fn field(width: usize, height: usize, seed: u64) -> Vec<f32> {
    let mut rng = Rng::new(seed);
    let mut buf: Vec<f32> = (0..width * height).map(|_| rng.next_f32()).collect();

    // Separable box blur, horizontal then vertical. Edges clamp rather than wrap: wrapping
    // would make the left and right edges correlate, and the background is not a tile.
    let mut scratch = vec![0.0; width * height];
    let r = BLUR_RADIUS as isize;
    for y in 0..height {
        for x in 0..width {
            let (mut sum, mut n) = (0.0, 0.0);
            for d in -r..=r {
                let xx = (x as isize + d).clamp(0, width as isize - 1) as usize;
                sum += buf[y * width + xx];
                n += 1.0;
            }
            scratch[y * width + x] = sum / n;
        }
    }
    for y in 0..height {
        for x in 0..width {
            let (mut sum, mut n) = (0.0, 0.0);
            for d in -r..=r {
                let yy = (y as isize + d).clamp(0, height as isize - 1) as usize;
                sum += scratch[yy * width + x];
                n += 1.0;
            }
            buf[y * width + x] = sum / n;
        }
    }
    buf
}

/// The three cut points that split `values` into the weighted shares, as quantiles.
///
/// Taken from a sorted copy of the field itself, so the proportions come out right whatever
/// the blur did to the distribution. Fixed cut points would not: blurring pulls a uniform
/// field towards its mean, so a cut at 0.1 would claim far fewer than a tenth of the pixels.
fn thresholds(values: &[f32]) -> [f32; 3] {
    let mut sorted = values.to_vec();
    sorted.sort_by(|a, b| a.partial_cmp(b).expect("the field holds no NaN"));
    let at = |share: f32| {
        let i = ((sorted.len() as f32 * share) as usize).min(sorted.len() - 1);
        sorted[i]
    };
    [
        at(WEIGHTS[0]),
        at(WEIGHTS[0] + WEIGHTS[1]),
        at(WEIGHTS[0] + WEIGHTS[1] + WEIGHTS[2]),
    ]
}

/// Which of the four levels a value falls in, 0 lightest.
fn level(value: f32, cuts: &[f32; 3]) -> usize {
    cuts.iter().filter(|&&c| value >= c).count()
}

/// The background as 8-bit RGBA, row-major, fully opaque.
pub fn rgba(width: u32, height: u32, finish: Finish, seed: u64) -> Vec<u8> {
    let (w, h) = (width as usize, height as usize);
    let values = field(w, h, seed);
    let cuts = thresholds(&values);
    let levels = match finish {
        Finish::Dark => DARK_LEVELS,
        Finish::Light => LIGHT_LEVELS,
    };

    let mut out = Vec::with_capacity(w * h * 4);
    for value in &values {
        let grey = levels[level(*value, &cuts)];
        out.extend_from_slice(&[grey, grey, grey, 0xFF]);
    }
    out
}

/// The background as a PNG.
pub fn png(
    width: u32,
    height: u32,
    finish: Finish,
    seed: u64,
) -> Result<Vec<u8>, png::EncodingError> {
    crate::raster::encode_png(width, height, &rgba(width, height, finish, seed))
}

#[cfg(test)]
mod tests {
    use super::*;

    const W: u32 = 300;
    const H: u32 = 200;

    /// Every level that appears, with how many pixels carry it.
    fn histogram(bytes: &[u8]) -> std::collections::BTreeMap<u8, usize> {
        let mut counts = std::collections::BTreeMap::new();
        for px in bytes.chunks_exact(4) {
            *counts.entry(px[0]).or_insert(0) += 1;
        }
        counts
    }

    #[test]
    fn two_bits_means_four_greys_and_never_a_fifth() {
        for finish in [Finish::Dark, Finish::Light] {
            let counts = histogram(&rgba(W, H, finish, 7));
            assert_eq!(
                counts.len(),
                4,
                "{finish:?} used {} levels, not 4: {:?}",
                counts.len(),
                counts.keys().collect::<Vec<_>>()
            );
        }
    }

    /// The table is the specification: a level's share is what makes the background read
    /// as dark, and it is the first thing a change to the blur or the cuts would break.
    #[test]
    fn the_levels_carry_their_weighted_shares_of_the_image() {
        let bytes = rgba(W, H, Finish::Dark, 7);
        let counts = histogram(&bytes);
        let total = (W * H) as f32;
        // Lightest first, which is the order `DARK_LEVELS` and `WEIGHTS` are both in.
        for (level, want) in DARK_LEVELS.iter().zip(WEIGHTS) {
            let got = counts[level] as f32 / total;
            assert!(
                (got - want).abs() < 0.01,
                "level {level} covers {got:.3} of the image, not {want:.3}"
            );
        }
    }

    /// The claim the blur exists for. Four levels drawn independently at these weights
    /// would agree with their neighbour with probability `sum(w^2)` = 0.30. At the blur
    /// radius this ships with the field agrees 0.58 of the time, so the bar is set half
    /// way between: comfortably above independence, with room for the radius to move.
    /// Mutation-checked at `BLUR_RADIUS` 0, where the blur is the identity and the
    /// figure falls to 0.30 — this is the only thing standing between grain and static.
    #[test]
    fn neighbours_agree_more_often_than_independent_noise_would() {
        let bytes = rgba(W, H, Finish::Dark, 7);
        let independent: f32 = WEIGHTS.iter().map(|w| w * w).sum();

        let (mut agree, mut pairs) = (0.0, 0.0);
        for y in 0..H as usize {
            for x in 0..(W as usize - 1) {
                let i = (y * W as usize + x) * 4;
                if bytes[i] == bytes[i + 4] {
                    agree += 1.0;
                }
                pairs += 1.0;
            }
        }
        let got = agree / pairs;
        assert!(
            got > independent * 1.5,
            "neighbours agree {got:.3} of the time; independent noise would manage \
             {independent:.3}, so this is not clustered"
        );
    }

    #[test]
    fn the_same_seed_draws_the_same_background_and_another_seed_does_not() {
        assert_eq!(rgba(W, H, Finish::Dark, 7), rgba(W, H, Finish::Dark, 7));
        assert_ne!(rgba(W, H, Finish::Dark, 7), rgba(W, H, Finish::Dark, 8));
    }

    #[test]
    fn the_background_is_opaque_at_every_pixel() {
        let bytes = rgba(W, H, Finish::Light, 7);
        assert!(bytes.chunks_exact(4).all(|px| px[3] == 0xFF));
    }

    #[test]
    fn the_light_finish_is_lighter_than_the_dark_one_at_every_level() {
        for (light, dark) in LIGHT_LEVELS.iter().zip(DARK_LEVELS) {
            assert!(
                *light > dark,
                "light level {light} is not above dark {dark}"
            );
        }
    }
}
