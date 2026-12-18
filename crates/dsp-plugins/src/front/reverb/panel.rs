//! The panel, and the editor that opens it.

use super::params::ReverbParams;
use super::plugin::TITLE;
use super::presets;
use crate::editor::{
    cell_width, centred, choice_row, chrome, group, knob, knob_row, knobs, late_mod_traces, meter,
    meter_pair, output_mode, picker, preset_menu, scope, section_row, tinted, title, toggle,
    uncaptioned, user_bank_row, Detector, MeterOrigin, Scope, Tint, Trace, UserBank,
    PRESET_MENU_NARROW, SCOPE_HEIGHT, SCOPE_KNOB_GAP, SCOPE_WIDTH,
};
use crate::meters::{BALANCE_RANGE_DB, GR_FLOOR_DB, METER_CEILING_DB, METER_FLOOR_DB};
use crate::params::SendTargets;
use nice_plug::context::gui::GuiContext;
use nice_plug::editor::dpi::LogicalSize;
use nice_plug::prelude::*;
use nice_plug_egui::{
    baseview, create_egui_editor, EguiEditor, EguiEditorState, EguiNiceSettings, Frame,
    NiceEguiApp, RepaintNotifier,
};
use std::sync::Arc;

/// How small the window may be dragged: below this the columns clip.
pub(crate) const MIN_SIZE: egui::Vec2 = egui::Vec2::new(420.0, 320.0);

/// The window this front end opens at, computed from the panel rather than written down.
pub fn size() -> (u32, u32) {
    crate::headless::FrontEnd::Reverb.measured_size()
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

pub struct ReverbApp {
    params: Arc<ReverbParams>,
    /// Built once rather than on every frame of an immediate-mode GUI, and filtered to the
    /// family this front end is for.
    presets: Vec<presets::Preset>,
    gui: Option<GuiContext>,
    /// Which preset the picker is showing, which is editor state and not a parameter:
    /// the host saves where the controls stand, and the name is only how they got there.
    preset: Showing,
    /// The player's own presets, as files rather than a table. Editor state, as `preset` is.
    bank: UserBank,
}

impl NiceEguiApp for ReverbApp {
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
            &self.presets,
            &gui.param_setter(),
            &mut self.preset,
            &mut self.bank,
        );
    }
}

/// Every shown control's normalized value, in `param_map` order.
///
/// Taken from the parameter set rather than from a list written out beside it, so it
/// covers exactly what this front end exposes and cannot fall behind it when a group is
/// held or shown. It is what lets the preset name clear itself the moment a knob moves,
/// which the other front ends get from a `still_applies` written per preset, these
/// presets are shared with the Lab and carry a whole `Settings`, so there is no such
/// list here to compare against.
pub(super) fn shown_values(p: &ReverbParams) -> Vec<f32> {
    p.param_map()
        .into_iter()
        // Safe: the parameter set outlives this call.
        .map(|(_, ptr, _)| unsafe { ptr.modulated_normalized_value() })
        .collect()
}

/// Which preset is showing, the panel as last seen, and whether its values have landed.
///
/// The third field is the one that is not obvious. `set_parameter` asks the *host* to
/// change the value; the host hands it back on a later frame, so reading the panel on the
/// frame a preset is clicked gives the values from before it was applied. Comparing
/// against those cleared the name on the very next frame, every time, which is why this
/// picker showed nothing while every other front end's showed the preset.
///
/// So the snapshot chases the panel until it stops moving, and only then becomes the
/// thing a knob is judged against. That costs a frame or two in which a deliberate move
/// is absorbed, and it is robust to a host taking any number of frames to land a value,
/// which guessing a fixed number of frames would not be.
pub(crate) type Showing = Option<(usize, Vec<f32>, bool)>;

fn preset_row(
    ui: &mut egui::Ui,
    p: &ReverbParams,
    presets: &[presets::Preset],
    setter: &ParamSetter,
    showing: &mut Showing,
) {
    if let Some((_, seen, landed)) = showing.as_mut() {
        let now = shown_values(p);
        if *landed {
            if now != *seen {
                *showing = None;
            }
        } else if now == *seen {
            *landed = true;
        } else {
            *seen = now;
        }
    }

    let picked = showing.as_ref().map(|(i, _, _)| *i);
    if let Some(i) = preset_menu(
        ui,
        "reverb-presets",
        PRESET_MENU_NARROW,
        presets,
        picked,
        |x| (x.name, x.note),
    ) {
        presets::apply(&presets[i], p, setter);
        *showing = Some((i, shown_values(p), false));
    }
}

pub fn panel(
    ui: &mut egui::Ui,
    p: &ReverbParams,
    presets: &[presets::Preset],
    setter: &ParamSetter,
    showing: &mut Showing,
    bank: &mut UserBank,
) -> egui::Vec2 {
    chrome(ui, "bitshop-reverb", MIN_SIZE, |ui| {
        title(ui, TITLE, |ui| {
            preset_row(ui, p, presets, setter, showing);
            let send = SendTargets {
                mix: Some(&p.output.mix),
                gain: &p.output.output_gain,
                dry: None,
            };
            let locked = if p.output_mode.is_send() {
                send.ptrs()
            } else {
                Vec::new()
            };
            user_bank_row(
                ui,
                bank,
                &[p as &dyn Params],
                &p.held_groups(),
                &locked,
                setter,
            );
            // "Input" as the four delays label it: the menu says what arrives, and what
            // leaves is decided by the pans and the width (`../README.md`). It is set once when
            // the patch goes together and then left alone, which is what the header is
            // for, and it grows the header sideways rather than the Output box taller.
            picker(ui, "Input", &p.output.channel_mode, setter);
            output_mode(ui, &p.output_mode, &send, setter);
        });

        // One row across the top, as the four delays have it: the controls that are about
        // the plugin's output rather than about its tail, where the eye expects them.
        // No Ceiling, a limiter is a mastering control and a reverb is a send. It still
        // runs, held at its default; see `ReverbParams`.
        section_row(ui, "reverb-top", |row| {
            // Ahead of Ducking because it is ahead of it in the chain, both acting on the
            // wet and keying on the input. Two rows of three rather than six across: the
            // first row is how far the gate shuts and the second is how fast, which is the
            // grouping a player reaches in, and six in a line would set this box's width
            // against the Output box beside it.
            row.section("Gate", |ui| {
                knobs(ui, |ui| {
                    knob(ui, "Threshold", &p.gate.gate_threshold, setter);
                    knob(ui, "Range", &p.gate.gate_range, setter);
                    knob(ui, "Ratio", &p.gate.gate_ratio, setter);
                    // Ending the first row, beside the Threshold whose tick it draws. The
                    // reduction reads to the meter floor rather than to the ducker's
                    // twenty-four, Range reaching 80 dB (`crate::meters`).
                    meter_pair(
                        ui,
                        &Detector {
                            label: "Gate",
                            key_db: p.meters.gate.level_db(),
                            key_window: (METER_FLOOR_DB, METER_CEILING_DB),
                            threshold_db: p.gate.gate_threshold.value(),
                            reduction_db: p.meters.gate.reduction_db(),
                            gr_window: (METER_FLOOR_DB, 0.0),
                        },
                    );
                });
                knobs(ui, |ui| {
                    knob(ui, "Attack", &p.gate.gate_attack, setter);
                    knob(ui, "Hold", &p.gate.gate_hold, setter);
                    knob(ui, "Release", &p.gate.gate_release, setter);
                });
            });

            row.section("Ducking", |ui| {
                // `knob_row` rather than `knobs`: four knobs is the whole of a wrapping
                // row, and the bar reporting what they did reads as a second subject once
                // it is wrapped onto a row of its own. The Output box beside it is the
                // same case.
                knob_row(ui, |ui| {
                    knob(ui, "Duck", &p.dynamics.duck_amount, setter);
                    knob(ui, "Threshold", &p.dynamics.duck_threshold, setter);
                    knob(ui, "Release", &p.dynamics.duck_release, setter);
                    knob(ui, "Swell", &p.dynamics.swell, setter);
                    meter_pair(
                        ui,
                        &Detector {
                            label: "Duck",
                            key_db: p.meters.duck.level_db(),
                            key_window: (METER_FLOOR_DB, METER_CEILING_DB),
                            threshold_db: p.dynamics.duck_threshold.value(),
                            reduction_db: p.meters.duck.reduction_db(),
                            gr_window: (GR_FLOOR_DB, 0.0),
                        },
                    );
                });
            });

            // Last in the row, which is what puts it top right, the four delays pack
            // their top row the same way. Not a right-aligned layout: the panel sizes
            // itself from its contents, so a layout that fills the available width
            // measures four thousand points wide and the window opens at it.
            row.section("Output", |ui| {
                knob_row(ui, |ui| {
                    group(ui, "Wet Filters", 2, |ui| {
                        knob(ui, "High-pass", &p.output.post_highpass, setter);
                        knob(ui, "Low-pass", &p.output.post_lowpass, setter);
                    });
                    uncaptioned(ui, 3, |ui| {
                        knob(ui, "Mix", &p.output.mix, setter);
                        knob(ui, "Out Gain", &p.output.output_gain, setter);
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

        section_row(ui, "reverb-tail", |row| {
            // One box, not three. "Reverb", "Tail" and "Network" were the Lab's own
            // grouping, where they separate the late stage from the delay stage in front
            // of it; here there is no other stage to be separate from, so the three
            // borders only made the reader hunt for which box a reverb control was filed
            // under. Density leads, because it is the control that walks the panel from a
            // wash back to a pattern of discrete reflections, and the rest of the box is
            // what that position is heard as (ADR-0028).
            row.section("Reverb", |ui| {
                knobs(ui, |ui| {
                    knob(ui, "Density", &p.continuum.late_density, setter);
                    knob(ui, "Size", &p.continuum.late_size, setter);
                    knob(ui, "Decay", &p.continuum.late_decay, setter);
                    knob(ui, "Tone", &p.continuum.late_tone, setter);
                });
                // No Topology, Ring, Ring Sep or Input Focus. Measured against Scatter at
                // sixteen lines they move nothing an ear is given to notice: density,
                // mixing time and T60 are flat across every ring count, and the first
                // three only do anything once the fourth is up. Focus itself measures as
                // close to a level trade, 4.6 dB down at full, almost nothing at a
                // quarter and a half. The Lab keeps all four; here Scatter is the reverb
                // and the injection pattern is a thing to sweep rather than to set
                // (`--bin topology`, `--bin distribution`).
                knobs(ui, |ui| {
                    knob(ui, "Pre-delay", &p.tail.late_predelay, setter);
                    knob(ui, "Width", &p.late.late_width, setter);
                });
                choice_row(ui, "Lines", &p.continuum.late_lines, setter);

                toggle(ui, "Freeze", &p.late.late_freeze, setter);
            });

            // The modulation keeps its own box, because the picture is what makes the
            // four controls under it mean anything: two move the read heads and two move
            // the matrix, and nothing but the trace says they are the same kind of thing
            // or shows what either is doing.
            row.section("Modulation", |ui| {
                let (rows, window_ms) = late_mod_traces(&p.tail, &p.late);
                // Drawn in the order the captions below read, and all at full weight:
                // none of the three is the subject, and fading the later ones would say
                // there is an ordering among them when there is not.
                let traces: Vec<Trace<'_>> = rows
                    .iter()
                    .enumerate()
                    .map(|(i, points)| Trace {
                        weight: 1.0,
                        ..Trace::voice(points, i)
                    })
                    .collect();
                // Centred over the knob rows, which are wider than the picture. The box
                // is given their exact width rather than the available one: a layout
                // that centres by filling what it is offered measures four thousand
                // points wide during the headless pass, where nothing bounds it.
                centred(ui, cell_width(4), SCOPE_WIDTH, |ui| {
                    scope(
                        ui,
                        &traces,
                        &Scope {
                            size: egui::vec2(SCOPE_WIDTH, SCOPE_HEIGHT),
                            y_range: (-1.0, 1.0),
                            baseline: 0.0,
                            x_span: window_ms,
                            y_unit: "",
                        },
                    );
                });
                ui.add_space(SCOPE_KNOB_GAP);
                // Captioned by what each pair moves, because "Mod" and "Matrix" named
                // neither: all three are modulation, and only one of them is the matrix.
                // The three targets are different parts of the network and the picture
                // above shows all three, so the names have to be the picture's names.
                // Each pair carries the colour of its own curve above, which is what says
                // which of three identical Depth and Rate pairs moved which line.
                knobs(ui, |ui| {
                    tinted(ui, Tint::voice(0), |ui| {
                        group(ui, "Line Length", 2, |ui| {
                            knob(ui, "Depth", &p.tail.late_mod_depth, setter);
                            knob(ui, "Rate", &p.tail.late_mod_rate, setter);
                        })
                    });
                    tinted(ui, Tint::voice(1), |ui| {
                        group(ui, "Feedback Matrix", 2, |ui| {
                            knob(ui, "Depth", &p.late.late_matrix_depth, setter);
                            knob(ui, "Rate", &p.late.late_matrix_rate, setter);
                        })
                    });
                });
                knobs(ui, |ui| {
                    tinted(ui, Tint::voice(2), |ui| {
                        group(ui, "Input Spread", 2, |ui| {
                            knob(ui, "Depth", &p.late.late_dist_depth, setter);
                            knob(ui, "Rate", &p.late.late_dist_rate, setter);
                        })
                    });
                });
                knobs(ui, |ui| {
                    // Four under one caption rather than two under it twice: they shape
                    // one oscillator between them, and a caption repeated reads as two
                    // groups that happen to share a name. The line length's oscillator,
                    // which is why they carry its colour and not all three.
                    tinted(ui, Tint::voice(0), |ui| {
                        group(ui, "Line Shape", 4, |ui| {
                            knobs(ui, |ui| {
                                knob(ui, "Shape", &p.tail.late_mod_shape, setter);
                                knob(ui, "Skew", &p.tail.late_mod_skew, setter);
                                knob(ui, "Bias", &p.tail.late_mod_bias, setter);
                                knob(ui, "Jitter", &p.tail.late_mod_jitter, setter);
                            });
                        });
                    });
                });
            });
        });
    })
}

pub fn create(params: Arc<ReverbParams>) -> Option<EguiEditor<ReverbApp>> {
    let presets = presets::all();
    create_egui_editor(
        params.editor_state.clone(),
        RepaintNotifier::new(),
        EguiNiceSettings::default().with_resize_hint(
            nice_plug::prelude::ResizeHint::resizable()
                .with_min_logical_size(LogicalSize::new(MIN_SIZE.x, MIN_SIZE.y)),
        ),
        ReverbApp {
            params,
            presets,
            gui: None,
            preset: None,
            bank: UserBank::new("reverb"),
        },
    )
}
