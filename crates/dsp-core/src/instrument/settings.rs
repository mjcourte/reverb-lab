//! One resolved description of the instrument, which is what a preset is.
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

use crate::controls::character::{Flavour, ValveKind};
use crate::controls::delay::DelaySetting;
use crate::instrument::engine::{Engine, GateAt, Levels, Routing};
use crate::{DensitySpine, LfoShape, Tone, Topology};

/// The tremolo's numbers, which say nothing about where it sits or whether it is heard.
///
/// The feeds in [`Levels`] decide that: `input_to_trem` is whether it is fed at all, and
/// `trem_level` with the two sends is where what it produces goes. So a preset can carry a
/// shape it does not use, and the shape is one question and the routing another.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TremSettings {
    pub rate_hz: f32,
    /// How far the gain falls at the bottom of the cycle, 0 to 1.
    pub depth: f32,
    /// Phase offset of the right channel, in turns. Half a turn is an auto-pan.
    pub stereo_phase: f32,
    pub shape: LfoShape,
}

impl Default for TremSettings {
    fn default() -> Self {
        // As with the gate below: the values a tremolo would want if it were switched on,
        // so a preset that turns it on does not also have to supply four numbers. A depth
        // short of full, because full depth reaches silence and that is an effect rather
        // than a default.
        Self {
            rate_hz: 4.0,
            depth: 0.6,
            stereo_phase: 0.0,
            shape: LfoShape::Sine,
        }
    }
}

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
        // Not neutral values but the ones a gate would want if it were switched on: a
        // preset that turns it on should not also have to supply six numbers to make it
        // do anything.
        Self {
            threshold_db: -40.0,
            range_db: 40.0,
            ratio: 20.0,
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
    /// Left and right delay time in milliseconds, after range and tempo are resolved.
    pub delay_ms: (f32, f32),
    /// Output-tap offsets, as a fraction of each side's own time. A fraction rather than
    /// milliseconds so that a synced delay's offset stays swing rather than drifting
    /// against the tempo.
    pub delay_offset: (f32, f32),
    pub feedback: (f32, f32),
    pub crossfeed: f32,
    pub delay_damping_hz: f32,
    pub character: f32,
    pub flavour: Flavour,
    pub character_in_loop: bool,
    pub delay_input_focus: f32,
    /// How many output pickups the delay has, tap zero included.
    pub taps: usize,
    /// Where the pickups sit, as a fraction of the base time, signed: forwards they fill
    /// the time after the first repeat, backwards the time before it
    /// (`../primitives/multitap/README.md`).
    pub tap_spacing: f32,
    /// How far each pickup falls below the one before it.
    pub tap_decay_db: f32,
    /// How much of the pattern's image is the taps' own, rather than the input's.
    pub tap_spread: f32,

    /// Modulation depth in milliseconds, after the range has scaled it. The character's
    /// own wow and flutter is added to this rather than replacing it.
    pub mod_depth_ms: f32,
    pub mod_rate_hz: f32,
    /// Where the sweep sits on the shape axis: -1 triangle, 0 sine, +1 square.
    ///
    /// An axis rather than a named landmark, as the late sweep's shape is and as every
    /// front end's own shape knob is: the landmark route reached the same oscillator but
    /// `DelaySetting::apply_to` writes the axis after it, so a `Settings` that named a
    /// square and left the axis alone was heard as a sine.
    pub mod_shape_axis: f32,
    /// How asymmetric the sweep is: the vintage chorus shapes are a sine that rises and
    /// falls at different rates.
    pub mod_skew: f32,
    pub mod_stereo_phase_turns: f32,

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
    pub late_mod_depth: f32,
    pub late_mod_rate: f32,
    pub matrix_depth: f32,
    pub matrix_rate: f32,
    /// How far the injection pattern sweeps toward focused, and how fast.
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
    pub width: f32,
    pub ring_amount: f32,
    pub group_separation: f32,
    /// Which amplifier the tank's two stages are, since they are stages of one amp.
    pub tank_amp: ValveKind,
    /// How hard the reverb circuit is run. Drives the stage ahead of the network and the
    /// one behind it together: one gain control raises the whole circuit (`README.md`).
    pub tank_drive: f32,

    // ---- the shared output stage ----
    pub micropitch_cents: f32,
    pub micropitch_mix: f32,
    pub post_hp_hz: f32,
    pub post_lp_hz: f32,
    pub gate_at: GateAt,
    pub gate: GateSettings,
    pub trem: TremSettings,
    pub duck: DuckSettings,
    pub ceiling_db: f32,

    /// The five controls that place the halves, plus mix and output gain.
    pub levels: Levels,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            channels: Channels::MonoToStereo,
            delay_ms: (250.0, 375.0),
            delay_offset: (0.0, 0.0),
            feedback: (0.0, 0.0),
            crossfeed: 0.0,
            delay_damping_hz: 8_000.0,
            character: 0.0,
            flavour: Flavour::Tape,
            character_in_loop: true,
            delay_input_focus: 0.0,
            // One tap is the delay as it was before taps existed, which is what a
            // setting that says nothing about the pattern should mean.
            taps: 1,
            tap_spacing: 1.0,
            tap_decay_db: 3.0,
            tap_spread: 0.0,
            mod_depth_ms: 0.0,
            mod_rate_hz: 0.3,
            mod_shape_axis: 0.0,
            mod_skew: 0.0,
            mod_stereo_phase_turns: 0.25,
            predelay_ms: 20.0,
            density: 1.0,
            lines: 16,
            topology: Topology::Scatter,
            late_input_focus: 0.0,
            decay_secs: 1.8,
            size: 1.0,
            freeze: false,
            tone: 0.5,
            late_mod_depth: 0.15,
            late_mod_rate: 0.7,
            matrix_depth: 0.25,
            dist_depth: 0.0,
            dist_rate: 0.3,
            late_mod_shape: 0.0,
            late_mod_skew: 0.0,
            late_mod_bias: 0.0,
            late_mod_jitter: 0.0,
            matrix_rate: 0.11,
            width: 1.0,
            ring_amount: 1.0,
            group_separation: 0.0,
            tank_amp: ValveKind::Tube,
            tank_drive: 0.0,
            micropitch_cents: 9.0,
            micropitch_mix: 0.0,
            post_hp_hz: crate::instrument::engine::POST_HP_MIN_HZ,
            post_lp_hz: crate::instrument::engine::POST_LP_MAX_HZ,
            gate_at: GateAt::Off,
            gate: GateSettings::default(),
            trem: TremSettings::default(),
            duck: DuckSettings::default(),
            // A little under unity, where the limiter earns its place without being
            // heard: at exactly 0 dB a true-peak overshoot leaves the plugin.
            ceiling_db: -0.3,
            // The plugin's own starting point, which is also every preset's: dry-leaning,
            // the delay silent and the network up, so a preset that writes nothing about
            // the halves still arrives as a reverb rather than as a delay.
            levels: Levels {
                input_to_delay: 1.0,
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

        // The whole delay stage, through the one implementation of it. Character, taps and
        // the modulation sum live in `DelaySetting::apply_to` rather than here, because the
        // Delay plugin is a chain over `StereoDelay` with no engine under it and needs the
        // same mapping — two copies of what a delay time means is the drift `README.md` is
        // about. Isolation is resolved on this side: a delay has no opinion about channel
        // modes, so it is told a crossfeed rather than a mode.
        DelaySetting {
            time_ms: self.delay_ms,
            offset: self.delay_offset,
            feedback: self.feedback,
            crossfeed: if isolate {
                (0.0, 0.0)
            } else {
                // The instrument keeps one cross-feed: an asymmetric pair is a control the
                // Dual Delay offers and `Settings` has never had an axis for
                // (`../effects/stereo_delay/README.md`).
                (self.crossfeed, self.crossfeed)
            },
            damping_hz: self.delay_damping_hz,
            flavour: self.flavour,
            character: self.character,
            character_in_loop: self.character_in_loop,
            tap_spread: self.tap_spread,
            mod_depth_ms: self.mod_depth_ms,
            mod_rate_hz: self.mod_rate_hz,
            // Both, agreeing: the landmark is what the named route takes and the axis is the
            // finer statement of the same thing, which `apply_to` writes last.
            mod_shape: LfoShape::nearest(self.mod_shape_axis),
            mod_shape_axis: self.mod_shape_axis,
            mod_skew: self.mod_skew,
            mod_stereo_phase_turns: self.mod_stereo_phase_turns,
            ..DelaySetting::default()
        }
        .with_tap_spine(self.taps, self.tap_spacing, self.tap_decay_db)
        .apply_to(engine.delay_mut());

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
        Tone::new(self.tone).apply_to(engine.late_mut());
        let mut density = DensitySpine::new(self.density);
        density.set_max_lines(self.lines);
        density.apply_to(engine.late_mut());
        {
            let late = engine.late_mut();
            late.set_pan_spread(self.width);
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

        engine
            .micropitch_mut()
            .set_detune_cents(self.micropitch_cents);
        engine.micropitch_mut().set_mix(self.micropitch_mix);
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
        let trem = engine.tremolo_mut();
        trem.set_rate(self.trem.rate_hz);
        trem.set_depth(self.trem.depth);
        trem.set_stereo_phase(self.trem.stereo_phase);
        trem.set_shape(self.trem.shape);

        engine.set_levels(self.levels);

        Routing {
            mono_in: !self.channels.stereo_in(),
            mono_out: self.channels.mono_out(),
            gate_at: self.gate_at,
            input_focus: self.delay_input_focus,
            predelay_ms: self.predelay_ms,
            post_hp_hz: self.post_hp_hz,
            post_lp_hz: self.post_lp_hz,
        }
    }
}
