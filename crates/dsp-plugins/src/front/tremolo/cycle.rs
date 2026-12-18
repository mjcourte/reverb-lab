//! What the tremolo does to the gain, derived once and used twice.
//!
//! One derivation, read by `process` and by the scope (`../../editor/tremolo.rs`) alike. Two would be two chances to
//! decide what a depth or a skew means, and the picture would then be a drawing of a
//! plugin that does not exist. `modulation::sweep` is the same argument on the delay side.

use super::params::Medium;
use super::TremoloParams;
use crate::params::tremolo_setting;
use crate::units::host_tempo;
use dsp_core::controls::character::CharacterSpine;
use dsp_core::{Tremolo, TremoloSetting};

/// Everything the tremolo is, read off the parameters once: the cycle, which is the core's
/// own setting, and the medium this plugin puts after it.
#[derive(Clone, Copy, Debug)]
pub struct CycleSetting {
    pub trem: TremoloSetting,
    pub spine: CharacterSpine,
}

/// What a parameter set adds up to.
pub fn cycle_setting(p: &TremoloParams) -> CycleSetting {
    CycleSetting {
        trem: tremolo_setting(&p.tremolo, host_tempo(&p.tempo)),
        spine: p.medium.value().spine(p.character.value()),
    }
}

/// Set a tremolo up to be this cycle, which is everything `process` decides before audio.
///
/// Shared with the scope and the tests rather than written twice: a picture that
/// configured its own oscillator would be a second engine that merely resembles this one.
pub fn configure(trem: &mut Tremolo, s: &CycleSetting) {
    s.trem.apply_to(trem);
}

/// Every medium, in the order the panel shows them. Here rather than in the panel because
/// the tests walk the same list.
pub const MEDIA: [Medium; 6] = [
    Medium::Clean,
    Medium::Bbd,
    Medium::Dig,
    Medium::Tape,
    Medium::Tube,
    Medium::Solid,
];
