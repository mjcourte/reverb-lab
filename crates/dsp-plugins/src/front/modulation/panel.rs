//! The panel, and the editor that opens it.

use super::params::ModulationParams;
use super::plugin::TITLE;
use super::presets::PRESETS;
use super::sweep::{sweep_setting, sweep_trace};
use crate::editor::{
    cell_width, centred, choice, chrome, grid_row, group, knob, knob_enabled, knob_switched, meter,
    output_mode, preset_menu, scope, section_row, tinted, title, uncaptioned, user_bank_row,
    MeterOrigin, Scope, Tint, Trace, UserBank, KNOB_WIDTH, PRESET_MENU_NARROW, SCOPE_KNOB_GAP,
    SHAPE_KNOBS,
};
use crate::meters::BALANCE_RANGE_DB;
use crate::params::SendTargets;
use crate::units::Medium;
use nice_plug::context::gui::GuiContext;
use nice_plug::editor::dpi::LogicalSize;
use nice_plug::prelude::*;
use nice_plug_egui::{
    baseview, create_egui_editor, EguiEditor, EguiEditorState, EguiNiceSettings, Frame,
    NiceEguiApp, RepaintNotifier,
};
use std::sync::Arc;

/// How small the window may be dragged. Below this the voice grid starts to clip.
pub(crate) const MIN_SIZE: egui::Vec2 = egui::Vec2::new(880.0, 560.0);

/// The scope's box, in points. Large, because it is the one part of this panel that says
/// what all the others add up to.
const SCOPE_WIDTH: f32 = 404.0;

const SCOPE_HEIGHT: f32 = 206.0;

/// The window this front end opens at, which `cargo xtask render` and the glyph test need
/// without building one to ask.
pub fn size() -> (u32, u32) {
    crate::headless::FrontEnd::Modulation.measured_size()
}

pub fn default_state() -> Arc<EguiEditorState> {
    let (w, h) = if crate::editor::measuring() {
        (MIN_SIZE.x as u32, MIN_SIZE.y as u32)
    } else {
        size()
    };
    EguiEditorState::from_size(LogicalSize::new(w as f64, h as f64), 1.0)
}

pub struct ModulationApp {
    params: Arc<ModulationParams>,
    gui: Option<GuiContext>,
    /// Which preset the picker is showing, if the patch is still that preset.
    ///
    /// Editor state rather than a parameter: which preset a patch came from is not
    /// something the host should save or automate, and a reloaded session that shows no
    /// name is telling the truth about a patch it cannot know the origin of.
    preset: Option<usize>,
    /// The player's own presets, as files rather than a table. Editor state, as `preset` is.
    bank: UserBank,
}

impl NiceEguiApp for ModulationApp {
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
    p: &ModulationParams,
    setter: &ParamSetter,
    preset: &mut Option<usize>,
    bank: &mut UserBank,
) -> egui::Vec2 {
    chrome(ui, "bitshop-modulation", MIN_SIZE, |ui| {
        title(ui, TITLE, |ui| {
            preset_row(ui, p, setter, preset);
            // Beside the factory picker, not under it: they answer one question.
            let send = SendTargets {
                mix: None,
                gain: &p.output_gain,
                dry: Some(&p.dry_level),
            };
            let locked = if p.output_mode.is_send() {
                send.ptrs()
            } else {
                Vec::new()
            };
            user_bank_row(ui, bank, &[p as &dyn Params], &[], &locked, setter);
            output_mode(ui, &p.output_mode, &send, setter);
        });

        // What the delay is, before anything is said about voices.
        section_row(ui, "modulation-top", |row| {
            row.section("Sweep", |ui| {
                grid_row(ui, 0.0, |ui| {
                    knob(ui, "Delay Time", &p.sweep_time, setter);
                    knob_switched(ui, "Rate", &p.sweep_rate, &p.rate_div, &p.sync, setter);
                    knob(ui, "Feedback", &p.sweep_feedback, setter);
                });
            });
            row.section("Medium", |ui| {
                ui.horizontal_top(|ui| {
                    choice(ui, "Flavour", &p.flavour, setter);
                    // Clean is no medium at all, so Character has nothing to drive and
                    // `character_moves_a_medium_and_does_nothing_at_all_on_clean` is the
                    // measurement that says so.
                    let has_medium = p.flavour.value() != Medium::Clean;
                    knob_enabled(ui, "Character", &p.character, setter, has_medium);
                });
            });
            row.section("Output", |ui| {
                grid_row(ui, 0.0, |ui| {
                    group(ui, "Wet Filters", 2, |ui| {
                        knob(ui, "High-pass", &p.wet_hp, setter);
                        knob(ui, "Low-pass", &p.wet_lp, setter);
                    });
                    uncaptioned(ui, 2, |ui| {
                        knob(ui, "Gain", &p.output_gain, setter);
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

        section_row(ui, "modulation-body", |row| {
            // A column per channel, a row per thing a channel has. The dry has two of the
            // four, which is why its column stops after Pan rather than carrying two
            // controls that would mean nothing on it.
            row.section("Voices", |ui| {
                // Explicit, because this section sits in a horizontal row and a frame's
                // contents inherit the layout around it: without this the four rows below
                // lay themselves out side by side.
                ui.vertical(|ui| {
                    let voices = p.voices();
                    // A column is a voice, and so is a curve in the picture beside it. The
                    // dry is not one of them and keeps the accent.
                    grid_row(ui, 0.0, |ui| {
                        knob(ui, "Dry", &p.dry_level, setter);
                        for (i, (level, _, _, _)) in voices.iter().enumerate() {
                            tinted(ui, Tint::voice(i), |ui| {
                                knob(ui, &format!("V{}", i + 1), *level, setter)
                            });
                        }
                    });
                    // A level is the voice's on switch, as a tap's is on the Multitap, so
                    // what a silent voice has of its own is drawn dead. The levels always
                    // turn, being how a voice is brought in, and the dry's balance goes
                    // dead with the dry.
                    let heard: Vec<bool> = voices.iter().map(|v| v.0.value() > 0.0).collect();
                    grid_row(ui, 0.0, |ui| {
                        let dry = p.dry_level.value() > 0.0;
                        knob_enabled(ui, "Bal", &p.dry_pan, setter, dry);
                        for (i, (_, pan, _, _)) in voices.iter().enumerate() {
                            tinted(ui, Tint::voice(i), |ui| {
                                knob_enabled(ui, "Pan", *pan, setter, heard[i])
                            });
                        }
                    });
                    grid_row(ui, KNOB_WIDTH, |ui| {
                        for (i, (_, _, depth, _)) in voices.iter().enumerate() {
                            tinted(ui, Tint::voice(i), |ui| {
                                knob_enabled(ui, "Depth", *depth, setter, heard[i])
                            });
                        }
                    });
                    grid_row(ui, KNOB_WIDTH, |ui| {
                        for (i, (_, _, _, phase)) in voices.iter().enumerate() {
                            tinted(ui, Tint::voice(i), |ui| {
                                knob_enabled(ui, "Phase", *phase, setter, heard[i])
                            });
                        }
                    });
                });
            });

            // One panel, not two. The picture and these four knobs are the same subject:
            // the knobs say what the sweep's shape is and the picture says what that
            // looks like, and a frame between them made the picture read as a readout
            // belonging to nothing in particular. It sits here rather than beside the
            // controls that feed it because every section on this panel feeds it, the
            // depths and phases to the left, the mapping from Medium, so under any one
            // of them it would read as that section's own.
            row.section("Sweep Shape", |ui| {
                ui.vertical(|ui| {
                    let trace = sweep_trace(&sweep_setting(p));
                    let traces: Vec<Trace<'_>> = trace
                        .voices
                        .iter()
                        .enumerate()
                        .map(|(i, points)| Trace::voice(points, i))
                        .collect();
                    scope(
                        ui,
                        &traces,
                        &Scope {
                            size: egui::vec2(SCOPE_WIDTH, SCOPE_HEIGHT),
                            y_range: (trace.low_ms, trace.high_ms),
                            baseline: trace.centre_ms,
                            x_span: trace.cycle_ms,
                            y_unit: " ms",
                        },
                    );
                    // The picture is a box with a border; the knobs need to be clear of
                    // it rather than hard against its bottom edge.
                    ui.add_space(SCOPE_KNOB_GAP);
                    // Centred under the picture rather than flush with its left edge:
                    // four knobs are narrower than the box above them, and left-aligned
                    // they read as a column that ran out rather than as a row belonging
                    // to the whole picture.
                    // One oscillator behind all four voices, so each track carries all
                    // four colours and says so without a caption.
                    centred(ui, SCOPE_WIDTH, cell_width(SHAPE_KNOBS), |ui| {
                        tinted(ui, Tint::shared(&[0, 1, 2, 3]), |ui| {
                            knob(ui, "Shape", &p.sweep_shape, setter);
                            knob(ui, "Skew", &p.sweep_skew, setter);
                            knob(ui, "Bias", &p.sweep_bias, setter);
                            knob(ui, "Jitter", &p.sweep_jitter, setter);
                        });
                    });
                });
            });
        });
    })
}

/// The preset list, as a dropdown that never shows a selection.
///
/// Nothing selected, ever, for the reason the Lab's own "Start from" gives: a box claiming
/// a preset is loaded could contradict itself the moment a knob moved, and these are
/// starting points rather than states the plugin is in.
/// The picker, showing the loaded preset for as long as the patch is still that preset.
///
/// `showing` is read back through [`Preset::still_applies`] rather than trusted, so the
/// name disappears the moment any control the preset set is moved. Clearing it on an edit
/// needs no hook in the knobs: the check is a comparison, and the picker is redrawn every
/// frame anyway.
fn preset_row(
    ui: &mut egui::Ui,
    p: &ModulationParams,
    setter: &ParamSetter,
    showing: &mut Option<usize>,
) {
    if showing.is_some_and(|i| !PRESETS[i].still_applies(p)) {
        *showing = None;
    }
    if let Some(i) = preset_menu(
        ui,
        "modulation-presets",
        PRESET_MENU_NARROW,
        PRESETS,
        *showing,
        |x| (x.name, x.note),
    ) {
        PRESETS[i].apply(p, setter);
        *showing = Some(i);
    }
}

pub fn create(params: Arc<ModulationParams>) -> Option<EguiEditor<ModulationApp>> {
    create_egui_editor(
        params.editor_state.clone(),
        RepaintNotifier::new(),
        EguiNiceSettings::default().with_resize_hint(
            nice_plug::prelude::ResizeHint::resizable()
                .with_min_logical_size(LogicalSize::new(MIN_SIZE.x, MIN_SIZE.y)),
        ),
        ModulationApp {
            params,
            gui: None,
            preset: None,
            bank: UserBank::new("modulation"),
        },
    )
}
