//! The panel, and the editor that opens it.

use super::params::CascadeParams;
use super::plugin::TITLE;
use super::presets::PRESETS;
use crate::editor::{
    choice, chrome, knob, knob_row, knobs, meter, output_mode, preset_menu, section_row, title,
    user_bank_row, MeterOrigin, UserBank, PRESET_MENU_NARROW,
};
use crate::meters::BALANCE_RANGE_DB;
use crate::params::SendTargets;
use nice_plug::context::gui::GuiContext;
use nice_plug::editor::dpi::LogicalSize;
use nice_plug::prelude::*;
use nice_plug_egui::{
    baseview, create_egui_editor, EguiEditor, EguiEditorState, EguiNiceSettings, Frame,
    NiceEguiApp, RepaintNotifier,
};
use std::sync::Arc;

/// How small the window may be dragged. Below this the knobs start to clip.
///
/// It has to stay under what the layout actually measures, which
/// `no_front_end_asks_for_a_minimum_bigger_than_it_opens_at` is what enforces.
pub(crate) const MIN_SIZE: egui::Vec2 = egui::Vec2::new(460.0, 200.0);

/// The window this front end opens at, which `cargo xtask render` and the glyph test need
/// without building one to ask.
pub fn size() -> (u32, u32) {
    crate::headless::FrontEnd::Cascade.measured_size()
}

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

pub struct CascadeApp {
    /// A clone of the editor's own notifier. `editor/repaint.rs` is why it cannot be asked
    /// for later.
    repaint: RepaintNotifier,
    params: Arc<CascadeParams>,
    gui: Option<GuiContext>,
    /// Which preset the picker is showing, which is editor state and not a parameter.
    preset: Option<usize>,
    /// The player's own presets, as files rather than a table.
    bank: UserBank,
}

impl NiceEguiApp for CascadeApp {
    fn build(
        &mut self,
        egui_ctx: egui::Context,
        nice_gui_ctx: GuiContext,
        _frame: &mut Frame,
    ) -> Result<(), baseview::HandlerError> {
        crate::editor::repaint::hold(&egui_ctx, self.repaint.clone());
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
    p: &CascadeParams,
    setter: &ParamSetter,
    preset: &mut Option<usize>,
    bank: &mut UserBank,
) -> egui::Vec2 {
    chrome(ui, "bitshop-cascade", MIN_SIZE, |ui| {
        title(ui, TITLE, |ui| {
            preset_row(ui, p, setter, preset);
            let send = SendTargets {
                mix: Some(&p.mix),
                gain: &p.output_gain,
                dry: None,
            };
            let locked = if p.output_mode.is_send() {
                send.ptrs()
            } else {
                Vec::new()
            };
            user_bank_row(ui, bank, &[p as &dyn Params], &[], &locked, setter);
            output_mode(ui, &p.output_mode, &send, setter);
        });

        section_row(ui, "cascade-top", |row| {
            row.section("Network", |ui| {
                knobs(ui, |ui| {
                    knob(ui, "Decay", &p.decay, setter);
                    knob(ui, "Size", &p.size, setter);
                    knob(ui, "Damping", &p.damping, setter);
                });
            });

            // Its own box, because these are the controls about what the tail holds
            // rather than about the space: how much longer it rings, and what is fed back
            // from it and where.
            row.compact("Resonances", |ui| {
                knob_row(ui, |ui| {
                    knob(ui, "Length", &p.length, setter);
                    knob(ui, "Feedback", &p.feedback, setter);
                    choice(ui, "Interval", &p.interval, setter);
                });
            });

            row.section("Output", |ui| {
                knob_row(ui, |ui| {
                    knob(ui, "Mix", &p.mix, setter);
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

fn preset_row(
    ui: &mut egui::Ui,
    p: &CascadeParams,
    setter: &ParamSetter,
    showing: &mut Option<usize>,
) {
    if showing.is_some_and(|i| !PRESETS[i].still_applies(p)) {
        *showing = None;
    }
    if let Some(i) = preset_menu(
        ui,
        "cascade-presets",
        PRESET_MENU_NARROW,
        PRESETS,
        *showing,
        |x| (x.name, x.note),
    ) {
        PRESETS[i].apply(p, setter);
        *showing = Some(i);
    }
}

pub fn create(params: Arc<CascadeParams>) -> Option<EguiEditor<CascadeApp>> {
    let repaint = RepaintNotifier::new();
    create_egui_editor(
        params.editor_state.clone(),
        repaint.clone(),
        EguiNiceSettings::default().with_resize_hint(
            nice_plug::prelude::ResizeHint::resizable()
                .with_min_logical_size(LogicalSize::new(MIN_SIZE.x, MIN_SIZE.y)),
        ),
        CascadeApp {
            repaint,
            params,
            gui: None,
            preset: None,
            bank: UserBank::new("cascade"),
        },
    )
}
