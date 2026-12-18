//! The panel, and the editor that opens it.

use super::notch::{notch_setting, notch_trace};
use super::params::PhaserParams;
use super::plugin::TITLE;
use super::presets::PRESETS;
use crate::editor::{
    cell_width, centred, chrome, knob, knob_row, knob_switched, knobs, meter, preset_menu, scope,
    section_row, steps, title, user_bank_row, MeterOrigin, Scope, Trace, UserBank,
    PRESET_MENU_NARROW, SCOPE_KNOB_GAP,
};
use crate::meters::BALANCE_RANGE_DB;
use nice_plug::context::gui::GuiContext;
use nice_plug::editor::dpi::LogicalSize;
use nice_plug::prelude::*;
use nice_plug_egui::{
    baseview, create_egui_editor, EguiEditor, EguiEditorState, EguiNiceSettings, Frame,
    NiceEguiApp, RepaintNotifier,
};
use std::sync::Arc;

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

/// The window this front end opens at, which `cargo xtask render` and the glyph test need
/// without building one to ask.
pub fn size() -> (u32, u32) {
    crate::headless::FrontEnd::Phaser.measured_size()
}

pub fn default_state() -> Arc<EguiEditorState> {
    let (w, h) = if crate::editor::measuring() {
        (MIN_SIZE.x as u32, MIN_SIZE.y as u32)
    } else {
        size()
    };
    EguiEditorState::from_size(LogicalSize::new(w as f64, h as f64), 1.0)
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
    /// The player's own presets, as files rather than a table. Editor state, as `preset` is.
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
/// `tremolo::panel` is why `ui` cannot be that entry point.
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
            // Beside the factory picker, not under it: they answer one question.
            user_bank_row(ui, bank, &[p as &dyn Params], &[], &[], setter);
        });

        section_row(ui, "phaser-top", |row| {
            row.section("Phase", |ui| {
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
            row.section("Sweep", |ui| {
                let trace = notch_trace(&notch_setting(p));
                let traces: Vec<Trace<'_>> = trace
                    .rows
                    .iter()
                    .enumerate()
                    // The left channel is the subject and the right is context, so it
                    // fades rather than competes. Untinted: these are two channels of one
                    // sweep, not two voices with knobs of their own.
                    .map(|(i, points)| Trace::fading(points, i))
                    .collect();
                scope(
                    ui,
                    &traces,
                    &Scope {
                        size: egui::vec2(SCOPE_WIDTH, SCOPE_HEIGHT),
                        y_range: (trace.low_hz, trace.high_hz),
                        baseline: trace.centre_hz,
                        x_span: trace.cycle_ms,
                        y_unit: " Hz",
                    },
                );
                ui.add_space(SCOPE_KNOB_GAP);
                // Centred beneath the picture, as the tremolo's four are.
                // Three rather than the four every other sweep has: Bias and Jitter are
                // not in this derivation.
                const SHAPE_KNOBS: usize = 3;
                centred(ui, SCOPE_WIDTH, cell_width(SHAPE_KNOBS), |ui| {
                    knob(ui, "Shape", &p.shape, setter);
                    knob(ui, "Skew", &p.skew, setter);
                    knob(ui, "Stereo", &p.stereo_phase, setter);
                });
            });

            row.compact("Output", |ui| {
                knob_row(ui, |ui| {
                    knob(ui, "Out Gain", &p.output_gain, setter);
                    meter(
                        ui,
                        "Balance",
                        p.meters.balance_db(),
                        (-BALANCE_RANGE_DB, BALANCE_RANGE_DB),
                        MeterOrigin::Centre,
                    );
                });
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
    if let Some(i) = preset_menu(
        ui,
        "phaser-presets",
        PRESET_MENU_NARROW,
        PRESETS,
        *showing,
        |x| (x.name, x.note),
    ) {
        PRESETS[i].apply(p, setter);
        *showing = Some(i);
    }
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
