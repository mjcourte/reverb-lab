//! One description of the setting, which the audio is built from.
//!
//! Every voice has the same two controls and the component is the only thing entitled to
//! say what they mean, so the parameters are read once into a [`VoiceSetting`] and
//! [`configure`] is the single place that writes one to a [`Micropitch`]. A preset builds
//! the same struct, which is why applying one and moving the knobs by hand cannot end up
//! meaning different things.

use dsp_core::primitives::lfo::Lfo;
use dsp_core::Micropitch;

use crate::editor::SCOPE_POINTS;

/// The smallest half-height the picture takes, in cents, so a small detune is drawn small.
const SCOPE_MIN_CENTS: f32 = 2.0;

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
    /// How far the detune wanders either side of where it was set, in cents, and how
    /// fast. Shared by both voices: it is one wobble the pair take in opposition, not a
    /// control each.
    pub mod_depth: f32,
    pub mod_rate_hz: f32,
    /// The wobble's shape, as `Lfo` states it: where it sits between triangle and
    /// square, and how far its rise and fall are from equal.
    pub mod_shape: f32,
    pub mod_skew: f32,
    pub mod_bias: f32,
    /// How unsteady the drift is. See `Lfo::set_jitter`.
    pub mod_jitter: f32,
}

pub fn voice_setting(p: &MicropitchParams) -> VoiceSetting {
    VoiceSetting {
        cents: [p.voices.cents_1.value(), p.voices.cents_2.value()],
        delay_ms: [p.voices.delay_1.value(), p.voices.delay_2.value()],
        level: [p.voices.level_1.value(), p.voices.level_2.value()],
        pan: [p.voices.pan_1.value(), p.voices.pan_2.value()],
        mix: p.mix.value(),
        mod_depth: p.voices.mod_depth.value(),
        mod_rate_hz: p.voices.mod_rate.value(),
        mod_shape: p.voices.mod_shape.value(),
        mod_skew: p.voices.mod_skew.value(),
        mod_bias: p.voices.mod_bias.value(),
        mod_jitter: p.voices.mod_jitter.value(),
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
    m.set_detune_mod(s.mod_depth, s.mod_rate_hz);
    m.set_detune_mod_shape(s.mod_shape, s.mod_skew, s.mod_bias, s.mod_jitter);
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
    let rate = s.mod_rate_hz.max(1e-4);
    let mut lfo = Lfo::new(rate, SCOPE_POINTS as f32 * rate);
    lfo.set_shape_axis(s.mod_shape);
    lfo.set_skew(s.mod_skew);
    lfo.set_bias(s.mod_bias);
    lfo.set_jitter(s.mod_jitter);

    let mut voices: Vec<Vec<f32>> = (0..VOICES)
        .map(|_| Vec::with_capacity(SCOPE_POINTS + 1))
        .collect();
    for _ in 0..=SCOPE_POINTS {
        for (voice, row) in voices.iter_mut().enumerate() {
            // The half cycle between the sides, and the lean, both as `tick_mod` has them.
            let m = lfo.value_offset(0.5 * voice as f32);
            let lean = if s.cents[voice] == 0.0 {
                0.0
            } else if s.cents[voice] < 0.0 {
                -1.0
            } else {
                1.0
            };
            row.push(s.cents[voice] + lean * s.mod_depth * m);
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
