//! The Reverb front end: the tail, and only as much of the delay as a reverb has an
//! opinion about (ADR-0053).
//!
//! A view of [`dsp_core::Engine`], like the Delay and unlike the Tremolo and Micropitch
//! front ends. It is the Delay seen from the other end of the one axis this project is
//! built on: the same network, the same resolve, the same engine, opened at the dense end
//! instead of the identity end. Nothing here is a second signal path, which is the rule
//! ADR-0028 and ADR-0029 set.
//!
//! Thirty-seven of the seventy-eight parameters: the continuum's seven, the tail's five,
//! the network's six, the gate's seven, the dynamics' four, the output's six and the early
//! stage's two. The other forty-one are held — the delay's own controls, the tremolo, the
//! feed matrix and the detuner.
//!
//! **What "no full delay controls" means here.** The panel has no delay times, divisions,
//! taps, feedback or character: the early reflections are the network's, which is what the
//! density axis is for — walked down, the same structure *is* a pattern of discrete early
//! reflections rather than a wash. What it does keep is [`crate::EarlyMixGroup`]: how loud
//! the stereo delay is and how hard it drives the tail. Those two are not delay controls,
//! they are the amount of a stage, and a reverb has an opinion about them even when it has
//! none about what that stage is doing.
//!
//! That split was expected to be forced by the presets and was not. Every reverb preset
//! leaves both of those at the base value, because `Settings::default` already has the
//! early stage silent and the network up — the reverb presets restate it rather than
//! change it. So unlike `TailGroup`, which a failing test dragged out of `LateGroup`,
//! `EarlyMixGroup` exists for the control surface alone. That is the thinner of the two
//! reasons and is worth saying plainly: nothing would load wrong without it.

use nice_plug::context::gui::GuiContext;
use nice_plug::editor::dpi::LogicalSize;
use nice_plug::prelude::*;
use nice_plug_egui::{
    baseview, create_egui_editor, EguiEditor, EguiEditorState, EguiNiceSettings, Frame,
    NiceEguiApp, RepaintNotifier,
};
use std::num::NonZeroU32;
use std::sync::atomic::AtomicU32;
use std::sync::Arc;

use crate::editor::{choice, chrome, knob, knobs, monitor_row, section, title, toggle};
use crate::units::DEFAULT_TEMPO;
use crate::VENDOR_NAME;
use crate::{
    audible_halves, presets, ContinuumGroup, DelayRange, DynamicsGroup, EarlyGroup, EarlyMixGroup,
    EngineParams, EngineState, GateGroup, LateGroup, MicropitchGroup, OutputGroup, RoutingGroup,
    TailGroup, TremGroup,
};
use dsp_core::{DenormalGuard, Family};

/// The name on the panel and the name the host lists, which are one fact.
const TITLE: &str = "BitShop Reverb";

/// How small the window may be dragged: below this the columns clip.
pub(crate) const MIN_SIZE: egui::Vec2 = egui::Vec2::new(420.0, 320.0);

/// The window this front end opens at, computed from the panel rather than written down.
pub fn size() -> (u32, u32) {
    crate::headless::FrontEnd::Reverb.measured_size()
}

#[derive(Params)]
pub struct ReverbParams {
    pub editor_state: Arc<EguiEditorState>,

    // ---- Shown ----
    #[nested]
    pub continuum: ContinuumGroup,

    #[nested]
    pub tail: TailGroup,

    #[nested]
    pub late: LateGroup,

    #[nested]
    pub early_mix: EarlyMixGroup,

    #[nested]
    pub gate: GateGroup,

    #[nested]
    pub dynamics: DynamicsGroup,

    #[nested]
    pub output: OutputGroup,

    // ---- Held, not shown ----
    //
    // No `#[nested]`, so the host never sees them. They exist because the resolve reads
    // every group; each stays at its default for the life of the instance. Writing one
    // through the setter would fault rather than be ignored: see the Delay's module header.
    pub early: EarlyGroup,
    pub trem: TremGroup,
    pub routing: RoutingGroup,
    pub micro: MicropitchGroup,
}

impl ReverbParams {
    pub fn new(range_state: Arc<AtomicU32>) -> Self {
        Self {
            editor_state: default_state(),

            // The dense end of the axis with the network up, which is what makes this open
            // as a reverb rather than as a delay: `ContinuumGroup::for_delay` is the same
            // group at the other end.
            continuum: ContinuumGroup::default(),
            tail: TailGroup::default(),
            late: LateGroup::default(),
            early_mix: EarlyMixGroup::default(),
            gate: GateGroup::default(),
            dynamics: DynamicsGroup::default(),
            output: OutputGroup::default(),

            early: EarlyGroup::new(range_state),
            trem: TremGroup::default(),
            routing: RoutingGroup::default(),
            micro: MicropitchGroup::default(),
        }
    }

    /// The groups the shared resolve reads: the seven on the panel and the four held.
    pub(crate) fn engine_params(&self) -> EngineParams<'_> {
        EngineParams {
            early: &self.early,
            early_mix: &self.early_mix,
            continuum: &self.continuum,
            tail: &self.tail,
            late: &self.late,
            trem: &self.trem,
            routing: &self.routing,
            output: &self.output,
            gate: &self.gate,
            dynamics: &self.dynamics,
            micro: &self.micro,
        }
    }
}

impl Default for ReverbParams {
    fn default() -> Self {
        Self::new(Arc::new(AtomicU32::new(DelayRange::Short.to_u32())))
    }
}

pub fn default_state() -> Arc<EguiEditorState> {
    // While a panel is being measured the window size is the number being computed, so it
    // cannot be asked for here. Any size will do then: the editor state does not move a
    // control.
    let (w, h) = if crate::editor::measuring() {
        (MIN_SIZE.x as u32, MIN_SIZE.y as u32)
    } else {
        size()
    };
    EguiEditorState::from_size(LogicalSize::new(w as f64, h as f64), 1.0)
}

pub struct BitShopReverb {
    params: Arc<ReverbParams>,
    state: EngineState,
}

impl Default for BitShopReverb {
    fn default() -> Self {
        let range_state = Arc::new(AtomicU32::new(DelayRange::Short.to_u32()));
        Self {
            params: Arc::new(ReverbParams::new(Arc::clone(&range_state))),
            state: EngineState::new(range_state),
        }
    }
}

impl Plugin for BitShopReverb {
    const NAME: &'static str = TITLE;
    const VENDOR: &'static str = VENDOR_NAME;
    const URL: &'static str = env!("CARGO_PKG_HOMEPAGE");
    const EMAIL: &'static str = "";
    const VERSION: &'static str = env!("CARGO_PKG_VERSION");

    const AUDIO_IO_LAYOUTS: &'static [AudioIOLayout] = &[AudioIOLayout {
        main_input_channels: NonZeroU32::new(2),
        main_output_channels: NonZeroU32::new(2),
        ..AudioIOLayout::const_default()
    }];

    type Editor = nice_plug_egui::EguiEditor<ReverbApp>;
    type SysExMessage = ();
    type BackgroundTask = ();

    fn editor(&mut self, _async_executor: AsyncExecutor<Self>) -> Option<Self::Editor> {
        create(self.params.clone())
    }

    fn params(&self) -> Arc<dyn Params> {
        self.params.clone()
    }

    fn activate(
        &mut self,
        _layout: &AudioIOLayout,
        buffer_config: &BufferConfig,
        _context: &mut impl ActivateContext<Self>,
    ) -> bool {
        self.state.activate(
            buffer_config.sample_rate,
            (buffer_config.max_buffer_size as usize).max(1),
        );
        true
    }

    fn reset(&mut self) {
        let p = &self.params;
        let (early, late) = audible_halves(p.early.delay_mute.value(), p.late.late_mute.value());
        self.state.reset(early, late);
    }

    fn process(
        &mut self,
        buffer: &mut Buffer,
        _aux: &mut AuxiliaryBuffers,
        context: &mut impl ProcessContext<Self>,
    ) -> ProcessStatus {
        let _denormals = DenormalGuard::new();

        let p = Arc::clone(&self.params);
        let bpm = context.transport().tempo.unwrap_or(DEFAULT_TEMPO as f64) as f32;
        self.state.render(&p.engine_params(), buffer, bpm)
    }
}

impl ClapPlugin for BitShopReverb {
    const CLAP_ID: &'static str = "dev.bitshop.reverb";
    const CLAP_DESCRIPTION: Option<&'static str> =
        Some("Feedback-delay-network reverb, on the same network as the delay");
    const CLAP_MANUAL_URL: Option<&'static str> = Some(Self::URL);
    const CLAP_SUPPORT_URL: Option<&'static str> = None;
    const CLAP_FEATURES: &'static [ClapFeature] = &[
        ClapFeature::AudioEffect,
        ClapFeature::Stereo,
        ClapFeature::Reverb,
    ];
}

impl Vst3Plugin for BitShopReverb {
    /// Permanent, and never reused: a host keys a saved session on this, so a collision
    /// loads the wrong plugin's state into this one.
    const VST3_CLASS_ID: [u8; 16] = *b"BitShopReverb001";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] =
        &[Vst3SubCategory::Fx, Vst3SubCategory::Reverb];
}

pub struct ReverbApp {
    params: Arc<ReverbParams>,
    /// Built once rather than on every frame of an immediate-mode GUI, and filtered to the
    /// family this front end is for.
    presets: Vec<presets::Preset>,
    gui: Option<GuiContext>,
}

impl NiceEguiApp for ReverbApp {
    fn build(
        &mut self,
        _egui_ctx: egui::Context,
        nice_gui_ctx: GuiContext,
        _frame: &mut Frame,
    ) -> Result<(), baseview::HandlerError> {
        self.gui = Some(nice_gui_ctx);
        Ok(())
    }

    fn editor_closed(&mut self) {
        self.gui = None;
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut Frame) {
        let Some(gui) = self.gui.as_ref() else {
            return;
        };
        panel(ui, &self.params, &self.presets, &gui.param_setter());
    }
}

pub fn panel(
    ui: &mut egui::Ui,
    p: &ReverbParams,
    presets: &[presets::Preset],
    setter: &ParamSetter,
) -> egui::Vec2 {
    chrome(ui, "bitshop-reverb", MIN_SIZE, |ui| {
        title(ui, TITLE, |_| {});
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                section(ui, "Presets", None, |ui| {
                    for preset in presets {
                        if ui.button(preset.name).on_hover_text(preset.note).clicked() {
                            // Only the groups this panel shows. A held group is never
                            // written: see the module header.
                            preset.apply_continuum(&p.continuum, setter);
                            preset.apply_tail(&p.tail, setter);
                            preset.apply_late(&p.late, setter);
                            preset.apply_early_mix(&p.early_mix, setter);
                            preset.apply_gate(&p.gate, setter);
                            preset.apply_dynamics(&p.dynamics, setter);
                            preset.apply_output(&p.output, setter);
                        }
                    }
                });

                // Density first, because it is the control that walks this panel from a
                // wash back to a pattern of discrete early reflections, and the rest of
                // the section is what the position is heard as (ADR-0028).
                section(ui, "Reverb", None, |ui| {
                    knobs(ui, |ui| {
                        knob(ui, "Density", &p.continuum.late_density, setter);
                        knob(ui, "Size", &p.continuum.late_size, setter);
                        knob(ui, "Decay", &p.continuum.late_decay, setter);
                        knob(ui, "Tone", &p.continuum.late_tone, setter);
                    });
                    knob(ui, "Reverb Out", &p.continuum.late_level, setter);
                    choice(ui, "Lines", &p.continuum.late_lines, setter);
                    choice(ui, "Topology", &p.continuum.late_topology, setter);
                });

                // The whole of the delay stage this panel has an opinion about: how loud
                // it is, and how hard it drives the tail. No controls for what it is
                // doing — that is the Delay front end's panel. See the module header.
                //
                // Under the Reverb section rather than beside the gate, because `Early
                // Out` and `Reverb Out` are the same kind of control — the two halves of
                // the wet signal — and reading them together is worth more than the
                // thirteen points a tighter packing of the columns would save.
                section(ui, "Early", None, |ui| {
                    knobs(ui, |ui| {
                        knob(ui, "Early Out", &p.early_mix.delay_level, setter);
                        knob(ui, "Early -> Rev", &p.early_mix.delay_send, setter);
                    });
                });
            });

            ui.vertical(|ui| {
                section(ui, "Tail", None, |ui| {
                    knobs(ui, |ui| {
                        knob(ui, "Pre-delay", &p.tail.late_predelay, setter);
                        knob(ui, "Reverb In", &p.tail.late_input_focus, setter);
                        knob(ui, "Mod Depth", &p.tail.late_mod_depth, setter);
                        knob(ui, "Mod Rate", &p.tail.late_mod_rate, setter);
                    });
                    knob(ui, "Separation", &p.tail.late_group_separation, setter);
                });

                section(ui, "Network", None, |ui| {
                    knobs(ui, |ui| {
                        knob(ui, "Matrix Depth", &p.late.late_matrix_depth, setter);
                        knob(ui, "Matrix Rate", &p.late.late_matrix_rate, setter);
                        knob(ui, "Ring", &p.late.late_ring_amount, setter);
                        knob(ui, "Width", &p.late.late_width, setter);
                    });
                    toggle(ui, "Freeze", &p.late.late_freeze, setter);
                    monitor_row(ui, "Reverb", &p.late.late_mute, setter);
                });

                section(ui, "Ducking", None, |ui| {
                    knobs(ui, |ui| {
                        knob(ui, "Duck", &p.dynamics.duck_amount, setter);
                        knob(ui, "Threshold", &p.dynamics.duck_threshold, setter);
                        knob(ui, "Release", &p.dynamics.duck_release, setter);
                        knob(ui, "Swell", &p.dynamics.swell, setter);
                    });
                });
            });

            ui.vertical(|ui| {
                // Gated reverb is a reverb sound rather than a utility, which is why the
                // gate is on this panel and not on the Delay's.
                section(ui, "Gate", None, |ui| {
                    choice(ui, "Position", &p.gate.gate_position, setter);
                    knobs(ui, |ui| {
                        knob(ui, "Threshold", &p.gate.gate_threshold, setter);
                        knob(ui, "Range", &p.gate.gate_range, setter);
                        knob(ui, "Ratio", &p.gate.gate_ratio, setter);
                        knob(ui, "Attack", &p.gate.gate_attack, setter);
                    });
                    knobs(ui, |ui| {
                        knob(ui, "Hold", &p.gate.gate_hold, setter);
                        knob(ui, "Release", &p.gate.gate_release, setter);
                    });
                });

                section(ui, "Output", None, |ui| {
                    choice(ui, "Channels", &p.output.channel_mode, setter);
                    knobs(ui, |ui| {
                        knob(ui, "Mix", &p.output.mix, setter);
                        knob(ui, "Out Gain", &p.output.output_gain, setter);
                        knob(ui, "Ceiling", &p.output.output_ceiling, setter);
                    });
                    knobs(ui, |ui| {
                        knob(ui, "Post HP", &p.output.post_highpass, setter);
                        knob(ui, "Post LP", &p.output.post_lowpass, setter);
                    });
                });
            });
        });
    })
}

pub fn create(params: Arc<ReverbParams>) -> Option<EguiEditor<ReverbApp>> {
    let presets = presets::all()
        .into_iter()
        .filter(|preset| preset.family == Family::Reverb)
        .collect();
    create_egui_editor(
        params.editor_state.clone(),
        RepaintNotifier::new(),
        EguiNiceSettings::default().with_resize_hint(
            nice_plug::prelude::ResizeHint::resizable()
                .with_min_logical_size(LogicalSize::new(MIN_SIZE.x, MIN_SIZE.y)),
        ),
        ReverbApp {
            params,
            presets,
            gui: None,
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use nice_plug::params::Params;

    /// The host sees the seven groups this panel shows and none of the four it holds.
    ///
    /// Thirty-seven of the seventy-eight, and the ids are the Lab's own: `#[nested]`
    /// without an `id_prefix` inlines a child's fields unprefixed, which is what lets a
    /// front end expose a subset without renaming anything.
    #[test]
    fn the_reverb_front_end_shows_the_seven_groups_it_owns() {
        let params = ReverbParams::default();
        let ids: Vec<String> = params
            .param_map()
            .into_iter()
            .map(|(id, _, _)| id)
            .collect();

        assert_eq!(
            ids.len(),
            37,
            "the panel's groups came to {} parameters, not 37: {ids:?}",
            ids.len()
        );

        // The two `EarlyMixGroup` exists for. No preset needs them — see the module
        // header — but a reverb with no control over how much early reflection it has is
        // missing a control, which is why they are here.
        for owed in ["dlevel", "dsend"] {
            assert!(ids.iter().any(|id| id == owed), "{owed} is not exposed");
        }

        // A sample of each held group. If one of these appears, a group stopped being
        // held and the panel owes it controls.
        for hidden in ["dtimel", "dtaps", "dflav", "tremrate", "in2dly", "mpcents"] {
            assert!(
                !ids.iter().any(|id| id == hidden),
                "{hidden} is exposed, but nothing on this panel writes it"
            );
        }
    }

    /// The Reverb opens at the dense end, and the axis still runs the whole way down.
    ///
    /// This used to read the Delay's own defaults as the other end — one axis, two plugins,
    /// which was ADR-0028 expressed as two starting points. The Delay is a chain over
    /// `StereoDelay` now and carries no continuum at all (ADR-0062), so the pair is gone and
    /// what is left to check is the part that still holds: this front end starts at the
    /// cloud, and the identity end is a control away rather than a second signal path.
    /// `engine::tests::every_region_is_reachable_with_the_controls` is where the walk down
    /// that axis is checked.
    #[test]
    fn the_reverb_opens_at_the_dense_end_of_the_axis() {
        let reverb = ReverbParams::default();

        assert_eq!(reverb.continuum.late_level.value(), 1.0);
        assert_eq!(
            reverb.continuum.late_density.default_normalized_value(),
            1.0
        );

        // The same control reaches the other end, which is the claim that survives the
        // Delay leaving: a bank of independent lines is this knob at zero, not another
        // plugin.
        assert_eq!(reverb.continuum.late_density.preview_plain(0.0), 0.0);

        // And the early stage is silent, so the reverb is a tail rather than a tail with a
        // delay in front of it.
        assert_eq!(reverb.early_mix.delay_level.value(), 0.0);
    }

    /// No reverb-family preset needs a setting this panel cannot write.
    ///
    /// The equivalent test on the Delay moved the group boundary twice. This one passed
    /// first time, including before `EarlyMixGroup` was split out, which is the finding:
    /// the reverb presets ask for nothing this panel hides, because `Settings::default` is
    /// already a reverb and they restate the early stage rather than change it.
    ///
    /// It still earns its place. It is what would notice a preset added later that reached
    /// for a delay time or a tremolo, and it is why the four held groups can be held.
    ///
    /// Every mismatch is collected rather than asserted one at a time, because finding
    /// them singly costs a round of discovery each.
    #[test]
    fn no_reverb_preset_needs_a_group_the_panel_hides() {
        let base = dsp_core::Settings::base();
        let mut wrong: Vec<String> = Vec::new();

        for preset in presets::all()
            .into_iter()
            .filter(|preset| preset.family == Family::Reverb)
        {
            let s = &preset.settings;
            let name = preset.name;
            let mut differs = |what: &str, got: f32, want: f32| {
                if (got - want).abs() > 1e-6 {
                    wrong.push(format!("{name} wants {what} {got} against {want}"));
                }
            };

            // The delay's own controls, which this panel does not draw.
            differs("delay time L", s.delay_ms.0, base.delay_ms.0);
            differs("delay time R", s.delay_ms.1, base.delay_ms.1);
            differs("offset L", s.delay_offset.0, base.delay_offset.0);
            differs("offset R", s.delay_offset.1, base.delay_offset.1);
            differs("feedback L", s.feedback.0, base.feedback.0);
            differs("feedback R", s.feedback.1, base.feedback.1);
            differs("crossfeed", s.crossfeed, base.crossfeed);
            differs("delay damping", s.delay_damping_hz, base.delay_damping_hz);
            differs("character", s.character, base.character);
            differs(
                "delay input focus",
                s.delay_input_focus,
                base.delay_input_focus,
            );
            differs("taps", s.taps as f32, base.taps as f32);
            differs("tap spacing", s.tap_spacing, base.tap_spacing);
            differs("tap decay", s.tap_decay_db, base.tap_decay_db);
            differs("tap spread", s.tap_spread, base.tap_spread);
            differs("mod depth", s.mod_depth_ms, base.mod_depth_ms);
            differs("mod rate", s.mod_rate_hz, base.mod_rate_hz);
            differs("mod skew", s.mod_skew, base.mod_skew);
            differs(
                "mod phase",
                s.mod_stereo_phase_turns,
                base.mod_stereo_phase_turns,
            );
            // The tremolo.
            differs("tremolo rate", s.trem.rate_hz, base.trem.rate_hz);
            differs("tremolo depth", s.trem.depth, base.trem.depth);
            differs("tremolo phase", s.trem.stereo_phase, base.trem.stereo_phase);
            differs("tremolo level", s.levels.trem_level, base.levels.trem_level);

            // The feed matrix, less the send, which is an early-mix control and is shown.
            differs(
                "input to delay",
                s.levels.input_to_delay,
                base.levels.input_to_delay,
            );
            differs(
                "input to reverb",
                s.levels.input_to_reverb,
                base.levels.input_to_reverb,
            );
            differs(
                "input to tremolo",
                s.levels.input_to_trem,
                base.levels.input_to_trem,
            );
            differs(
                "tremolo to delay",
                s.levels.trem_to_delay,
                base.levels.trem_to_delay,
            );
            differs(
                "tremolo to reverb",
                s.levels.trem_to_reverb,
                base.levels.trem_to_reverb,
            );
            differs(
                "input to out",
                s.levels.input_to_out,
                base.levels.input_to_out,
            );

            // The detuner.
            differs(
                "micropitch cents",
                s.micropitch_cents,
                base.micropitch_cents,
            );
            differs("micropitch mix", s.micropitch_mix, base.micropitch_mix);

            // After the closure, which holds `wrong` while it lives.
            if s.flavour != base.flavour {
                wrong.push(format!("{name} wants a delay flavour"));
            }
            if s.character_in_loop != base.character_in_loop {
                wrong.push(format!("{name} wants character in the loop"));
            }
        }

        assert!(
            wrong.is_empty(),
            "these reverb presets need a group the panel hides:\n  {}",
            wrong.join("\n  ")
        );
    }
}
