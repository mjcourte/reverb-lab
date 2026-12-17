//! The Phaser front end: an allpass cascade and nothing else.
//!
//! Notches and not stages, because a null needs two sections and an odd count cannot reach
//! one. Depth sums against a dry path held at unity rather than crossfading away from it,
//! because the notches *are* the interference between the cascade and the dry and a full-wet
//! allpass passes everything. The sweep is a centre and a span in octaves, because what the
//! ear hears is the ratio. `README.md` has the reasoning for each of
//! those; what is repeated here is only what a reader of this file needs in order not to
//! undo one of them.
//!
//! The parameters keep the ids, ranges and defaults Modulation's Phase section had, so a
//! patch written there reads back identically here. The class id does not, so a saved
//! session reaching for Modulation does not find this — the cost of the split, recorded.
//!
//! `dsp-core/src/effects/README.md` for why this is its own plugin rather than a position
//! on Modulation's axis, ADR-0029 for why the sweep is knobs and not a mode switch, and
//! issue No. 74 for why the presets are a local table of figures.

pub(crate) mod help;
mod notch;
mod presets;
#[cfg(test)]
mod tests;

pub use notch::{configure, notch_setting, notch_trace, NotchSetting, NotchTrace, SCOPE_CYCLES};
pub use presets::{Preset, PRESETS};

use nice_plug::context::gui::GuiContext;
use nice_plug::editor::dpi::LogicalSize;
use nice_plug::prelude::*;
use nice_plug_egui::{
    baseview, create_egui_editor, EguiEditor, EguiEditorState, EguiNiceSettings, Frame,
    NiceEguiApp, RepaintNotifier,
};
use std::num::NonZeroU32;
use std::sync::Arc;

use crate::editor::{
    chrome, grid_row, knob, knob_switched, knobs, scope, section, steps, title, user_bank_row,
    Trace, UserBank, KNOB_WIDTH,
};
use crate::params::GAIN_SMOOTH_MS;
use crate::units::TempoDivision;
use crate::units::{set_host_tempo, DEFAULT_TEMPO, HALF_TURN_DEGREES};
use crate::VENDOR_NAME;
use dsp_core::effects::phaser::{MAX_BREAK_HZ, MIN_BREAK_HZ};
use dsp_core::{DenormalGuard, LfoShape, Phaser};
use std::sync::atomic::AtomicU32;

/// The name on the panel and the name the host lists, which are one fact.
const TITLE: &str = "BitShop Phaser";

/// How small the window may be dragged. Below this the sections start to clip.
pub(crate) const MIN_SIZE: egui::Vec2 = egui::Vec2::new(660.0, 340.0);

/// The scope's box, in points.
///
/// Wide enough to sit under the controls rather than beside them, which is the shape the
/// tremolo's cycle has for the same reason: a picture that describes every knob above it
/// should span them. Shorter than that one, because this panel's controls are a single
/// row and a square box under them would make the picture the larger half of the window.
const SCOPE_WIDTH: f32 = 470.0;
const SCOPE_HEIGHT: f32 = 190.0;

/// Between the picture and the row of controls under it.
///
/// The box has a border, and the controls hard against it read as part of the drawing.
const SCOPE_KNOB_GAP: f32 = 10.0;

/// The window this front end opens at, for `cargo xtask render` and the glyph test, which
/// need a size without building a window to ask one.
pub fn size() -> (u32, u32) {
    crate::headless::FrontEnd::Phaser.measured_size()
}

#[derive(Params)]
pub struct PhaserParams {
    pub editor_state: Arc<EguiEditorState>,

    #[id = "phnotch"]
    pub notches: IntParam,
    #[id = "phrate"]
    pub rate: FloatParam,
    #[id = "phsync"]
    pub sync: BoolParam,
    #[id = "phdiv"]
    pub rate_div: EnumParam<TempoDivision>,
    #[id = "phshape"]
    pub shape: FloatParam,
    #[id = "phskew"]
    pub skew: FloatParam,
    #[id = "phcentre"]
    pub centre: FloatParam,
    #[id = "phspan"]
    pub span: FloatParam,
    #[id = "phfb"]
    pub feedback: FloatParam,
    #[id = "phdepth"]
    pub depth: FloatParam,
    #[id = "phphase"]
    pub stereo_phase: FloatParam,

    #[id = "outgain"]
    pub output_gain: FloatParam,

    /// The last tempo the host reported, for the panel to draw a synced sweep with.
    #[persist = "tempo"]
    pub tempo: Arc<AtomicU32>,
}

impl Default for PhaserParams {
    fn default() -> Self {
        Self {
            editor_state: default_state(),

            // Notches and not stages, because notches are what is heard and because a
            // stage count has a wrong answer. Each section is a quarter turn at the
            // break, so an odd count cannot reach the half turn a null needs; exposing
            // the pair count leaves nothing to round.
            notches: IntParam::new("Notches", 2, IntRange::Linear { min: 1, max: 6 }),

            rate: FloatParam::new(
                "Notch Rate",
                0.3,
                FloatRange::Skewed {
                    min: 0.02,
                    max: 20.0,
                    factor: FloatRange::skew_factor(-1.5),
                },
            )
            .with_unit(" Hz")
            .with_value_to_string(formatters::v2s_f32_rounded(2)),

            // Eighths at the default tempo is 4 Hz, which is a phaser that moves rather
            // than one that crawls — the free Rate defaults slower because a knob invites
            // being turned and a division does not.
            sync: BoolParam::new("Notch Sync", false),
            rate_div: EnumParam::new("Notch Div", TempoDivision::Eighth),

            // The axis, with the three named shapes as places to stand on it: -1
            // triangle, 0 sine, +1 square. A knob and not a menu, because the places
            // between them are the point — ADR-0029 and R78, which is why the tremolo's
            // and the chorus's shapes are knobs too. The readout names a landmark when it
            // is standing on one, so the panel can still say "Triangle".
            //
            // Triangle rather than the tremolo's sine, because that is where the menu
            // this replaced started and the default sound does not change under a control
            // that was only meant to gain the places in between.
            shape: FloatParam::new(
                "Notch Shape",
                LfoShape::Triangle.position(),
                FloatRange::Linear {
                    min: -1.0,
                    max: 1.0,
                },
            )
            .with_value_to_string(Arc::new(|v| {
                let name = LfoShape::nearest(v);
                if (v - name.position()).abs() < 1e-3 {
                    format!("{name:?}")
                } else {
                    format!("{v:+.2}")
                }
            })),

            skew: FloatParam::new(
                "Notch Skew",
                0.0,
                FloatRange::Linear {
                    min: -1.0,
                    max: 1.0,
                },
            )
            .with_value_to_string(formatters::v2s_f32_rounded(2)),

            centre: FloatParam::new(
                "Notch Centre",
                600.0,
                FloatRange::Skewed {
                    min: MIN_BREAK_HZ,
                    max: MAX_BREAK_HZ,
                    factor: FloatRange::skew_factor(-2.0),
                },
            )
            .with_unit(" Hz")
            .with_value_to_string(formatters::v2s_f32_rounded(0)),

            // Octaves because the sweep is geometric: a span that is right at 200 Hz is
            // inaudible at 2 kHz written in hertz.
            span: FloatParam::new("Notch Span", 4.0, FloatRange::Linear { min: 0.0, max: 8.0 })
                .with_unit(" oct")
                .with_value_to_string(formatters::v2s_f32_rounded(2)),

            feedback: FloatParam::new(
                "Notch Feedback",
                0.0,
                FloatRange::Linear {
                    min: 0.0,
                    max: 0.875,
                },
            )
            .with_unit(" %")
            .with_value_to_string(formatters::v2s_f32_percentage(0))
            .with_string_to_value(formatters::s2v_f32_percentage()),

            depth: FloatParam::new(
                "Notch Depth",
                1.0,
                FloatRange::Linear { min: 0.0, max: 1.0 },
            )
            .with_unit(" %")
            .with_value_to_string(formatters::v2s_f32_percentage(0))
            .with_string_to_value(formatters::s2v_f32_percentage()),

            // Degrees, because that is what a player means by "the other side of the
            // cycle"; the component takes turns, and `notch_setting` is where the two
            // meet. Half a turn is the whole travel: beyond it the sides simply swap.
            stereo_phase: FloatParam::new(
                "Notch Phase",
                0.0,
                FloatRange::Linear {
                    min: 0.0,
                    max: HALF_TURN_DEGREES,
                },
            )
            .with_unit(" \u{b0}")
            .with_value_to_string(formatters::v2s_f32_rounded(0)),

            tempo: Arc::new(AtomicU32::new(DEFAULT_TEMPO.to_bits())),

            output_gain: FloatParam::new(
                "Out Gain",
                1.0,
                FloatRange::Linear { min: 0.0, max: 2.0 },
            )
            .with_smoother(SmoothingStyle::Linear(GAIN_SMOOTH_MS))
            .with_value_to_string(formatters::v2s_f32_rounded(2)),
        }
    }
}

pub fn default_state() -> Arc<EguiEditorState> {
    let (w, h) = if crate::editor::measuring() {
        (MIN_SIZE.x as u32, MIN_SIZE.y as u32)
    } else {
        size()
    };
    EguiEditorState::from_size(LogicalSize::new(w as f64, h as f64), 1.0)
}

pub struct BitShopPhaser {
    params: Arc<PhaserParams>,
    phase: Phaser,
}

impl Default for BitShopPhaser {
    fn default() -> Self {
        Self {
            params: Arc::new(PhaserParams::default()),
            phase: Phaser::new(48_000.0),
        }
    }
}

impl Plugin for BitShopPhaser {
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

    type Editor = EguiEditor<PhaserApp>;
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
        self.phase.prepare(buffer_config.sample_rate);
        true
    }

    fn reset(&mut self) {
        self.phase.reset();
    }

    fn process(
        &mut self,
        buffer: &mut Buffer,
        _aux: &mut AuxiliaryBuffers,
        context: &mut impl ProcessContext<Self>,
    ) -> ProcessStatus {
        let _denormals = DenormalGuard::new();

        let n = buffer.samples();
        let p = Arc::clone(&self.params);

        // Set once per block, as `Micropitch::set_mix` is in its own front end. Depth is a
        // knob rather than a swept control, so what a block boundary costs it is a step
        // the size of one gesture's worth of movement.
        //
        // The tempo first: `notch_setting` reads it back out when Sync is on, and so does
        // the panel, which is what keeps the drawn sweep and the played one the same.
        set_host_tempo(
            &p.tempo,
            context.transport().tempo.unwrap_or(DEFAULT_TEMPO as f64) as f32,
        );
        // Through `configure` rather than setter by setter, so the scope and the tests
        // drive the same cascade this does.
        configure(&mut self.phase, &notch_setting(&p));

        let channels = buffer.as_slice();
        let (left, right) = channels.split_at_mut(1);
        let (left, right) = (&mut left[0][..n], &mut right[0][..n]);

        self.phase.process_in_place(left, right);

        for k in 0..n {
            let gain = p.output_gain.smoothed.next();
            left[k] *= gain;
            right[k] *= gain;
        }

        ProcessStatus::Normal
    }
}

impl ClapPlugin for BitShopPhaser {
    const CLAP_ID: &'static str = "dev.bitshop.phaser";
    const CLAP_DESCRIPTION: Option<&'static str> =
        Some("An allpass cascade, whose notches sit where no delay can put them");
    const CLAP_MANUAL_URL: Option<&'static str> = Some(Self::URL);
    const CLAP_SUPPORT_URL: Option<&'static str> = None;
    const CLAP_FEATURES: &'static [ClapFeature] = &[
        ClapFeature::AudioEffect,
        ClapFeature::Stereo,
        ClapFeature::PhaseVocoder,
    ];
}

impl Vst3Plugin for BitShopPhaser {
    // Exactly 16 bytes, stable forever, and distinct from every other plugin this crate
    // exports: `every_exported_plugin_has_an_identity_of_its_own` is what enforces the last.
    const VST3_CLASS_ID: [u8; 16] = *b"BitShopPhaser001";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] =
        &[Vst3SubCategory::Fx, Vst3SubCategory::Modulation];
}

pub struct PhaserApp {
    params: Arc<PhaserParams>,
    gui: Option<GuiContext>,
    /// Which preset the picker is showing, if the patch is still that preset.
    ///
    /// Editor state rather than a parameter, for the reason `modulation::ModulationApp`
    /// gives: which preset a patch came from is not something the host should save or
    /// automate, and a reloaded session showing no name is telling the truth about a patch
    /// it cannot know the origin of.
    preset: Option<usize>,
    /// The player's own presets, which are files rather than a table in the source
    /// and so keep their own listing. Editor state for the same reason `preset` is.
    bank: UserBank,
}

impl NiceEguiApp for PhaserApp {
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
            &gui.param_setter(),
            &mut self.preset,
            &mut self.bank,
        );
    }
}

/// The panel itself, taking only what it draws from, so it is reachable without a host.
/// See `tremolo::panel` for why `ui` cannot be that entry point.
pub fn panel(
    ui: &mut egui::Ui,
    p: &PhaserParams,
    setter: &ParamSetter,
    preset: &mut Option<usize>,
    bank: &mut UserBank,
) -> egui::Vec2 {
    chrome(ui, "bitshop-phaser", MIN_SIZE, |ui| {
        title(ui, TITLE, |ui| {
            preset_row(ui, p, setter, preset);
            // Beside the factory picker, not under it: they answer the same question,
            // and a player looking for "where are my presets" looks where presets are.
            user_bank_row(ui, bank, &[p as &dyn Params], &[], setter);
        });

        ui.horizontal_top(|ui| {
            section(ui, "Phase", None, |ui| {
                // A count, so buttons: six values on a knob sit a fifth of a travel apart
                // and the control reads as though it sticks.
                steps(ui, "Notches", &p.notches, setter);
                // Where the sweep goes and how hard it bites. What shape it travels in
                // belongs under the picture of that shape, which is the Sweep section.
                knobs(ui, |ui| {
                    knob(ui, "Centre", &p.centre, setter);
                    knob(ui, "Span", &p.span, setter);
                    // The switch sits in this cell because it speaks only about this
                    // knob: on, the division drives the sweep and the Hz knob is not in
                    // the path at all.
                    knob_switched(ui, "Rate", &p.rate, &p.rate_div, &p.sync, setter);
                });
                knobs(ui, |ui| {
                    knob(ui, "Feedback", &p.feedback, setter);
                    knob(ui, "Depth", &p.depth, setter);
                });
            });

            // The sweep, drawn from the same derivation `process` runs on, with the
            // controls that decide its shape under the drawing of it as the tremolo's
            // are. Beside the Phase column rather than under it: the two are the same
            // height this way, and stacked they make a window twice as tall as it is
            // wide for a panel of eight controls.
            section(ui, "Sweep", None, |ui| {
                let trace = notch_trace(&notch_setting(p));
                let traces: Vec<Trace<'_>> = trace
                    .rows
                    .iter()
                    .enumerate()
                    .map(|(i, points)| Trace {
                        points,
                        // The left channel is the subject and the right is context, so it
                        // fades rather than competes.
                        weight: 1.0 - 0.3 * i as f32,
                    })
                    .collect();
                scope(
                    ui,
                    egui::vec2(SCOPE_WIDTH, SCOPE_HEIGHT),
                    &traces,
                    (trace.low_hz, trace.high_hz),
                    trace.centre_hz,
                    trace.cycle_ms,
                    " Hz",
                );
                ui.add_space(SCOPE_KNOB_GAP);
                // Centred beneath the picture, as the tremolo's four are.
                const SHAPE_KNOBS: usize = 3;
                let row = SHAPE_KNOBS as f32 * KNOB_WIDTH;
                grid_row(ui, ((SCOPE_WIDTH - row) * 0.5).max(0.0), |ui| {
                    knob(ui, "Shape", &p.shape, setter);
                    knob(ui, "Skew", &p.skew, setter);
                    knob(ui, "Stereo", &p.stereo_phase, setter);
                });
            });

            section(ui, "Output", None, |ui| {
                knob(ui, "Out Gain", &p.output_gain, setter);
            });
        });
    })
}

/// The preset list, as a dropdown that never shows a selection the controls have left.
fn preset_row(
    ui: &mut egui::Ui,
    p: &PhaserParams,
    setter: &ParamSetter,
    showing: &mut Option<usize>,
) {
    if showing.is_some_and(|i| !PRESETS[i].still_applies(p)) {
        *showing = None;
    }

    ui.label("Presets");
    egui::ComboBox::from_id_salt("phaser-presets")
        .selected_text(showing.map_or("", |i| PRESETS[i].name))
        .width(180.0)
        .show_ui(ui, |ui| {
            for (i, preset) in PRESETS.iter().enumerate() {
                if ui
                    .selectable_label(*showing == Some(i), preset.name)
                    .on_hover_text(preset.note)
                    .clicked()
                {
                    preset.apply(p, setter);
                    *showing = Some(i);
                }
            }
        });
}

pub fn create(params: Arc<PhaserParams>) -> Option<EguiEditor<PhaserApp>> {
    create_egui_editor(
        params.editor_state.clone(),
        RepaintNotifier::new(),
        EguiNiceSettings::default().with_resize_hint(
            nice_plug::prelude::ResizeHint::resizable()
                .with_min_logical_size(LogicalSize::new(MIN_SIZE.x, MIN_SIZE.y)),
        ),
        PhaserApp {
            params,
            gui: None,
            preset: None,
            bank: UserBank::new("phaser"),
        },
    )
}
