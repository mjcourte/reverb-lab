//! Whether the plugin sits on a send or in the track, and what Insert had before Send.
//!
//! A mode on the controls that decide how much dry gets through, not a second signal path:
//! Send writes them once, and while it holds a preset leaves them alone. The knobs stay
//! live. `../front/README.md` has why it is not a parameter.

use nice_plug::prelude::*;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::Arc;

/// Saved with the session and invisible to the host, as `TapEngine::unit_state` is.
#[derive(Params)]
pub struct OutputMode {
    #[persist = "outmode"]
    send: Arc<AtomicBool>,
    #[persist = "outkeptmix"]
    kept_mix: Arc<AtomicU32>,
    #[persist = "outkeptgain"]
    kept_gain: Arc<AtomicU32>,
    #[persist = "outkeptdry"]
    kept_dry: Arc<AtomicU32>,
}

impl Default for OutputMode {
    fn default() -> Self {
        Self {
            send: Arc::new(AtomicBool::new(false)),
            kept_mix: Arc::new(AtomicU32::new(0)),
            kept_gain: Arc::new(AtomicU32::new(0)),
            kept_dry: Arc::new(AtomicU32::new(0)),
        }
    }
}

/// The controls a send pins, as one front end has them.
///
/// Mix is absent on the Modulation, which blends with a Dry level instead. Elsewhere a Mix
/// at full already silences the dry, In -> Out included, so there is no Dry to name.
pub(crate) struct SendTargets<'a> {
    pub mix: Option<&'a FloatParam>,
    pub gain: &'a FloatParam,
    pub dry: Option<&'a FloatParam>,
}

impl SendTargets<'_> {
    /// Every control the mode holds, for a user preset to skip.
    pub(crate) fn ptrs(&self) -> Vec<ParamPtr> {
        let mut out = vec![self.gain.as_ptr()];
        out.extend(self.mix.map(|p| p.as_ptr()));
        out.extend(self.dry.map(|p| p.as_ptr()));
        out
    }
}

impl OutputMode {
    pub(crate) fn is_send(&self) -> bool {
        self.send.load(Ordering::Relaxed)
    }

    /// Keep what Insert had, then write a send's levels: all wet, unity, no dry.
    pub(crate) fn enter_send(&self, t: &SendTargets<'_>, setter: &ParamSetter) {
        if self.is_send() {
            return;
        }
        let keep = |slot: &AtomicU32, p: Option<&FloatParam>| {
            if let Some(p) = p {
                slot.store(p.unmodulated_plain_value().to_bits(), Ordering::Relaxed);
            }
        };
        keep(&self.kept_mix, t.mix);
        keep(&self.kept_gain, Some(t.gain));
        keep(&self.kept_dry, t.dry);
        write(t.mix, 1.0, setter);
        write(Some(t.gain), 1.0, setter);
        write(t.dry, 0.0, setter);
        self.send.store(true, Ordering::Relaxed);
    }

    /// Put back what Insert had when Send was chosen.
    pub(crate) fn enter_insert(&self, t: &SendTargets<'_>, setter: &ParamSetter) {
        if !self.is_send() {
            return;
        }
        let kept = |slot: &AtomicU32| f32::from_bits(slot.load(Ordering::Relaxed));
        write(t.mix, kept(&self.kept_mix), setter);
        write(Some(t.gain), kept(&self.kept_gain), setter);
        write(t.dry, kept(&self.kept_dry), setter);
        self.send.store(false, Ordering::Relaxed);
    }
}

fn write(param: Option<&FloatParam>, value: f32, setter: &ParamSetter) {
    if let Some(param) = param {
        setter.begin_set_parameter(param);
        setter.set_parameter(param, value);
        setter.end_set_parameter(param);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::params::output_gain_param;
    use crate::presets::Recorder;

    fn level(name: &str, default: f32) -> FloatParam {
        FloatParam::new(name, default, FloatRange::Linear { min: 0.0, max: 1.0 })
    }

    #[test]
    fn entering_send_and_back_restores_what_insert_had() {
        let (mix, gain, dry) = (
            level("Mix", 0.3),
            output_gain_param("Out Gain"),
            level("Dry", 0.8),
        );
        let recorder = Recorder::default();
        let setter = ParamSetter::new(&recorder);
        setter.set_parameter(&gain, 0.5);
        let t = SendTargets {
            mix: Some(&mix),
            gain: &gain,
            dry: Some(&dry),
        };
        let mode = OutputMode::default();

        mode.enter_send(&t, &setter);
        assert!(mode.is_send());
        assert_eq!(mix.unmodulated_plain_value(), 1.0);
        assert!(
            (gain.unmodulated_plain_value() - 1.0).abs() < 1e-4,
            "a send is not at unity"
        );
        assert_eq!(dry.unmodulated_plain_value(), 0.0);

        // A second Send must not overwrite what Insert had with the send's own levels.
        mode.enter_send(&t, &setter);
        mode.enter_insert(&t, &setter);
        assert!(!mode.is_send());
        assert!((mix.unmodulated_plain_value() - 0.3).abs() < 1e-4);
        assert!((gain.unmodulated_plain_value() - 0.5).abs() < 1e-4);
        assert!((dry.unmodulated_plain_value() - 0.8).abs() < 1e-4);
    }
}
