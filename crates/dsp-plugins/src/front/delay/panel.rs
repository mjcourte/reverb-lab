//! The panel, and the editor that opens it.
//!
//! [`panel`] draws it and returns the size it came to, which is what lets [`crate::headless`]
//! measure the window and render it without a host. [`create`] is the editor the plugin
//! hands the framework. `README.md` is the layout.

use super::params::{publish_times, resolved_times, sweep_ceiling_ms, DelayParams, SWEEP_MAPPING};
use super::plugin::TITLE;
use super::presets::PRESETS;
use crate::editor::{
    cell_width, cells, centred, choice, chrome, group, knob, knob_enabled, knob_linked, knob_row,
    knob_switched, knobs, meter, meter_pair, output_mode, picker, preset_menu, section_row,
    sweep_view, tinted, title, uncaptioned, user_bank_row, Detector, MeterOrigin, Sweep,
    SweepVoice, Tint, UserBank, PRESET_MENU_WIDTH, SCOPE_KNOB_GAP, SHAPE_KNOBS,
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

/// How small the window may be dragged.
pub(crate) const MIN_SIZE: egui::Vec2 = egui::Vec2::new(820.0, 520.0);

/// The window this front end opens at, which `cargo xtask render` and the glyph test need
/// without building one to ask.
pub fn size() -> (u32, u32) {
    crate::headless::FrontEnd::Delay.measured_size()
}

/// How wide the sweep picture is drawn, and how tall, in knob cells.
///
/// Three cells tall is what makes this section's two columns fill the row rather than being
/// padded out to it: the picture and the shape knobs under it come to four cells and a gap,
/// which is what the Delay Lines beside them come to. Six wide is what carries the lower
/// row of the panel out to the width of the three sections above it.
const SCOPE_SIZE: egui::Vec2 = cells(6, 3);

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
            // Three short sections over two tall ones. The tall pair are the two halves of
            // what this plugin is, the lines, and what sweeps them, and giving them the
            // full height is what lets the picture be big enough to read.
            section_row(ui, "delay-top", |row| {
                row.section("Ducking", |ui| {
                    knobs(ui, |ui| {
                        knob(ui, "Duck", &p.duck_amount, setter);
                        // Zero is off, which is why there is no separate switch, and why
                        // the two that serve it are greyed rather than absent.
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

                // What the repeats are made of: the device and how much of it. Damping
                // and Diffusion are with the lines, where what they do is per line and
                // where a plugin holding more than one line keeps them apart; this box is
                // the same two controls on every front end that has a medium.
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

            section_row(ui, "delay-lines", |row| {
                row.section("Delay Lines", |ui| {
                    // A row of this box is a line, and the trace beside it is the same
                    // line: the first voice above the second, throughout. Three rows deep,
                    // which is what the picture beside it comes to.
                    let (left, right) = (Tint::voice(0), Tint::voice(1));
                    // Sync sits in each cell because it speaks about that knob: on, the
                    // division drives the side and the ms knob is not in the path at all.
                    // One switch over two cells would put the cause a column from the
                    // effect.
                    //
                    // No link holding the right at the left: this plugin is the two times,
                    // and the patch that wants one is the Multitap, which holds one by
                    // construction (`../README.md`). A preset that wants the sides together
                    // states the same figure twice.
                    tinted(ui, left, |ui| {
                        knobs(ui, |ui| {
                            knob_switched(ui, "Time L", &p.time_l, &p.div_l, &p.sync, setter);
                            knob(ui, "Offset L", &p.offset_l, setter);
                            knob(ui, "Feedback", &p.feedback, setter);
                            knob(ui, "Cross L", &p.cross_l, setter);
                        });
                    });
                    // Linked, the right side's feedback is computed from the ratio of the
                    // two times rather than copied, so the two decay together, and the dial
                    // greys out because the number it shows is then a readout. The two
                    // cross-feeds need not agree either: at full left and none right the
                    // left keeps its own train and the right only echoes it, which no
                    // single cross-feed reaches
                    // (`dsp-core/src/effects/stereo_delay/README.md`).
                    tinted(ui, right, |ui| {
                        knobs(ui, |ui| {
                            knob_switched(ui, "Time R", &p.time_r, &p.div_r, &p.sync, setter);
                            knob(ui, "Offset R", &p.offset_r, setter);
                            knob_linked(ui, "Fb R", &p.feedback_r, &p.fb_link, setter);
                            knob_linked(ui, "Cross R", &p.cross_r, &p.cf_link, setter);
                        });
                    });
                    // What each lap loses and how far it is smeared, which both lines share
                    // and which belong to the line rather than to the device in front of
                    // it: a band a line, because one control moves the pair.
                    tinted(ui, Tint::shared(&[0, 1]), |ui| {
                        knobs(ui, |ui| {
                            knob(ui, "Damping", &p.damping, setter);
                            knob(ui, "Diffusion", &p.diffusion, setter);
                        });
                    });
                });

                // One section, not two. The picture and the knobs under it are the same
                // subject: the knobs say what the sweep's shape is and the picture says what
                // that looks like, and a frame between them made the picture read as a
                // readout belonging to nothing in particular.
                row.section("Modulation", |ui| {
                    // The three that say how far and how fast stand beside the picture they
                    // describe; the four that shape the curve run underneath it, as
                    // Modulation lays the same four out. Grouping by what a control does
                    // rather than by how many fit on a line.
                    // One oscillator drives both lines, so every control in this box
                    // moves the pair and carries a band for each of them.
                    tinted(ui, Tint::shared(&[0, 1]), |ui| {
                        ui.horizontal_top(|ui| {
                            ui.vertical(|ui| {
                                knob(ui, "Depth", &p.mod_depth, setter);
                                knob(ui, "Rate", &p.mod_rate, setter);
                                knob(ui, "Stereo", &p.mod_stereo_phase, setter);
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

/// The picture: what the sweep does to each line, in milliseconds about where it rests.
///
/// Deviation rather than absolute time, because the two lines may rest an order of magnitude
/// apart and no absolute window holds both. `editor::sweep` carries the whole of that
/// argument. It is also what makes the difference between the two mappings visible, for
/// when the device is allowed to choose one.
fn line_sweep(ui: &mut egui::Ui, p: &DelayParams) {
    let (time_l, time_r) = resolved_times(p, host_tempo(&p.tempo));
    let voices = [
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
    ];
    sweep_view(
        ui,
        SCOPE_SIZE,
        &voices,
        &Sweep {
            depth_ms: p.mod_depth.value() * sweep_ceiling_ms(time_l, time_r),
            rate_hz: p.mod_rate.value(),
            shape: p.mod_shape.value(),
            skew: p.mod_skew.value(),
            bias: p.mod_bias.value(),
            jitter: p.mod_jitter.value(),
            mapping: SWEEP_MAPPING,
        },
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
    if showing.is_some_and(|i| !PRESETS[i].still_applies(p)) {
        *showing = None;
    }
    if let Some(i) = preset_menu(
        ui,
        "bitshop-delay-presets",
        PRESET_MENU_WIDTH,
        PRESETS,
        *showing,
        |x| (x.name, x.note),
    ) {
        PRESETS[i].apply(p, setter);
        *showing = Some(i);
    }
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
