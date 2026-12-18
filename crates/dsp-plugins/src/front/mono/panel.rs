//! The panel, and the editor that opens it.

use super::params::{publish_time, resolved_time, sweep_ceiling_ms, MonoParams, SWEEP_MAPPING};
use super::plugin::TITLE;
use super::presets::PRESETS;
use crate::editor::{
    cell_width, cells, centred, choice, chrome, group, knob, knob_enabled, knob_row, knob_switched,
    knobs, meter, meter_pair, output_mode, picker, preset_menu, section_row, sweep_view, tinted,
    title, uncaptioned, user_bank_row, Detector, MeterOrigin, Sweep, SweepVoice, Tint, UserBank,
    PRESET_MENU_WIDTH, SCOPE_KNOB_GAP, SHAPE_KNOBS,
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

/// How small the window may be dragged. Below this the grid starts to clip.
pub(crate) const MIN_SIZE: egui::Vec2 = egui::Vec2::new(900.0, 420.0);

/// The window this front end opens at, for `cargo xtask render` and the glyph test.
pub fn size() -> (u32, u32) {
    crate::headless::FrontEnd::Mono.measured_size()
}

/// How wide the sweep picture is drawn, and how tall.
const SCOPE_SIZE: egui::Vec2 = cells(4, 2);

pub fn default_state() -> Arc<EguiEditorState> {
    let (w, h) = if crate::editor::measuring() {
        (MIN_SIZE.x as u32, MIN_SIZE.y as u32)
    } else {
        size()
    };
    EguiEditorState::from_size(LogicalSize::new(w as f64, h as f64), 1.0)
}

pub struct MonoApp {
    params: Arc<MonoParams>,
    gui: Option<GuiContext>,
    preset: Option<usize>,
    /// The player's own presets, as files rather than a table. Editor state, as `preset` is.
    bank: UserBank,
}

impl NiceEguiApp for MonoApp {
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

pub fn panel(
    ui: &mut egui::Ui,
    p: &MonoParams,
    setter: &ParamSetter,
    preset: &mut Option<usize>,
    bank: &mut UserBank,
) -> egui::Vec2 {
    publish_time(p);

    chrome(ui, "bitshop-mono", MIN_SIZE, |ui| {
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
            section_row(ui, "mono-top", |row| {
                row.section("Ducking", |ui| {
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

                // What the repeats are made of: the device and how much of it, which is
                // this box on every front end that has a medium. Damping and Diffusion
                // are with the line, being what a lap loses and how far it is smeared.
                row.section("Medium", |ui| {
                    ui.horizontal_top(|ui| {
                        choice(ui, "Device", &p.device, setter);
                        ui.vertical(|ui| {
                            knobs(ui, |ui| {
                                knob(ui, "Character", &p.character, setter);
                            });
                        });
                    });
                });

                row.section("Output", |ui| {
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

            section_row(ui, "mono-line", |row| {
                row.section("Line", |ui| {
                    // One row: the whole line, including what each lap loses and how far
                    // it is smeared. A second row here left the box as tall as the
                    // Modulation beside it for a handful of controls.
                    knob_row(ui, |ui| {
                        knob_switched(ui, "Time", &p.time, &p.div, &p.sync, setter);
                        knob(ui, "Offset", &p.offset, setter);
                        knob(ui, "Feedback", &p.feedback, setter);
                        knob(ui, "Damping", &p.damping, setter);
                        knob(ui, "Diffusion", &p.diffusion, setter);
                    });
                });

                row.section("Modulation", |ui| {
                    // Depth and Rate beside the picture they describe, the four that shape
                    // the curve underneath it, as the Dual Delay and Modulation lay them
                    // out. No Stereo: that control offsets one line's sweep against the
                    // other's, and there is one line.
                    // Every control here moves the one line, and the picture draws it in
                    // the first voice's colour, so the knobs carry it too.
                    tinted(ui, Tint::voice(0), |ui| {
                        ui.horizontal_top(|ui| {
                            ui.vertical(|ui| {
                                knob(ui, "Depth", &p.mod_depth, setter);
                                knob(ui, "Rate", &p.mod_rate, setter);
                            });
                            ui.vertical(|ui| {
                                line_sweep(ui, p);
                                ui.add_space(SCOPE_KNOB_GAP);
                                centred(ui, SCOPE_SIZE.x, cell_width(SHAPE_KNOBS), |ui| {
                                    knob(ui, "Shape", &p.mod_shape, setter);
                                    knob(ui, "Skew", &p.mod_skew, setter);
                                    knob(ui, "Bias", &p.mod_bias, setter);
                                    knob(ui, "Jitter", &p.mod_jitter, setter);
                                });
                            });
                        });
                    });
                });
            });
        });
    })
}

/// The picture: what the sweep does to each tap, in milliseconds about where it rests.
///
/// One trace per tap that is heard, because each has its own depth and its own place in the
/// cycle, which is the whole of what the two new rows buy, and the only way to see at a
/// glance whether four voices are spread around the turn or stacked on top of each other.
fn line_sweep(ui: &mut egui::Ui, p: &MonoParams) {
    let time = resolved_time(p, host_tempo(&p.tempo));
    // One read, so one trace: the picture is this line's own excursion, not a pattern's.
    let voices = [SweepVoice {
        centre_ms: time,
        depth_scale: 1.0,
        phase_turns: 0.0,
    }];
    sweep_view(
        ui,
        SCOPE_SIZE,
        &voices,
        &Sweep {
            depth_ms: p.mod_depth.value() * sweep_ceiling_ms(time),
            rate_hz: p.mod_rate.value(),
            shape: p.mod_shape.value(),
            skew: p.mod_skew.value(),
            bias: p.mod_bias.value(),
            jitter: p.mod_jitter.value(),
            mapping: SWEEP_MAPPING,
        },
    );
}

fn preset_row(
    ui: &mut egui::Ui,
    p: &MonoParams,
    setter: &ParamSetter,
    showing: &mut Option<usize>,
) {
    if showing.is_some_and(|i| !PRESETS[i].still_applies(p)) {
        *showing = None;
    }
    if let Some(i) = preset_menu(
        ui,
        "bitshop-mono-presets",
        PRESET_MENU_WIDTH,
        PRESETS,
        *showing,
        |x| (x.name, x.note),
    ) {
        PRESETS[i].apply(p, setter);
        *showing = Some(i);
    }
}

pub fn create(params: Arc<MonoParams>) -> Option<EguiEditor<MonoApp>> {
    create_egui_editor(
        params.editor_state.clone(),
        RepaintNotifier::new(),
        EguiNiceSettings::default().with_resize_hint(
            nice_plug::prelude::ResizeHint::resizable()
                .with_min_logical_size(LogicalSize::new(MIN_SIZE.x, MIN_SIZE.y)),
        ),
        MonoApp {
            params,
            gui: None,
            preset: None,
            bank: UserBank::new("mono"),
        },
    )
}
