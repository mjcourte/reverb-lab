//! The Reverb front end: the tail, and nothing in front of it (ADR-0053).
//!
//! A view of [`dsp_core::Engine`], like the Delay and unlike the Tremolo and Micropitch
//! front ends. It is the Delay seen from the other end of the one axis this project is
//! built on: the same network, the same resolve, the same engine, opened at the dense end
//! instead of the identity end. Nothing here is a second signal path, which is the rule
//! ADR-0028 and ADR-0029 set.
//!
//! Thirty-five of the seventy-eight parameters: the continuum's seven, the tail's five,
//! the network's six, the gate's seven, the dynamics' four and the output's six. The other
//! forty-three are held — the delay's own controls, the early stage and its mix, the
//! tremolo, the feed matrix and the detuner.
//!
//! **There are no early reflections here, and that is the whole shape of this front end.**
//! Not "no controls for them": none at all. The early stage is held at a default that is
//! silent, so what reaches the output is the network and only the network. A room's early
//! pattern is the network walked *down* the density axis — the same structure at a lower
//! density is a pattern of discrete reflections rather than a wash — which is why a
//! separate early stage would be a second way to make the same sound, and ADR-0029 is
//! about exactly that.
//!
//! [`crate::EarlyMixGroup`] was on this panel for a while, as the two controls that say
//! how loud the early stage is and how hard it drives the tail. It is held now. The
//! argument for keeping it had already admitted its own weakness: every reverb preset
//! leaves both at the base value, because `Settings::default` has the early stage silent,
//! so the presets restated the default rather than changing it, and the module header said
//! plainly that nothing would load wrong without it. A control that no preset moves, on a
//! stage this front end does not have, is a control for a stage that belongs to the Lab.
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

pub(crate) mod presets;

#[cfg(test)]
mod tests;

use crate::editor::{
    choice_row, chrome, knob, knobs, picker, scope, section, sweep_picture, title, toggle,
    SweepPicture, SweepVoice, Trace,
};
use dsp_core::fdn::network::mod_phase_turns;
use dsp_core::ModMapping;

use crate::units::DEFAULT_TEMPO;
use crate::VENDOR_NAME;
use crate::{
    audible_halves, ContinuumGroup, DelayRange, DynamicsGroup, EarlyGroup, EarlyMixGroup,
    EngineParams, EngineState, GateGroup, LateGroup, LateMixGroup, LimiterGroup, MicropitchGroup,
    MonitorGroup, OutputGroup, RoutingGroup, TailGroup, TremGroup,
};
use dsp_core::DenormalGuard;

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
    // No limiter on this panel: a ceiling is a mastering control and a reverb is a
    // send. Held at its default, which is -0.3 dB, so the tail is still caught before it
    // clips — the limiter runs, it just is not a knob here.
    // No reverb level on this panel: with no early stage to balance against it is Mix in
    // series with Mix, and all seven presets set it to full. Held there.
    // No reverb mute on this panel: it is one side of the Lab's A/B pair, the other side
    // is in a group this front end already holds, and muting the only stage is the
    // bypass the host already provides.
    pub monitor: MonitorGroup,
    pub late_mix: LateMixGroup,
    pub limiter: LimiterGroup,
    pub early: EarlyGroup,
    pub early_mix: EarlyMixGroup,
    pub trem: TremGroup,
    pub routing: RoutingGroup,
    pub micro: MicropitchGroup,
}

impl ReverbParams {
    /// Every group this front end holds, as `Params`, for walking their parameters.
    fn held_groups(&self) -> [&dyn Params; 8] {
        [
            &self.monitor,
            &self.late_mix,
            &self.limiter,
            &self.early,
            &self.early_mix,
            &self.trem,
            &self.routing,
            &self.micro,
        ]
    }

    /// Bring the held groups' smoothers to their parameters' values.
    ///
    /// A wrapper walks `param_map` to do this at `activate`, and a held group is not in
    /// `param_map` — that is what holding one means. A smoother that is never woken
    /// reads zero for ever, however the parameter itself reads, and the engine reads
    /// several of these smoothed rather than plain: `input_to_reverb` and `input_to_out`
    /// among them, so the panel was silent at every Mix setting, wet and dry alike.
    ///
    /// Held is still the right answer for these groups — the alternative is a parameter
    /// the host can automate and the player cannot see. Holding one simply has a second
    /// obligation attached, and this is it.
    fn wake_held_smoothers(&self, sample_rate: f32) {
        for group in self.held_groups() {
            for (_, ptr, _) in group.param_map() {
                // Safe: the parameter set outlives this call, which is the requirement.
                unsafe { ptr._internal_update_smoother(sample_rate, true) };
            }
        }
    }

    pub fn new(range_state: Arc<AtomicU32>) -> Self {
        Self {
            editor_state: default_state(),

            // The dense end of the axis with the network up, which is what makes this open
            // as a reverb rather than as a delay: `ContinuumGroup::for_delay` is the same
            // group at the other end.
            continuum: ContinuumGroup::default(),
            tail: TailGroup::default(),
            late: LateGroup::default(),
            gate: GateGroup::default(),
            dynamics: DynamicsGroup::default(),
            output: OutputGroup::default(),

            monitor: MonitorGroup::default(),
            late_mix: LateMixGroup::default(),
            limiter: LimiterGroup::default(),
            early: EarlyGroup::new(range_state),
            early_mix: EarlyMixGroup::default(),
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
            late_mix: &self.late_mix,
            tail: &self.tail,
            late: &self.late,
            monitor: &self.monitor,
            trem: &self.trem,
            routing: &self.routing,
            output: &self.output,
            limiter: &self.limiter,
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
        self.params.wake_held_smoothers(buffer_config.sample_rate);
        self.state.activate(
            buffer_config.sample_rate,
            (buffer_config.max_buffer_size as usize).max(1),
        );
        true
    }

    fn reset(&mut self) {
        let p = &self.params;
        let (early, late) = audible_halves(p.early.delay_mute.value(), p.monitor.late_mute.value());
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
    /// Which preset the picker is showing, which is editor state and not a parameter:
    /// the host saves where the controls stand, and the name is only how they got there.
    preset: Showing,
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
        panel(
            ui,
            &self.params,
            &self.presets,
            &gui.param_setter(),
            &mut self.preset,
        );
    }
}

/// Every shown control's normalized value, in `param_map` order.
///
/// Taken from the parameter set rather than from a list written out beside it, so it
/// covers exactly what this front end exposes and cannot fall behind it when a group is
/// held or shown. It is what lets the preset name clear itself the moment a knob moves,
/// which the other front ends get from a `still_applies` written per preset — these
/// presets are shared with the Lab and carry a whole `Settings`, so there is no such
/// list here to compare against.
fn shown_values(p: &ReverbParams) -> Vec<f32> {
    p.param_map()
        .into_iter()
        // Safe: the parameter set outlives this call, which is the whole requirement.
        .map(|(_, ptr, _)| unsafe { ptr.modulated_normalized_value() })
        .collect()
}

/// Which preset is showing, and what the panel looked like when it was applied.
pub(crate) type Showing = Option<(usize, Vec<f32>)>;

fn preset_row(
    ui: &mut egui::Ui,
    p: &ReverbParams,
    presets: &[presets::Preset],
    setter: &ParamSetter,
    showing: &mut Showing,
) {
    if showing
        .as_ref()
        .is_some_and(|(_, applied)| shown_values(p) != *applied)
    {
        *showing = None;
    }

    ui.label("Presets");
    egui::ComboBox::from_id_salt("reverb-presets")
        .selected_text(showing.as_ref().map_or("", |(i, _)| presets[*i].name))
        .width(180.0)
        .show_ui(ui, |ui| {
            for (i, preset) in presets.iter().enumerate() {
                let picked = showing.as_ref().is_some_and(|(j, _)| *j == i);
                if ui
                    .selectable_label(picked, preset.name)
                    .on_hover_text(preset.note)
                    .clicked()
                {
                    presets::apply(preset, p, setter);
                    *showing = Some((i, shown_values(p)));
                }
            }
        });
}

pub fn panel(
    ui: &mut egui::Ui,
    p: &ReverbParams,
    presets: &[presets::Preset],
    setter: &ParamSetter,
    showing: &mut Showing,
) -> egui::Vec2 {
    chrome(ui, "bitshop-reverb", MIN_SIZE, |ui| {
        title(ui, TITLE, |ui| {
            preset_row(ui, p, presets, setter, showing);
            // "Input" as the four delays label it: the menu says what arrives, and what
            // leaves is decided by the pans and the width (ADR-0069). It is set once when
            // the patch goes together and then left alone, which is what the header is
            // for — and it grows the header sideways rather than the Output box taller.
            picker(ui, "Input", &p.output.channel_mode, setter);
        });

        // One row across the top, as the four delays have it: the controls that are about
        // the plugin's output rather than about its tail, where the eye expects them.
        // No Ceiling — a limiter is a mastering control and a reverb is a send. It still
        // runs, held at its default; see `ReverbParams`.
        ui.horizontal_top(|ui| {
            section(ui, "Ducking", None, |ui| {
                knobs(ui, |ui| {
                    knob(ui, "Duck", &p.dynamics.duck_amount, setter);
                    knob(ui, "Threshold", &p.dynamics.duck_threshold, setter);
                    knob(ui, "Release", &p.dynamics.duck_release, setter);
                    knob(ui, "Swell", &p.dynamics.swell, setter);
                });
            });

            // Last in the row, which is what puts it top right — the four delays pack
            // their top row the same way. Not a right-aligned layout: the panel sizes
            // itself from its contents, so a layout that fills the available width
            // measures four thousand points wide and the window opens at it.
            section(ui, "Output", None, |ui| {
                knobs(ui, |ui| {
                    knob(ui, "Wet HP", &p.output.post_highpass, setter);
                    knob(ui, "Wet LP", &p.output.post_lowpass, setter);
                    knob(ui, "Mix", &p.output.mix, setter);
                    knob(ui, "Out Gain", &p.output.output_gain, setter);
                });
            });
        });

        ui.horizontal_top(|ui| {
            // One box, not three. "Reverb", "Tail" and "Network" were the Lab's own
            // grouping, where they separate the late stage from the delay stage in front
            // of it; here there is no other stage to be separate from, so the three
            // borders only made the reader hunt for which box a reverb control was filed
            // under. Density leads, because it is the control that walks the panel from a
            // wash back to a pattern of discrete reflections, and the rest of the box is
            // what that position is heard as (ADR-0028).
            section(ui, "Reverb", None, |ui| {
                knobs(ui, |ui| {
                    knob(ui, "Density", &p.continuum.late_density, setter);
                    knob(ui, "Size", &p.continuum.late_size, setter);
                    knob(ui, "Decay", &p.continuum.late_decay, setter);
                    knob(ui, "Tone", &p.continuum.late_tone, setter);
                });
                // Input Focus and Ring Sep read as their parameters' own names. "Reverb
                // In" was neither of those things: it is where the input enters the
                // network, not how hard it drives it, and it pairs with Topology below.
                knobs(ui, |ui| {
                    knob(ui, "Pre-delay", &p.tail.late_predelay, setter);
                    knob(ui, "Input Focus", &p.tail.late_input_focus, setter);
                    knob(ui, "Ring", &p.late.late_ring_amount, setter);
                    knob(ui, "Ring Sep", &p.tail.late_group_separation, setter);
                });
                // `knobs` is four to a row, so the ninth sits alone whichever row it is
                // put in. Last, where the selects follow it, it reads as the end of the
                // knobs rather than as a row that ran out.
                knob(ui, "Width", &p.late.late_width, setter);
                choice_row(ui, "Lines", &p.continuum.late_lines, setter);
                choice_row(ui, "Topology", &p.continuum.late_topology, setter);

                toggle(ui, "Freeze", &p.late.late_freeze, setter);
            });

            // The modulation keeps its own box, because the picture is what makes the
            // four controls under it mean anything: two move the read heads and two move
            // the matrix, and nothing but the trace says they are the same kind of thing
            // or shows what either is doing.
            section(ui, "Modulation", None, |ui| {
                let picture = tail_sweep(p);
                let traces: Vec<Trace<'_>> = picture
                    .rows
                    .iter()
                    // Every line at the same weight: none of them is the subject, and
                    // fading the later ones would read as a depth ordering the network
                    // does not have.
                    .map(|points| Trace {
                        points,
                        weight: 1.0,
                    })
                    .collect();
                scope(
                    ui,
                    egui::vec2(SCOPE_WIDTH, SCOPE_HEIGHT),
                    &traces,
                    (-picture.half_ms, picture.half_ms),
                    0.0,
                    picture.cycle_ms,
                    " ms",
                );
                ui.add_space(SCOPE_KNOB_GAP);
                knobs(ui, |ui| {
                    knob(ui, "Mod Depth", &p.tail.late_mod_depth, setter);
                    knob(ui, "Mod Rate", &p.tail.late_mod_rate, setter);
                    knob(ui, "Matrix Depth", &p.late.late_matrix_depth, setter);
                    knob(ui, "Matrix Rate", &p.late.late_matrix_rate, setter);
                });
            });

            // Gated reverb is a reverb sound rather than a utility, which is why the gate
            // is on this panel and not on the Delay's.
            section(ui, "Gate", None, |ui| {
                choice_row(ui, "Position", &p.gate.gate_position, setter);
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
        });
    })
}

pub fn create(params: Arc<ReverbParams>) -> Option<EguiEditor<ReverbApp>> {
    let presets = presets::all();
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
            preset: None,
        },
    )
}

/// How wide and tall the tail-modulation picture is drawn.
const SCOPE_WIDTH: f32 = 300.0;
const SCOPE_HEIGHT: f32 = 128.0;
/// The picture is a box with a border; the knobs below want to be clear of it.
const SCOPE_KNOB_GAP: f32 = 10.0;

/// Where every line's read head goes over one cycle of the tail's modulation.
///
/// Built from [`sweep_picture`], which runs the same [`Lfo`](dsp_core::Lfo) and
/// [`swept_position`](dsp_core::swept_position) the network runs, and from
/// [`mod_phase_turns`], which is the network's own phase law rather than a guess at it.
/// A picture drawn from its own idea of the waveform is a second implementation of it.
///
/// Every line is drawn, not a representative few, because the spread *is* the subject: the
/// network puts `n` lines at `i/n` turns so that no two sweeps ever align, and a picture
/// showing four of sixteen would make that look like a chorus.
///
/// The network adds its offset in samples straight onto the read position, so the mapping
/// is [`ModMapping::Linear`]. Under it the excursion does not depend on where a line rests
/// — `pos - centre` comes to `depth * m` whatever the centre — so every line is given the
/// same nominal resting time and the curves differ by phase alone, which is exactly what
/// the network does to them. The Fdn's own oscillator is constructed with no shape, skew,
/// bias or jitter set, so those are zero here for the same reason.
fn tail_sweep(p: &ReverbParams) -> SweepPicture {
    let lines = p.continuum.late_lines.value().count();
    let voices: Vec<SweepVoice> = (0..lines)
        .map(|i| SweepVoice {
            centre_ms: 0.0,
            depth_scale: 1.0,
            phase_turns: mod_phase_turns(i, lines),
        })
        .collect();
    sweep_picture(
        &voices,
        p.tail.late_mod_depth.value(),
        p.tail.late_mod_rate.value(),
        0.0,
        0.0,
        0.0,
        0.0,
        ModMapping::Linear,
    )
}
