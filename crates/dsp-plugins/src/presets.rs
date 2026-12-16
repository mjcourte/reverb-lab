//! Named starting points, as this plugin's controls.
//!
//! The presets themselves are in [`dsp_core::instrument::presets`], because a preset is a
//! description of the instrument rather than of a control surface (ADR-0045). What is here
//! is the other half: the handful of facts a resolved preset cannot carry, and the code
//! that writes a preset into the parameters.
//!
//! **Two parameters are deliberately exempt: the two mutes.** They are monitoring rather
//! than sound, and the workflow they exist for is auditioning one half while moving
//! through presets — which a preset that cleared them would break on every click. The risk
//! the rule guards against is a preset that sounds wrong for an invisible reason, and these
//! two are not invisible: the editor lights them, and leaving a preset silent is a state
//! the user can see they caused. If that ever stops being true, the exemption is the thing
//! to revisit.
//!
//! There were four, until the feed matrix made a solo redundant (R90).

use dsp_core::instrument::presets::PresetId;
use dsp_core::{Family, Settings};
use nice_plug::prelude::*;

use crate::{
    ContinuumGroup, DelayRange, Device, DynamicsGroup, EarlyGroup, EarlyMixGroup, GateGroup,
    GatePosition, InputMode, LabParams, LateGroup, LateMixGroup, LimiterGroup, LineCount,
    MicropitchGroup, MixTopology, ModShape, NetworkShapeGroup, OutputGroup, RoutingGroup,
    TailGroup, TapsGroup, TempoDivision, TremGroup,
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
    pub range: DelayRange,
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
            range: DelayRange::Short,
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
    /// Not a field of the core table, because a range is not a fact about the sound: a
    /// preset whose times happen to suit the Short range says nothing to the engine by
    /// sitting there, and `dsp-core` has no business knowing what a tempo division is
    /// (ADR-0045).
    ///
    /// **Exhaustive, and keyed on [`PresetId`] rather than on the display name.** It was a
    /// match on `name` with a `_` arm, which meant a preset renamed in the core silently
    /// arrived with the default range and link flags — wrong controls, no failure anywhere.
    /// Ten of the twenty-two depended on that match. Keying on the id makes a rewording
    /// harmless and, because there is no catch-all, makes adding a preset a compile error
    /// here until somebody decides what it should look like (ADR-0053).
    fn for_id(id: PresetId) -> Self {
        use PresetId::*;
        match id {
            // Modulation lives in the two short ranges, which also scale the sweep depth
            // down to something a 12 ms delay can use.
            Micropitch | Chorus => Self {
                range: DelayRange::Chorus,
                ..Self::default()
            },
            // One time written once, because the two sides hold the same delay and the
            // width is the half-turn sweep phase rather than the times disagreeing. The
            // Chorus range is also what scales the sweep: these depths are a fraction of
            // its ceiling, not milliseconds.
            DimensionOne | DimensionTwo | DimensionThree | DimensionFour => Self {
                range: DelayRange::Chorus,
                link: true,
                ..Self::default()
            },
            Flange => Self {
                range: DelayRange::Flange,
                ..Self::default()
            },
            // One time, written once: these are not stereo delays and linking says so.
            BucketBrigade | LoFiDigital | Slapback => Self {
                link: true,
                ..Self::default()
            },
            // Two free-running times, neither following the other, and a range that
            // reaches 798 ms. Feedback is unlinked because the two tails differing is
            // the sound.
            DualDigital => Self {
                range: DelayRange::Long,
                fb_link: false,
                ..Self::default()
            },
            // An 876 ms lap needs the range that reaches it, and both sides read the same
            // line: the figure is made by the taps, not by the two channels disagreeing.
            CircularDelays => Self {
                range: DelayRange::Long,
                link: true,
                ..Self::default()
            },
            // Two independent sides at a quarter and a dotted eighth, which is what makes
            // it two delays rather than one wide one.
            DualMonoDelay => Self {
                sync: true,
                div_l: TempoDivision::Quarter,
                div_r: TempoDivision::EighthDotted,
                fb_link: false,
                ..Self::default()
            },
            DottedEighthSync => Self {
                sync: true,
                div_l: TempoDivision::EighthDotted,
                div_r: TempoDivision::EighthDotted,
                link: true,
                ..Self::default()
            },
            // Written in the defaults. Listed rather than left to a catch-all, so that a
            // preset added to the core arrives here as a compile error and not as a guess.
            PingPongDelay | TapeEcho | Symphonic | TriStereo | Ambience | Room | Chamber
            | Plate | Hall | Cathedral | Cloud | Undertow | Glassworks | Driftwood | Nebula => {
                Self::default()
            }
            // The Lab's own. Every one of them reaches past 400 ms on at least one side,
            // so none can be written in the Short range; and every one has the two
            // feedbacks disagreeing, which is what keeps the two sides from decaying as
            // one voice, so the link has to be off for the panel to show what is there.
            Shatter => Self {
                fb_link: false,
                ..Self::default()
            },
            Cascade | GravityWell | BreathingRoom | TapeCathedral => Self {
                range: DelayRange::Long,
                fb_link: false,
                ..Self::default()
            },
        }
    }
}

/// A named preset, with the controls it was written in.
#[derive(Clone, Debug)]
pub struct Preset {
    pub name: &'static str,
    pub note: &'static str,
    pub family: Family,
    pub settings: Settings,
    pub surface: Surface,
}

impl Preset {
    /// Write the whole preset into the parameters, as one gesture per parameter.
    ///
    /// Every parameter is written, not only the ones that differ, for the reason the core
    /// table is complete: a preset that set some controls would leave the rest wherever
    /// the last one put them.
    /// Every parameter in every group, which is what the Lab front end wants.
    ///
    /// Every parameter is written, not only the ones that differ, for the reason the core
    /// table is complete: a preset that set some controls would leave the rest wherever
    /// the last one put them.
    ///
    /// Split per group because a front end may only write what the host knows about.
    /// `GuiContext::raw_set_parameter_normalized` matches the pointer against the
    /// registered set and its `None` arm is a debug assertion, so a front end that holds a
    /// group it does not expose — which is how the engine-backed front ends keep one chain
    /// without one panel (ADR-0053) — must not write that group here. Calling only the
    /// writers for the groups it composes is what makes that structural rather than a rule
    /// somebody remembers.
    pub fn apply(&self, p: &LabParams, setter: &ParamSetter) {
        self.apply_early(&p.early, setter);
        self.apply_early_mix(&p.early_mix, setter);
        self.apply_continuum(&p.continuum, setter);
        self.apply_network_shape(&p.network_shape, setter);
        self.apply_taps(&p.taps, setter);
        self.apply_tail(&p.tail, setter);
        self.apply_late(&p.late, setter);
        self.apply_trem(&p.trem, setter);
        self.apply_routing(&p.routing, setter);
        self.apply_output(&p.output, setter);
        self.apply_late_mix(&p.late_mix, setter);
        self.apply_limiter(&p.limiter, setter);
        self.apply_gate(&p.gate, setter);
        self.apply_micro(&p.micro, setter);
        self.apply_dynamics(&p.dynamics, setter);
    }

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
        let surface = self.surface;
        let range = surface.range;

        // The range has to be set before the times, because a time is normalised within
        // whatever range is active.
        set!(setter, &g.range, range);
        // Written even on a synced preset, so that switching sync off lands on the time
        // the preset means rather than on whatever was there before.
        set!(setter, &g.delay_time_l, range.norm_from_ms(s.delay_ms.0));
        set!(setter, &g.delay_time_r, range.norm_from_ms(s.delay_ms.1));
        set!(setter, &g.delay_offset_l, s.delay_offset.0);
        set!(setter, &g.delay_offset_r, s.delay_offset.1);
        set!(setter, &g.delay_link, surface.link);
        set!(setter, &g.delay_sync, surface.sync);
        set!(setter, &g.delay_div_l, surface.div_l);
        set!(setter, &g.delay_div_r, surface.div_r);
        set!(setter, &g.delay_feedback, s.feedback.0);
        set!(setter, &g.delay_feedback_r, s.feedback.1);
        set!(setter, &g.delay_fb_link, surface.fb_link);
        set!(setter, &g.delay_input_focus, s.delay_input_focus);

        set!(setter, &g.delay_crossfeed, s.crossfeed);
        set!(setter, &g.delay_damping, s.delay_damping_hz);
        set!(setter, &g.delay_character, s.character);
        set!(setter, &g.delay_device, Device::from_core(s.flavour));
        set!(setter, &g.delay_char_in_loop, s.character_in_loop);
        // Depth is a fraction of what the range allows, so it is divided by the same
        // ceiling the block rate multiplies it by.
        set!(
            setter,
            &g.mod_depth,
            s.mod_depth_ms / range.max_mod_depth_ms()
        );
        set!(setter, &g.mod_rate, s.mod_rate_hz);
        set!(setter, &g.mod_shape, ModShape::from_core(s.mod_shape));
        set!(setter, &g.mod_skew, s.mod_skew);
        set!(
            setter,
            &g.mod_stereo_phase,
            s.mod_stereo_phase_turns * 360.0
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

    /// The tremolo insert.
    pub fn apply_trem(&self, g: &TremGroup, setter: &ParamSetter) {
        let s = &self.settings;
        set!(setter, &g.input_to_trem, s.levels.input_to_trem);
        set!(setter, &g.trem_to_delay, s.levels.trem_to_delay);
        set!(setter, &g.trem_to_reverb, s.levels.trem_to_reverb);
        set!(setter, &g.trem_level, s.levels.trem_level);
        set!(setter, &g.trem_rate, s.trem.rate_hz);
        set!(setter, &g.trem_depth, s.trem.depth);
        set!(setter, &g.trem_shape, ModShape::from_core(s.trem.shape));
        set!(setter, &g.trem_stereo_phase, s.trem.stereo_phase * 360.0);
    }

    /// The tap train, which only the tap plugins draw.
    pub fn apply_taps(&self, g: &TapsGroup, setter: &ParamSetter) {
        let s = &self.settings;
        set!(setter, &g.delay_taps, s.taps as i32);
        set!(setter, &g.delay_tap_spacing, s.tap_spacing);
        set!(setter, &g.delay_tap_decay, s.tap_decay_db);
        set!(setter, &g.delay_tap_spread, s.tap_spread);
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
        set!(setter, &g.gate_position, GatePosition::from_core(s.gate_at));
        set!(setter, &g.gate_threshold, s.gate.threshold_db);
        set!(setter, &g.gate_range, s.gate.range_db);
        set!(setter, &g.gate_ratio, s.gate.ratio);
        set!(setter, &g.gate_attack, s.gate.attack_ms);
        set!(setter, &g.gate_hold, s.gate.hold_ms);
        set!(setter, &g.gate_release, s.gate.release_ms);
    }

    /// The detuner.
    pub fn apply_micro(&self, g: &MicropitchGroup, setter: &ParamSetter) {
        let s = &self.settings;
        set!(setter, &g.micropitch_cents, s.micropitch_cents);
        set!(setter, &g.micropitch_mix, s.micropitch_mix);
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

/// Every preset, grouped loosely from delay to reverb.
///
/// Built once and handed to the editor as its user state, rather than rebuilt on every
/// frame of an immediate-mode GUI.
pub fn all() -> Vec<Preset> {
    dsp_core::instrument::presets::all()
        .into_iter()
        .map(|preset| Preset {
            name: preset.name,
            note: preset.note,
            family: preset.family,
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
/// parameter's own `name()` goes on the list — keyed on the parameter for the reason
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
