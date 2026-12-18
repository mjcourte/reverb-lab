//! One description of the setting, which the audio is built from.
//!
//! Every voice has the same two controls and the component is the only thing entitled to
//! say what they mean, so the parameters are read once into a [`VoiceSetting`] and
//! [`configure`] is the single place that writes one to a [`Micropitch`]. A preset builds
//! the same struct, which is why applying one and moving the knobs by hand cannot end up
//! meaning different things.

use dsp_core::primitives::lfo::Lfo;
use dsp_core::{Micropitch, PitchSetting};

use crate::editor::SCOPE_POINTS;
use crate::params::pitch_setting;

/// The smallest half-height the picture takes, in cents, so a small detune is drawn small.
const SCOPE_MIN_CENTS: f32 = 2.0;

use super::MicropitchParams;

/// How many voices there are. Two today, because the component is two sides: a left and a
/// right, each with its own detune and its own distance. Named rather than written as a
/// literal because the panel, the presets and the write-out all walk the same count.
pub const VOICES: usize = 2;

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

/// What the wobble does to each voice's detune, over one cycle.
///
/// Built from `Lfo` and the same sign handling `Micropitch::tick_mod` uses, rather than
/// from a formula written out again here: a picture drawn from its own idea of the
/// waveform is a second implementation, and the first time the two disagree the picture is
/// the one that convinces.
///
/// Signed cents, not magnitudes, so a pair at +8 and -8 is drawn as two curves on opposite
/// sides of zero, which is what the setting is, rather than as one curve twice.
pub struct DetuneTrace {
    /// Signed cents, one row per voice, `SCOPE_POINTS + 1` points covering a whole cycle
    /// so the curve closes where it started.
    pub voices: Vec<Vec<f32>>,
    pub low_cents: f32,
    pub high_cents: f32,
    pub cycle_ms: f32,
}

pub fn detune_trace(s: &VoiceSetting) -> DetuneTrace {
    let rate = s.voices.mod_rate_hz.max(1e-4);
    let mut lfo = Lfo::new(rate, SCOPE_POINTS as f32 * rate);
    lfo.set_shape_axis(s.voices.mod_shape);
    lfo.set_skew(s.voices.mod_skew);
    lfo.set_bias(s.voices.mod_bias);
    lfo.set_jitter(s.voices.mod_jitter);

    let mut voices: Vec<Vec<f32>> = (0..VOICES)
        .map(|_| Vec::with_capacity(SCOPE_POINTS + 1))
        .collect();
    for _ in 0..=SCOPE_POINTS {
        for (voice, row) in voices.iter_mut().enumerate() {
            // The half cycle between the sides, and the lean, both as `tick_mod` has them.
            let m = lfo.value_offset(0.5 * voice as f32);
            let lean = if s.voices.cents[voice] == 0.0 {
                0.0
            } else if s.voices.cents[voice] < 0.0 {
                -1.0
            } else {
                1.0
            };
            row.push(s.voices.cents[voice] + lean * s.voices.mod_depth * m);
        }
        lfo.advance(1);
    }

    // Wide enough to hold the detunes themselves even at no depth, so turning the depth up
    // opens the curves out inside a fixed box rather than leaving the box where it was.
    let mut half = SCOPE_MIN_CENTS;
    for row in &voices {
        for &v in row {
            if v.is_finite() {
                half = half.max(v.abs());
            }
        }
    }
    // A little past the widest the curves reach, so a resting detune is a line inside the
    // box rather than one lying along its edge, where it reads as the border.
    half *= 1.15;
    DetuneTrace {
        voices,
        low_cents: -half,
        high_cents: half,
        cycle_ms: 1000.0 / rate,
    }
}
