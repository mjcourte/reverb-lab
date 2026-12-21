//! A bound on sines fed back into the signal they were read from.
//!
//! Voices at an interval of a tail's partials, fed back into what makes the tail, come back
//! as partials of their own, and those are voiced in turn: a partial at 200 Hz voiced an
//! octave up returns at 400, which is voiced at 800, and so on up. Each return is the
//! voice's level times whatever the network does to a held sine at that frequency, and that
//! is no fixed figure: a dense network's mid output sits 5 dB over a held sine's level at
//! its peaks at a 0.3 s decay and 20 dB over at 20 s, before any band is lengthened
//! (`--bin feedback`). A gain on the voices that held the loop under one at the long end
//! would be inaudible at the short end.
//!
//! So the bound is not on the gain but on the **lineage**. A partial sitting where a voice
//! was sent is that voice's child, and its own voice is held to no louder than what its
//! parent sent. Every generation is then at most the voice gain times the one before, and
//! with that gain under one the chain dies away whatever the network's gain is. A child
//! keeps its bound after its parent has gone, for as long as it is followed by the same id,
//! so a parent that stops does not promote its children to originals.
//!
//! A unison would be its own child and could only ever hold its level, which with a gain
//! over one in the network is a freeze rather than a decay. A caller feeding voices back
//! keeps the interval well away from unison.

use super::resynth::{Voiced, MAX_VOICES};

/// How near, in cents, a partial has to sit to a voice's frequency to be its child.
///
/// A voice is in tune with its partial to well under a cent, and the detector reads a held
/// sine to under one (`README.md`), so this is generous. It is also well inside the
/// smallest interval a caller should feed back, so a partial is not mistaken for the child
/// of a voice a step away.
pub const KIN_CENTS: f32 = 30.0;

#[derive(Clone, Copy, Debug, Default)]
struct Sent {
    hz: f32,
    level_db: f32,
}

#[derive(Clone, Copy, Debug, Default)]
struct Kin {
    id: u32,
    cap_db: f32,
}

/// Which partials are children of voices already sent, and how loud each may be voiced.
#[derive(Clone, Debug)]
pub struct Lineage {
    sent: [Sent; MAX_VOICES],
    sent_count: usize,
    kin: [Kin; MAX_VOICES],
    kin_count: usize,
}

impl Default for Lineage {
    fn default() -> Self {
        Self::new()
    }
}

impl Lineage {
    pub fn new() -> Self {
        Self {
            sent: [Sent::default(); MAX_VOICES],
            sent_count: 0,
            kin: [Kin::default(); MAX_VOICES],
            kin_count: 0,
        }
    }

    /// Forget every voice sent and every child known.
    pub fn reset(&mut self) {
        self.sent_count = 0;
        self.kin_count = 0;
    }

    /// Bound this block's partials in place, then note what their voices will send.
    ///
    /// `tones` are the partials as they will be handed to the voices, in that order, and
    /// `ratio` and `gain` are the one interval each is sounded at. A child's level is
    /// lowered to what its parent sent and never raised. Only the first [`MAX_VOICES`] are
    /// noted as sent, which are the ones a [`Resynth`](super::resynth::Resynth) sounds.
    pub fn bound(&mut self, tones: &mut [Voiced], ratio: f32, gain: f32) {
        let mut kin = [Kin::default(); MAX_VOICES];
        let mut kin_count = 0;
        for t in tones.iter_mut() {
            let parent = self.sent[..self.sent_count]
                .iter()
                .filter(|s| (1_200.0 * (t.hz / s.hz).log2()).abs() < KIN_CENTS)
                .map(|s| s.level_db)
                .reduce(f32::max);
            let held = self.kin[..self.kin_count]
                .iter()
                .find(|k| k.id == t.id)
                .map(|k| k.cap_db);
            let Some(cap) = parent.or(held) else { continue };
            t.level_db = t.level_db.min(cap);
            if kin_count < MAX_VOICES {
                kin[kin_count] = Kin {
                    id: t.id,
                    cap_db: cap,
                };
                kin_count += 1;
            }
        }
        self.kin = kin;
        self.kin_count = kin_count;

        // Nothing is sent at no gain, so nothing becomes a child of a silent voice and
        // keeps that bound once the gain is raised.
        self.sent_count = 0;
        if gain <= 0.0 {
            return;
        }
        let gain_db = 20.0 * gain.log10();
        for t in tones.iter().take(MAX_VOICES) {
            self.sent[self.sent_count] = Sent {
                hz: t.hz * ratio,
                level_db: t.level_db + gain_db,
            };
            self.sent_count += 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A loop with a gain of `network` on every held sine: each block, every partial is an
    /// original at 200 Hz, or what the last block's voices sent, made louder by the network.
    /// Returns the level of each generation as it was last sent, octave by octave.
    fn run(lineage: &mut Lineage, network_db: f32, gain: f32, blocks: usize) -> Vec<f32> {
        let gain_db = 20.0 * gain.log10();
        let mut sent: Vec<(f32, f32)> = Vec::new();
        let mut generations = vec![f32::NEG_INFINITY; 8];
        for _ in 0..blocks {
            let mut tones = vec![Voiced {
                id: 0,
                hz: 200.0,
                level_db: 0.0,
            }];
            for (k, &(hz, level)) in sent.iter().enumerate() {
                tones.push(Voiced {
                    id: 1 + k as u32,
                    hz,
                    level_db: level + network_db,
                });
            }
            lineage.bound(&mut tones, 2.0, gain);
            sent = tones
                .iter()
                .filter(|t| t.hz * 2.0 < 200.0 * 2f32.powi(8))
                .map(|t| (t.hz * 2.0, t.level_db + gain_db))
                .collect();
            for &(hz, level) in &sent {
                let g = (hz / 200.0).log2().round() as usize - 1;
                generations[g] = level;
            }
        }
        generations
    }

    /// Through a network 20 dB over unity on a held sine, each generation is at most the
    /// voice gain under the one before it.
    #[test]
    fn each_generation_is_the_gain_under_the_last_whatever_the_network() {
        let gain = 0.8;
        let mut lineage = Lineage::new();
        let levels = run(&mut lineage, 20.0, gain, 20);
        let step = 20.0 * gain.log10();
        for (k, pair) in levels.windows(2).enumerate() {
            assert!(
                pair[1] <= pair[0] + step + 1e-3,
                "generation {} at {} dB after {} dB",
                k + 2,
                pair[1],
                pair[0]
            );
        }
    }

    /// The bound is the lineage's: the same loop with every partial taken as an original
    /// climbs by the network's gain a generation.
    #[test]
    fn without_the_lineage_the_same_loop_climbs() {
        let mut lineage = Lineage::new();
        let mut levels = Vec::new();
        let gain = 0.8f32;
        let mut sent: Vec<(f32, f32)> = Vec::new();
        for _ in 0..20 {
            let mut tones: Vec<Voiced> = std::iter::once((200.0, 0.0))
                .chain(sent.iter().map(|&(hz, l)| (hz, l + 20.0)))
                .enumerate()
                .map(|(k, (hz, level_db))| Voiced {
                    id: k as u32,
                    hz,
                    level_db,
                })
                .collect();
            // A fresh lineage every block knows no parents.
            lineage.reset();
            lineage.bound(&mut tones, 2.0, gain);
            sent = tones
                .iter()
                .filter(|t| t.hz < 200.0 * 2f32.powi(7))
                .map(|t| (t.hz * 2.0, t.level_db + 20.0 * gain.log10()))
                .collect();
            levels = sent.iter().map(|s| s.1).collect();
        }
        assert!(levels[levels.len() - 1] > levels[0] + 20.0, "{levels:?}");
    }

    /// A child keeps its bound when its parent stops being read.
    #[test]
    fn a_child_keeps_its_bound_after_its_parent_has_gone() {
        let mut lineage = Lineage::new();
        let parent = Voiced {
            id: 1,
            hz: 300.0,
            level_db: -10.0,
        };
        let child = |level_db| Voiced {
            id: 2,
            hz: 600.0,
            level_db,
        };
        lineage.bound(&mut [parent], 2.0, 0.5);
        let mut both = [parent, child(5.0)];
        lineage.bound(&mut both, 2.0, 0.5);
        let cap = -10.0 + 20.0 * 0.5f32.log10();
        assert!(
            (both[1].level_db - cap).abs() < 1e-4,
            "{}",
            both[1].level_db
        );
        // Two blocks: the first still has the parent's last send to go by.
        let mut alone = [child(5.0)];
        lineage.bound(&mut alone, 2.0, 0.5);
        let mut alone = [child(5.0)];
        lineage.bound(&mut alone, 2.0, 0.5);
        assert!(
            (alone[0].level_db - cap).abs() < 1e-4,
            "{}",
            alone[0].level_db
        );
    }

    /// An original is never touched, and a child quieter than its bound keeps its level.
    #[test]
    fn the_bound_only_ever_lowers() {
        let mut lineage = Lineage::new();
        let parent = Voiced {
            id: 1,
            hz: 300.0,
            level_db: -10.0,
        };
        lineage.bound(&mut [parent], 2.0, 0.5);
        let mut tones = [
            parent,
            Voiced {
                id: 2,
                hz: 600.0,
                level_db: -40.0,
            },
            Voiced {
                id: 3,
                hz: 450.0,
                level_db: 3.0,
            },
        ];
        lineage.bound(&mut tones, 2.0, 0.5);
        assert_eq!(tones[0].level_db, -10.0);
        assert_eq!(tones[1].level_db, -40.0);
        assert_eq!(tones[2].level_db, 3.0);
    }

    /// At no gain nothing is sent, so nothing is bound for when the gain comes up.
    #[test]
    fn nothing_sent_at_no_gain_binds_nothing() {
        let mut lineage = Lineage::new();
        let parent = Voiced {
            id: 1,
            hz: 300.0,
            level_db: -10.0,
        };
        lineage.bound(&mut [parent], 2.0, 0.0);
        let mut tones = [Voiced {
            id: 2,
            hz: 600.0,
            level_db: -3.0,
        }];
        lineage.bound(&mut tones, 2.0, 0.5);
        assert_eq!(tones[0].level_db, -3.0);
    }
}
