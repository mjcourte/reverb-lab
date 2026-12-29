//! One resolved description of [`Engine`]'s chain, which is what a preset is.
//!
//! Of the suite, this is the Lab's parameter space and the Reverb's, not the player's: the
//! other eleven front ends are chains over components and carry their own tables of figures
//! (ADR-0053). So a setting here is one those two panels can reach, and whether every
//! control a panel draws is demonstrated by some preset is asked of `param_map` in
//! `dsp-plugins`, where the controls are.
//!
//! The plugin's parameters are not this: they are a control surface, with normalised
//! times that mean nothing without a range, tempo divisions that mean nothing without a
//! host, and link flags that mean one value is a copy of another. Those are resolved into
//! the figures below, and **everything downstream reads only the resolved form** — the
//! plugin's `process` builds one of these per block and applies it, and `dsp-measure`
//! builds one and applies it, so a measured preset goes through the path the plugin plays
//! (`README.md`).
//!
//! What is deliberately *not* here: anything that only the control surface needs. Which
//! range a time was typed into, whether a side was linked, which division a synced time
//! came from — those stay with the parameters, because two settings that resolve to the
//! same figures are the same sound however they were reached.

use crate::controls::character::ValveKind;
use crate::controls::delay::DelaySetting;
use crate::instrument::engine::{Engine, Levels, Routing};
use crate::{
    DensitySpine, LengthenSetting, PitchSetting, Tone, Topology, TremoloSetting, VoicesSetting,
};

/// The gate's own six numbers. Separate because they are one effect's worth of settings
/// and a flat struct of sixty fields is harder to read than four of fifteen.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GateSettings {
    pub threshold_db: f32,
    pub range_db: f32,
    pub ratio: f32,
    pub attack_ms: f32,
    pub hold_ms: f32,
    pub release_ms: f32,
}

impl Default for GateSettings {
    fn default() -> Self {
        // Ratio is the switch, 1:1 being a wire, so the default is a gate that is off.
        // The other five are what one would want if it were turned on, so a preset that
        // turns it on does not also have to supply five numbers to make it do anything.
        Self {
            threshold_db: -40.0,
            range_db: 40.0,
            ratio: crate::dynamics::gate::BYPASS_RATIO,
            attack_ms: 1.0,
            hold_ms: 10.0,
            release_ms: 100.0,
        }
    }
}

/// Ducking and swell, which are one detector with two destinations
/// (`../dynamics/README.md`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DuckSettings {
    pub amount_db: f32,
    pub threshold_db: f32,
    pub release_ms: f32,
    pub swell: f32,
}

impl Default for DuckSettings {
    fn default() -> Self {
        // Off, but with a detector that would do something sensible if it were switched
        // on: a threshold and a release of zero are not "no ducking", they are ducking
        // set to numbers nobody would choose.
        Self {
            amount_db: crate::dynamics::follower::BYPASS_AMOUNT_DB,
            threshold_db: -30.0,
            release_ms: 200.0,
            swell: 0.0,
        }
    }
}

/// How the two sides of the host's stereo pair are to be read and written.

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Channels {
    /// Sum to mono, process, send the same signal both ways.
    MonoToMono,
    /// Sum to mono, process, and let the instrument make the field.
    #[default]
    MonoToStereo,
    /// Two sides that may talk to each other.
    StereoToStereo,
    /// Two sides that may not: cross-feed is forced off and the network's groups are
    /// fully separated, because the mode is a promise about independence.
    DualMono,
}

impl Channels {
    pub fn stereo_in(self) -> bool {
        matches!(self, Self::StereoToStereo | Self::DualMono)
    }

    pub fn mono_out(self) -> bool {
        matches!(self, Self::MonoToMono)
    }

    pub fn isolate_sides(self) -> bool {
        matches!(self, Self::DualMono)
    }
}

/// Everything the engine needs, resolved.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Settings {
    pub channels: Channels,

    // ---- the delay half ----
    /// The two early delays, A then B, each completely described. One type for both and
    /// the same one every delay front end resolves to, so what a delay time means is one
    /// fact (`../controls/delay.rs`). How much of each is heard is in `levels`.
    pub early: [DelaySetting; 2],
    /// How much of the delays' input is the mono sum rather than the side's own channel.
    /// Routing, so it is the stage's and not either delay's.
    pub delay_input_focus: f32,

    // ---- the inserts either side of the halves ----
    /// The detuned voices, first in the chain. Heard only where a pitch feed is up.
    pub pitch: PitchSetting,
    /// The tremolo, last in the chain. Heard only where a tremolo feed is up.
    pub tremolo: TremoloSetting,

    // ---- the network ----
    pub predelay_ms: f32,
    pub density: f32,
    pub lines: usize,
    pub topology: Topology,
    pub late_input_focus: f32,
    pub decay_secs: f32,
    pub size: f32,
    pub freeze: bool,
    pub tone: f32,
    /// Trims on what `tone` asks of the bottom's decay and the top's. 1.0 is none.
    pub low_decay: f32,
    pub high_decay: f32,
    pub late_mod_depth: f32,
    pub late_mod_rate: f32,
    pub matrix_depth: f32,
    pub matrix_rate: f32,
    /// How far and how fast the injection pattern sweeps toward focused.
    ///
    /// Separate from `late_input_focus`, which is where it rests. Standing still, focus
    /// under Scatter measures close to a level trade; swept, it is movement the static
    /// control never reaches at any setting. `--bin distribution` is the table.
    pub dist_depth: f32,
    pub dist_rate: f32,
    /// Waveform, skew, bias and jitter for the line sweep, as [`Lfo`](crate::Lfo) takes
    /// them. Safe at any setting: a line sweep moves a read position and never the matrix,
    /// so it cannot cost the losslessness the mixer guarantees.
    pub late_mod_shape: f32,
    pub late_mod_skew: f32,
    pub late_mod_bias: f32,
    pub late_mod_jitter: f32,
    /// The same four for the matrix sweep and the distribution sweep, which are their own
    /// oscillators. Safe for the reason `Fdn::set_matrix_modulation_shape` gives.
    pub matrix_shape: f32,
    pub matrix_skew: f32,
    pub matrix_bias: f32,
    pub matrix_jitter: f32,
    pub dist_shape: f32,
    pub dist_skew: f32,
    pub dist_bias: f32,
    pub dist_jitter: f32,
    pub width: f32,
    pub ring_amount: f32,
    pub group_separation: f32,
    /// Which amplifier the tank's two stages are, since they are stages of one amp.
    pub tank_amp: ValveKind,
    /// How hard the reverb circuit is run. Drives the stage ahead of the network and the
    /// one behind it together: one gain control raises the whole circuit (`README.md`).
    pub tank_drive: f32,
    /// The network's tail listened to and handed back: resonances rung longer, and voices at
    /// an interval of them fed back in. Controls of the network rather than a stage, since
    /// both act on its loop (`README.md`).
    pub lengthen: LengthenSetting,
    /// Voices at intervals of what the network is fed, played into it after the driver.
    pub voices: VoicesSetting,

    // ---- the shared output stage ----
    pub post_hp_hz: f32,
    pub post_lp_hz: f32,
    pub gate: GateSettings,
    pub duck: DuckSettings,
    pub ceiling_db: f32,

    /// The five controls that place the halves, plus mix and output gain.
    pub levels: Levels,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            channels: Channels::MonoToStereo,
            early: [DelaySetting::default(); 2],
            delay_input_focus: 0.0,
            pitch: PitchSetting::default(),
            tremolo: TremoloSetting::default(),
            predelay_ms: 20.0,
            density: 1.0,
            lines: 16,
            topology: Topology::Scatter,
            late_input_focus: 0.0,
            decay_secs: 1.8,
            size: 1.0,
            freeze: false,
            tone: 0.5,
            low_decay: 1.0,
            high_decay: 1.0,
            late_mod_depth: 0.15,
            late_mod_rate: 0.7,
            matrix_depth: 0.25,
            dist_depth: 0.0,
            dist_rate: 0.3,
            late_mod_shape: 0.0,
            late_mod_skew: 0.0,
            late_mod_bias: 0.0,
            late_mod_jitter: 0.0,
            matrix_shape: 0.0,
            matrix_skew: 0.0,
            matrix_bias: 0.0,
            matrix_jitter: 0.0,
            dist_shape: 0.0,
            dist_skew: 0.0,
            dist_bias: 0.0,
            dist_jitter: 0.0,
            matrix_rate: 0.11,
            width: 1.0,
            ring_amount: 1.0,
            group_separation: 0.0,
            tank_amp: ValveKind::Tube,
            tank_drive: 0.0,
            lengthen: LengthenSetting::default(),
            voices: VoicesSetting::default(),
            post_hp_hz: crate::instrument::engine::POST_HP_MIN_HZ,
            post_lp_hz: crate::instrument::engine::POST_LP_MAX_HZ,
            gate: GateSettings::default(),
            duck: DuckSettings::default(),
            // A little under unity, where the limiter earns its place without being
            // heard: at exactly 0 dB a true-peak overshoot leaves the plugin.
            ceiling_db: -0.3,
            // Every preset's starting point: dry-leaning and the network up, so a preset
            // that writes nothing about the halves still arrives as a reverb rather than as
            // a delay. The delay is out of circuit at both ends, fed nothing and with its
            // engines down, so a preset that uses it opens it on purpose and one that does
            // not shows no routing into a stage nobody hears.
            levels: Levels {
                input_to_delay: 0.0,
                early_a: 0.0,
                input_to_reverb: 1.0,
                send: 0.0,
                delay_level: 0.0,
                late_level: 1.0,
                mix: 0.3,
                output_gain: 1.0,
                ..Levels::default()
            },
        }
    }
}

impl Settings {
    /// The starting point every preset is written against.
    ///
    /// A preset carries a value for *every* setting rather than a sparse set of
    /// overrides, because one that changed only some would leave the rest wherever the
    /// last preset put them — so "Plate" would sound different depending on what was
    /// tried before it. Writing each literal as this plus its overrides keeps the source
    /// short while the result stays complete.
    pub fn base() -> Self {
        Self::default()
    }

    /// Put all of this on an engine, and say how it is to be routed.
    ///
    /// The returned [`Routing`] is the part the engine needs per block rather than per
    /// setting; hand it straight to [`Engine::process`]. Levels are set here as constants,
    /// which is what a measurement wants; a caller that smooths overwrites them afterwards
    /// through [`Engine::levels_mut`].
    ///
    /// The order is not arbitrary and two steps are easy to get wrong. The density spine
    /// is applied before width, ring amount and separation, because those are not
    /// functions of density whatever the macro assumes. And under a ring the line count is
    /// the number of stops energy visits rather than a ceiling, so it is written after the
    /// spine — the only way to reach a circulating delay with stops in the middle rather
    /// than a two-line ping-pong.
    pub fn apply_to(&self, engine: &mut Engine) -> Routing {
        let isolate = self.channels.isolate_sides();

        // Each delay through the one implementation of it, `DelaySetting::apply_to`, which
        // the chain front ends use too: two copies of what a delay time means is the drift
        // `README.md` is about. Isolation is resolved on this side, because a delay has no
        // opinion about channel modes and is told a crossfeed rather than a mode.
        for (setting, delay) in self.early.iter().zip(engine.delays_mut()) {
            let mut setting = *setting;
            if isolate {
                setting.crossfeed = (0.0, 0.0);
            }
            setting.apply_to(delay);
        }

        self.pitch.apply_to(engine.pitch_mut());
        self.tremolo.apply_to(engine.tremolo_mut());

        // Swell scales the decay, and `set_t60` recomputes every line's gain, so it is
        // read here rather than per sample: a swell is far slower than a block.
        let decay_scale = engine.dynamics().decay_scale();
        {
            let late = engine.late_mut();
            late.set_input_stereo(if self.channels.stereo_in() { 1.0 } else { 0.0 });
            late.set_t60(self.decay_secs * decay_scale);
            late.set_size(self.size);
            late.set_freeze(self.freeze);
        }
        Tone::new(self.tone)
            .with_trims(self.low_decay, self.high_decay)
            .apply_to(engine.late_mut());
        let mut density = DensitySpine::new(self.density);
        density.set_max_lines(self.lines);
        density.apply_to(engine.late_mut());
        {
            let late = engine.late_mut();
            // Past 1 each line reaches the far channel inverted, and isolated sides may not
            // hear each other at all.
            late.set_pan_spread(if isolate {
                self.width.min(1.0)
            } else {
                self.width
            });
            late.set_ring_amount(self.ring_amount);
            late.set_group_separation(if isolate { 1.0 } else { self.group_separation });
            late.set_modulation(self.late_mod_depth, self.late_mod_rate);
            late.set_matrix_modulation(self.matrix_depth, self.matrix_rate);
            late.set_distribution_modulation(self.dist_depth, self.dist_rate);
            late.set_modulation_shape(
                self.late_mod_shape,
                self.late_mod_skew,
                self.late_mod_bias,
                self.late_mod_jitter,
            );
            late.set_matrix_modulation_shape(
                self.matrix_shape,
                self.matrix_skew,
                self.matrix_bias,
                self.matrix_jitter,
            );
            late.set_distribution_modulation_shape(
                self.dist_shape,
                self.dist_skew,
                self.dist_bias,
                self.dist_jitter,
            );
            late.set_topology(self.topology);
            if !matches!(self.topology, Topology::Scatter) {
                late.set_lines(self.lines);
            }
            // After the spine deliberately: where the signal enters is a routing choice
            // and not a point on the delay-to-cloud journey.
            late.set_input_focus(self.late_input_focus);
        }
        {
            // Both stages from one figure, because one gain control in an amplifier raises
            // the whole reverb circuit. Zero is a wire on both sides (`README.md`).
            let tank = engine.tank_mut();
            tank.set_kind(self.tank_amp);
            tank.set_drive(self.tank_drive);
        }
        self.lengthen.apply_to(engine.tail_loop_mut());
        self.voices.apply_to(engine.late_voices_mut());

        engine.limiter_mut().set_ceiling_db(self.ceiling_db);
        let sample_rate = engine.sample_rate();
        {
            let duck = engine.dynamics_mut();
            duck.set_amount_db(self.duck.amount_db);
            duck.set_threshold_db(self.duck.threshold_db);
            duck.set_release_ms(self.duck.release_ms, sample_rate);
            duck.set_swell(self.duck.swell);
        }
        {
            let gate = engine.gate_mut();
            gate.set_threshold_db(self.gate.threshold_db);
            gate.set_range_db(self.gate.range_db);
            gate.set_ratio(self.gate.ratio);
            gate.set_attack_ms(self.gate.attack_ms);
            gate.set_hold_ms(self.gate.hold_ms);
            gate.set_release_ms(self.gate.release_ms);
        }
        engine.set_levels(self.levels);

        Routing {
            mono_in: !self.channels.stereo_in(),
            mono_out: self.channels.mono_out(),
            input_focus: self.delay_input_focus,
            predelay_ms: self.predelay_ms,
            post_hp_hz: self.post_hp_hz,
            post_lp_hz: self.post_lp_hz,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Two isolated sides stay isolated however wide the network is asked to be.
    #[test]
    fn width_past_full_does_not_join_two_isolated_sides() {
        // What a left-only click leaves on the right.
        let leak = |channels: Channels, width: f32| -> f32 {
            let settings = Settings {
                channels,
                topology: Topology::Rings { groups: 2 },
                density: 0.3,
                width,
                predelay_ms: 0.0,
                levels: Levels {
                    mix: 1.0,
                    ..Settings::base().levels
                },
                ..Settings::base()
            };
            const N: usize = 48_000;
            let mut engine = Engine::new(48_000.0, N, 1.0, 1.0);
            let routing = settings.apply_to(&mut engine);
            let (mut l, mut r) = (vec![0.0f32; N], vec![0.0f32; N]);
            l[0] = 0.5;
            engine.process_in_place(&routing, &mut l, &mut r);
            let energy = |x: &[f32]| x.iter().map(|v| v * v).sum::<f32>();
            10.0 * ((energy(&r) + 1e-20) / energy(&l)).log10()
        };
        let (full, past) = (leak(Channels::DualMono, 1.0), leak(Channels::DualMono, 2.0));
        assert!(
            full < -60.0,
            "the sides are not isolated to begin with: {full:.1} dB"
        );
        assert!(
            past < -60.0,
            "width opened a path between the sides: {past:.1} dB"
        );
    }
}
