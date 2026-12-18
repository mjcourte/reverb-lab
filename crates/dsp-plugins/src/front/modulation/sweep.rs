//! What the sweep does to the delay time, derived once and used twice.
//!
//! One derivation, read by `process` and by the scope alike. Two would be two chances to
//! decide what a depth means or which mapping a flavour implies, and the picture would
//! then be a drawing of a plugin that does not exist.

use super::params::FULL_TURN_DEGREES;
use super::ModulationParams;
use dsp_core::controls::character::CharacterSpine;
use dsp_core::primitives::multitap::MAX_TAPS;
use dsp_core::{swept_position, Lfo, ModMapping, Tap};

use crate::editor::SCOPE_POINTS;
use crate::units::{host_tempo, swept_rate_hz};
use nice_plug::params::Param;

/// The smallest window the scope will draw, as a share of Delay Time either side.
///
/// Without a floor the box would auto-range, and then every depth would fill it equally,
/// which is to say a depth knob would change the numbers beside the picture and nothing in
/// the picture itself. With one, a shallow sweep looks like a shallow sweep.
pub(super) const SCOPE_MIN_HALF: f32 = 0.5;

/// Everything the sweep is, read off the parameters once.
///
/// One derivation, used by `process` and by the scope alike. Two would be two chances to
/// decide what a depth means or which mapping a flavour implies, and the picture would
/// then be a drawing of a plugin that does not exist.
#[derive(Clone, Copy, Debug)]
pub struct SweepSetting {
    pub centre_ms: f32,
    pub rate_hz: f32,
    pub shape: f32,
    pub skew: f32,
    pub bias: f32,
    pub jitter: f32,
    pub mapping: ModMapping,
    pub spine: CharacterSpine,
    /// Per voice: level, pan, depth as a share of `centre_ms`, and phase in turns, the
    /// controls read in degrees and are converted on the way in, here and nowhere else.
    pub voices: [(f32, f32, f32, f32); MAX_TAPS],
}

impl SweepSetting {
    /// What the one read that feeds the loop sweeps by, in milliseconds.
    ///
    /// The deepest heard voice's figure. The voices are reads taken off the line and each
    /// may move as it likes, but the feedback is a single read written back, so it has to
    /// pick one, and the deepest is the only choice that never has a voice reaching
    /// somewhere the loop never went. A silent voice reaches nowhere, so its depth is not
    /// counted, which is what lets the panel grey it out. Zero when every voice is still,
    /// which is a delay that does not move: the right answer rather than a special case.
    pub fn base_depth_ms(&self) -> f32 {
        let deepest = self
            .voices
            .iter()
            .filter(|v| v.0 > 0.0)
            .map(|v| v.2)
            .fold(0.0f32, f32::max);
        self.centre_ms * deepest
    }

    /// The voices as taps, and how many of them the delay has to read.
    ///
    /// Trailing silent voices are dropped rather than read and multiplied by zero, but a
    /// silent voice with a louder one after it stays: the array is positional, and closing
    /// the gap would move voice three into voice two's place and give it voice two's
    /// phase.
    pub fn taps(&self) -> ([Tap; MAX_TAPS], usize) {
        let base = self.base_depth_ms();
        let mut taps = [Tap::default(); MAX_TAPS];
        let mut used = 1;
        for (i, (level, pan, depth, phase)) in self.voices.iter().enumerate() {
            taps[i] = Tap {
                // All at one centre time. Real units stagger the centres too, and
                // `spacing` is what would do it; left at zero because a chorus's voices
                // are the same delay heard several times, and staggering them is a
                // different effect with a different name.
                spacing: 0.0,
                gain: *level,
                pan: *pan,
                // Heard and never recirculated, which is what a voice is here. The
                // feedback that makes a flanger is the base read's, around the one line.
                send: 0.0,
                // Nowhere to route to: this plugin holds one delay.
                cross: 0.0,
                // A share of the base rather than of the time, because the component
                // multiplies this by the base: at the deepest voice it is one.
                depth_scale: if base > 0.0 {
                    self.centre_ms * depth / base
                } else {
                    0.0
                },
                phase_turns: *phase,
            };
            if *level > 0.0 {
                used = i + 1;
            }
        }
        (taps, used)
    }
}

/// What a parameter set adds up to.
pub fn sweep_setting(p: &ModulationParams) -> SweepSetting {
    let flavour = p.flavour.value();
    let mut voices = [(0.0, 0.0, 0.0, 0.0); MAX_TAPS];
    for (slot, (level, pan, depth, phase)) in voices.iter_mut().zip(p.voices()) {
        *slot = (
            level.value(),
            pan.value(),
            depth.value(),
            phase.value() / FULL_TURN_DEGREES,
        );
    }
    SweepSetting {
        centre_ms: p.sweep_time.value(),
        rate_hz: swept_rate_hz(
            p.sweep_rate.value(),
            p.rate_div.value(),
            p.sync.value(),
            host_tempo(&p.tempo),
            (
                p.sweep_rate.preview_plain(0.0),
                p.sweep_rate.preview_plain(1.0),
            ),
        ),
        shape: p.sweep_shape.value(),
        skew: p.sweep_skew.value(),
        bias: p.sweep_bias.value(),
        jitter: p.sweep_jitter.value(),
        mapping: flavour.mapping(),
        spine: flavour.spine(p.character.value()),
        voices,
    }
}

/// What the sweep does to the delay time, one trace per voice.
pub struct SweepTrace {
    /// Delay in milliseconds, one row per voice that is heard, `SCOPE_POINTS + 1` points
    /// covering a whole cycle so the curve closes where it started. A silent voice is left
    /// out: the picture is of what is heard.
    pub voices: Vec<Vec<f32>>,
    pub centre_ms: f32,
    pub low_ms: f32,
    pub high_ms: f32,
    pub cycle_ms: f32,
}

/// Walk the sweep for one cycle and report where each voice's read pointer goes.
///
/// Built from `Lfo` and `swept_position`, the same two pieces `StereoDelay` uses, rather
/// than from a formula written out again here. A picture drawn from its own idea of the
/// waveform is a second implementation of it, and the first time the two disagree the
/// picture is the one that convinces.
///
/// One channel. Each voice's phase is its own, so the picture already shows what the voices
/// do to each other; the two sides differ only in which voices are loud on them.
///
/// Jitter is drawn from a fresh oscillator every time, so the wobble is a fixed picture of
/// what jitter does rather than a live trace of what it is doing. The oscillator's own
/// sample rate here is `SCOPE_POINTS` per cycle, which leaves the jitter's corner the same
/// number of wobbles per cycle as it has at audio rate, since the corner and the rate scale
/// together, the wobble is drawn at the rate it is heard, down to where one cycle holds
/// more wobbles than the box holds points.
pub fn sweep_trace(s: &SweepSetting) -> SweepTrace {
    let centre = s.centre_ms;
    let rate = s.rate_hz.max(1e-4);
    let base = s.base_depth_ms();

    let mut lfo = Lfo::new(rate, SCOPE_POINTS as f32 * rate);
    lfo.set_shape_axis(s.shape);
    lfo.set_skew(s.skew);
    lfo.set_bias(s.bias);
    lfo.set_jitter(s.jitter);

    let (taps, _) = s.taps();
    let heard: Vec<usize> = (0..MAX_TAPS).filter(|&i| s.voices[i].0 > 0.0).collect();
    let mut voices: Vec<Vec<f32>> = heard
        .iter()
        .map(|_| Vec::with_capacity(SCOPE_POINTS + 1))
        .collect();

    for _ in 0..=SCOPE_POINTS {
        for (row, &i) in voices.iter_mut().zip(heard.iter()) {
            let m = lfo.value_offset(taps[i].phase_turns);
            row.push(swept_position(
                s.mapping,
                centre,
                base * taps[i].depth_scale,
                m,
            ));
        }
        lfo.advance(1);
    }

    // Centred on the resting time, so a clock-space sweep reaching further out than in is
    // a curve sitting high in its box rather than a curve the box has quietly recentred.
    let mut half = centre * SCOPE_MIN_HALF;
    for row in &voices {
        for &v in row {
            if v.is_finite() {
                half = half.max((v - centre).abs());
            }
        }
    }
    SweepTrace {
        voices,
        centre_ms: centre,
        low_ms: (centre - half).max(0.0),
        high_ms: centre + half,
        cycle_ms: 1000.0 / rate,
    }
}
