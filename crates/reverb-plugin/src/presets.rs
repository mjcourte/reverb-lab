//! Named starting points, as this plugin's controls.
//!
//! The presets themselves are in [`reverb_core::presets`], because a preset is a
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

use nice_plug::prelude::*;
use reverb_core::{presets::PresetId, Family, Settings};

use crate::{
    ChannelMode, DelayFlavour, DelayRange, GatePosition, LineCount, MixTopology, ModShape,
    ReverbLabParams, TempoDivision,
};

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
    /// sitting there, and `reverb-core` has no business knowing what a tempo division is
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
            PingPongDelay | TapeEcho | CirculatingDelay | Symphonic | TriStereo | Ambience
            | Room | Chamber | Plate | Hall | Cathedral | Cloud => Self::default(),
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
    pub fn apply(&self, p: &ReverbLabParams, setter: &ParamSetter) {
        macro_rules! set {
            ($param:expr, $value:expr) => {{
                setter.begin_set_parameter($param);
                setter.set_parameter($param, $value);
                setter.end_set_parameter($param);
            }};
        }

        let s = &self.settings;
        let surface = self.surface;
        let range = surface.range;

        // The range has to be set before the times, because a time is normalised within
        // whatever range is active.
        set!(&p.early.range, range);
        set!(&p.output.channel_mode, ChannelMode::from_core(s.channels));
        set!(&p.output.mix, s.levels.mix);
        set!(&p.micro.micropitch_cents, s.micropitch_cents);
        set!(&p.micro.micropitch_mix, s.micropitch_mix);
        set!(&p.output.post_highpass, s.post_hp_hz);
        set!(&p.output.post_lowpass, s.post_lp_hz);
        // Written even on a synced preset, so that switching sync off lands on the time
        // the preset means rather than on whatever was there before.
        set!(&p.early.delay_time_l, range.norm_from_ms(s.delay_ms.0));
        set!(&p.early.delay_time_r, range.norm_from_ms(s.delay_ms.1));
        set!(&p.early.delay_offset_l, s.delay_offset.0);
        set!(&p.early.delay_offset_r, s.delay_offset.1);
        set!(&p.early.delay_link, surface.link);
        set!(&p.early.delay_sync, surface.sync);
        set!(&p.early.delay_div_l, surface.div_l);
        set!(&p.early.delay_div_r, surface.div_r);
        set!(&p.early.delay_feedback, s.feedback.0);
        set!(&p.early.delay_feedback_r, s.feedback.1);
        set!(&p.early.delay_fb_link, surface.fb_link);
        set!(&p.early.delay_input_focus, s.delay_input_focus);
        set!(&p.early.delay_taps, s.taps as i32);
        set!(&p.early.delay_tap_spacing, s.tap_spacing);
        set!(&p.early.delay_tap_decay, s.tap_decay_db);
        set!(&p.early.delay_tap_spread, s.tap_spread);
        set!(&p.early.delay_crossfeed, s.crossfeed);
        set!(&p.early.delay_damping, s.delay_damping_hz);
        set!(&p.early.delay_character, s.character);
        set!(&p.early.delay_flavour, DelayFlavour::from_core(s.flavour));
        set!(&p.early.delay_char_in_loop, s.character_in_loop);
        set!(&p.early.delay_level, s.levels.delay_level);
        set!(&p.routing.delay_send, s.levels.send);
        set!(&p.routing.input_to_delay, s.levels.input_to_delay);
        set!(&p.routing.input_to_reverb, s.levels.input_to_reverb);
        // Depth is a fraction of what the range allows, so it is divided by the same
        // ceiling the block rate multiplies it by.
        set!(
            &p.early.mod_depth,
            s.mod_depth_ms / range.max_mod_depth_ms()
        );
        set!(&p.early.mod_rate, s.mod_rate_hz);
        set!(&p.early.mod_shape, ModShape::from_core(s.mod_shape));
        set!(&p.early.mod_skew, s.mod_skew);
        set!(&p.early.mod_stereo_phase, s.mod_stereo_phase_turns * 360.0);
        set!(&p.routing.input_to_trem, s.levels.input_to_trem);
        set!(&p.routing.trem_to_delay, s.levels.trem_to_delay);
        set!(&p.routing.trem_to_reverb, s.levels.trem_to_reverb);
        set!(&p.trem.trem_level, s.levels.trem_level);
        set!(&p.routing.input_to_out, s.levels.input_to_out);
        set!(&p.trem.trem_rate, s.trem.rate_hz);
        set!(&p.trem.trem_depth, s.trem.depth);
        set!(&p.trem.trem_shape, ModShape::from_core(s.trem.shape));
        set!(&p.trem.trem_stereo_phase, s.trem.stereo_phase * 360.0);
        set!(&p.late.late_predelay, s.predelay_ms);
        set!(&p.continuum.late_density, s.density);
        set!(&p.continuum.late_lines, LineCount::from_count(s.lines));
        set!(
            &p.continuum.late_topology,
            MixTopology::from_core(s.topology)
        );
        set!(&p.late.late_input_focus, s.late_input_focus);
        set!(&p.continuum.late_decay, s.decay_secs);
        set!(&p.continuum.late_size, s.size);
        set!(&p.late.late_freeze, s.freeze);
        set!(&p.continuum.late_tone, s.tone);
        set!(&p.late.late_mod_depth, s.late_mod_depth);
        set!(&p.late.late_mod_rate, s.late_mod_rate);
        set!(&p.late.late_matrix_depth, s.matrix_depth);
        set!(&p.late.late_matrix_rate, s.matrix_rate);
        set!(&p.late.late_width, s.width);
        set!(&p.late.late_ring_amount, s.ring_amount);
        set!(&p.late.late_group_separation, s.group_separation);
        set!(&p.continuum.late_level, s.levels.late_level);
        set!(&p.gate.gate_position, GatePosition::from_core(s.gate_at));
        set!(&p.gate.gate_threshold, s.gate.threshold_db);
        set!(&p.gate.gate_range, s.gate.range_db);
        set!(&p.gate.gate_ratio, s.gate.ratio);
        set!(&p.gate.gate_attack, s.gate.attack_ms);
        set!(&p.gate.gate_hold, s.gate.hold_ms);
        set!(&p.gate.gate_release, s.gate.release_ms);
        // The output stage and the detector, which a preset would otherwise leave at
        // whatever the last one set: a preset carries every parameter or it is a preset
        // that sounds different depending on what you tried before it.
        set!(&p.output.output_gain, s.levels.output_gain);
        set!(&p.output.output_ceiling, s.ceiling_db);
        set!(&p.dynamics.duck_amount, s.duck.amount_db);
        set!(&p.dynamics.duck_threshold, s.duck.threshold_db);
        set!(&p.dynamics.duck_release, s.duck.release_ms);
        set!(&p.dynamics.swell, s.duck.swell);
    }
}

/// Every preset, grouped loosely from delay to reverb.
///
/// Built once and handed to the editor as its user state, rather than rebuilt on every
/// frame of an immediate-mode GUI.
pub fn all() -> Vec<Preset> {
    reverb_core::presets::all()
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
