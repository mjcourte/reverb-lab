//! Chosen resonances made to ring longer: bells in the loop, under a ceiling.
//!
//! The loop already loses `L` dB a pass at every frequency, from the decay gain, the
//! damping pole and the bass shelf. A bell of `L (1 - 1/m)` dB at a frequency leaves
//! `L / m` lost there, so that band decays `m` times slower and nothing else moves. It is
//! [`Fdn::set_bass_multiply`](super::Fdn::set_bass_multiply)'s `g^(1/m - 1)` narrowed to
//! one band, and for the same reason it cannot reach unity: `L / m` is above zero for any
//! finite `m`.
//!
//! A bell is `x + (G - 1) bp(x)` over a unity-peak bandpass, rather than a cookbook peaking
//! section, so a small boost is computed as a small correction and a bell at unity is a
//! wire. Its shape is then exact: `(G^2 + v^2) / (1 + v^2)` in power, in the bandpass's
//! own warped offset `v`.
//!
//! Two things keep the loop below unity at every frequency and not only at the centres.
//! The factor is capped at [`MAX_LENGTHENING`], which leaves `L / 8` of margin for the
//! loss to change across a bell, and the damping and the shelf are far too gentle to
//! spend it. And each bell is lowered by a bound on what its neighbours' skirts
//! add at its centre, with no two live bells closer than [`SPACING`] bandwidths, so a bell
//! alone is the factor it was asked for and a crowded one gives way rather than the loop.
//! `../README.md` has the argument, and
//! `a_lengthened_loop_stays_below_unity_at_every_frequency` holds the code to it.
//!
//! Who decides which resonances is not this file's business: a caller hands over
//! [`Resonance`]s keyed by an id, and a bell follows its id as a voice follows its partial
//! in `crate::effects::resynth`. A caller with a fixed grid hands over the grid's index.

/// The most bells live at once on every line.
pub const MAX_BELLS: usize = 8;

/// The most a band may be lengthened by, as a factor on its decay time.
///
/// Finite so the loop never reaches unity at a bell. At eight, a band losing 1.5 dB a pass
/// loses 0.19 dB a pass, which is the margin the skirt reading and the bells' own shape
/// spend from.
pub const MAX_LENGTHENING: f32 = 8.0;

/// How far apart two live bells must be, in bandwidths, measured between centres against
/// the wider of the two.
const SPACING: f32 = 3.0;

/// How long a bell takes to move most of the way to a new factor, in seconds.
///
/// A factor changes the loop's gain, so a step in it is a step in the level of everything
/// in that band on the next pass; gliding it makes the change a swell instead.
const GLIDE_SECS: f32 = 0.05;

/// Below this distance from unity, in natural log of the factor, a released bell is
/// counted as gone and its slot is free.
const SETTLED: f32 = 1e-3;

/// A resonance to lengthen, and by how much.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Resonance {
    /// Which resonance this is, so the bell holding it follows it rather than another.
    pub id: u32,
    pub hz: f32,
    /// The bell's width between its half-gain points, in hertz.
    pub bandwidth_hz: f32,
    /// How many times longer this band should ring, from 1 (unchanged) to
    /// [`MAX_LENGTHENING`].
    pub factor: f32,
}

#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Slot {
    pub(super) id: u32,
    pub(super) busy: bool,
    held: bool,
    /// Claimed since the lines last saw it, so each line's section starts from rest.
    pub(super) fresh: bool,
    pub(super) hz: f32,
    pub(super) bandwidth_hz: f32,
    /// The factor now, as its natural log, so a glide is even in decay time.
    pub(super) log_factor: f32,
    target: f32,
}

/// Which bells are where and how far each has got.
#[derive(Clone, Debug, Default)]
pub(super) struct Lengthening {
    pub(super) slots: [Slot; MAX_BELLS],
    /// The busy slots, in slot order, so the inner loop walks only those.
    pub(super) live: [usize; MAX_BELLS],
    pub(super) live_count: usize,
}

impl Lengthening {
    /// The resonances for the next block, most important first.
    ///
    /// A slot holding an id follows it. A new id takes a free slot unless it would sit
    /// within [`SPACING`] of a bell already live, in which case it is not lengthened: the
    /// earlier one in the list wins, so a caller handing over loudest first loses least.
    /// A held bell that moves too close to another is let go for the same reason. Ids
    /// absent from the list glide back to unity and then free their slots.
    pub(super) fn set(&mut self, wanted: impl IntoIterator<Item = Resonance>) {
        for s in &mut self.slots {
            s.held = false;
        }
        for r in wanted {
            if !(r.hz > 0.0 && r.bandwidth_hz > 0.0 && r.factor.is_finite()) {
                continue;
            }
            let target = r.factor.clamp(1.0, MAX_LENGTHENING).ln();
            let mine = self.slots.iter().position(|s| s.busy && s.id == r.id);
            let crowded = self.slots.iter().enumerate().any(|(i, s)| {
                s.busy
                    && Some(i) != mine
                    && (s.hz - r.hz).abs() < SPACING * s.bandwidth_hz.max(r.bandwidth_hz)
            });
            // A held bell that has come too close is left unheld, so it glides out at the
            // frequency it already had.
            if crowded {
                continue;
            }
            let slot = match mine {
                Some(i) => i,
                None => match self.slots.iter().position(|s| !s.busy) {
                    Some(i) => {
                        self.slots[i] = Slot {
                            id: r.id,
                            busy: true,
                            fresh: true,
                            ..Slot::default()
                        };
                        i
                    }
                    None => continue,
                },
            };
            let s = &mut self.slots[slot];
            s.held = true;
            s.hz = r.hz;
            s.bandwidth_hz = r.bandwidth_hz;
            s.target = target;
        }
        for s in &mut self.slots {
            if !s.held {
                s.target = 0.0;
            }
        }
    }

    /// Glide every bell by one block of `samples`, free the ones that have arrived back at
    /// unity unheld, and list the ones not at unity.
    pub(super) fn advance(&mut self, samples: usize, sample_rate: f32) {
        let step = 1.0 - (-(samples as f32) / (GLIDE_SECS * sample_rate)).exp();
        self.live_count = 0;
        for (i, s) in self.slots.iter_mut().enumerate() {
            if !s.busy {
                continue;
            }
            s.log_factor += (s.target - s.log_factor) * step;
            if !s.held && s.log_factor < SETTLED {
                *s = Slot::default();
                continue;
            }
            // A bell at unity is left out of the cascade rather than run at 0 dB. Its
            // numerator and denominator are equal, but the section sums its five terms in
            // an order that does not cancel exactly, so running it is not quite a wire.
            if s.log_factor == 0.0 {
                continue;
            }
            self.live[self.live_count] = i;
            self.live_count += 1;
        }
    }

    /// Back to no bells at all.
    pub(super) fn clear(&mut self) {
        *self = Self::default();
    }
}

/// Where `hz` sits on the skirt of a bell centred at `centre_hz` with bandpass Q `q`, as
/// `1 / (1 + v^2)`: one at the centre, a half at the bandpass's -3 dB points.
///
/// A bell is `1 + (G - 1) bp`, and a cookbook bandpass is the bilinear image of
/// `1 / (1 + j v)` with `v = Q (W - 1/W)` and `W = tan(w/2) / tan(w0/2)`, so the bell's
/// power at `hz` is exactly `(G^2 + v^2) / (1 + v^2)`. This is the part of that no gain
/// changes.
pub(super) fn overlap(centre_hz: f32, q: f32, hz: f32, sample_rate: f32) -> f32 {
    let half = core::f32::consts::PI / sample_rate;
    let w = (half * hz).tan() / (half * centre_hz).tan();
    let v = q * (w - 1.0 / w);
    1.0 / (1.0 + v * v)
}

/// At most what a bell of `peak_db` adds, in dB, where its skirt is at `reach`.
///
/// The exact figure is `10 log10(1 + (G^2 - 1) reach)`, and `ln(1 + x) <= x` makes this
/// the bound above it with no logarithm: 4.34 `(G^2 - 1) reach`. Tight where it matters, a
/// neighbour's far skirt, and loose only near a centre, which no neighbour reaches.
pub(super) fn skirt_db_bound(peak_db: f32, reach: f32) -> f32 {
    let power = 10f32.powf(peak_db / 10.0);
    10.0 * core::f32::consts::LOG10_E * (power - 1.0) * reach
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fdn::network::Fdn;
    use crate::primitives::bank::erb_hz;
    use crate::primitives::magnitude::Biquad;
    use crate::StereoProcessor;

    const SR: f32 = 48_000.0;
    const BLOCK: usize = 64;

    fn resonance(id: u32, hz: f32, factor: f32) -> Resonance {
        Resonance {
            id,
            hz,
            bandwidth_hz: erb_hz(hz) / 3.0,
            factor,
        }
    }

    /// `input` through the network, left side, in blocks.
    fn run(rev: &mut Fdn, input: &[f32]) -> Vec<f32> {
        let mut out = Vec::with_capacity(input.len());
        let (mut l, mut r) = ([0.0f32; BLOCK], [0.0f32; BLOCK]);
        for chunk in input.chunks(BLOCK) {
            let n = chunk.len();
            rev.process(chunk, chunk, &mut l[..n], &mut r[..n]);
            out.extend_from_slice(&l[..n]);
        }
        out
    }

    /// A network at a short decay with `wanted` already glided in, then its response to
    /// an impulse.
    fn lengthened_ir(wanted: &[Resonance], seconds: f32) -> Vec<f32> {
        let mut rev = Fdn::new(SR);
        rev.set_lines(8);
        rev.set_t60(1.0);
        // Centred, because `run` reads one channel and would hear half the lines.
        rev.set_pan_spread(0.0);
        rev.set_resonances(wanted.iter().copied());
        // Half a second of silence, ten glide times, so the bells are where they are going.
        run(&mut rev, &vec![0.0; SR as usize / 2]);
        let mut input = vec![0.0; (seconds * SR) as usize];
        input[0] = 1.0;
        run(&mut rev, &input)
    }

    /// The decay time of the band around `hz`, in seconds, read from 5 to 25 dB down the
    /// backward-integrated energy of a narrow cascade at `hz`.
    fn band_t60(ir: &[f32], hz: f32) -> f32 {
        let (mut a, mut b) = (
            Biquad::bandpass(hz, 30.0, SR),
            Biquad::bandpass(hz, 30.0, SR),
        );
        let energy: Vec<f64> = ir
            .iter()
            .map(|&x| f64::from(b.process(a.process(x))).powi(2))
            .collect();
        let mut edc = vec![0.0f64; energy.len()];
        let mut acc = 0.0;
        for k in (0..energy.len()).rev() {
            acc += energy[k];
            edc[k] = acc;
        }
        let db = |k: usize| 10.0 * (edc[k] / edc[0]).log10();
        let at = |level: f64| (0..edc.len()).find(|&k| db(k) < level).unwrap();
        3.0 * (at(-25.0) - at(-5.0)) as f32 / SR
    }

    /// The whole claim: with every bell at its largest and packed as close as the spacing
    /// lets them, no line's per-pass gain reaches one at any frequency.
    ///
    /// Over the settings that move the loss a bell is sized against: the decay, the
    /// damping, which loses less below a bell than at it, and the bass shelf, which can
    /// lose more below a bell than at it. Every line, and a frequency grid a hundredth of a
    /// bell wide around each centre, where a peak too tall would show first.
    #[test]
    fn a_lengthened_loop_stays_below_unity_at_every_frequency() {
        let mut worst = 0.0f32;
        for t60 in [0.3, 2.0, 20.0] {
            for damping in [1_500.0, 6_000.0, 20_000.0] {
                for bass in [0.25, 1.0, 4.0] {
                    for first in [60.0, 400.0, 3_000.0, 14_000.0] {
                        let mut rev = Fdn::new(SR);
                        rev.set_lines(16);
                        rev.set_t60(t60);
                        rev.set_damping_hz(damping);
                        rev.set_bass_multiply(bass);
                        // A row of bells, each as close to the last as it is allowed.
                        let mut wanted = Vec::new();
                        let mut hz = first;
                        for id in 0..MAX_BELLS as u32 {
                            wanted.push(resonance(id, hz, MAX_LENGTHENING));
                            // Spaced against the wider bell, which is the upper one, so
                            // found by iterating to where the gap is its own spacing.
                            let below = hz;
                            for _ in 0..8 {
                                hz = below + SPACING * erb_hz(hz) / 3.0 * 1.0001;
                            }
                        }
                        let wanted: Vec<_> =
                            wanted.into_iter().filter(|r| r.hz < 20_000.0).collect();
                        rev.set_resonances(wanted.iter().copied());
                        run(&mut rev, &vec![0.0; SR as usize / 2]);
                        assert_eq!(rev.resonances_live(), wanted.len());
                        for i in 0..16 {
                            for r in &wanted {
                                for step in -300..=300 {
                                    let f = r.hz + step as f32 * r.bandwidth_hz / 100.0;
                                    if f <= 0.0 || f >= 0.49 * SR {
                                        continue;
                                    }
                                    let g = rev.loop_gain_at(i, f);
                                    worst = worst.max(g);
                                    assert!(
                                        g < 1.0,
                                        "line {i} passes {g} at {f} Hz: t60 {t60}, damping \
                                         {damping}, bass {bass}, row from {first}"
                                    );
                                }
                            }
                        }
                    }
                }
            }
        }
        println!("the largest per-pass gain anywhere: {worst}");
    }

    /// A band asked to ring three times longer does, and a band an octave away does not.
    #[test]
    fn a_lengthened_band_rings_as_many_times_longer_as_it_was_asked() {
        let plain = lengthened_ir(&[], 4.0);
        let long = lengthened_ir(&[resonance(0, 1_000.0, 3.0)], 4.0);
        let ratio = band_t60(&long, 1_000.0) / band_t60(&plain, 1_000.0);
        assert!(
            (2.6..=3.4).contains(&ratio),
            "the lengthened band rings {ratio} times as long"
        );
        for away in [500.0, 2_000.0] {
            let moved = band_t60(&long, away) / band_t60(&plain, away);
            assert!(
                (moved - 1.0).abs() < 0.05,
                "a band at {away} Hz moved by a factor of {moved}"
            );
        }
    }

    /// A resonance at a factor of one leaves the network exactly as it was: a peaking bell
    /// at 0 dB has equal numerator and denominator, so every existing measurement stands.
    #[test]
    fn a_resonance_at_unity_is_bit_exact() {
        let plain = lengthened_ir(&[], 0.5);
        let unity = lengthened_ir(&[resonance(0, 1_000.0, 1.0)], 0.5);
        assert_eq!(plain, unity);
    }

    /// Two resonances closer than the spacing are one bell, the first one asked for.
    #[test]
    fn a_resonance_crowding_a_live_one_is_refused() {
        let mut rev = Fdn::new(SR);
        let near = resonance(1, 1_000.0 + erb_hz(1_000.0) / 3.0, 4.0);
        rev.set_resonances([resonance(0, 1_000.0, 4.0), near]);
        run(&mut rev, &[0.0; BLOCK]);
        let centres: Vec<f32> = rev.resonance_centres().collect();
        assert_eq!(centres, vec![1_000.0]);
    }

    /// A resonance no longer asked for glides back to unity and gives its slot up.
    #[test]
    fn a_resonance_let_go_glides_out_and_frees_its_bell() {
        let mut rev = Fdn::new(SR);
        rev.set_resonances([resonance(0, 1_000.0, 4.0)]);
        run(&mut rev, &[0.0; BLOCK]);
        assert_eq!(rev.resonances_live(), 1);
        rev.set_resonances([]);
        // One glide time on, still on its way out.
        run(&mut rev, &vec![0.0; (GLIDE_SECS * SR) as usize]);
        assert_eq!(rev.resonances_live(), 1, "gone without gliding");
        run(&mut rev, &vec![0.0; SR as usize]);
        assert_eq!(rev.resonances_live(), 0, "never let go");
    }
}
