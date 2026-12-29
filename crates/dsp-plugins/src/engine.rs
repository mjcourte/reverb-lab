//! The resolve, and the render every engine-backed front end shares.
//!
//! `EngineParams` is the parameters a front end lends, `EngineState` is everything else one
//! needs, and between them is the single path from a parameter set to a
//! [`dsp_core::Settings`] and to the engine's per-sample level ramps. A front end that is a
//! view of `Engine` is then its parameter groups, its panel and this (ADR-0053).

use crate::meters::{Balance, Meters};
use crate::params::taps::{publish_engine_time, tap_engine_setting};
use crate::params::{
    audible_halves, pitch_setting, tremolo_setting, ContinuumGroup, DynamicsGroup, EarlyGroup,
    EarlyMixGroup, GateGroup, InsertFeedGroup, LateGroup, LateMixGroup, LateVoicesGroup,
    LengthenGroup, LimiterGroup, MicropitchGroup, MonitorGroup, NetworkShapeGroup, OutputGroup,
    RoutingGroup, TailGroup, TapCross, TapEngine, TapMedium, TapSweep, TremoloGroup,
    GAIN_SMOOTH_MS,
};
use crate::{MAX_DELAY_SECS, MAX_PREDELAY_MS};
use dsp_core::controls::delay::DelaySetting;
use dsp_core::util::lin_to_db;
use dsp_core::{Engine, LengthenSetting, PitchSetting, Settings, TremoloSetting, VoicesSetting};
use nice_plug::prelude::*;

/// Fallback scratch size before the host tells us its real maximum block size.
const DEFAULT_MAX_BLOCK: usize = 1 << 14;

/// How fast Density is allowed to travel, in fractions of its axis per second.
///
/// Density is the exception to the rule above: applied straight from `.value()` once a
/// block it steps audibly, because it moves six structural settings at once and the
/// per-line diffusion among them is read every sample. With the two quantisations
/// underneath it removed, the rate limit works:
/// before that the step was the same height however slowly the control approached it.
///
/// A limit on the **rate**, not nice-plug's `SmoothingStyle::Linear`, which ramps over a
/// fixed *time* and so lets the per-block movement grow with the size of the jump. The
/// difference is the guarantee: this one holds however far the control is asked to
/// travel, where a fixed time also spends all of itself on the smallest nudge. `--bin
/// zipper` has the table it was chosen from, and `../README.md` the rest of the reasoning.
///
/// What a rate limit cannot reach is a jump across a line-count boundary, which restarts
/// lines from zero state and is an order of magnitude larger.
const DENSITY_SLEW_PER_SEC: f32 = 1.0;

/// Everything an engine-backed front end needs besides its parameters.
///
/// Split out of [`BitShopLab`] so that the resolve from parameters to `Settings`, and the
/// per-sample level writing that follows it, exist once for every front end that is a view
/// of `Engine` (ADR-0053). A front end is then its parameter groups, its panel and this.
pub(crate) struct EngineState {
    pub sample_rate: f32,

    /// The chain itself, which lives in `dsp-core` so that what a preset does can be
    /// measured rather than assembled by hand from its components (ADR-0053). This crate's
    /// job is the parameters, the panel and the host contract; the order of the stages
    /// is not its business.
    pub engine: Engine,

    /// A mute as a smoothed gain rather than a branch. A `BoolParam` carries no
    /// smoother, and switching a level between 0 and 1 in one sample is a click on
    /// anything already sounding, which a tail always is, since that is when the button
    /// gets used. Same ramp as the levels, so a mute and a level drag sound alike.
    pub delay_gate: Smoother<f32>,
    pub late_gate: Smoother<f32>,
    /// Density as the engine currently has it, slew-limited towards the parameter.
    ///
    /// The one structural control that is not inaudible applied once a block, and the
    /// only one that needs its own limiter here. See [`DENSITY_SLEW_PER_SEC`].
    pub density_now: f32,
    /// The two weighted windows behind the balance bar. Here rather than in each front
    /// end, because `render` is the one place both views of `Engine` pass through.
    pub balance: Balance,
}

impl EngineState {
    pub(crate) fn new() -> Self {
        Self {
            sample_rate: 48_000.0,
            engine: Engine::new(
                48_000.0,
                DEFAULT_MAX_BLOCK,
                MAX_DELAY_SECS,
                MAX_PREDELAY_MS * 1e-3,
            ),
            delay_gate: Smoother::new(SmoothingStyle::Linear(GAIN_SMOOTH_MS)),
            late_gate: Smoother::new(SmoothingStyle::Linear(GAIN_SMOOTH_MS)),
            density_now: f32::NAN,
            balance: Balance::new(),
        }
    }

    /// The host owns the sample rate: 44.1, 48, 88.2, 96, 176.4 and 192 kHz all arrive
    /// here. Every coefficient is derived from it rather than hardcoded, and the delay
    /// buffers are reallocated for it.
    pub(crate) fn activate(&mut self, sample_rate: f32, max_block: usize) {
        self.sample_rate = sample_rate;
        self.balance.prepare(sample_rate);
        self.engine.prepare(
            sample_rate,
            max_block,
            MAX_DELAY_SECS,
            MAX_PREDELAY_MS * 1e-3,
        );
    }

    /// Clears the tank and jumps every gate to wherever the buttons currently say, rather
    /// than ramping from the last session's value: there is nothing sounding to click.
    pub(crate) fn reset(&mut self, early_audible: bool, late_audible: bool) {
        self.engine.clear();
        self.balance.reset();
        self.delay_gate.reset(if early_audible { 1.0 } else { 0.0 });
        self.late_gate.reset(if late_audible { 1.0 } else { 0.0 });
        // Same argument for Density: with the tank cleared there is nothing for a glide
        // across the axis to be heard against, and arriving a second late would be worse
        // than arriving at once.
        self.density_now = f32::NAN;
    }

    /// Density, moved towards `target` by at most this block's share of
    /// [`DENSITY_SLEW_PER_SEC`], and returned.
    ///
    /// A non-finite stored value means "nothing to glide from", the first block, and
    /// every `reset`, and snaps instead, so loading a session or starting the transport
    /// does not sweep the whole axis before the reverb is what the preset says. That also
    /// makes a zero sample rate safe, which is the state before `activate`: the step
    /// comes out infinite, the clamp is a no-op and the target is taken whole.
    fn density_towards(&mut self, target: f32, samples: usize) -> f32 {
        self.density_now = if self.density_now.is_finite() {
            let step = DENSITY_SLEW_PER_SEC * samples as f32 / self.sample_rate;
            self.density_now + (target - self.density_now).clamp(-step, step)
        } else {
            target
        };
        self.density_now
    }

    /// One block: resolve the parameters into `Settings`, apply them, write the level
    /// ramps per sample and run the chain.
    ///
    /// `bpm` is the host's tempo, taken as a number rather than read from the context
    /// here, because it is the one input that comes from the host rather than from a
    /// parameter. That is what keeps this free of the `ProcessContext<Self>` generic, and
    /// so shareable by every front end that is a view of `Engine`.
    ///
    /// `meters` is where the balance between what arrived and what left is published. Not
    /// in `ep`, because nothing in there is a reading: a parameter is a promise to the
    /// host and a meter is a measurement of audio.
    ///
    /// `watched` is whether the editor is open, which decides whether the balance is
    /// measured at all.
    pub(crate) fn render(
        &mut self,
        ep: &EngineParams,
        buffer: &mut Buffer,
        bpm: f32,
        meters: &Meters,
        watched: bool,
    ) -> ProcessStatus {
        let n = buffer.samples();
        // The shortest of the per-block buffers, not `dry_l`: three of them were once
        // sized at construction and never resized, so a block larger than
        // DEFAULT_MAX_BLOCK passed a guard that looked only at `dry_l` and then indexed
        // past the end. Asking the buffers their real length makes the next omission a
        // refused block rather than a panic on the audio thread.
        if n > self.engine.max_block() {
            return ProcessStatus::Error("block larger than the negotiated maximum");
        }

        // What arrived, before the chain is run over it in place. After the guard above,
        // because a refused block is not a measurement of anything.
        self.balance.observe_input(buffer, watched);

        // ---- block-rate structural parameters ----
        // The mutes, retargeted per block and ramped per sample. Both act on what reaches
        // the output and neither touches the send, which is taken from the delay ahead of
        // its level and so is pre-fader already: muting the delay to listen to the tail
        // must not also stop feeding the tail.
        let early_muted = ep
            .early
            .as_ref()
            .is_some_and(|e| e.stage.delay_mute.value());
        let (early_audible, late_audible) =
            audible_halves(early_muted, ep.monitor.late_mute.value());
        let sr = self.sample_rate;
        self.delay_gate
            .set_target(sr, if early_audible { 1.0 } else { 0.0 });
        self.late_gate
            .set_target(sr, if late_audible { 1.0 } else { 0.0 });

        let early = match &ep.early {
            // Each engine resolves as the Mega resolves its own, through the one function
            // that says what a tap engine's controls mean, and publishes its time for the
            // panel's readouts.
            Some(e) => {
                publish_engine_time(e.a, bpm);
                publish_engine_time(e.b, bpm);
                [
                    tap_engine_setting(e.a, e.medium, e.sweep, Some(e.cross_a), bpm),
                    tap_engine_setting(e.b, e.medium, e.sweep, Some(e.cross_b), bpm),
                ]
            }
            // No early stage on this panel: the delays sit at their defaults, and with no
            // feed below they do not run.
            None => [DelaySetting::default(); 2],
        };

        // Everything the engine needs, resolved, and applied through the one implementation
        // of "settings to components", so the measured path and the played path are the
        // same path.
        //
        // Density is the one setting here that is not read straight from its parameter:
        // see `density_towards` and DENSITY_SLEW_PER_SEC. It is limited on this side of
        // the spine because `DensitySpine` is a pure function of one number and should
        // stay one: a smoother in `dsp-core` would make what a preset means depend on
        // what was playing before it.
        let density = self.density_towards(ep.continuum.late_density.value(), n);
        let settings = Settings {
            channels: ep.output.channel_mode.value().to_core(),
            early,
            delay_input_focus: ep
                .early
                .as_ref()
                .map_or(0.0, |e| e.stage.delay_input_focus.value()),
            // No inserts on this panel: the levels below feed neither, so what they are set
            // to is never heard.
            pitch: ep
                .inserts
                .as_ref()
                .map_or_else(PitchSetting::default, |i| pitch_setting(i.pitch)),
            tremolo: ep
                .inserts
                .as_ref()
                .map_or_else(TremoloSetting::default, |i| tremolo_setting(i.tremolo, bpm)),

            predelay_ms: ep.tail.late_predelay.value(),
            density,
            lines: ep.continuum.late_lines.value().count(),
            topology: ep.network_shape.late_topology.value().to_core(),
            late_input_focus: ep.network_shape.late_input_focus.value(),
            decay_secs: ep.continuum.late_decay.value(),
            size: ep.continuum.late_size.value(),
            freeze: ep.late.late_freeze.value(),
            tone: ep.continuum.late_tone.value(),
            low_decay: ep.continuum.late_low_decay.value(),
            high_decay: ep.continuum.late_high_decay.value(),
            late_mod_depth: ep.tail.late_mod_depth.value(),
            late_mod_rate: ep.tail.late_mod_rate.value(),
            matrix_depth: ep.late.late_matrix_depth.value(),
            matrix_rate: ep.late.late_matrix_rate.value(),
            dist_depth: ep.late.late_dist_depth.value(),
            dist_rate: ep.late.late_dist_rate.value(),
            late_mod_shape: ep.tail.late_mod_shape.value(),
            late_mod_skew: ep.tail.late_mod_skew.value(),
            late_mod_bias: ep.tail.late_mod_bias.value(),
            late_mod_jitter: ep.tail.late_mod_jitter.value(),
            matrix_shape: ep.late.late_matrix_shape.value(),
            matrix_skew: ep.late.late_matrix_skew.value(),
            matrix_bias: ep.late.late_matrix_bias.value(),
            matrix_jitter: ep.late.late_matrix_jitter.value(),
            dist_shape: ep.late.late_dist_shape.value(),
            dist_skew: ep.late.late_dist_skew.value(),
            dist_bias: ep.late.late_dist_bias.value(),
            dist_jitter: ep.late.late_dist_jitter.value(),
            width: ep.late.late_width.value(),
            ring_amount: ep.network_shape.late_ring_amount.value(),
            group_separation: ep.network_shape.late_group_separation.value(),
            // The tank amplifiers have no control surface yet: the core carries the pair
            // and `--bin tank` measures it, but no parameter writes it, so every session
            // plays exactly as it did. See `dsp-core/src/instrument/README.md`.
            tank_amp: dsp_core::ValveKind::Tube,
            tank_drive: 0.0,
            // No Lengthen or late voices on this panel: off, so no detector runs.
            lengthen: ep
                .partials
                .as_ref()
                .map_or_else(LengthenSetting::default, |p| p.lengthen.setting()),
            voices: ep
                .partials
                .as_ref()
                .map_or_else(VoicesSetting::default, |p| p.voices.setting()),
            post_hp_hz: ep.output.post_highpass.value(),
            post_lp_hz: ep.output.post_lowpass.value(),
            gate: dsp_core::GateSettings {
                threshold_db: ep.gate.gate_threshold.value(),
                range_db: ep.gate.gate_range.value(),
                ratio: ep.gate.gate_ratio.value(),
                attack_ms: ep.gate.gate_attack.value(),
                hold_ms: ep.gate.gate_hold.value(),
                release_ms: ep.gate.gate_release.value(),
            },
            duck: dsp_core::DuckSettings {
                amount_db: ep.dynamics.duck_amount.value(),
                threshold_db: ep.dynamics.duck_threshold.value(),
                release_ms: ep.dynamics.duck_release.value(),
                swell: ep.dynamics.swell.value(),
            },
            ceiling_db: ep.limiter.output_ceiling.value(),
            // Placeholders: the levels this block actually uses are the ramps below, and
            // a host's smoothing is the whole reason they are ramps rather than numbers.
            levels: dsp_core::Levels::default(),
        };
        let routing = settings.apply_to(&mut self.engine);

        // The levels, written one per sample because the host smooths them its own way
        // and a block-linear approximation of that is audibly not the same on a moving
        // fader. The mutes ride on the two output levels: both act on what reaches the
        // output and neither touches the send, which is taken from the delay ahead of its
        // level and so is pre-fader already: muting the delay to listen to the tail must
        // not also stop feeding the tail.
        {
            let Self {
                engine,
                delay_gate,
                late_gate,
                ..
            } = self;
            let ramps = engine.levels_mut();
            for k in 0..n {
                ramps.input_to_reverb[k] = ep.routing.input_to_reverb.smoothed.next();
                // With no early stage nothing feeds the delays, and the engine steps over a
                // pair that nothing has fed.
                let (feed, send, level, a, b) = match &ep.early {
                    Some(e) => (
                        ep.routing.input_to_delay.smoothed.next(),
                        e.mix.delay_send.smoothed.next(),
                        e.mix.delay_level.smoothed.next(),
                        e.mix.level_a.smoothed.next(),
                        e.mix.level_b.smoothed.next(),
                    ),
                    None => (0.0, 0.0, 0.0, 0.0, 0.0),
                };
                ramps.input_to_delay[k] = feed;
                ramps.send[k] = send;
                ramps.delay_level[k] = level * delay_gate.next();
                ramps.early_a[k] = a;
                ramps.early_b[k] = b;
                ramps.late_level[k] = ep.late_mix.late_level.smoothed.next() * late_gate.next();
                ramps.mix[k] = ep.output.mix.smoothed.next();
                ramps.output_gain[k] = ep.output.output_gain.smoothed.next();
                ramps.input_to_out[k] = ep.routing.input_to_out.smoothed.next();
                // Unfed when there are no inserts, which the engine answers by not running
                // them. Written rather than left, because a row holds the last block's.
                let feeds = ep.inserts.as_ref().map(|i| i.feeds);
                let next = |pick: fn(&InsertFeedGroup) -> &FloatParam| {
                    feeds.map_or(0.0, |f| pick(f).smoothed.next())
                };
                ramps.input_to_pitch[k] = next(|f| &f.input_to_pitch);
                ramps.pitch_to_delay[k] = next(|f| &f.pitch_to_delay);
                ramps.pitch_to_reverb[k] = next(|f| &f.pitch_to_reverb);
                ramps.pitch_to_trem[k] = next(|f| &f.pitch_to_trem);
                ramps.pitch_level[k] = next(|f| &f.pitch_level);
                ramps.input_to_trem[k] = next(|f| &f.input_to_trem);
                ramps.delay_to_trem[k] = next(|f| &f.delay_to_trem);
                ramps.late_to_trem[k] = next(|f| &f.late_to_trem);
                ramps.trem_level[k] = next(|f| &f.trem_level);
            }
        }

        let channels = buffer.as_slice();
        let (left, right) = channels.split_at_mut(1);
        self.engine
            .process_in_place(&routing, &mut left[0][..n], &mut right[0][..n]);

        // What the two detectors on the wet heard and what they did about it, taken at the
        // end of the block as the compressor's reduction is. Both key on the dry, and both
        // follow it whether or not they are in circuit, so the bars read while a player is
        // still looking for the threshold.
        let gate = self.engine.gate();
        meters.gate.feed(
            gate.key_level(),
            lin_to_db(gate.gain()),
            n,
            self.sample_rate,
        );
        let duck = self.engine.dynamics();
        meters.duck.feed(
            duck.key_level(),
            lin_to_db(duck.gain()),
            n,
            self.sample_rate,
        );

        self.balance.observe_output(buffer, meters);

        ProcessStatus::Normal
    }
}

/// The parameter groups an engine-backed front end resolves into [`Settings`].
///
/// A borrow of whatever groups a front end composes, rather than a struct that owns them,
/// so there is still exactly one resolve from parameters to `Settings` and every front end
/// reaches it. ADR-0053 splits the plugin into front ends that are views of `Engine` and
/// front ends that are chains over the core; this is what the first kind have in common.
///
/// A front end that does not put a group on its panel holds one at its defaults and lends
/// it here. That is not a special case: the feed matrix defaults to unity into both the
/// delay and the network, so a front end with no routing row still plays through one chain,
/// and what the network contributes is decided by `late_level`, which is a continuum
/// control and so always on the panel.
pub(crate) struct EngineParams<'a> {
    /// The early stage, which only the Lab has. `None` is a front end with no delay in
    /// front of its tail, and it holds none of these groups rather than holding them at
    /// defaults: a held group's smoothers have to be woken by hand, and a group that is
    /// not there has nothing to wake.
    pub early: Option<EarlyParams<'a>>,
    /// The pitch voices, the tremolo and their cells of the matrix, which only the Lab has.
    /// `None` for the reason `early` is.
    pub inserts: Option<InsertParams<'a>>,
    /// The loop around the late network and the voices into it, which only the Lab has.
    /// `None` for the reason `early` is.
    pub partials: Option<PartialsParams<'a>>,
    pub continuum: &'a ContinuumGroup,
    pub network_shape: &'a NetworkShapeGroup,
    pub late_mix: &'a LateMixGroup,
    pub tail: &'a TailGroup,
    pub late: &'a LateGroup,
    pub monitor: &'a MonitorGroup,
    pub routing: &'a RoutingGroup,
    pub output: &'a OutputGroup,
    pub limiter: &'a LimiterGroup,
    pub gate: &'a GateGroup,
    pub dynamics: &'a DynamicsGroup,
}

/// The early stage's groups: two tap engines, what they share, and the stage around them.
///
/// Two engines with one medium and one sweep between them, as the Mega holds them, and
/// resolved through the same `tap_engine_setting` (`front/README.md`).
pub(crate) struct EarlyParams<'a> {
    pub stage: &'a EarlyGroup,
    pub mix: &'a EarlyMixGroup,
    pub a: &'a TapEngine,
    pub b: &'a TapEngine,
    pub cross_a: &'a TapCross,
    pub cross_b: &'a TapCross,
    pub medium: &'a TapMedium,
    pub sweep: &'a TapSweep,
}

impl EarlyParams<'_> {
    /// Every group in the stage, as `Params`, for walking their parameters.
    #[cfg(test)]
    pub(crate) fn groups(&self) -> [&dyn Params; 8] {
        [
            self.stage,
            self.mix,
            self.a,
            self.b,
            self.cross_a,
            self.cross_b,
            self.medium,
            self.sweep,
        ]
    }
}

/// What the Late stage makes of the partials it holds: the Cascade's loop and the Voicing's
/// voices, without either plugin's rooms (`../../dsp-core/src/instrument/README.md`).
pub(crate) struct PartialsParams<'a> {
    pub lengthen: &'a LengthenGroup,
    pub voices: &'a LateVoicesGroup,
}

impl PartialsParams<'_> {
    /// Both groups, as `Params`, for walking their parameters.
    #[cfg(test)]
    pub(crate) fn groups(&self) -> [&dyn Params; 2] {
        [self.lengthen, self.voices]
    }
}

/// The two inserts, and the nine cells of the matrix that feed or leave them.
pub(crate) struct InsertParams<'a> {
    pub feeds: &'a InsertFeedGroup,
    pub pitch: &'a MicropitchGroup,
    pub tremolo: &'a TremoloGroup,
}

impl InsertParams<'_> {
    /// Every group, as `Params`, for walking their parameters.
    #[cfg(test)]
    pub(crate) fn groups(&self) -> [&dyn Params; 3] {
        [self.feeds, self.pitch, self.tremolo]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::front::lab::BitShopLab;
    use crate::params::{LATE_SIZE_MAX, LATE_SIZE_MIN, POST_LP_MIN_HZ};
    use crate::units::{InputMode, LineCount, Medium, MixTopology};
    use dsp_core::controls::character::Flavour;
    use dsp_core::instrument::engine::POST_LP_MAX_HZ;
    use dsp_core::instrument::engine::{delay_input, reverb_input};

    #[test]
    fn every_menu_choice_survives_the_trip_through_the_core() {
        // The preset table is resolved settings and the menus are this crate's, so every
        // preset click goes core -> menu and every block goes menu -> core. A variant
        // that maps to the wrong one on the way back is silent: the preset loads, the
        // sound is someone else's.
        for mode in [InputMode::Mono, InputMode::Stereo] {
            assert_eq!(InputMode::from_core(mode.to_core()), mode, "{mode:?}");
        }
        for flavour in [
            Flavour::Analog,
            Flavour::Tape,
            Flavour::Digital,
            Flavour::Tube,
            Flavour::SolidState,
        ] {
            assert_eq!(
                Medium::from_core(flavour).to_core(),
                Some(flavour),
                "{flavour:?}"
            );
        }
        for topology in [
            MixTopology::Scatter,
            MixTopology::PingPong,
            MixTopology::TwoRings,
            MixTopology::FourRings,
            MixTopology::EightRings,
        ] {
            assert_eq!(
                MixTopology::from_core(topology.to_core()),
                topology,
                "{topology:?}"
            );
        }
        for lines in [
            LineCount::One,
            LineCount::Two,
            LineCount::Four,
            LineCount::Eight,
            LineCount::Sixteen,
        ] {
            assert_eq!(LineCount::from_count(lines.count()), lines, "{lines:?}");
        }
    }

    /// One block of 64 at 48 kHz, which is what the tests below step by.
    fn one_block_step() -> f32 {
        DENSITY_SLEW_PER_SEC * 64.0 / 48_000.0
    }

    #[test]
    fn density_takes_the_first_block_whole_and_glides_after_it() {
        let mut plugin = BitShopLab::default();
        // Nothing has sounded yet, so the first block takes the parameter as it stands
        // however far that is from the default: a session opening on a dense preset must
        // be dense, not sweep up to it over a second.
        assert_eq!(plugin.state.density_towards(0.9, 64), 0.9);
        // After that it is limited, and limited from where it actually is rather than
        // from where the parameter was.
        let want = 0.9 - one_block_step();
        let got = plugin.state.density_towards(0.2, 64);
        assert!((got - want).abs() < 1e-6, "expected {want}, got {got}");
    }

    #[test]
    fn density_never_moves_faster_than_its_limit_however_far_it_is_asked_to() {
        let mut plugin = BitShopLab::default();
        plugin.state.density_towards(0.0, 64);
        let step = one_block_step();
        let mut previous = 0.0;
        // The whole axis asked for at once, which is what a preset recall does. The
        // guarantee is per block and does not depend on the size of the jump, which is
        // the reason this is a rate limit and not `SmoothingStyle::Linear`, whose step
        // grows with the distance.
        for block in 0..1_200 {
            let now = plugin.state.density_towards(1.0, 64);
            assert!(
                now - previous <= step + 1e-7,
                "block {block} moved {} against a limit of {step}",
                now - previous
            );
            previous = now;
        }
        // And it does arrive: a whole axis at one axis a second is 750 blocks of 64.
        assert!(
            (previous - 1.0).abs() < 1e-6,
            "stopped short, at {previous}"
        );
    }

    #[test]
    fn density_takes_a_block_whole_again_after_a_reset() {
        let mut plugin = BitShopLab::default();
        plugin.state.density_towards(0.0, 64);
        plugin.state.density_towards(1.0, 64);
        assert!(plugin.state.density_now < 1.0, "the glide never started");
        // `reset` means the tank is cleared, so there is nothing for a glide to be heard
        // against and arriving a second late would be the worse of the two.
        plugin.reset();
        assert_eq!(plugin.state.density_towards(1.0, 64), 1.0);
    }

    /// The guard in `process` and the buffers it guards have to agree about the longest
    /// block, and once they did not: three buffers were sized at construction and never
    /// resized, while the guard measured only one of them, so a host negotiating a block
    /// larger than `DEFAULT_MAX_BLOCK` got past the guard and indexed off the end. The
    /// buffers now live in the engine, which sizes all of them together, so what is left
    /// to check here is that the guard asks the engine rather than remembering a number.
    #[test]
    fn the_block_guard_asks_the_engine_how_long_a_block_may_be() {
        let mut plugin = BitShopLab::default();
        assert_eq!(plugin.state.engine.max_block(), DEFAULT_MAX_BLOCK);
        for max_block in [1usize, 64, 512, DEFAULT_MAX_BLOCK, DEFAULT_MAX_BLOCK * 2] {
            plugin.state.engine.prepare(
                48_000.0,
                max_block,
                MAX_DELAY_SECS,
                MAX_PREDELAY_MS * 1e-3,
            );
            assert_eq!(
                plugin.state.engine.max_block(),
                max_block,
                "after preparing for {max_block} the engine reports {}",
                plugin.state.engine.max_block()
            );
        }
    }

    /// The four routing positions the five controls name, as a table.
    ///
    /// The point of the ticket is that series and parallel stop being a mode and become
    /// places you can stand on two continuous controls, so the thing worth pinning is
    /// that each of those places is actually reachable. Series is the one that was not:
    /// while Input -> Reverb was an implicit 1.0, the network heard the dry signal
    /// whatever the send was set to, and no setting put the two halves in a line.
    #[test]
    fn the_feeds_place_the_halves_in_series_or_parallel() {
        // Distinct values, so a swapped argument shows up as the wrong number rather
        // than as the right one by luck.
        let (input, repeats) = (1.0, 0.25);

        // (what it is called, in->delay, in->reverb, delay->reverb,
        //  what the delay hears, what the reverb hears)
        let cases = [
            (
                "parallel, which is what shipped",
                1.0,
                1.0,
                0.0,
                input,
                input,
            ),
            (
                "series: the reverb hears only the repeats",
                1.0,
                0.0,
                1.0,
                input,
                repeats,
            ),
            ("both at once", 1.0, 1.0, 1.0, input, input + repeats),
            ("the reverb alone", 0.0, 1.0, 0.0, 0.0, input),
            ("the delay alone", 1.0, 0.0, 0.0, input, 0.0),
            ("silence, without touching a level", 0.0, 0.0, 0.0, 0.0, 0.0),
        ];

        for (name, to_delay, to_reverb, send, delay_hears, reverb_hears) in cases {
            // Focus at zero, so the delay's own input routing is out of the way and this
            // is only about the feed.
            let (got_l, _) = delay_input(input, input, 0.0, to_delay);
            assert_eq!(got_l, delay_hears, "{name}: the delay was given {got_l}");

            let got = reverb_input(input, repeats, to_reverb, send);
            assert_eq!(got, reverb_hears, "{name}: the reverb was given {got}");
        }
    }

    /// Input -> Delay is a level on the delay's input, whatever the focus is doing.
    ///
    /// Two controls meet at the same sum and the risk is that one quietly rescales the
    /// other: a feed that interacted with focus would make the mono collapse change
    /// level as it swept, which is the bug `delay_input` exists to make impossible to
    /// write by accident.
    #[test]
    fn the_delay_feed_scales_the_focus_mix_without_disturbing_it() {
        for focus in [0.0, 0.25, 0.5, 0.75, 1.0] {
            let (full_l, full_r) = delay_input(0.8, -0.3, focus, 1.0);
            for feed in [0.0, 0.3, 1.0] {
                let (l, r) = delay_input(0.8, -0.3, focus, feed);
                assert!(
                    (l - feed * full_l).abs() < 1e-6 && (r - feed * full_r).abs() < 1e-6,
                    "at focus {focus} and feed {feed} the mix came out ({l}, {r}), not \
                     {feed} times ({full_l}, {full_r})"
                );
            }
        }
    }

    /// Every landmark can actually be reached with the controls the editor offers.
    ///
    /// Seven of the nine could. Hall and Cathedral could not, and nothing noticed: their
    /// centres were fixed when damping was a raw parameter reaching down to 2.5 kHz,
    /// the tone macro then held in-loop damping at or above 7 kHz to stop the throbbing,
    /// and the region table was never moved on. So the region row and the map could name
    /// seven landmarks out of nine, and the Hall and Cathedral presets sat outside the
    /// regions they are named for. See `dsp-core/src/controls/README.md`.
    ///
    /// Reachability is the property that was missing. `--regions` already checks that the
    /// landmarks measure differently from each other, which says nothing about whether
    /// you can get to one.
    #[test]
    fn every_region_is_reachable_with_the_controls() {
        use dsp_core::instrument::regions::{Coord, REGIONS};

        // Coarse on purpose: the question is whether a landmark is inside the controls'
        // reach at all, and the half-widths are far wider than these steps.
        let (nd, ns, nt, np) = (20, 20, 10, 20);
        let closest = |r: &dsp_core::instrument::regions::Region| {
            let mut best = f32::INFINITY;
            for di in 0..=nd {
                for si in 0..=ns {
                    for ti in 0..=nt {
                        for pi in 0..=np {
                            let size = LATE_SIZE_MIN
                                + (LATE_SIZE_MAX - LATE_SIZE_MIN) * si as f32 / ns as f32;
                            // Geometric, because brightness is compared in octaves.
                            let post = POST_LP_MIN_HZ
                                * (POST_LP_MAX_HZ / POST_LP_MIN_HZ).powf(pi as f32 / np as f32);
                            let at = Coord::new(
                                di as f32 / nd as f32,
                                size,
                                dsp_core::Tone::new(ti as f32 / nt as f32).damping_hz(),
                                post,
                            );
                            best = best.min(r.distance(at));
                        }
                    }
                }
            }
            best
        };

        let out: Vec<String> = REGIONS
            .iter()
            .map(|r| (r.name, closest(r)))
            .filter(|(_, d)| *d > 1.0)
            .map(|(name, d)| format!("{name} (closest {d:.3})"))
            .collect();
        assert!(
            out.is_empty(),
            "these landmarks cannot be reached with density, size, tone and the post \
             low-pass, so nothing can ever be notated as being in one: {}",
            out.join(", ")
        );
    }

    /// A jump asks for a post low-pass the parameter can actually hold.
    ///
    /// The core test proves a jump lands dead centre, but it works in hertz and knows
    /// nothing about the control's range. If a landmark's brightness fell outside it the
    /// setter would clamp, the jump would quietly miss, and the region row would disagree
    /// with the button that had just been pressed.
    #[test]
    fn every_region_jump_fits_the_post_lowpass_range() {
        for region in dsp_core::instrument::regions::REGIONS {
            let hz = region.brightness_controls().post_lowpass_hz;
            assert!(
                (POST_LP_MIN_HZ..=POST_LP_MAX_HZ).contains(&hz),
                "{} wants a {hz:.0} Hz post low-pass, outside {POST_LP_MIN_HZ:.0}-{POST_LP_MAX_HZ:.0}",
                region.name
            );
        }
    }
}
