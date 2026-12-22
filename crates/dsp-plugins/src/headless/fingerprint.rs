//! A front end's output reduced to one number, to hold a refactor to.
//!
//! A change that is meant to leave a plugin's sound alone is checked by playing the same
//! signal through it before and after and asking for the same bits. Comparing outputs by
//! eye or by level passes a change that moved the sound by less than anyone looks for, so
//! this hashes every sample of both sides, and one bit anywhere changes the answer.
//!
//! The signal is a three-note chord, a different one a side, for two seconds and then two
//! of silence, so the tail is held to it too. The host block is 300 samples, which no
//! stride or power of two in the suite divides, so a chain that cuts its work into strides
//! is asked about the stride a block leaves over as well.

use nice_plug::prelude::*;

use super::front::FrontEnd;
use super::host::Rig;

/// The rate the fingerprint is played at.
pub const RATE: f32 = 48_000.0;

/// The host block, chosen to fall across strides rather than on them.
pub const BLOCK: usize = 300;

/// FNV-1a over every output sample's bits, left then right a block at a time, with `set`
/// applied by id in each parameter's own units.
///
/// Panics on an id the front end does not have, as [`Rig::set`] does.
pub fn fingerprint<P: Plugin + Default>(set: &[(&str, f32)]) -> u64 {
    let mut rig = Rig::<P>::new(RATE, BLOCK);
    for (id, plain) in set {
        rig.set(id, *plain);
    }
    let total = (4.0 * RATE) as usize;
    let on = (2.0 * RATE) as usize;
    let chord = |n: usize, notes: [f32; 3]| -> f32 {
        if n >= on {
            return 0.0;
        }
        let t = n as f32 / RATE;
        notes
            .iter()
            .map(|hz| 0.1 * (std::f32::consts::TAU * hz * t).sin())
            .sum()
    };
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for start in (0..total).step_by(BLOCK) {
        let l: [f32; BLOCK] = std::array::from_fn(|k| chord(start + k, [220.0, 330.0, 523.25]));
        let r: [f32; BLOCK] = std::array::from_fn(|k| chord(start + k, [220.0, 392.0, 659.25]));
        let (ol, or) = rig.process(&l, &r);
        for x in ol.iter().chain(or) {
            hash ^= u64::from(x.to_bits());
            hash = hash.wrapping_mul(0x0100_0000_01b3);
        }
    }
    hash
}

impl FrontEnd {
    /// This front end's [`fingerprint`], with `set` applied by id.
    pub fn fingerprint(self, set: &[(&str, f32)]) -> u64 {
        use crate::front::*;
        match self {
            FrontEnd::Lab => fingerprint::<crate::BitShopLab>(set),
            FrontEnd::Delay => fingerprint::<delay::BitShopDelay>(set),
            FrontEnd::Reverb => fingerprint::<reverb::BitShopReverb>(set),
            FrontEnd::Tremolo => fingerprint::<tremolo::BitShopTremolo>(set),
            FrontEnd::Micropitch => fingerprint::<micropitch::BitShopMicropitch>(set),
            FrontEnd::Mega => fingerprint::<mega::BitShopMega>(set),
            FrontEnd::Mono => fingerprint::<mono::BitShopMono>(set),
            FrontEnd::Multitap => fingerprint::<multitap::BitShopMultitap>(set),
            FrontEnd::Modulation => fingerprint::<modulation::BitShopModulation>(set),
            FrontEnd::Phaser => fingerprint::<phaser::BitShopPhaser>(set),
            FrontEnd::Spring => fingerprint::<spring::BitShopSpring>(set),
            FrontEnd::Flutter => fingerprint::<flutter::BitShopFlutter>(set),
            FrontEnd::Ring => fingerprint::<ring::BitShopRing>(set),
            FrontEnd::Settle => fingerprint::<settle::BitShopSettle>(set),
            FrontEnd::Voicing => fingerprint::<voicing::BitShopVoicing>(set),
            FrontEnd::Cascade => fingerprint::<cascade::BitShopCascade>(set),
            FrontEnd::Character => fingerprint::<character::BitShopCharacter>(set),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The same front end at the same settings gives the same number, and a setting that
    /// changes the sound changes it: a fingerprint that never moved would pass anything.
    #[test]
    fn a_fingerprint_repeats_and_moves_with_the_sound() {
        let at_rest = FrontEnd::Cascade.fingerprint(&[]);
        assert_eq!(at_rest, FrontEnd::Cascade.fingerprint(&[]));
        assert_ne!(at_rest, FrontEnd::Cascade.fingerprint(&[("csmix", 0.5)]));
    }
}
