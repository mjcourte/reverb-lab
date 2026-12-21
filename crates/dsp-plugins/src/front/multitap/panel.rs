//! The panel, and the editor that opens it.

use super::params::{publish_time, MultitapParams};
use super::plugin::TITLE;
use super::presets::OFFERED;
use crate::editor::{
    chrome, engine_body, engine_medium, group, knob, knob_enabled, knob_row, knobs, meter,
    meter_pair, output_mode, picker, preset_menu_headed, section, title, uncaptioned,
    user_bank_row, Detector, MeterOrigin, UserBank, PRESET_MENU_WIDTH,
};
use crate::meters::{BALANCE_RANGE_DB, GR_FLOOR_DB, METER_CEILING_DB, METER_FLOOR_DB};
use crate::params::SendTargets;
use crate::units::host_tempo;
use nice_plug::context::gui::GuiContext;
use nice_plug::editor::dpi::LogicalSize;
use nice_plug::prelude::*;
use nice_plug_egui::{
    baseview, create_egui_editor, EguiEditor, EguiEditorState, EguiNiceSettings, Frame,
    NiceEguiApp, RepaintNotifier,
};
use std::sync::Arc;

/// How small the window may be dragged. Below this the engine box starts to clip.
pub(crate) const MIN_SIZE: egui::Vec2 = egui::Vec2::new(900.0, 480.0);

/// The window this front end opens at, for `cargo xtask render` and the glyph test.
pub fn size() -> (u32, u32) {
    crate::headless::FrontEnd::Multitap.measured_size()
}

pub fn default_state() -> Arc<EguiEditorState> {
    let (w, h) = if crate::editor::measuring() {
        (MIN_SIZE.x as u32, MIN_SIZE.y as u32)
    } else {
        size()
    };
    EguiEditorState::from_size(LogicalSize::new(w as f64, h as f64), 1.0)
}

pub struct MultitapApp {
    /// A clone of the editor's own notifier, handed to the widgets that move
    /// on their own. `editor/repaint.rs` is why it cannot be asked for later.
    repaint: RepaintNotifier,
    params: Arc<MultitapParams>,
    gui: Option<GuiContext>,
    preset: Option<usize>,
    /// The player's own presets, as files rather than a table. Editor state, as `preset` is.
    bank: UserBank,
}

impl NiceEguiApp for MultitapApp {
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

pub fn panel(
    ui: &mut egui::Ui,
    p: &MultitapParams,
    setter: &ParamSetter,
    preset: &mut Option<usize>,
    bank: &mut UserBank,
) -> egui::Vec2 {
    publish_time(p);

    chrome(ui, "bitshop-multitap", MIN_SIZE, |ui| {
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
            picker(ui, "Input", &p.input, setter);
            output_mode(ui, &p.output_mode, &send, setter);
        });

        ui.vertical(|ui| {
            // Not a `section_row`: `engine_medium` draws the box between these two, and
            // the Mega draws that same helper in a column, so it cannot take a row. A row
            // levels what it draws itself, and this one would level two boxes of three.
            ui.horizontal_top(|ui| {
                section(ui, "Ducking", None, |ui| {
                    knobs(ui, |ui| {
                        knob(ui, "Duck", &p.duck_amount, setter);
                        let ducking = p.duck_amount.value() > 0.0;
                        knob_enabled(ui, "Threshold", &p.duck_threshold, setter, ducking);
                        knob_enabled(ui, "Release", &p.duck_release, setter, ducking);
                        // The fourth cell of the row the knobs sit in, because what it
                        // reports is what they set. The key reads whether or not Duck is
                        // up, so it is not greyed with the two that are.
                        meter_pair(
                            ui,
                            &Detector {
                                label: "Duck",
                                key_db: p.meters.duck.level_db(),
                                key_window: (METER_FLOOR_DB, METER_CEILING_DB),
                                threshold_db: p.duck_threshold.value(),
                                reduction_db: p.meters.duck.reduction_db(),
                                gr_window: (GR_FLOOR_DB, 0.0),
                            },
                        );
                    });
                });

                engine_medium(ui, &p.medium, setter);

                section(ui, "Output", None, |ui| {
                    knob_row(ui, |ui| {
                        group(ui, "Wet Filters", 2, |ui| {
                            knob(ui, "High-pass", &p.post_highpass, setter);
                            knob(ui, "Low-pass", &p.post_lowpass, setter);
                        });
                        uncaptioned(ui, 3, |ui| {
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
            });

            ui.horizontal_top(|ui| {
                engine_body(ui, &p.engine, &p.sweep, setter, host_tempo(&p.tempo));
            });
        });
    })
}

fn preset_row(
    ui: &mut egui::Ui,
    p: &MultitapParams,
    setter: &ParamSetter,
    showing: &mut Option<usize>,
) {
    if showing.is_some_and(|i| !OFFERED[i].preset.still_applies(p)) {
        *showing = None;
    }
    if let Some(i) = preset_menu_headed(
        ui,
        "bitshop-multitap-presets",
        PRESET_MENU_WIDTH,
        &OFFERED,
        *showing,
        |x| (x.preset.name, x.preset.note),
        |x| x.heading,
    ) {
        OFFERED[i].preset.apply(p, setter);
        *showing = Some(i);
    }
}

pub fn create(params: Arc<MultitapParams>) -> Option<EguiEditor<MultitapApp>> {
    let repaint = RepaintNotifier::new();
    create_egui_editor(
        params.editor_state.clone(),
        repaint.clone(),
        EguiNiceSettings::default().with_resize_hint(
            nice_plug::prelude::ResizeHint::resizable()
                .with_min_logical_size(LogicalSize::new(MIN_SIZE.x, MIN_SIZE.y)),
        ),
        MultitapApp {
            repaint,
            params,
            gui: None,
            preset: None,
            bank: UserBank::new("multitap"),
        },
    )
}
