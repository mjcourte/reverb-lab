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
    choice_row, chrome, group, knob, knobs, picker, scope, section, title, toggle, user_bank_row,
    Trace, UserBank, KNOB_WIDTH, ROW_SPACING, SCOPE_POINTS,
};
use dsp_core::Lfo;

use crate::units::DEFAULT_TEMPO;
use crate::VENDOR_NAME;
use crate::{
    audible_halves, ContinuumGroup, DelayRange, DynamicsGroup, EarlyGroup, EarlyMixGroup,
    EngineParams, EngineState, GateGroup, LateGroup, LateMixGroup, LimiterGroup, MicropitchGroup,
    MonitorGroup, NetworkShapeGroup, OutputGroup, RoutingGroup, TailGroup, TremGroup,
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
    // No gate on this panel. Gated reverb is a real sound, but it is a sound the host
    // already makes with a gate after this plugin, and keeping it here cost the panel a
    // column for seven controls that are not about the tail. The code stays: it is a
    // front end of its own waiting to happen, not something to delete.
    pub network_shape: NetworkShapeGroup,
    pub gate: GateGroup,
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
    pub(crate) fn held_groups(&self) -> [&dyn Params; 10] {
        [
            &self.network_shape,
            &self.gate,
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
            network_shape: NetworkShapeGroup::default(),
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
            network_shape: &self.network_shape,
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
    /// The player's own presets, which are files rather than a table in the source and
    /// so keep their own listing. Editor state for the same reason `preset` is.
    bank: UserBank,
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
            &mut self.bank,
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

/// Which preset is showing, the panel as last seen, and whether its values have landed.
///
/// The third field is the one that is not obvious. `set_parameter` asks the *host* to
/// change the value; the host hands it back on a later frame, so reading the panel on the
/// frame a preset is clicked gives the values from before it was applied. Comparing
/// against those cleared the name on the very next frame, every time, which is why this
/// picker showed nothing while every other front end's showed the preset.
///
/// So the snapshot chases the panel until it stops moving, and only then becomes the
/// thing a knob is judged against. That costs a frame or two in which a deliberate move
/// is absorbed, and it is robust to a host taking any number of frames to land a value,
/// which guessing a fixed number of frames would not be.
pub(crate) type Showing = Option<(usize, Vec<f32>, bool)>;

fn preset_row(
    ui: &mut egui::Ui,
    p: &ReverbParams,
    presets: &[presets::Preset],
    setter: &ParamSetter,
    showing: &mut Showing,
) {
    if let Some((_, seen, landed)) = showing.as_mut() {
        let now = shown_values(p);
        if *landed {
            if now != *seen {
                *showing = None;
            }
        } else if now == *seen {
            *landed = true;
        } else {
            *seen = now;
        }
    }

    ui.label("Presets");
    egui::ComboBox::from_id_salt("reverb-presets")
        .selected_text(showing.as_ref().map_or("", |(i, _, _)| presets[*i].name))
        .width(180.0)
        .show_ui(ui, |ui| {
            for (i, preset) in presets.iter().enumerate() {
                let picked = showing.as_ref().is_some_and(|(j, _, _)| *j == i);
                if ui
                    .selectable_label(picked, preset.name)
                    .on_hover_text(preset.note)
                    .clicked()
                {
                    presets::apply(preset, p, setter);
                    *showing = Some((i, shown_values(p), false));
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
    bank: &mut UserBank,
) -> egui::Vec2 {
    chrome(ui, "bitshop-reverb", MIN_SIZE, |ui| {
        title(ui, TITLE, |ui| {
            preset_row(ui, p, presets, setter, showing);
            user_bank_row(ui, bank, &[p as &dyn Params], &p.held_groups(), setter);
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
                // No Topology, Ring, Ring Sep or Input Focus. Measured against Scatter at
                // sixteen lines they move nothing an ear is given to notice: density,
                // mixing time and T60 are flat across every ring count, and the first
                // three only do anything once the fourth is up. Focus itself measures as
                // close to a level trade — 4.6 dB down at full, almost nothing at a
                // quarter and a half. The Lab keeps all four; here Scatter is the reverb
                // and the injection pattern is a thing to sweep rather than to set
                // (`--bin topology`, `--bin distribution`).
                knobs(ui, |ui| {
                    knob(ui, "Pre-delay", &p.tail.late_predelay, setter);
                    knob(ui, "Width", &p.late.late_width, setter);
                });
                choice_row(ui, "Lines", &p.continuum.late_lines, setter);

                toggle(ui, "Freeze", &p.late.late_freeze, setter);
            });

            // The modulation keeps its own box, because the picture is what makes the
            // four controls under it mean anything: two move the read heads and two move
            // the matrix, and nothing but the trace says they are the same kind of thing
            // or shows what either is doing.
            section(ui, "Modulation", None, |ui| {
                let (rows, window_ms) = mod_traces(p);
                // Drawn in the order the captions below read, and all at full weight:
                // none of the three is the subject, and fading the later ones would say
                // there is an ordering among them when there is not.
                let traces: Vec<Trace<'_>> = rows
                    .iter()
                    .map(|points| Trace {
                        points,
                        weight: 1.0,
                    })
                    .collect();
                // Centred over the knob rows, which are wider than the picture. The box
                // is given their exact width rather than the available one: a layout
                // that centres by filling what it is offered measures four thousand
                // points wide during the headless pass, where nothing bounds it.
                let row_width = 4.0 * KNOB_WIDTH + 3.0 * ROW_SPACING;
                ui.allocate_ui_with_layout(
                    egui::vec2(row_width, SCOPE_HEIGHT),
                    egui::Layout::top_down(egui::Align::Center),
                    |ui| {
                        scope(
                            ui,
                            egui::vec2(SCOPE_WIDTH, SCOPE_HEIGHT),
                            &traces,
                            (-1.0, 1.0),
                            0.0,
                            window_ms,
                            "",
                        );
                    },
                );
                ui.add_space(SCOPE_KNOB_GAP);
                // Captioned by what each pair moves, because "Mod" and "Matrix" named
                // neither: all three are modulation, and only one of them is the matrix.
                // The three targets are different parts of the network and the picture
                // above shows all three, so the names have to be the picture's names.
                knobs(ui, |ui| {
                    group(ui, "Line Length", 2, |ui| {
                        knob(ui, "Depth", &p.tail.late_mod_depth, setter);
                        knob(ui, "Rate", &p.tail.late_mod_rate, setter);
                    });
                    group(ui, "Feedback Matrix", 2, |ui| {
                        knob(ui, "Depth", &p.late.late_matrix_depth, setter);
                        knob(ui, "Rate", &p.late.late_matrix_rate, setter);
                    });
                });
                knobs(ui, |ui| {
                    group(ui, "Input Spread", 2, |ui| {
                        knob(ui, "Depth", &p.late.late_dist_depth, setter);
                        knob(ui, "Rate", &p.late.late_dist_rate, setter);
                    });
                });
                knobs(ui, |ui| {
                    // Four under one caption rather than two under it twice: they shape
                    // one oscillator between them, and a caption repeated reads as two
                    // groups that happen to share a name.
                    group(ui, "Line Shape", 4, |ui| {
                        knobs(ui, |ui| {
                            knob(ui, "Shape", &p.tail.late_mod_shape, setter);
                            knob(ui, "Skew", &p.tail.late_mod_skew, setter);
                            knob(ui, "Bias", &p.tail.late_mod_bias, setter);
                            knob(ui, "Jitter", &p.tail.late_mod_jitter, setter);
                        });
                    });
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
            bank: UserBank::new("reverb"),
        },
    )
}

/// How wide and tall the tail-modulation picture is drawn.
const SCOPE_WIDTH: f32 = 300.0;
const SCOPE_HEIGHT: f32 = 128.0;
/// The picture is a box with a border; the knobs below want to be clear of it.
const SCOPE_KNOB_GAP: f32 = 10.0;

/// What each of the three modulators is doing, over the slowest one's cycle.
///
/// Sixteen phase-spread sines was the honest picture of the line sweep and an unreadable
/// one: at the line counts this panel offers it draws a braid, and a braid says "they are
/// spread" and nothing else — not the depth, not the rate, not the waveform. Since the
/// box now carries three modulators aimed at three different parts of the network, one
/// trace each is both the readable picture and the truthful one, and the captions under it
/// are the key.
///
/// Normalised to each modulator's own depth rather than drawn in its own units, because
/// milliseconds of read offset, a position in scatter space and a share of the injection
/// pattern have no axis in common. What the picture answers is the question the three
/// controls actually raise: what shape is each one, how fast, and are they in step.
///
/// Built from [`Lfo`](dsp_core::Lfo) directly — the same oscillator all three run — so the
/// waveform here cannot drift from the waveform played. The line sweep carries this panel's
/// shape, skew, bias and jitter; the other two run the plain sine the network gives them.
///
/// The window is the slowest modulator's cycle, so a fast one draws several cycles and
/// reads as fast. Drawing each over its own cycle would make every rate look identical.
fn mod_traces(p: &ReverbParams) -> (Vec<Vec<f32>>, f32) {
    let rates = [
        p.tail.late_mod_rate.value(),
        p.late.late_matrix_rate.value(),
        p.late.late_dist_rate.value(),
    ];
    let depths = [
        p.tail.late_mod_depth.value(),
        p.late.late_matrix_depth.value(),
        p.late.late_dist_depth.value(),
    ];
    // The slowest rate sets the window. A modulator at zero depth is not drawn and so has
    // no say in it; with all three silent any window will do.
    let slowest = rates
        .iter()
        .zip(depths.iter())
        .filter(|(_, d)| **d > 0.0)
        .map(|(r, _)| r.max(1e-4))
        .fold(f32::INFINITY, f32::min);
    let window_secs = if slowest.is_finite() {
        1.0 / slowest
    } else {
        1.0
    };

    let mut rows = Vec::with_capacity(3);
    for (i, (rate, depth)) in rates.iter().zip(depths.iter()).enumerate() {
        let rate = rate.max(1e-4);
        // One sample per scope point across the whole window, whatever the rate, so a fast
        // modulator draws its several cycles inside it.
        let mut lfo = Lfo::new(rate, SCOPE_POINTS as f32 / window_secs);
        if i == 0 {
            lfo.set_shape_axis(p.tail.late_mod_shape.value());
            lfo.set_skew(p.tail.late_mod_skew.value());
            lfo.set_bias(p.tail.late_mod_bias.value());
            lfo.set_jitter(p.tail.late_mod_jitter.value());
        }
        // Scaled by its own depth against the largest in play, so a modulator turned down
        // draws smaller than one turned up and one at zero draws flat.
        let reach = depths.iter().cloned().fold(0.0f32, f32::max).max(1e-6);
        let scale = depth / reach;
        let mut row = Vec::with_capacity(SCOPE_POINTS + 1);
        for _ in 0..=SCOPE_POINTS {
            // The spread sweep is unipolar in the network, so it is unipolar here too.
            let v = if i == 2 {
                0.5 + 0.5 * lfo.value()
            } else {
                lfo.value()
            };
            row.push(v * scale);
            lfo.advance(1);
        }
        rows.push(row);
    }
    (rows, window_secs * 1000.0)
}
