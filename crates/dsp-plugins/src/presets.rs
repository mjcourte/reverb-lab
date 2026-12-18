//! Named starting points, as this plugin's controls.
//!
//! The presets themselves are in [`dsp_core::instrument::presets`], because a preset is a
//! description of the instrument rather than of a control surface. What is here
//! is the other half: the handful of facts a resolved preset cannot carry, and the code
//! that writes a preset into the parameters.
//!
//! **Two parameters are deliberately exempt: the two mutes.** They are monitoring rather
//! than sound, and the workflow they exist for is auditioning one half while moving
//! through presets, which a preset that cleared them would break on every click. The risk
//! the rule guards against is a preset that sounds wrong for an invisible reason, and these
//! two are not invisible: the editor lights them, and leaving a preset silent is a state
//! the user can see they caused. If that ever stops being true, the exemption is the thing
//! to revisit.
//!
use dsp_core::instrument::presets as core;
use dsp_core::instrument::presets::PresetId;
use dsp_core::Settings;
use nice_plug::prelude::*;

use crate::{
    delay_norm_from_ms, ContinuumGroup, Device, DynamicsGroup, EarlyGroup, EarlyMixGroup,
    GateGroup, InputMode, LateGroup, LateMixGroup, LimiterGroup, LineCount, MixTopology,
    NetworkShapeGroup, OutputGroup, RoutingGroup, TailGroup, TempoDivision, MAX_MOD_DEPTH_MS,
};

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

/// What resolving a preset throws away.
///
/// Several ranges can express 320 ms, and nothing in a figure says whether 250 ms was
/// meant as a number or as a beat, so a resolved preset cannot be inverted back into the
/// controls that would produce it. These are the choices that have to be stated
/// separately for the write-back to land where the preset's author meant it to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Surface {
    pub sync: bool,
    pub div_l: TempoDivision,
    pub div_r: TempoDivision,
    /// The right delay time follows the left.
    pub link: bool,
    /// The right feedback follows the left.
    pub fb_link: bool,
}

impl Default for Surface {
    fn default() -> Self {
        Self {
            sync: false,
            div_l: TempoDivision::Eighth,
            div_r: TempoDivision::QuarterDotted,
            link: false,
            fb_link: true,
        }
    }
}

impl Surface {
    /// The controls a preset was written in, keyed on its permanent id.
    ///
    /// Not a field of the core table, because a link flag is not a fact about the sound: a
    /// preset whose two sides happen to hold the same delay says nothing to the engine by
    /// sitting there, and `dsp-core` has no business knowing what a tempo division is.
    /// See `dsp-core/src/instrument/README.md`.
    ///
    /// **Exhaustive, and keyed on [`PresetId`] rather than on the display name.** It was a
    /// match on `name` with a `_` arm, which meant a preset renamed in the core silently
    /// arrived with the default link flags. Wrong controls, no failure anywhere. Ten of
    /// the twenty-two depended on that match. Keying on the id makes a rewording harmless
    /// and, because there is no catch-all, makes adding a preset a compile error here until
    /// somebody decides what it should look like (ADR-0053).
    ///
    fn for_id(id: PresetId) -> Self {
        use PresetId::*;
        match id {
            // Written in the defaults. Listed rather than left to a catch-all, so that a
            // preset added to the core arrives here as a compile error and not as a guess.
            Ambience | Room | Chamber | Plate | Hall | Cathedral | Cloud | Undertow
            | Glassworks | Driftwood | Nebula | EventHorizon | Keyhole => Self::default(),
            // The Lab's own, where the two sides hold different delays. The feedbacks
            // disagree, which is what keeps the sides from decaying as one voice, so the
            // link has to be off for the panel to show what is there.
            Shatter | Cascade | GravityWell | BreathingRoom | TapeCathedral => Self {
                fb_link: false,
                ..Self::default()
            },
            // One time on both sides, the shuffle being the right pickup's offset rather
            // than a second time, so the link states what is there.
            Lilt => Self {
                link: true,
                fb_link: false,
                ..Self::default()
            },
            // No delay in them at all: a tail, a gate, a ring or a ceiling, and nothing
            // for a link to describe. Gated Plate is the Reverb's and the rest are the
            // Lab's, which is a fact about the menus rather than about the surface.
            GatedPlate | Threshold | Carousel | Pressure => Self::default(),
        }
    }
}

/// A named preset, with the controls it was written in.
#[derive(Clone, Debug)]
pub struct Preset {
    pub name: &'static str,
    pub note: &'static str,
    pub settings: Settings,
    pub surface: Surface,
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

    /// How loud the early stage is and how hard it drives the tail.
    ///
    /// Apart from the rest of the delay because a front end can want these without wanting
    /// the delay: the Reverb panel shows both and none of the controls that make them.
    pub fn apply_early_mix(&self, g: &EarlyMixGroup, setter: &ParamSetter) {
        let s = &self.settings;
        set!(setter, &g.delay_level, s.levels.delay_level);
        set!(setter, &g.delay_send, s.levels.send);
    }

    /// The delay, its taps, its character and its modulation.
    pub fn apply_early(&self, g: &EarlyGroup, setter: &ParamSetter) {
        let s = &self.settings;
        // The panel draws one delay, and it is delay A.
        let a = &s.early[0];
        let surface = self.surface;
        // Normalised within the one band of delay times there is.
        // Written even on a synced preset, so that switching sync off lands on the time
        // the preset means rather than on whatever was there before.
        set!(setter, &g.delay_time_l, delay_norm_from_ms(a.time_ms.0));
        set!(setter, &g.delay_time_r, delay_norm_from_ms(a.time_ms.1));
        set!(setter, &g.delay_offset_l, a.offset.0);
        set!(setter, &g.delay_offset_r, a.offset.1);
        set!(setter, &g.delay_link, surface.link);
        set!(setter, &g.delay_sync, surface.sync);
        set!(setter, &g.delay_div_l, surface.div_l);
        set!(setter, &g.delay_div_r, surface.div_r);
        set!(setter, &g.delay_feedback, a.feedback.0);
        set!(setter, &g.delay_feedback_r, a.feedback.1);
        set!(setter, &g.delay_fb_link, surface.fb_link);
        set!(setter, &g.delay_input_focus, s.delay_input_focus);

        set!(setter, &g.delay_crossfeed, a.crossfeed.0);
        set!(setter, &g.delay_damping, a.damping_hz);
        set!(setter, &g.delay_character, a.character);
        set!(setter, &g.delay_device, Device::from_core(a.flavour));
        // Depth is a fraction of what the band allows, so it is divided by the same
        // ceiling the block rate multiplies it by.
        set!(setter, &g.mod_depth, a.mod_depth_ms / MAX_MOD_DEPTH_MS);
        set!(setter, &g.mod_rate, a.mod_rate_hz);
        set!(setter, &g.mod_shape, a.mod_shape_axis);
        set!(setter, &g.mod_skew, a.mod_skew);
        set!(
            setter,
            &g.mod_stereo_phase,
            a.mod_stereo_phase_turns * 360.0
        );
    }

    /// The seven controls that walk the delay-to-cloud axis.
    pub fn apply_continuum(&self, g: &ContinuumGroup, setter: &ParamSetter) {
        let s = &self.settings;
        set!(setter, &g.late_density, s.density);
        set!(setter, &g.late_lines, LineCount::from_count(s.lines));
        set!(setter, &g.late_decay, s.decay_secs);
        set!(setter, &g.late_size, s.size);
        set!(setter, &g.late_tone, s.tone);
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
    }

    /// The network interior, which only the Reverb front end shows.
    pub fn apply_late(&self, g: &LateGroup, setter: &ParamSetter) {
        let s = &self.settings;
        set!(setter, &g.late_freeze, s.freeze);
        set!(setter, &g.late_matrix_depth, s.matrix_depth);
        set!(setter, &g.late_matrix_rate, s.matrix_rate);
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

    /// The feed matrix, for as long as there is one.
    pub fn apply_routing(&self, g: &RoutingGroup, setter: &ParamSetter) {
        let s = &self.settings;

        set!(setter, &g.input_to_delay, s.levels.input_to_delay);
        set!(setter, &g.input_to_reverb, s.levels.input_to_reverb);

        set!(setter, &g.input_to_out, s.levels.input_to_out);
    }

    /// The output stage, which a preset would otherwise leave at whatever the last one
    /// set: a preset carries every parameter or it is a preset that sounds different
    /// depending on what you tried before it.
    pub fn apply_output(&self, g: &OutputGroup, setter: &ParamSetter) {
        let s = &self.settings;
        set!(setter, &g.channel_mode, InputMode::from_core(s.channels));
        set!(setter, &g.mix, s.levels.mix);
        set!(setter, &g.post_highpass, s.post_hp_hz);
        set!(setter, &g.post_lowpass, s.post_lp_hz);
        set!(setter, &g.output_gain, s.levels.output_gain);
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

/// Both engine-backed front ends' presets, in the core's order.
///
/// A panel is handed its own list, so the only thing that wants the pair at once is the
/// test asking whether the shared resolve handles every preset that reaches it.
#[cfg(test)]
pub fn all() -> Vec<Preset> {
    dressed(core::all())
}

/// The Lab's own: the series path, a delay into a reverb.
pub fn lab() -> Vec<Preset> {
    dressed(core::lab())
}

/// The Reverb's own: the network with nothing in front of it.
pub fn reverb() -> Vec<Preset> {
    dressed(core::reverb())
}

/// A core preset with the surface added that a resolved `Settings` cannot carry.
fn dressed(presets: Vec<core::Preset>) -> Vec<Preset> {
    presets
        .into_iter()
        .map(|preset| Preset {
            name: preset.name,
            note: preset.note,
            settings: preset.settings,
            surface: Surface::for_id(preset.id),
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
