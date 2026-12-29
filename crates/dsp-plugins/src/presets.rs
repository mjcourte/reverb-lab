//! Named starting points, as this plugin's controls.
//!
//! The presets themselves are in [`dsp_core::instrument::presets`], because a preset is a
//! description of the instrument rather than of a control surface. What is here
//! is the other half, the code that writes a preset into the parameters.
//!
//! **Two parameters are deliberately exempt: the two mutes.** They are monitoring rather
//! than sound, and the workflow they exist for is auditioning one half while moving
//! through presets, which a preset that cleared them would break on every click. The risk
//! the rule guards against is a preset that sounds wrong for an invisible reason, and these
//! two are not invisible: the editor lights them, and leaving a preset silent is a state
//! the user can see they caused. If that ever stops being true, the exemption is the thing
//! to revisit.

use dsp_core::controls::delay::DelaySetting;
use dsp_core::instrument::presets as core;
use dsp_core::Settings;
use nice_plug::prelude::*;

use crate::engine::{EarlyParams, InsertParams};
use crate::params::taps::sweep_ceiling_ms;
use crate::units::{Medium, HALF_TURN_DEGREES};
use crate::{
    ContinuumGroup, DynamicsGroup, GateGroup, InputMode, LateGroup, LateMixGroup, LimiterGroup,
    LineCount, MixTopology, NetworkShapeGroup, OutputGroup, OutputMode, RoutingGroup, TailGroup,
};
use crate::{TapCross, TapEngine};

/// One parameter written as a complete gesture, which is what a host expects: a preset
/// recall is an edit, and an edit the host did not see begin and end is one it cannot
/// record or undo.
macro_rules! set {
    ($setter:expr, $param:expr, $value:expr) => {{
        $setter.begin_set_parameter($param);
        $setter.set_parameter($param, $value);
        $setter.end_set_parameter($param);
    }};
}

/// A named preset.
#[derive(Clone, Debug)]
pub struct Preset {
    pub name: &'static str,
    pub note: &'static str,
    pub settings: Settings,
}

impl Preset {
    // One writer per parameter group, and a front end calls the writers for the groups it
    // registers and no others.
    //
    // Every parameter in a group it does call is written, not only the ones that differ,
    // for the reason the core table is complete: a preset that set some controls would
    // leave the rest wherever the last one put them.
    //
    // Split per group because a front end may only write what the host knows about.
    // `GuiContext::raw_set_parameter_normalized` matches the pointer against the
    // registered set, and its `None` arm is a debug assertion with no write behind it, so
    // a write to a group a front end holds reaches nothing: the preset loads as a patch
    // nobody chose. Holding a group it does not draw is how the engine-backed front ends
    // keep one chain without one panel (ADR-0053). There is no writer here for a group
    // that no front end registers, so the omission cannot be made by forgetting.

    /// The early stage: both engines, what they share, and the stage around them.
    ///
    /// One writer for all of it, because no front end holds part of the stage: the Lab
    /// draws every group in it and the Reverb holds none. The medium and the sweep are one
    /// across both engines and are written from A; a preset that gives B another says
    /// something this panel cannot, and `every_lab_preset_survives_the_trip_through_the_panel`
    /// is what notices.
    pub(crate) fn apply_early(&self, e: &EarlyParams, setter: &ParamSetter) {
        let s = &self.settings;
        set!(setter, &e.stage.delay_input_focus, s.delay_input_focus);
        set!(setter, &e.mix.delay_level, s.levels.delay_level);
        set!(setter, &e.mix.delay_send, s.levels.send);
        set!(setter, &e.mix.level_a, s.levels.early_a);
        set!(setter, &e.mix.level_b, s.levels.early_b);

        write_engine(e.a, e.cross_a, &s.early[0], setter);
        write_engine(e.b, e.cross_b, &s.early[1], setter);

        let a = &s.early[0];
        set!(setter, &e.medium.device, Medium::from_core(a.flavour));
        set!(setter, &e.medium.character, a.character);
        // Depth is a fraction of the widest sweep the time allows, so it is divided by the
        // same ceiling the resolve multiplies it by.
        let ceiling = sweep_ceiling_ms(a.time_ms.0);
        let depth = if ceiling > 0.0 {
            a.mod_depth_ms / ceiling
        } else {
            0.0
        };
        set!(setter, &e.sweep.mod_depth, depth);
        set!(setter, &e.sweep.mod_rate, a.mod_rate_hz);
        set!(setter, &e.sweep.mod_shape, a.mod_shape_axis);
        set!(setter, &e.sweep.mod_skew, a.mod_skew);
        set!(setter, &e.sweep.mod_bias, a.mod_bias);
        set!(setter, &e.sweep.mod_jitter, a.mod_jitter);
    }

    /// The controls that walk the delay-to-cloud axis.
    pub fn apply_continuum(&self, g: &ContinuumGroup, setter: &ParamSetter) {
        let s = &self.settings;
        set!(setter, &g.late_density, s.density);
        set!(setter, &g.late_lines, LineCount::from_count(s.lines));
        set!(setter, &g.late_decay, s.decay_secs);
        set!(setter, &g.late_size, s.size);
        set!(setter, &g.late_tone, s.tone);
        set!(setter, &g.late_low_decay, s.low_decay);
        set!(setter, &g.late_high_decay, s.high_decay);
    }

    /// How much of the tail reaches the output, which only a front end that draws it may
    /// be given.
    ///
    /// Separate from `apply_continuum` for the same reason `apply_limiter` is separate
    /// from `apply_output`: the Reverb holds this group rather than nesting it, and
    /// writing a held parameter through the setter is not a no-op.
    pub fn apply_late_mix(&self, g: &LateMixGroup, setter: &ParamSetter) {
        set!(setter, &g.late_level, self.settings.levels.late_level);
    }

    /// The network's own detail, which only the Reverb front end shows.
    /// Where the tail starts, where it is fed, and whether it moves.
    pub fn apply_tail(&self, g: &TailGroup, setter: &ParamSetter) {
        let s = &self.settings;
        set!(setter, &g.late_predelay, s.predelay_ms);
        set!(setter, &g.late_mod_depth, s.late_mod_depth);
        set!(setter, &g.late_mod_rate, s.late_mod_rate);
        set!(setter, &g.late_mod_shape, s.late_mod_shape);
        set!(setter, &g.late_mod_skew, s.late_mod_skew);
        set!(setter, &g.late_mod_bias, s.late_mod_bias);
        set!(setter, &g.late_mod_jitter, s.late_mod_jitter);
    }

    /// The network interior, which only the Reverb front end shows.
    pub fn apply_late(&self, g: &LateGroup, setter: &ParamSetter) {
        let s = &self.settings;
        set!(setter, &g.late_freeze, s.freeze);
        set!(setter, &g.late_matrix_depth, s.matrix_depth);
        set!(setter, &g.late_matrix_rate, s.matrix_rate);
        set!(setter, &g.late_matrix_shape, s.matrix_shape);
        set!(setter, &g.late_matrix_skew, s.matrix_skew);
        set!(setter, &g.late_matrix_bias, s.matrix_bias);
        set!(setter, &g.late_matrix_jitter, s.matrix_jitter);
        set!(setter, &g.late_dist_depth, s.dist_depth);
        set!(setter, &g.late_dist_rate, s.dist_rate);
        set!(setter, &g.late_dist_shape, s.dist_shape);
        set!(setter, &g.late_dist_skew, s.dist_skew);
        set!(setter, &g.late_dist_bias, s.dist_bias);
        set!(setter, &g.late_dist_jitter, s.dist_jitter);
        set!(setter, &g.late_width, s.width);
    }

    /// The network's shape, which only the Lab shows. The Reverb holds this group, so a
    /// preset still carries these four even where no control reaches them.
    pub fn apply_network_shape(&self, g: &NetworkShapeGroup, setter: &ParamSetter) {
        let s = &self.settings;
        set!(setter, &g.late_topology, MixTopology::from_core(s.topology));
        set!(setter, &g.late_input_focus, s.late_input_focus);
        set!(setter, &g.late_ring_amount, s.ring_amount);
        set!(setter, &g.late_group_separation, s.group_separation);
    }

    /// The cells of the feed matrix that leave the input, short of the inserts' own.
    pub fn apply_routing(&self, g: &RoutingGroup, setter: &ParamSetter) {
        let s = &self.settings;

        set!(setter, &g.input_to_delay, s.levels.input_to_delay);
        set!(setter, &g.input_to_reverb, s.levels.input_to_reverb);

        set!(setter, &g.input_to_out, s.levels.input_to_out);
    }

    /// The two inserts and the cells of the matrix that feed or leave them.
    ///
    /// The tremolo's sync is written off and its division back to the default, for the
    /// reason `write_engine` gives for a delay's.
    pub(crate) fn apply_inserts(&self, i: &InsertParams, setter: &ParamSetter) {
        let l = &self.settings.levels;
        set!(setter, &i.feeds.input_to_pitch, l.input_to_pitch);
        set!(setter, &i.feeds.pitch_to_delay, l.pitch_to_delay);
        set!(setter, &i.feeds.pitch_to_reverb, l.pitch_to_reverb);
        set!(setter, &i.feeds.pitch_to_trem, l.pitch_to_trem);
        set!(setter, &i.feeds.pitch_level, l.pitch_level);
        set!(setter, &i.feeds.input_to_trem, l.input_to_trem);
        set!(setter, &i.feeds.delay_to_trem, l.delay_to_trem);
        set!(setter, &i.feeds.late_to_trem, l.late_to_trem);
        set!(setter, &i.feeds.trem_level, l.trem_level);

        let (g, s) = (i.pitch, &self.settings.pitch);
        set!(setter, &g.cents_1, s.cents[0]);
        set!(setter, &g.cents_2, s.cents[1]);
        set!(setter, &g.delay_1, s.delay_ms[0]);
        set!(setter, &g.delay_2, s.delay_ms[1]);
        set!(setter, &g.level_1, s.level[0]);
        set!(setter, &g.level_2, s.level[1]);
        set!(setter, &g.pan_1, s.pan[0]);
        set!(setter, &g.pan_2, s.pan[1]);
        set!(setter, &g.mod_depth, s.mod_depth);
        set!(setter, &g.mod_rate, s.mod_rate_hz);
        set!(setter, &g.mod_shape, s.mod_shape);
        set!(setter, &g.mod_skew, s.mod_skew);
        set!(setter, &g.mod_bias, s.mod_bias);
        set!(setter, &g.mod_jitter, s.mod_jitter);

        let (g, s) = (i.tremolo, &self.settings.tremolo);
        set!(setter, &g.rate, s.rate_hz);
        set!(setter, &g.sync, false);
        set!(setter, &g.rate_div, g.rate_div.default_plain_value());
        set!(setter, &g.depth, s.depth);
        set!(
            setter,
            &g.stereo_phase,
            s.stereo_turns * 2.0 * HALF_TURN_DEGREES
        );
        set!(
            setter,
            &g.band_phase,
            s.band_turns * 2.0 * HALF_TURN_DEGREES
        );
        set!(setter, &g.crossover, s.crossover_hz);
        set!(setter, &g.shape, s.shape);
        set!(setter, &g.skew, s.skew);
        set!(setter, &g.bias, s.bias);
        set!(setter, &g.jitter, s.jitter);
    }

    /// The output stage, which a preset would otherwise leave at whatever the last one
    /// set: a preset carries every parameter or it is a preset that sounds different
    /// depending on what you tried before it.
    ///
    /// On a send, Mix and the level are the send's and are left alone (`OutputMode`).
    pub fn apply_output(&self, g: &OutputGroup, mode: &OutputMode, setter: &ParamSetter) {
        self.apply_output_but_gain(g, mode, setter);
        if !mode.is_send() {
            set!(setter, &g.output_gain, self.settings.levels.output_gain);
        }
    }

    /// The output stage short of Out Gain, for a preset whose home leaves the player's level
    /// where the player put it, as the Mega's do. Written as 1.0 it would not stay 1.0:
    /// the gain range is skewed, so the host's trip through the normalized value lands one
    /// step under, and the preset would no longer play as it does at home (ADR-0077).
    pub fn apply_output_but_gain(&self, g: &OutputGroup, mode: &OutputMode, setter: &ParamSetter) {
        let s = &self.settings;
        set!(setter, &g.channel_mode, InputMode::from_core(s.channels));
        set!(setter, &g.post_highpass, s.post_hp_hz);
        set!(setter, &g.post_lowpass, s.post_lp_hz);
        if !mode.is_send() {
            set!(setter, &g.mix, s.levels.mix);
        }
    }

    /// The output limiter's ceiling, which only a front end that draws it may be given.
    ///
    /// Separate from `apply_output` because the Reverb holds `LimiterGroup` rather than
    /// nesting it, and writing a held parameter through the setter is not a no-op.
    pub fn apply_limiter(&self, g: &LimiterGroup, setter: &ParamSetter) {
        set!(setter, &g.output_ceiling, self.settings.ceiling_db);
    }

    /// The gate and expander.
    pub fn apply_gate(&self, g: &GateGroup, setter: &ParamSetter) {
        let s = &self.settings;
        set!(setter, &g.gate_threshold, s.gate.threshold_db);
        set!(setter, &g.gate_range, s.gate.range_db);
        set!(setter, &g.gate_ratio, s.gate.ratio);
        set!(setter, &g.gate_attack, s.gate.attack_ms);
        set!(setter, &g.gate_hold, s.gate.hold_ms);
        set!(setter, &g.gate_release, s.gate.release_ms);
    }

    /// The detector, which keys on the input and acts on the whole wet.
    pub fn apply_dynamics(&self, g: &DynamicsGroup, setter: &ParamSetter) {
        let s = &self.settings;
        set!(setter, &g.duck_amount, s.duck.amount_db);
        set!(setter, &g.duck_threshold, s.duck.threshold_db);
        set!(setter, &g.duck_release, s.duck.release_ms);
        set!(setter, &g.swell, s.duck.swell);
    }
}

/// One engine's controls, from the delay setting a preset gives it: the inverse of
/// `tap_engine_setting`, for the settings a tap engine can express.
///
/// A tap past `tap_count` is written silent and sending nothing, because the resolve counts
/// live taps from the levels and sends rather than reading a count. Sync is written off,
/// since a resolved time carries no division, and the division is put back to its default
/// so a preset loads the same whatever was there before.
fn write_engine(e: &TapEngine, cross: &TapCross, d: &DelaySetting, setter: &ParamSetter) {
    set!(setter, &e.time, d.time_ms.0);
    set!(setter, &e.sync, false);
    set!(setter, &e.div, e.div.default_plain_value());
    set!(setter, &e.offset, d.offset.0);
    set!(setter, &e.feedback, d.feedback.0);
    set!(setter, &e.damping, d.damping_hz);
    set!(setter, &e.diffusion, d.diffusion);
    set!(setter, &e.tap_spread, d.tap_spread);
    for (i, ((spacing, level, pan, send, depth, phase), x)) in
        e.taps().into_iter().zip(cross.sends()).enumerate()
    {
        let t = d.taps[i];
        let live = i < d.tap_count;
        set!(setter, spacing, t.spacing);
        set!(setter, level, if live { t.gain } else { 0.0 });
        set!(setter, pan, t.pan);
        set!(setter, send, if live { t.send } else { 0.0 });
        set!(setter, depth, t.depth_scale);
        set!(setter, phase, t.phase_turns);
        set!(setter, x, if live { t.cross } else { 0.0 });
    }
}

/// Both engine-backed front ends' presets, in the core's order.
///
/// A panel is handed its own list, so the only thing that wants the pair at once is the
/// test asking whether the shared resolve handles every preset that reaches it.
#[cfg(test)]
pub fn all() -> Vec<Preset> {
    dressed(core::all())
}

/// The Lab's own: the whole chain, inserts and all.
pub fn lab() -> Vec<Preset> {
    dressed(core::lab())
}

/// The Reverb's own: the network with nothing in front of it.
pub fn reverb() -> Vec<Preset> {
    dressed(core::reverb())
}

/// A core preset as this crate's menus carry it.
fn dressed(presets: Vec<core::Preset>) -> Vec<Preset> {
    presets
        .into_iter()
        .map(|preset| Preset {
            name: preset.name,
            note: preset.note,
            settings: preset.settings,
        })
        .collect()
}

/// A `ParamSetter` with nothing behind it, so a test can call a real `apply`.
///
/// `apply` is the half of a preset that decides *which* controls it touches, and until
/// this nothing could see that list: a test that re-declares the writes by hand proves its
/// own table and not the code, which is how three front ends came to state a rate in hertz
/// and leave Sync alone. The write lands on the parameter as a host's would, and the
/// parameter's own `name()` goes on the list, keyed on the parameter for the reason
/// `every_parameter_explains_itself` is (ADR-0018): it is the only thing that knows, so a
/// gap is a failing test rather than an omission nobody sees.
#[cfg(test)]
#[derive(Default)]
#[allow(clippy::disallowed_types, reason = "a test's own list")]
pub(crate) struct Recorder {
    touched: std::sync::Mutex<Vec<String>>,
}

#[cfg(test)]
impl Recorder {
    /// Every control this preset wrote, in the order it wrote them.
    pub(crate) fn touched(&self) -> Vec<String> {
        self.touched.lock().unwrap().clone()
    }

    /// Whether a named control was written at all.
    pub(crate) fn wrote(&self, name: &str) -> bool {
        self.touched().iter().any(|n| n == name)
    }
}

#[cfg(test)]
impl GuiContextInner for Recorder {
    fn plugin_api(&self) -> PluginApi {
        PluginApi::Standalone
    }

    /// The gesture a host sees begin is the gesture that names the control, so the list is
    /// built here and the value arrives next.
    unsafe fn raw_begin_set_parameter(&self, param: ParamPtr) {
        let name = unsafe { param.name() }.to_owned();
        self.touched.lock().unwrap().push(name);
    }

    unsafe fn raw_set_parameter_normalized(&self, param: ParamPtr, normalized: f32) {
        unsafe { param._internal_set_normalized_value(normalized) };
    }

    unsafe fn raw_end_set_parameter(&self, _param: ParamPtr) {}

    fn get_state(&self) -> PluginState {
        unimplemented!("a preset recall asks the host for nothing")
    }

    fn set_state(&self, _state: PluginState) {
        unimplemented!("a preset recall asks the host for nothing")
    }

    fn request_restart(&self) {}
}

/// Which of a send's controls a preset load wrote while the plugin was on a send, by name.
///
/// Puts the plugin on a send first, through a recorder of its own, so the list is only the
/// load's.
#[cfg(test)]
pub(crate) fn sent_and_written(
    mode: &OutputMode,
    targets: &crate::params::SendTargets<'_>,
    load: impl Fn(&ParamSetter),
) -> Vec<String> {
    mode.enter_send(targets, &ParamSetter::new(&Recorder::default()));
    let recorder = Recorder::default();
    load(&ParamSetter::new(&recorder));
    let held: Vec<&str> = [targets.mix, Some(targets.gain), targets.dry]
        .into_iter()
        .flatten()
        .map(|p| p.name())
        .collect();
    recorder
        .touched()
        .into_iter()
        .filter(|name| held.contains(&name.as_str()))
        .collect()
}

/// Every control no preset in a list ever moves off its default, by name.
///
/// The stronger half of a pair. Each front end's
/// `every_control_is_either_a_presets_business_or_declared_exempt` asks whether `apply`
/// *wrote* a control, which a table that states every field satisfies by writing the
/// default back. This asks whether the list ever puts a control somewhere else, because a
/// control nothing demonstrates is a control nobody finds, and a menu is the only
/// documentation of the parameter space that a player reads.
///
/// Asked of `param_map` rather than of a struct of settings, so there is no written list to
/// keep in step: a control added later is reported here until some preset uses it or its
/// own front end declares it exempt. A caller holds the exemptions, each being a fact about
/// that panel.
#[cfg(test)]
pub(crate) fn controls_no_preset_moves<P: Params>(
    params: &P,
    count: usize,
    apply: impl Fn(usize, &ParamSetter),
) -> Vec<String> {
    let recorder = Recorder::default();
    let setter = ParamSetter::new(&recorder);
    let mut moved = vec![false; params.param_map().len()];

    for index in 0..count {
        apply(index, &setter);
        for (slot, (_, ptr, _)) in moved.iter_mut().zip(params.param_map()) {
            // Safe: the parameter set outlives this call, which is the requirement.
            unsafe {
                if (ptr.unmodulated_normalized_value() - ptr.default_normalized_value()).abs()
                    > 1e-6
                {
                    *slot = true;
                }
            }
        }
    }

    params
        .param_map()
        .into_iter()
        .zip(moved)
        .filter(|(_, moved)| !moved)
        // Safe: as above.
        .map(|((_, ptr, _), _)| unsafe { ptr.name() }.to_owned())
        .collect()
}

/// Samples a block in the comparison below. Any size would do; one size is what lets the
/// two plugins be handed the same blocks.
#[cfg(test)]
pub(crate) const COMPARE_BLOCK: usize = 256;

/// A rig of `P` with a preset loaded through `load` and every smoother arrived.
#[cfg(test)]
pub(crate) fn loaded<P: Plugin + Default>(
    load: impl FnOnce(&mut P, &ParamSetter),
) -> crate::headless::Rig<P> {
    let mut rig = crate::headless::Rig::<P>::new(48_000.0, COMPARE_BLOCK);
    load(rig.plugin(), &ParamSetter::new(&Recorder::default()));
    rig.arrive();
    rig
}

/// Two seconds of one burst through a preset's home and through a plugin that contains it,
/// and what is wrong.
///
/// The condition for a promotion (ADR-0077): the preset is loaded into both real plugins
/// through their own writers, the same signal is played through both, and the outputs
/// have to agree to the bit, tail included. The containing plugin as it opens plays beside
/// them, so a load that wrote nothing cannot pass as a match.
#[cfg(test)]
pub(crate) fn plays_the_same<H: Plugin + Default, C: Plugin + Default>(
    name: &str,
    mut home: crate::headless::Rig<H>,
    mut there: crate::headless::Rig<C>,
) -> Option<String> {
    let mut untouched = crate::headless::Rig::<C>::new(48_000.0, COMPARE_BLOCK);
    let (mut worst, mut peak, mut moved) = (0.0f32, 0.0f32, 0.0f32);
    let mut seed = 0x2545_f491u32;
    // A quarter second of signal, then the tail.
    for block in 0..(96_000 / COMPARE_BLOCK) {
        let (mut l, mut r) = ([0.0f32; COMPARE_BLOCK], [0.0f32; COMPARE_BLOCK]);
        for k in 0..COMPARE_BLOCK {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let noise = (seed >> 8) as f32 / (1u32 << 24) as f32 - 0.5;
            let t = (block * COMPARE_BLOCK + k) as f32 / 48_000.0;
            let on = if t < 0.25 { 1.0 } else { 0.0 };
            l[k] = on * (0.3 * (std::f32::consts::TAU * 330.0 * t).sin() + 0.1 * noise);
            r[k] = on * (0.3 * (std::f32::consts::TAU * 440.0 * t).sin() - 0.1 * noise);
        }
        let (hl, hr) = home.process(&l, &r);
        let theirs: Vec<f32> = hl.iter().chain(hr).copied().collect();
        let (ul, ur) = untouched.process(&l, &r);
        let opened: Vec<f32> = ul.iter().chain(ur).copied().collect();
        let (cl, cr) = there.process(&l, &r);
        for ((a, b), o) in theirs.iter().zip(cl.iter().chain(cr)).zip(&opened) {
            worst = worst.max((a - b).abs());
            peak = peak.max(a.abs());
            moved = moved.max((b - o).abs());
        }
    }
    if peak < 1e-3 {
        Some(format!("{name}: silent at home, so nothing was compared"))
    } else if moved < 1e-3 {
        Some(format!(
            "{name}: plays as the plugin opens, so the load wrote nothing"
        ))
    } else if worst > 0.0 {
        Some(format!(
            "{name}: differs by {worst:.3e} against a peak of {peak:.3}"
        ))
    } else {
        None
    }
}
