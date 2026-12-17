//! The panel, and the editor that opens it.

use super::cycle::{self, cycle_setting, gain_trace};
use super::params::{Medium, TremoloParams};
use super::plugin::TITLE;
use super::presets::PRESETS;

use crate::editor::{
    choice, chrome, grid_row, knob, knob_enabled, knob_switched, knobs, scope, section, title,
    user_bank_row, Trace, UserBank, KNOB_WIDTH,
};
use nice_plug::context::gui::GuiContext;
use nice_plug::editor::dpi::LogicalSize;
use nice_plug::prelude::*;
use nice_plug_egui::{
    baseview, create_egui_editor, EguiEditor, EguiEditorState, EguiNiceSettings, Frame,
    NiceEguiApp, RepaintNotifier,
};
use std::sync::Arc;

/// How small the window may be dragged. Below this the scope starts to clip.
pub(crate) const MIN_SIZE: egui::Vec2 = egui::Vec2::new(720.0, 500.0);

/// The window this front end opens at, which `cargo xtask render` and the glyph test need
/// without building one to ask.
pub fn size() -> (u32, u32) {
    crate::headless::FrontEnd::Tremolo.measured_size()
}

/// The scope's box, in points.
///
/// Wide, because two cycles of a rhythm need room to read as two, and because this is the
/// one part of the panel that says what the other four controls add up to. The figure is
/// not a taste: it is what makes the Shape panel's edges line up with the row of sections
/// above it, and `the_scope_is_as_wide_as_the_row_of_sections_above_it` is both where it
/// came from and what holds it there. Changing a knob in that row moves this number, and
/// the test says by how much.
const SCOPE_WIDTH: f32 = 881.0;

const SCOPE_HEIGHT: f32 = 240.0;

/// Between the picture and the knobs under it. The scope draws its own border, so without
/// this the dials sit against it and read as part of the frame.
const SCOPE_KNOB_GAP: f32 = 10.0;

/// How many knobs sit under the scope, so the centring arithmetic has a name for the thing
/// it is halving rather than a bare four.
const SHAPE_KNOBS: usize = 4;

pub fn default_state() -> Arc<EguiEditorState> {
    // Measuring computes the window size, so it cannot be asked for here. Any size will
    // do: the editor state does not move a control.
    let (w, h) = if crate::editor::measuring() {
        (MIN_SIZE.x as u32, MIN_SIZE.y as u32)
    } else {
        size()
    };
    EguiEditorState::from_size(LogicalSize::new(w as f64, h as f64), 1.0)
}

pub struct TremoloApp {
    params: Arc<TremoloParams>,
    gui: Option<GuiContext>,
    /// Which preset the picker is showing, if the patch is still that preset. Editor
    /// state rather than a parameter, for the reason `modulation::ModulationApp` gives.
    preset: Option<usize>,
    /// The player's own presets, as files rather than a table. Editor state, as `preset` is.
    bank: UserBank,
}

impl NiceEguiApp for TremoloApp {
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

/// The panel itself, taking only what it draws from.
///
/// Separate from `ui` because `ui` is handed a `baseview::Frame`, which wraps a live window
/// and cannot be built off one, so a panel that is reachable without a host has to be
/// reachable without that argument. This is what `cargo xtask render` and the glyph test
/// run, the panel that ships, not a copy of it.
pub fn panel(
    ui: &mut egui::Ui,
    p: &TremoloParams,
    setter: &ParamSetter,
    preset: &mut Option<usize>,
    bank: &mut UserBank,
) -> egui::Vec2 {
    chrome(ui, "bitshop-tremolo", MIN_SIZE, |ui| {
        title(ui, TITLE, |ui| {
            preset_row(ui, p, setter, preset);
            // Beside the factory picker, not under it: they answer one question.
            user_bank_row(ui, bank, &[p as &dyn Params], &[], setter);
        });

        ui.horizontal_top(|ui| {
            section(ui, "Tremolo", None, |ui| {
                knobs(ui, |ui| {
                    knob_switched(ui, "Rate", &p.rate, &p.rate_div, &p.sync, setter);
                    knob(ui, "Depth", &p.depth, setter);
                    knob(ui, "Stereo", &p.stereo_phase, setter);
                });
            });
            // Its own section rather than two more knobs beside Rate and Depth: these
            // two are about how the signal is divided before the cycle reaches it, and
            // the three to the left are about the cycle itself.
            section(ui, "Bands", None, |ui| {
                knobs(ui, |ui| {
                    knob(ui, "Bands", &p.band_phase, setter);
                    // One band and the crossover decides nothing, which the component
                    // makes literally true by never running the filter.
                    let split = p.band_phase.value() > 0.0;
                    knob_enabled(ui, "Split", &p.crossover, setter, split);
                });
            });
            section(ui, "Medium", None, |ui| {
                ui.horizontal_top(|ui| {
                    choice(ui, "Flavour", &p.medium, setter);
                    // Clean is no medium at all, so Character has nothing to drive.
                    let has_medium = p.medium.value() != Medium::Clean;
                    knob_enabled(ui, "Character", &p.character, setter, has_medium);
                });
            });
            section(ui, "Output", None, |ui| {
                knobs(ui, |ui| {
                    knob(ui, "Mix", &p.mix, setter);
                    knob(ui, "Gain", &p.output_gain, setter);
                });
            });
        });

        // One panel, not two. The picture and these four knobs are the same subject: the
        // knobs say what the cycle's shape is and the picture says what that looks like,
        // and a frame between them would make the picture read as a readout belonging to
        // nothing in particular.
        section(ui, "Shape", None, |ui| {
            ui.vertical(|ui| {
                let trace = gain_trace(&cycle_setting(p));
                // The first curve is the subject and the rest are context, so they fade
                // rather than compete. There are as many as there are *different* gains:
                // with the sides together and one band there is one, and a second curve
                // drawn exactly under the first would say otherwise.
                let traces: Vec<Trace<'_>> = trace
                    .rows
                    .iter()
                    .enumerate()
                    .map(|(i, points)| Trace {
                        points,
                        weight: 1.0 - 0.2 * i as f32,
                    })
                    .collect();
                scope(
                    ui,
                    egui::vec2(SCOPE_WIDTH, SCOPE_HEIGHT),
                    &traces,
                    // Fixed at the whole of the gain's range rather than fitted to the
                    // trace. A box that auto-ranged would make every depth fill it
                    // equally, which is to say the Depth knob would change the numbers
                    // beside the picture and nothing inside it.
                    (0.0, 1.0),
                    trace.mean,
                    trace.cycle_ms * cycle::SCOPE_CYCLES as f32,
                    "",
                );
                ui.add_space(SCOPE_KNOB_GAP);
                let lead = (SCOPE_WIDTH - SHAPE_KNOBS as f32 * KNOB_WIDTH) * 0.5;
                grid_row(ui, lead.max(0.0), |ui| {
                    knob(ui, "Shape", &p.shape, setter);
                    knob(ui, "Skew", &p.skew, setter);
                    knob(ui, "Bias", &p.bias, setter);
                    knob(ui, "Jitter", &p.jitter, setter);
                });
            });
        });
    })
}

/// The picker, showing the loaded preset for as long as the patch is still that preset.
///
/// `showing` is read back through [`Preset::still_applies`] rather than trusted, so the
/// name disappears the moment any control the preset set is moved. Clearing it on an edit
/// needs no hook in the knobs: the check is a comparison, and the picker is redrawn every
/// frame anyway.
fn preset_row(
    ui: &mut egui::Ui,
    p: &TremoloParams,
    setter: &ParamSetter,
    showing: &mut Option<usize>,
) {
    if showing.is_some_and(|i| !PRESETS[i].still_applies(p)) {
        *showing = None;
    }

    ui.label("Presets");
    egui::ComboBox::from_id_salt("tremolo-presets")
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

pub fn create(params: Arc<TremoloParams>) -> Option<EguiEditor<TremoloApp>> {
    create_egui_editor(
        params.editor_state.clone(),
        RepaintNotifier::new(),
        EguiNiceSettings::default().with_resize_hint(
            nice_plug::prelude::ResizeHint::resizable()
                .with_min_logical_size(LogicalSize::new(MIN_SIZE.x, MIN_SIZE.y)),
        ),
        TremoloApp {
            params,
            gui: None,
            preset: None,
            bank: UserBank::new("tremolo"),
        },
    )
}
