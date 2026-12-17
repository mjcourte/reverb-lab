//! The panel, and the editor that opens it.
//!
//! [`panel`] draws it and returns the size it came to, which is what lets [`crate::headless`]
//! measure the window and render it without a host. [`create`] is the editor the plugin
//! hands the framework. `README.md` is the layout.

use super::params::{publish_times, resolved_times, sweep_ceiling_ms, DelayParams, SWEEP_MAPPING};
use super::plugin::TITLE;
use super::presets::PRESETS;
use crate::editor::{
    choice, chrome, knob, knob_enabled, knob_linked, knob_switched, knobs, picker, scope, section,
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

/// How small the window may be dragged.
pub(crate) const MIN_SIZE: egui::Vec2 = egui::Vec2::new(820.0, 520.0);

/// The window this front end opens at, which `cargo xtask render` and the glyph test need
/// without building one to ask.
pub fn size() -> (u32, u32) {
    crate::headless::FrontEnd::Delay.measured_size()
}

/// How wide the sweep picture is drawn, and how tall.
/// Wide enough that the bottom row of the panel reaches the same width as the three sections
/// above it, and exactly two knob cells tall.
///
/// The height is not a look: the picture sits over one row of knobs and beside a column of
/// three, so at two cells the two columns end level and the section needs no packing to
/// square itself off.
const SCOPE_SIZE: egui::Vec2 = egui::Vec2::new(7.0 * KNOB_WIDTH, 2.0 * KNOB_CELL_HEIGHT);

/// The gap between the picture and the knobs under it, so they are not hard against it.
const SCOPE_KNOB_GAP: f32 = 6.0;

/// How wide the preset menu is drawn, so the longest name does not set the header's width.
const PRESET_MENU_WIDTH: f32 = 4.0 * KNOB_WIDTH;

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

pub struct DelayApp {
    params: Arc<DelayParams>,
    gui: Option<GuiContext>,
    /// Which preset the picker is showing, if the patch is still that preset.
    ///
    /// Editor state rather than a parameter: which preset a patch came from is not something
    /// the host should save or automate, and a reloaded session that shows no name is telling
    /// the truth about a patch it cannot know the origin of.
    preset: Option<usize>,
    /// The player's own presets, as files rather than a table. Editor state, as `preset` is.
    bank: UserBank,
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
    p: &DelayParams,
    setter: &ParamSetter,
    preset: &mut Option<usize>,
    bank: &mut UserBank,
) -> egui::Vec2 {
    publish_times(p);

    chrome(ui, "bitshop-delay", MIN_SIZE, |ui| {
        title(ui, TITLE, |ui| {
            preset_row(ui, p, setter, preset);
            // Beside the factory picker, not under it: they answer the same question
            // and a player looking for "where are my presets" looks where the presets are.
            user_bank_row(ui, bank, &[p as &dyn Params], &[], setter);
            picker(ui, "Input", &p.input, setter);
        });

        ui.vertical(|ui| {
            // Three short sections over two tall ones. The tall pair are the two halves of
            // what this plugin is, the lines, and what sweeps them, and giving them the
            // full height is what lets the picture be big enough to read.
            ui.horizontal_top(|ui| {
                section(ui, "Ducking", None, |ui| {
                    knobs(ui, |ui| {
                        knob(ui, "Duck", &p.duck_amount, setter);
                        // Zero is off, which is why there is no separate switch, and why
                        // the two that serve it are greyed rather than absent.
                        let ducking = p.duck_amount.value() > 0.0;
                        knob_enabled(ui, "Threshold", &p.duck_threshold, setter, ducking);
                        knob_enabled(ui, "Release", &p.duck_release, setter, ducking);
                    });
                });

                // Damping sits here rather than with the lines, because it and Character are
                // the two halves of one question, what dulls a repeat. Damping is the loss
                // coming off the medium and Character is the electronics after it, and the
                // spine already takes the one as an argument to the other, so a panel that
                // put them in different boxes was describing two things where there is one.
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
                section(ui, "Delay Lines", None, |ui| {
                    knobs(ui, |ui| {
                        // Sync sits in each cell because it speaks about that knob: on, the
                        // division drives the side and the ms knob is not in the path at
                        // all. One switch over two cells would put the cause a column from
                        // the effect.
                        knob_switched(ui, "Time L", &p.time_l, &p.div_l, &p.sync, setter);
                        // No link holding the right at the left: this plugin is the two
                        // times, and the patch that wants one is the Multitap, which holds
                        // one by construction (`../README.md`). A preset that wants the sides
                        // together states the same figure twice.
                        knob_switched(ui, "Time R", &p.time_r, &p.div_r, &p.sync, setter);
                    });
                    knobs(ui, |ui| {
                        knob(ui, "Offset L", &p.offset_l, setter);
                        knob(ui, "Offset R", &p.offset_r, setter);
                    });
                    knobs(ui, |ui| {
                        knob(ui, "Feedback", &p.feedback, setter);
                        // Linked, the right side is computed from the ratio of the two times
                        // rather than copied, so the two decay together. Greyed for the same
                        // reason Time R is: it is a readout then, not a control.
                        knob_linked(ui, "Fb R", &p.feedback_r, &p.fb_link, setter);
                    });
                    knobs(ui, |ui| {
                        knob(ui, "Cross L", &p.cross_l, setter);
                        // The sides need not agree: at full left and none right the left
                        // keeps its own train and the right only echoes it, which no single
                        // cross-feed reaches (`dsp-core/src/effects/stereo_delay/README.md`).
                        knob_linked(ui, "Cross R", &p.cross_r, &p.cf_link, setter);
                    });
                });

                // One section, not two. The picture and the knobs under it are the same
                // subject: the knobs say what the sweep's shape is and the picture says what
                // that looks like, and a frame between them made the picture read as a
                // readout belonging to nothing in particular.
                section(ui, "Modulation", None, |ui| {
                    // The three that say how far and how fast stand beside the picture they
                    // describe; the four that shape the curve run underneath it, as
                    // Modulation lays the same four out. Grouping by what a control does
                    // rather than by how many fit on a line.
                    ui.horizontal_top(|ui| {
                        ui.vertical(|ui| {
                            knob(ui, "Depth", &p.mod_depth, setter);
                            knob(ui, "Rate", &p.mod_rate, setter);
                            knob(ui, "Stereo", &p.mod_stereo_phase, setter);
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

/// The picture: what the sweep does to each line, in milliseconds about where it rests.
///
/// Deviation rather than absolute time, because the two lines may rest an order of magnitude
/// apart and no absolute window holds both. `editor::sweep` carries the whole of that
/// argument. It is also what makes the difference between the two mappings visible, for
/// when the device is allowed to choose one.
fn sweep_view(ui: &mut egui::Ui, p: &DelayParams) {
    let (time_l, time_r) = resolved_times(p, host_tempo(&p.tempo));
    let depth = p.mod_depth.value() * sweep_ceiling_ms(time_l, time_r);

    let picture = sweep_picture(
        &[
            SweepVoice {
                centre_ms: time_l,
                depth_scale: 1.0,
                phase_turns: 0.0,
            },
            SweepVoice {
                centre_ms: time_r,
                depth_scale: 1.0,
                phase_turns: p.mod_stereo_phase.value() / 360.0,
            },
        ],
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
            // The left line is the subject and the right is context, so it fades rather than
            // competes, which is also true of the sound, since the right side is the left
            // side's relationship in every patch where the two are linked.
            weight: 1.0 - 0.35 * i as f32,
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

/// The picker, showing the loaded preset for as long as the patch is still that preset.
///
/// `showing` is read back through [`Preset::still_applies`] rather than trusted, so the name
/// disappears the moment any control the preset set is moved. Clearing it on an edit needs no
/// hook in the knobs: the check is a comparison, and the picker is redrawn every frame.
fn preset_row(
    ui: &mut egui::Ui,
    p: &DelayParams,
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
    egui::ComboBox::from_id_salt("bitshop-delay-presets")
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

pub fn create(params: Arc<DelayParams>) -> Option<EguiEditor<DelayApp>> {
    create_egui_editor(
        params.editor_state.clone(),
        RepaintNotifier::new(),
        EguiNiceSettings::default().with_resize_hint(
            nice_plug::prelude::ResizeHint::resizable()
                .with_min_logical_size(LogicalSize::new(MIN_SIZE.x, MIN_SIZE.y)),
        ),
        DelayApp {
            params,
            gui: None,
            preset: None,
            bank: UserBank::new("delay"),
        },
    )
}
