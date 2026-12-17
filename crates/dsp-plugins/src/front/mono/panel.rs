//! The panel, and the editor that opens it.

use super::params::{publish_time, resolved_time, sweep_ceiling_ms, MonoParams, SWEEP_MAPPING};
use super::plugin::TITLE;
use super::presets::PRESETS;
use crate::editor::{
    choice, chrome, knob, knob_enabled, knob_switched, knobs, picker, scope, section,
    sweep_picture, title, user_bank_row, SweepVoice, Trace, UserBank, KNOB_CELL_HEIGHT, KNOB_WIDTH,
};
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
const SCOPE_SIZE: egui::Vec2 = egui::Vec2::new(4.0 * KNOB_WIDTH, 2.0 * KNOB_CELL_HEIGHT);

/// The gap between the picture and the knobs under it.
const SCOPE_KNOB_GAP: f32 = 6.0;

/// How wide the preset menu is drawn, so the longest name does not set the header's width.
const PRESET_MENU_WIDTH: f32 = 4.0 * KNOB_WIDTH;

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
            user_bank_row(ui, bank, &[p as &dyn Params], &[], setter);
            picker(ui, "Input", &p.input, setter);
        });

        ui.vertical(|ui| {
            ui.horizontal_top(|ui| {
                section(ui, "Ducking", None, |ui| {
                    knobs(ui, |ui| {
                        knob(ui, "Duck", &p.duck_amount, setter);
                        let ducking = p.duck_amount.value() > 0.0;
                        knob_enabled(ui, "Threshold", &p.duck_threshold, setter, ducking);
                        knob_enabled(ui, "Release", &p.duck_release, setter, ducking);
                    });
                });

                // Damping sits here beside Character for the reason the Dual Delay gives:
                // they are the two halves of one question, and the spine already takes the
                // one as an argument to the other.
                section(ui, "Medium", None, |ui| {
                    ui.horizontal_top(|ui| {
                        choice(ui, "Device", &p.device, setter);
                        ui.vertical(|ui| {
                            knobs(ui, |ui| {
                                knob(ui, "Character", &p.character, setter);
                                knob(ui, "Damping", &p.damping, setter);
                                knob(ui, "Diffusion", &p.diffusion, setter);
                            });
                        });
                    });
                });

                section(ui, "Output", None, |ui| {
                    knobs(ui, |ui| {
                        knob(ui, "Wet HP", &p.post_highpass, setter);
                        knob(ui, "Wet LP", &p.post_lowpass, setter);
                        knob(ui, "Mix", &p.mix, setter);
                        knob(ui, "Out Gain", &p.output_gain, setter);
                    });
                });
            });

            ui.horizontal_top(|ui| {
                section(ui, "Line", None, |ui| {
                    // One row: three knobs is the whole line, and a second row here left
                    // the box as tall as the Modulation beside it for a third of the controls.
                    knobs(ui, |ui| {
                        knob_switched(ui, "Time", &p.time, &p.div, &p.sync, setter);
                        knob(ui, "Offset", &p.offset, setter);
                        knob(ui, "Feedback", &p.feedback, setter);
                    });
                });

                section(ui, "Modulation", None, |ui| {
                    // Depth and Rate beside the picture they describe, the four that shape
                    // the curve underneath it, as the Dual Delay and Modulation lay them
                    // out. No Stereo: that control offsets one line's sweep against the
                    // other's, and there is one line.
                    ui.horizontal_top(|ui| {
                        ui.vertical(|ui| {
                            knob(ui, "Depth", &p.mod_depth, setter);
                            knob(ui, "Rate", &p.mod_rate, setter);
                        });
                        ui.vertical(|ui| {
                            sweep_view(ui, p);
                            ui.add_space(SCOPE_KNOB_GAP);
                            centred_knobs(ui, 4, |ui| {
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
    })
}

/// Centre a row of `n` knobs under the picture above it.
///
/// The row is narrower than the trace, and left-aligned it reads as a row that ran out
/// rather than as a row belonging to the picture.
fn centred_knobs(ui: &mut egui::Ui, n: usize, body: impl FnOnce(&mut egui::Ui)) {
    ui.horizontal(|ui| {
        let slack = SCOPE_SIZE.x - n as f32 * KNOB_WIDTH;
        ui.add_space((slack * 0.5).max(0.0));
        body(ui);
    });
}

/// The picture: what the sweep does to each tap, in milliseconds about where it rests.
///
/// One trace per tap that is heard, because each has its own depth and its own place in the
/// cycle, which is the whole of what the two new rows buy, and the only way to see at a
/// glance whether four voices are spread around the turn or stacked on top of each other.
fn sweep_view(ui: &mut egui::Ui, p: &MonoParams) {
    let time = resolved_time(p, host_tempo(&p.tempo));
    let depth = p.mod_depth.value() * sweep_ceiling_ms(time);
    // One read, so one trace: the picture is this line's own excursion, not a pattern's.
    let voices = [SweepVoice {
        centre_ms: time,
        depth_scale: 1.0,
        phase_turns: 0.0,
    }];

    let picture = sweep_picture(
        &voices,
        depth,
        p.mod_rate.value(),
        p.mod_shape.value(),
        p.mod_skew.value(),
        p.mod_bias.value(),
        p.mod_jitter.value(),
        SWEEP_MAPPING,
    );

    let traces: Vec<Trace<'_>> = picture
        .rows
        .iter()
        .enumerate()
        .map(|(i, points)| Trace {
            points,
            // The first tap is the subject and the rest are context, so they fade rather
            // than compete.
            weight: 1.0 - 0.2 * i as f32,
        })
        .collect();

    scope(
        ui,
        SCOPE_SIZE,
        &traces,
        (-picture.half_ms, picture.half_ms),
        0.0,
        picture.cycle_ms,
        " ms",
    );
}

fn preset_row(
    ui: &mut egui::Ui,
    p: &MonoParams,
    setter: &ParamSetter,
    showing: &mut Option<usize>,
) {
    if let Some(i) = *showing {
        if !PRESETS[i].still_applies(p) {
            *showing = None;
        }
    }
    let label = showing.map(|i| PRESETS[i].name).unwrap_or("");

    ui.label("Presets");
    egui::ComboBox::from_id_salt("bitshop-mono-presets")
        .selected_text(label)
        .width(PRESET_MENU_WIDTH)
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
