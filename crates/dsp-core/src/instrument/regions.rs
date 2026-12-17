//! Named regions of the parameter space, and the notation for where you are in it.
//!
//! # Why regions instead of algorithms
//!
//! "Hall", "plate" and "room" are usually separate code paths, chosen from a menu. Here
//! there is one structure, so they cannot be separate algorithms — but they are still the
//! words people think in, and throwing them away would make the space harder to navigate,
//! not easier. So they are kept as *landmarks*: named volumes in the continuous space,
//! with the parameter settings and the measured behaviour that define them.
//!
//! This buys two things a preset menu cannot:
//!
//! * **You can be between landmarks.** Three-quarters of the way from Chamber to Hall is
//!   a real, reachable, describable place.
//! * **The naming is falsifiable.** A region is only real if it measures differently from
//!   its neighbours. `--regions` in the measurement harness checks exactly that, and if
//!   two landmarks produce the same echo density, mixing time and decay, then they are one
//!   region with two names and one of them should go.
//!
//! # The metric has to be perceptual
//!
//! The axes have incompatible units — a density of 0 to 1, a decay in seconds, a brightness
//! cutoff in hertz — so a plain Euclidean distance would be meaningless, dominated by
//! whichever axis happens to have big numbers. Worse, two of the axes are *ratio* axes:
//! the step from 0.5 s to 1.0 s of decay is the same musical step as 2.0 s to 4.0 s, and
//! 1 kHz to 2 kHz is the same step as 4 kHz to 8 kHz. Those axes are therefore compared
//! in **octaves**, and every axis is divided by its own extent before the distances are
//! combined. A distance of 1.0 means "on the surface of this region"; 0 means dead centre.

use crate::controls::density::DensitySpine;
use crate::fdn::network::Fdn;

/// A point in the space a region is defined over.
///
/// Deliberately four axes. Topology is a mode rather than a position, pre-delay and the
/// wet/dry mix are context rather than character, and everything the spine drives is
/// already summarised by `density`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Coord {
    /// Position along the density spine, 0 (clean delay) to 1 (diffuse cloud).
    pub density: f32,
    /// Size multiplier on the delay lengths. Compared logarithmically.
    pub size: f32,
    /// Where the tail's top sits, in hertz. Compared logarithmically.
    ///
    /// The *effective* brightness: the lower of the in-loop damping cutoff and the post
    /// low-pass, because the darker of the two decides what is still audible. Build it
    /// with [`Coord::new`] rather than by hand. See `../controls/README.md`.
    pub brightness_hz: f32,
}

impl Coord {
    /// A position in the space, from the two filters that between them set the top.
    ///
    /// Brightness is the lower of the two. Reading the in-loop cutoff alone is what left
    /// Hall and Cathedral unreachable: the loop will not darken below
    /// [`DAMPING_WARM_HZ`](crate::controls::tone::DAMPING_WARM_HZ), so a landmark darker than that
    /// can only be met outside the loop.
    pub fn new(density: f32, size: f32, in_loop_hz: f32, post_lowpass_hz: f32) -> Self {
        Self {
            density,
            size,
            brightness_hz: in_loop_hz.min(post_lowpass_hz),
        }
    }

    /// Axes rescaled so that equal numeric steps are roughly equal perceptual steps.
    fn perceptual(&self) -> [f32; 3] {
        [
            self.density,
            self.size.max(1e-3).log2(),
            self.brightness_hz.max(1.0).log2(),
        ]
    }
}

/// Half-widths of a region, in the same perceptual units as `Coord::perceptual`.
#[derive(Clone, Copy, Debug)]
pub struct Extent {
    /// In density units.
    pub density: f32,
    /// In octaves of size.
    pub size_oct: f32,
    /// In octaves of brightness.
    pub brightness_oct: f32,
}

impl Extent {
    fn as_array(&self) -> [f32; 3] {
        [self.density, self.size_oct, self.brightness_oct]
    }
}

/// What a region's brightness asks of the two filters that set it.
///
/// Brightness is the lower of the two (`../controls/README.md`), so the mapping back to
/// controls has a
/// degree of freedom: many pairs give the same answer. This picks the pair that disturbs
/// least.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BrightnessControls {
    /// Post low-pass cutoff. Always set: it is the only one of the two that can reach the
    /// dark landmarks at all.
    pub post_lowpass_hz: f32,
    /// Tone amount, or `None` when the loop clears the target at every tone and so should
    /// be left where the user put it.
    ///
    /// Tone is a macro over three things — damping, bass multiply, crossover — and a
    /// region names none of them except the brightness. Moving it to pin a figure the post
    /// filter can pin on its own would change the bass character for no stated reason,
    /// which is the argument that keeps decay off the density spine.
    pub tone: Option<f32>,
}

/// A named landmark in the parameter space.
#[derive(Clone, Copy, Debug)]
pub struct Region {
    pub name: &'static str,
    pub centre: Coord,
    pub extent: Extent,
    /// A sensible decay to start from, in seconds.
    ///
    /// Explicitly **not** part of the region's identity and not used by [`distance`].
    /// Decay belongs to the user: a plate at 1 s and a plate at 4 s are both plates, and
    /// the measured proof is that Plate and Hall differ by 5.7x in mixing time at nearly
    /// identical decay. Forcing a decay when you pick a landmark would throw away a
    /// setting the user already chose.
    ///
    /// [`distance`]: Region::distance
    pub suggested_t60: f32,
    /// What the region is for, in one line.
    pub note: &'static str,
}

impl Region {
    /// Normalised distance from this region's centre. 0 is dead centre, 1 is the surface,
    /// and above 1 is outside.
    pub fn distance(&self, at: Coord) -> f32 {
        let (c, p, e) = (
            self.centre.perceptual(),
            at.perceptual(),
            self.extent.as_array(),
        );
        let mut sum = 0.0;
        for i in 0..3 {
            let d = (p[i] - c[i]) / e[i].max(1e-6);
            sum += d * d;
        }
        sum.sqrt()
    }

    pub fn contains(&self, at: Coord) -> bool {
        self.distance(at) <= 1.0
    }

    /// The filter settings that put the tail at this region's brightness.
    ///
    /// For going from a centre back to controls, which is what a "go to" button needs:
    /// `apply_to` drives an `Fdn`, and an editor sets parameters.
    pub fn brightness_controls(&self) -> BrightnessControls {
        let hz = self.centre.brightness_hz;
        BrightnessControls {
            post_lowpass_hz: hz,
            // Only above the floor does the loop need opening. Below it the loop is
            // already brighter than the target whatever the tone, so the post filter is
            // the lower of the two and sets the top on its own.
            tone: (hz > crate::controls::tone::DAMPING_WARM_HZ)
                .then(|| crate::controls::tone::tone_for_damping_hz(hz)),
        }
    }

    /// Put a network at this region's centre, leaving its decay time untouched.
    ///
    /// Decay is a deviation the user owns, so moving to a landmark must not overwrite it.
    /// Use [`suggested_t60`](Self::suggested_t60) explicitly if you want a starting point.
    ///
    /// Returns the post low-pass cutoff the caller has to apply **outside** the loop. An
    /// `Fdn` cannot hold a region's brightness on its own: the loop will not darken below
    /// [`DAMPING_WARM_HZ`](crate::controls::tone::DAMPING_WARM_HZ), so the rest has to happen after
    /// it. Dropping the return value leaves every dark landmark too bright, which is the
    /// bug `../controls/README.md`'s brightness axis is about, so it is `must_use`.
    #[must_use]
    pub fn apply_to(&self, fdn: &mut Fdn) -> f32 {
        let c = self.centre;
        fdn.set_size(c.size);
        // The loop darkens as far as it safely can and the post filter does the rest.
        // Set unconditionally rather than branched: when the landmark is brighter than
        // the band, the post filter sits at or above the loop's cutoff, so the lower of
        // the two is still exactly `brightness_hz`.
        fdn.set_damping_hz(c.brightness_hz.clamp(
            crate::controls::tone::DAMPING_WARM_HZ,
            crate::controls::tone::DAMPING_EVEN_HZ,
        ));
        DensitySpine::new(c.density).apply_to(fdn);
        c.brightness_hz
    }
}

/// The landmarks, ordered along the density spine.
///
/// There is no "Cloud" here, and its absence is the metric working. It was defined at
/// density 1.0, size 1.8, brightness 3500 Hz and a 12 s decay — but strip the decay, which is
/// not part of a region's identity, and its centre falls inside Cathedral at a distance of
/// 0.78. A cloud is Cathedral held for a long time: a landmark plus a deviation, which is
/// exactly how the design is supposed to express it. Naming it separately would have
/// implied a structural difference that is not there.
///
/// The familiar names are kept because they are the words people reach for, but the
/// values come from what each thing actually is rather than from tradition. A plate is
/// dense, bright and has no discrete early reflections, so it sits at high density, high
/// brightness and small size. A hall is large and darker with genuinely discrete early
/// reflections, so it sits at large size, low brightness and slightly lower density.
/// Those two differ most in *size* and *brightness*, not in decay time, which is why
/// choosing between them from a decay knob never worked.
pub const REGIONS: &[Region] = &[
    Region {
        name: "Slapback",
        centre: Coord {
            density: 0.0,
            size: 0.5,
            brightness_hz: 8_000.0,
        },
        extent: Extent {
            density: 0.10,
            size_oct: 0.7,
            brightness_oct: 1.0,
        },
        suggested_t60: 0.25,
        note: "One clean repeat. The far clean end of the density spine.",
    },
    Region {
        name: "Plex",
        centre: Coord {
            density: 0.22,
            size: 1.0,
            brightness_hz: 6_000.0,
        },
        extent: Extent {
            density: 0.12,
            size_oct: 0.6,
            brightness_oct: 1.0,
        },
        suggested_t60: 0.9,
        note: "Discrete multi-tap cluster: countable echoes, not yet a wash.",
    },
    Region {
        name: "Bloom",
        centre: Coord {
            density: 0.40,
            size: 1.2,
            brightness_hz: 7_000.0,
        },
        extent: Extent {
            density: 0.12,
            size_oct: 0.6,
            brightness_oct: 1.0,
        },
        suggested_t60: 1.2,
        note: "Sparse early, dense late: the wash arrives after the first echoes.",
    },
    Region {
        name: "Ambience",
        centre: Coord {
            density: 0.55,
            size: 0.6,
            brightness_hz: 9_000.0,
        },
        extent: Extent {
            density: 0.15,
            size_oct: 0.6,
            brightness_oct: 1.0,
        },
        suggested_t60: 0.35,
        note: "Short and dense. Space without tail.",
    },
    Region {
        name: "Room",
        centre: Coord {
            density: 0.68,
            size: 0.8,
            brightness_hz: 6_000.0,
        },
        extent: Extent {
            density: 0.13,
            size_oct: 0.5,
            brightness_oct: 0.9,
        },
        suggested_t60: 0.8,
        note: "Small, slightly damped, believable.",
    },
    Region {
        name: "Chamber",
        centre: Coord {
            density: 0.80,
            size: 1.1,
            brightness_hz: 5_000.0,
        },
        extent: Extent {
            density: 0.13,
            size_oct: 0.5,
            brightness_oct: 0.9,
        },
        suggested_t60: 1.5,
        note: "Mid-sized and warm, between room and hall.",
    },
    Region {
        name: "Plate",
        centre: Coord {
            density: 0.97,
            size: 0.7,
            brightness_hz: 9_500.0,
        },
        extent: Extent {
            density: 0.10,
            size_oct: 0.5,
            brightness_oct: 0.8,
        },
        suggested_t60: 2.2,
        note: "Dense and bright with no discrete early reflections. Small, not short.",
    },
    Region {
        name: "Hall",
        centre: Coord {
            density: 0.85,
            size: 1.6,
            brightness_hz: 4_000.0,
        },
        extent: Extent {
            density: 0.12,
            size_oct: 0.5,
            brightness_oct: 0.8,
        },
        suggested_t60: 2.6,
        note: "Large and darker, with early reflections you can still hear.",
    },
    Region {
        name: "Cathedral",
        centre: Coord {
            density: 0.95,
            size: 2.0,
            brightness_hz: 2_500.0,
        },
        extent: Extent {
            density: 0.12,
            size_oct: 0.5,
            brightness_oct: 0.8,
        },
        suggested_t60: 6.0,
        note: "Very long and dark. Jot's bound is the limit here, not taste.",
    },
];

/// The closest landmark, with its normalised distance.
pub fn nearest(at: Coord) -> (&'static Region, f32) {
    let mut best = (&REGIONS[0], f32::INFINITY);
    for region in REGIONS {
        let d = region.distance(at);
        if d < best.1 {
            best = (region, d);
        }
    }
    best
}

/// Every landmark whose volume contains this point, nearest first. Regions are allowed to
/// overlap: being in both Room and Chamber is a true statement about a sound.
pub fn containing(at: Coord) -> Vec<(&'static Region, f32)> {
    let mut found: Vec<(&'static Region, f32)> = REGIONS
        .iter()
        .map(|r| (r, r.distance(at)))
        .filter(|(_, d)| *d <= 1.0)
        .collect();
    found.sort_by(|a, b| a.1.partial_cmp(&b.1).unwrap());
    found
}

/// A short human-readable position, which is the notation this whole module exists for.
///
/// Inside one region it is just the name. Inside two it names both, because that is
/// honest. Outside every region it reports the two nearest and how far along you are
/// between them, so there is no position in the space that cannot be described.
pub fn notate(at: Coord) -> String {
    let inside = containing(at);
    match inside.len() {
        1 => inside[0].0.name.to_string(),
        n if n >= 2 => format!("{} / {}", inside[0].0.name, inside[1].0.name),
        _ => {
            let mut ranked: Vec<(&Region, f32)> =
                REGIONS.iter().map(|r| (r, r.distance(at))).collect();
            ranked.sort_by(|a, b| a.1.partial_cmp(&b.1).unwrap());
            let (first, d0) = ranked[0];
            let (second, d1) = ranked[1];
            // Weight by inverse distance so the figure reads as "how far toward".
            let toward = d0 / (d0 + d1);
            if toward < 0.18 {
                format!("near {}", first.name)
            } else {
                format!(
                    "{}% from {} toward {}",
                    (toward * 100.0).round() as i32,
                    first.name,
                    second.name
                )
            }
        }
    }
}

/// Look a landmark up by name, case-insensitively.
pub fn by_name(name: &str) -> Option<&'static Region> {
    REGIONS.iter().find(|r| r.name.eq_ignore_ascii_case(name))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_centre_notates_as_its_own_region() {
        for region in REGIONS {
            let (nearest_region, distance) = nearest(region.centre);
            assert_eq!(
                distance, 0.0,
                "{}: centre is not at distance 0",
                region.name
            );
            assert_eq!(nearest_region.name, region.name);
            assert!(
                notate(region.centre).contains(region.name),
                "{}: notated as {:?}",
                region.name,
                notate(region.centre)
            );
        }
    }

    #[test]
    fn no_region_centre_sits_inside_another() {
        // The falsifiability test, in parameter space. If one landmark's centre is inside
        // another's volume then the two are not separately nameable.
        for a in REGIONS {
            for b in REGIONS {
                if a.name == b.name {
                    continue;
                }
                let d = b.distance(a.centre);
                assert!(
                    d > 1.0,
                    "{} centre is inside {} (distance {d:.2})",
                    a.name,
                    b.name
                );
            }
        }
    }

    #[test]
    fn the_landmarks_span_the_density_spine() {
        let lowest = REGIONS
            .iter()
            .map(|r| r.centre.density)
            .fold(1.0f32, f32::min);
        let highest = REGIONS
            .iter()
            .map(|r| r.centre.density)
            .fold(0.0f32, f32::max);
        assert!(
            lowest <= 0.05,
            "nothing at the clean end, lowest is {lowest}"
        );
        assert!(
            highest >= 0.95,
            "nothing at the dense end, highest is {highest}"
        );
        // No large gap along the density axis, or there are unreachable sounds between
        // landmarks that cannot be described.
        let mut densities: Vec<f32> = REGIONS.iter().map(|r| r.centre.density).collect();
        densities.sort_by(|a, b| a.partial_cmp(b).unwrap());
        for pair in densities.windows(2) {
            assert!(
                pair[1] - pair[0] < 0.30,
                "gap in density coverage between {} and {}",
                pair[0],
                pair[1]
            );
        }
    }

    #[test]
    fn a_point_between_landmarks_is_described_as_between_them() {
        let hall = by_name("Hall").unwrap().centre;
        let chamber = by_name("Chamber").unwrap().centre;
        let midpoint = Coord {
            density: (hall.density + chamber.density) * 0.5,

            size: (hall.size * chamber.size).sqrt(),
            brightness_hz: (hall.brightness_hz * chamber.brightness_hz).sqrt(),
        };
        let text = notate(midpoint);
        println!("midpoint of Chamber and Hall notates as {text:?}");
        assert!(
            text.contains("Chamber") && text.contains("Hall"),
            "got {text:?}"
        );
    }

    #[test]
    fn the_metric_is_logarithmic_on_the_ratio_axes() {
        // Doubling the brightness should be the same distance wherever you start,
        // which a linear metric would get wrong.
        let region = by_name("Hall").unwrap();
        let at = |brightness_hz: f32| Coord {
            brightness_hz,
            ..region.centre
        };
        let a = (region.distance(at(1_000.0)) - region.distance(at(2_000.0))).abs();
        let b = (region.distance(at(8_000.0)) - region.distance(at(16_000.0))).abs();
        assert!((a - b).abs() < 1e-4, "octave steps unequal: {a} vs {b}");
    }

    #[test]
    fn every_landmark_is_reachable_and_stable() {
        use crate::StereoProcessor;
        for region in REGIONS {
            let mut fdn = Fdn::new(48_000.0);
            // The post cutoff is dropped on purpose: there is no post filter in this
            // harness, and what is asserted below is stability rather than brightness.
            let _post_lp_hz = region.apply_to(&mut fdn);
            let mut input = vec![0.0f32; 24_000];
            input[0] = 1.0;
            let mut out_l = [0.0f32; 64];
            let mut out_r = [0.0f32; 64];
            let mut energy = 0.0f32;
            for chunk in input.chunks(64) {
                let n = chunk.len();
                fdn.process(chunk, chunk, &mut out_l[..n], &mut out_r[..n]);
                let e: f32 = out_l[..n].iter().map(|x| x * x).sum();
                assert!(e.is_finite(), "{}: not finite", region.name);
                energy += e;
            }
            assert!(energy > 0.0, "{}: silent", region.name);
        }
    }

    #[test]
    fn decay_is_independent_of_the_region() {
        // The design rule: decay belongs to the user, not to the landmark. Moving to
        // a region must not disturb a decay time already set, and every region must
        // be reachable at any decay.
        for region in REGIONS {
            let mut fdn = Fdn::new(48_000.0);
            fdn.set_t60(2.75);
            // Dropped for the same reason: this is about decay surviving, not brightness.
            let _post_lp_hz = region.apply_to(&mut fdn);
            assert_eq!(fdn.t60(), 2.75, "{} overwrote the decay time", region.name);
        }
    }

    #[test]
    fn the_metric_ignores_decay_entirely() {
        // Two sounds differing only in decay are the same region, by construction:
        // Coord has no decay axis at all, so this is enforced by the type.
        for region in REGIONS {
            assert!(region.suggested_t60 > 0.0, "{}", region.name);
            assert_eq!(region.distance(region.centre), 0.0);
        }
    }

    #[test]
    fn names_are_unique_and_looked_up_case_insensitively() {
        for region in REGIONS {
            assert_eq!(
                by_name(&region.name.to_lowercase()).unwrap().name,
                region.name
            );
            let same = REGIONS.iter().filter(|r| r.name == region.name).count();
            assert_eq!(same, 1, "{} appears twice", region.name);
        }
    }
    /// Going to a region lands inside it, from any tone the user might have left.
    ///
    /// The point of the test is the `None` case. For a landmark darker than the loop's
    /// floor the jump deliberately does not touch tone, on the grounds that the post
    /// filter alone decides the top — so if that reasoning were wrong, a dark landmark
    /// would land somewhere different depending on where the user happened to be, and
    /// this sweeps the tones that would expose it.
    #[test]
    fn going_to_a_region_lands_in_it() {
        for region in REGIONS {
            let controls = region.brightness_controls();
            for step in 0..=10 {
                let left_at = step as f32 / 10.0;
                let tone = controls.tone.unwrap_or(left_at);
                let at = Coord::new(
                    region.centre.density,
                    region.centre.size,
                    crate::Tone::new(tone).damping_hz(),
                    controls.post_lowpass_hz,
                );
                let d = region.distance(at);
                assert!(
                    region.contains(at),
                    "{} does not contain its own centre after a jump: distance {d:.3} \
                     with tone {tone:.2} and post low-pass {:.0} Hz",
                    region.name,
                    controls.post_lowpass_hz
                );
                // Dead centre, not merely inside: the jump sets all three axes, so any
                // distance at all would mean one of them was not met.
                assert!(
                    d < 1e-3,
                    "{} is reached but not centred: distance {d:.4}",
                    region.name
                );
            }
        }
    }

    /// Tone is moved only when the loop has to open to meet the target.
    #[test]
    fn a_jump_leaves_tone_alone_unless_it_must_move_it() {
        for region in REGIONS {
            let hz = region.centre.brightness_hz;
            let moved = region.brightness_controls().tone.is_some();
            assert_eq!(
                moved,
                hz > crate::controls::tone::DAMPING_WARM_HZ,
                "{} at {hz:.0} Hz: tone moved {moved}",
                region.name
            );
        }
    }
}
