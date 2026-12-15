//! One description of the setting, which the audio is built from.
//!
//! Every voice has the same two controls and the component is the only thing entitled to
//! say what they mean, so the parameters are read once into a [`VoiceSetting`] and
//! [`configure`] is the single place that writes one to a [`Micropitch`]. A preset builds
//! the same struct, which is why applying one and moving the knobs by hand cannot end up
//! meaning different things.

use dsp_core::Micropitch;

use super::MicropitchParams;

/// How many voices there are. Two today, because the component is two sides: a left and a
/// right, each with its own detune and its own distance. Named rather than written as a
/// literal because the panel, the presets and the write-out all walk the same count.
pub const VOICES: usize = 2;

/// What each voice is set to, and the blend they share.
pub struct VoiceSetting {
    /// Signed detune per voice, in cents. Positive raises.
    pub cents: [f32; VOICES],
    /// How far behind each voice starts, before any detune.
    pub delay_ms: [f32; VOICES],
    /// How much of each voice reaches the blend, 0..1. One at zero is a single detune
    /// against the dry, which is a setting rather than half of this one.
    pub level: [f32; VOICES],
    /// Where each voice sits in the field, -1..1. Both in the centre is the setting that
    /// survives a mono fold.
    pub pan: [f32; VOICES],
    pub mix: f32,
}

pub fn voice_setting(p: &MicropitchParams) -> VoiceSetting {
    VoiceSetting {
        cents: [p.cents_1.value(), p.cents_2.value()],
        delay_ms: [p.delay_1.value(), p.delay_2.value()],
        level: [p.level_1.value(), p.level_2.value()],
        pan: [p.pan_1.value(), p.pan_2.value()],
        mix: p.mix.value(),
    }
}

/// The one place a setting reaches the component.
///
/// `process` calls this and so does every test, so a control that stopped arriving would
/// stop arriving everywhere at once rather than in the audio alone, where nothing here
/// would notice.
pub fn configure(m: &mut Micropitch, s: &VoiceSetting) {
    for voice in 0..VOICES {
        m.set_side_cents(voice, s.cents[voice]);
        m.set_delay_ms(voice, s.delay_ms[voice]);
        m.set_level(voice, s.level[voice]);
        m.set_pan(voice, s.pan[voice]);
    }
    m.set_mix(s.mix);
}
