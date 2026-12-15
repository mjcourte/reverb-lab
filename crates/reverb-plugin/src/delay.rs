//! The Delay front end: the stereo delay, and as much of the network as a delay is owed
//! (ADR-0053).
//!
//! A view of [`reverb_core::Engine`] rather than a chain over the core, which is what
//! separates it from the Tremolo and Micropitch front ends. The evidence for that is the
//! `Circulating Delay` preset: it is a delay-family preset that runs *entirely* on the FDN,
//! at eight lines and a ping-pong ring with the stereo delay silent. A front end built on
//! `StereoDelay` alone could not play it, so this one is built on the engine and composes
//! the parameter groups a delay needs.
//!
//! Forty-six of the seventy-eight parameters: the delay's twenty-nine, the continuum's
//! seven, the dynamics' four and the output's six. The other thirty-two are held at their
//! defaults and never shown — the network's own detail, the tremolo, the feed matrix, the
//! gate and the detuner. Held rather than absent because the resolve runs one chain
//! whatever the panel shows; the defaults are already the right ones, since the feed matrix
//! is unity into both the delay and the network with the tremolo rows silent, and what the
//! network contributes is decided by `late_level`, which is a continuum control and so
//! always on the panel.
//!
//! **A held group is never written.** `Preset::apply` is split per group for exactly this
//! reason: `GuiContext::raw_set_parameter_normalized` matches the pointer against the
//! parameters the host registered and its `None` arm is a debug assertion, so writing a
//! held group would fault rather than be ignored. This front end calls the four writers for
//! the groups it composes, and `no_delay_preset_needs_a_group_the_panel_hides` checks that
//! no Delay-family preset wanted one of the other five.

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

use crate::assets;
use crate::editor::{choice, chrome, knob, knobs, monitor_row, section, title, toggle};
use crate::VENDOR_NAME;
use crate::{
    audible_halves, presets, ContinuumGroup, DelayRange, DynamicsGroup, EarlyGroup, EarlyMixGroup,
    EngineParams, EngineState, GateGroup, LateGroup, MicropitchGroup, OutputGroup, RoutingGroup,
    TailGroup, TremGroup,
};
use reverb_core::{DenormalGuard, Family};

/// The name on the panel and the name the host lists, which are one fact.
const TITLE: &str = "BitShop Delay";

/// How small the window may be dragged, matching the Lab's: below this the columns clip.
const MIN_SIZE: egui::Vec2 = egui::Vec2::new(420.0, 320.0);

/// The window this front end opens at, for `cargo xtask render` and the glyph test, which
/// need a size without building a window to ask one.
pub fn size() -> (u32, u32) {
    crate::headless::FrontEnd::Delay.measured_size()
}

#[derive(Params)]
pub struct DelayParams {
    pub editor_state: Arc<EguiEditorState>,

    // ---- Shown ----
    #[nested]
    pub early: EarlyGroup,
    #[nested]
    pub early_mix: EarlyMixGroup,

    #[nested]
    pub continuum: ContinuumGroup,

    #[nested]
    pub tail: TailGroup,

    #[nested]
    pub dynamics: DynamicsGroup,

    #[nested]
    pub output: OutputGroup,

    // ---- Held, not shown ----
    //
    // No `#[nested]`, so the host never sees them and they are not automatable here. They
    // exist because the resolve reads every group; each stays at its default for the life
    // of the instance, which is what makes this a delay rather than the Lab with columns
    // hidden. Writing one through the setter would fault: see the module header.
    pub late: LateGroup,
    pub trem: TremGroup,
    pub routing: RoutingGroup,
    pub gate: GateGroup,
    pub micro: MicropitchGroup,
}

impl DelayParams {
    pub fn new(range_state: Arc<AtomicU32>) -> Self {
        Self {
            editor_state: default_state(),

            early: EarlyGroup::new(range_state),
            early_mix: EarlyMixGroup::default(),
            // The identity end of the axis with the network silent, which is what makes
            // this open as a delay. See `ContinuumGroup::for_delay`.
            continuum: ContinuumGroup::for_delay(),
            tail: TailGroup::default(),
            dynamics: DynamicsGroup::default(),
            output: OutputGroup::default(),

            late: LateGroup::default(),
            trem: TremGroup::default(),
            routing: RoutingGroup::default(),
            gate: GateGroup::default(),
            micro: MicropitchGroup::default(),
        }
    }

    /// The groups the shared resolve reads: the four on the panel and the five held.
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

impl Default for DelayParams {
    fn default() -> Self {
        Self::new(Arc::new(AtomicU32::new(DelayRange::Short.to_u32())))
    }
}

pub fn default_state() -> Arc<EguiEditorState> {
    // While a panel is being measured the window size is the number being computed, so
    // it cannot be asked for here. Any size will do then: the editor state does not move
    // a control.
    let (w, h) = if crate::editor::measuring() {
        (MIN_SIZE.x as u32, MIN_SIZE.y as u32)
    } else {
        size()
    };
    EguiEditorState::from_size(LogicalSize::new(w as f64, h as f64), 1.0)
}

pub struct ReverbLabDelay {
    params: Arc<DelayParams>,
    state: EngineState,
}

impl Default for ReverbLabDelay {
    fn default() -> Self {
        let range_state = Arc::new(AtomicU32::new(DelayRange::Short.to_u32()));
        Self {
            params: Arc::new(DelayParams::new(Arc::clone(&range_state))),
            state: EngineState::new(range_state),
        }
    }
}

impl Plugin for ReverbLabDelay {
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

    type Editor = nice_plug_egui::EguiEditor<DelayApp>;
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
        // Flush denormals for the duration of the callback and restore the host's MXCSR on
        // the way out. Without this the tail costs more than the signal.
        let _denormals = DenormalGuard::new();

        let p = Arc::clone(&self.params);
        let bpm = context.transport().tempo.unwrap_or(120.0) as f32;
        self.state.render(&p.engine_params(), buffer, bpm)
    }
}

impl ClapPlugin for ReverbLabDelay {
    const CLAP_ID: &'static str = "dev.bitshop.delay";
    const CLAP_DESCRIPTION: Option<&'static str> =
        Some("Stereo delay that walks to a cloud, on the same network as the reverb");
    const CLAP_MANUAL_URL: Option<&'static str> = Some(Self::URL);
    const CLAP_SUPPORT_URL: Option<&'static str> = None;
    const CLAP_FEATURES: &'static [ClapFeature] = &[
        ClapFeature::AudioEffect,
        ClapFeature::Stereo,
        ClapFeature::Delay,
    ];
}

impl Vst3Plugin for ReverbLabDelay {
    /// Permanent, and never reused: a host keys a saved session on this, so a collision
    /// loads the wrong plugin's state into this one.
    const VST3_CLASS_ID: [u8; 16] = *b"BitShopDelay0001";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] =
        &[Vst3SubCategory::Fx, Vst3SubCategory::Delay];
}

pub struct DelayApp {
    params: Arc<DelayParams>,
    /// Built once rather than on every frame of an immediate-mode GUI, and filtered to the
    /// family this front end is for.
    presets: Vec<presets::Preset>,
    gui: Option<GuiContext>,
    /// Held rather than rebuilt per frame: see [`assets::Background`].
    background: assets::Background,
}

impl NiceEguiApp for DelayApp {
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
        panel(
            ui,
            &self.params,
            &self.presets,
            &gui.param_setter(),
            &mut self.background,
        );
    }
}

/// The panel itself, taking only what it draws from, so it is reachable without a host.
/// See `tremolo::panel` for why `ui` cannot be that entry point.
///
/// The preset list is passed in rather than rebuilt here, because this runs every frame
/// of an immediate-mode GUI.
pub fn panel(
    ui: &mut egui::Ui,
    p: &DelayParams,
    presets: &[presets::Preset],
    setter: &ParamSetter,
    background: &mut assets::Background,
) -> egui::Vec2 {
    chrome(ui, "bitshop-delay", MIN_SIZE, background, |ui| {
        title(ui, TITLE);
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                section(ui, "Presets", None, |ui| {
                    for preset in presets {
                        if ui.button(preset.name).on_hover_text(preset.note).clicked() {
                            // The four groups on the panel, and no others: the five
                            // held groups are not registered with the host and writing
                            // one would fault rather than be ignored.
                            preset.apply_early(&p.early, setter);
                            preset.apply_continuum(&p.continuum, setter);
                            preset.apply_tail(&p.tail, setter);
                            preset.apply_dynamics(&p.dynamics, setter);
                            preset.apply_output(&p.output, setter);
                        }
                    }
                });

                section(ui, "Delay", None, |ui| {
                    choice(ui, "Range", &p.early.range, setter);
                    knobs(ui, |ui| {
                        knob(ui, "Time L", &p.early.delay_time_l, setter);
                        knob(ui, "Time R", &p.early.delay_time_r, setter);
                        knob(ui, "Offset L", &p.early.delay_offset_l, setter);
                        knob(ui, "Offset R", &p.early.delay_offset_r, setter);
                    });
                    toggle(ui, "Link Times", &p.early.delay_link, setter);
                    toggle(ui, "Sync", &p.early.delay_sync, setter);
                    choice(ui, "Div L", &p.early.delay_div_l, setter);
                    choice(ui, "Div R", &p.early.delay_div_r, setter);
                    knobs(ui, |ui| {
                        knob(ui, "Feedback", &p.early.delay_feedback, setter);
                        knob(ui, "Fb R", &p.early.delay_feedback_r, setter);
                        knob(ui, "Crossfeed", &p.early.delay_crossfeed, setter);
                        knob(ui, "Damping", &p.early.delay_damping, setter);
                    });
                    toggle(ui, "Link Feedback", &p.early.delay_fb_link, setter);
                    knobs(ui, |ui| {
                        knob(ui, "Delay In", &p.early.delay_input_focus, setter);
                        knob(ui, "Delay Out", &p.early_mix.delay_level, setter);
                    });
                    monitor_row(ui, "Delay", &p.early.delay_mute, setter);
                });
            });

            ui.vertical(|ui| {
                section(ui, "Taps", None, |ui| {
                    knobs(ui, |ui| {
                        knob(ui, "Taps", &p.early.delay_taps, setter);
                        knob(ui, "Spacing", &p.early.delay_tap_spacing, setter);
                        knob(ui, "Tap Decay", &p.early.delay_tap_decay, setter);
                        knob(ui, "Spread", &p.early.delay_tap_spread, setter);
                    });
                });

                section(ui, "Character", None, |ui| {
                    knob(ui, "Character", &p.early.delay_character, setter);
                    choice(ui, "Flavour", &p.early.delay_flavour, setter);
                    toggle(ui, "In Loop", &p.early.delay_char_in_loop, setter);
                });

                section(ui, "Modulation", None, |ui| {
                    knobs(ui, |ui| {
                        knob(ui, "Depth", &p.early.mod_depth, setter);
                        knob(ui, "Rate", &p.early.mod_rate, setter);
                        knob(ui, "Skew", &p.early.mod_skew, setter);
                        knob(ui, "Stereo", &p.early.mod_stereo_phase, setter);
                    });
                    choice(ui, "Shape", &p.early.mod_shape, setter);
                });

                // Ducking sits in this column rather than beside the output because
                // this one had room and the others did not. A three-column panel with
                // a column that stops halfway up is wasted width, and the render is
                // what showed it.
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
                // Density first, because it is the control that walks this panel from a
                // delay to a cloud and the rest of the section is what the position is
                // heard as (ADR-0028).
                section(ui, "Continuum", None, |ui| {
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

                // Where that tail starts, where it is fed and whether it moves. On the
                // panel because the presets need it: `Circulating Delay` wants no
                // pre-delay, one injection point and no modulation, and `Dual Mono
                // Delay` wants the rings fully separated.
                section(ui, "Tail", None, |ui| {
                    knobs(ui, |ui| {
                        knob(ui, "Pre-delay", &p.tail.late_predelay, setter);
                        knob(ui, "Reverb In", &p.tail.late_input_focus, setter);
                        knob(ui, "Mod Depth", &p.tail.late_mod_depth, setter);
                        knob(ui, "Mod Rate", &p.tail.late_mod_rate, setter);
                    });
                    knob(ui, "Separation", &p.tail.late_group_separation, setter);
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

pub fn create(params: Arc<DelayParams>) -> Option<EguiEditor<DelayApp>> {
    let presets = presets::all()
        .into_iter()
        .filter(|preset| preset.family == Family::Delay)
        .collect();
    create_egui_editor(
        params.editor_state.clone(),
        RepaintNotifier::new(),
        EguiNiceSettings::default().with_resize_hint(
            nice_plug::prelude::ResizeHint::resizable()
                .with_min_logical_size(LogicalSize::new(720.0, 520.0)),
        ),
        DelayApp {
            params,
            presets,
            gui: None,
            background: assets::Background::default(),
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The panel's four groups, and nothing from the five it holds.
    ///
    /// Listed rather than counted, because a count cannot tell a group that moved from a
    /// group that was swapped for another of the same size.
    #[test]
    fn the_delay_front_end_shows_the_five_groups_it_owns() {
        let ids: Vec<String> = DelayParams::default()
            .param_map()
            .into_iter()
            .map(|(id, _, _)| id)
            .collect();

        for owed in [
            "range", "dtimel", "dfb", "dlevel", "dsend", "moddepth", "ldensity", "lsize", "ldecay",
            "ltone", "llevel", "llines", "ltopo", "lpre", "linfocus", "lmoddep", "lmodrate",
            "lgsep", "duckamt", "swell", "mix", "outgain",
        ] {
            assert!(
                ids.contains(&owed.to_string()),
                "{owed} is not on the panel"
            );
        }

        // The held groups: the network's detail, the tremolo, the feed matrix, the gate
        // and the detuner. A host that saw these would be looking at the Lab.
        for hidden in [
            "lmtxdep", "lmtxrate", "lringamt", "lwidth", "lfreeze", "lmute", "tremrate", "tremlvl",
            "infeedd", "infeedr", "infeedt", "inout", "gatepos", "gatethr", "mpcents", "mpmix",
        ] {
            assert!(
                !ids.contains(&hidden.to_string()),
                "{hidden} leaked onto the panel"
            );
        }

        assert_eq!(ids.len(), 52, "the panel is {} parameters", ids.len());
    }

    /// A delay opens as a delay.
    ///
    /// The identity end of the axis, which is a bank of independent delay lines rather than
    /// the reverb turned down (ADR-0028). The Lab opens at the other end, from the same
    /// group, which is the thing worth checking: one axis, two starting points.
    #[test]
    fn the_delay_opens_at_the_identity_end_of_the_axis() {
        let delay = DelayParams::default();
        assert_eq!(delay.continuum.late_density.default_normalized_value(), 0.0);
        assert_eq!(delay.continuum.late_level.default_normalized_value(), 0.0);

        let lab = crate::ReverbLabParams::default();
        assert_eq!(lab.continuum.late_density.default_normalized_value(), 1.0);
        assert_eq!(lab.continuum.late_level.default_normalized_value(), 1.0);
    }

    /// No Delay-family preset needs a group this front end hides.
    ///
    /// The front end writes only the four groups on its panel, because writing a parameter
    /// the host never registered trips a debug assertion in the wrapper rather than being
    /// ignored. That is safe only while no preset in this family carries a value for one of
    /// the held groups that differs from its default — otherwise the preset would load
    /// quietly wrong. Checked against the settings rather than against the write, so it
    /// fails when a preset changes, not when the panel does.
    #[test]
    fn no_delay_preset_needs_a_group_the_panel_hides() {
        let base = reverb_core::Settings::base();
        let mut wrong: Vec<String> = Vec::new();

        for preset in presets::all()
            .into_iter()
            .filter(|preset| preset.family == Family::Delay)
        {
            let s = &preset.settings;
            let name = preset.name;
            let mut differs = |what: &str, got: f32, want: f32| {
                if (got - want).abs() > 1e-6 {
                    wrong.push(format!("{name} wants {what} {got} against {want}"));
                }
            };

            // The network interior. Pre-delay, injection, the modulation pair and ring
            // separation are NOT here: they are on the panel, because these presets are
            // what proved a delay needs them.
            differs("matrix depth", s.matrix_depth, base.matrix_depth);
            differs("matrix rate", s.matrix_rate, base.matrix_rate);
            differs("width", s.width, base.width);
            differs("ring amount", s.ring_amount, base.ring_amount);

            // The tremolo.
            differs("tremolo rate", s.trem.rate_hz, base.trem.rate_hz);
            differs("tremolo depth", s.trem.depth, base.trem.depth);
            differs("tremolo phase", s.trem.stereo_phase, base.trem.stereo_phase);
            differs("tremolo level", s.levels.trem_level, base.levels.trem_level);

            // The feed matrix, less the send, which belongs to the delay and is shown.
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

            // The gate and the detuner.
            differs(
                "gate threshold",
                s.gate.threshold_db,
                base.gate.threshold_db,
            );
            differs("gate range", s.gate.range_db, base.gate.range_db);
            differs("gate ratio", s.gate.ratio, base.gate.ratio);
            differs("detune cents", s.micropitch_cents, base.micropitch_cents);
            differs("detune mix", s.micropitch_mix, base.micropitch_mix);

            if s.freeze != base.freeze {
                wrong.push(format!("{name} wants freeze"));
            }
            if s.gate_at != base.gate_at {
                wrong.push(format!("{name} wants the gate"));
            }
            if s.trem.shape != base.trem.shape {
                wrong.push(format!("{name} wants a tremolo shape"));
            }
        }

        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    }
}
