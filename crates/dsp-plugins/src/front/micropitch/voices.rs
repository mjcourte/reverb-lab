//! One description of the setting, which the audio is built from.
//!
//! Every voice has the same two controls and the component is the only thing entitled to
//! say what they mean, so the parameters are read once into a [`VoiceSetting`] and
//! [`configure`] is the single place that writes one to a [`Micropitch`]. A preset builds
//! the same struct, which is why applying one and moving the knobs by hand cannot end up
//! meaning different things.

use dsp_core::{Micropitch, PitchSetting};

use super::MicropitchParams;
use crate::params::pitch_setting;

/// What each voice is set to, which is the core's own setting, and the blend they share.
pub struct VoiceSetting {
    pub voices: PitchSetting,
    pub mix: f32,
}

pub fn voice_setting(p: &MicropitchParams) -> VoiceSetting {
    VoiceSetting {
        voices: pitch_setting(&p.voices),
        mix: p.mix.value(),
    }
}

/// The one place a setting reaches the component.
///
/// `process` calls this and so does every test, so a control that stopped arriving would
/// stop arriving everywhere at once rather than in the audio alone, where nothing here
/// would notice.
pub fn configure(m: &mut Micropitch, s: &VoiceSetting) {
    s.voices.apply_to(m);
    m.set_mix(s.mix);
}
