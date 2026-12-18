//! The panel, and the editor that opens it.

use super::params::MicropitchParams;
use super::plugin::TITLE;
use super::presets::PRESETS;
use super::voices::{detune_trace, voice_setting, VOICES};
use crate::editor::{
    chrome, group, knob, knob_row, knobs, lfo_body, meter, output_mode, preset_menu, scope,
    section, section_row, tinted, title, user_bank_row, MeterOrigin, Osc, Scope, Tint, Trace,
    UserBank, Wave, LFO, PRESET_MENU_NARROW,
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

/// The drift picture, sized as the Modulation panel sizes its own.
const SCOPE_WIDTH: f32 = 404.0;

const SCOPE_HEIGHT: f32 = 206.0;

/// How small the window may be dragged. Below this the knobs start to clip.
pub(crate) const MIN_SIZE: egui::Vec2 = egui::Vec2::new(560.0, 320.0);

/// The window this front end opens at, which `cargo xtask render` and the glyph test need
/// without building one to ask.
pub fn size() -> (u32, u32) {
    crate::headless::FrontEnd::Micropitch.measured_size()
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

pub struct MicropitchApp {
    params: Arc<MicropitchParams>,
    gui: Option<GuiContext>,
    /// Which preset the picker is showing, which is editor state and not a parameter:
    /// the host saves where the controls stand, and the name is only how they got there.
    preset: Option<usize>,
    /// The player's own presets, as files rather than a table. Editor state, as `preset` is.
    bank: UserBank,
}

impl NiceEguiApp for MicropitchApp {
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
        let setter = gui.param_setter();
        panel(ui, &self.params, &setter, &mut self.preset, &mut self.bank);
    }
}

/// The panel itself, taking only what it draws from, so it is reachable without a host.
/// `tremolo::panel` is why `ui` cannot be that entry point.
pub fn panel(
    ui: &mut egui::Ui,
    p: &MicropitchParams,
    setter: &ParamSetter,
    preset: &mut Option<usize>,
    bank: &mut UserBank,
) -> egui::Vec2 {
    chrome(ui, "bitshop-micropitch", MIN_SIZE, |ui| {
        title(ui, TITLE, |ui| {
            preset_row(ui, p, setter, preset);
            // Beside the factory picker, not under it: they answer one question.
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

        section_row(ui, "micropitch-top", |row| {
            // A group per control with the voices inside it, which is the delay panel's
            // idiom: the caption says what the pair is and the knobs under it say which
            // voice. They are V1 and V2 rather than L and R because a voice is placed by
            // its own Pan and is not a channel; hard apart is only where they start. The
            // colour is what carries a voice across four groups and into the picture.
            row.section("Voices", |ui| {
                knobs(ui, |ui| {
                    group(ui, "Detune", VOICES, |ui| {
                        tinted(ui, Tint::voice(0), |ui| {
                            knob(ui, "V1", &p.voices.cents_1, setter)
                        });
                        tinted(ui, Tint::voice(1), |ui| {
                            knob(ui, "V2", &p.voices.cents_2, setter)
                        });
                    });
                    group(ui, "Delay", VOICES, |ui| {
                        tinted(ui, Tint::voice(0), |ui| {
                            knob(ui, "V1", &p.voices.delay_1, setter)
                        });
                        tinted(ui, Tint::voice(1), |ui| {
                            knob(ui, "V2", &p.voices.delay_2, setter)
                        });
                    });
                    // One voice at zero is a single detune against the dry, which is why
                    // this is a level per voice rather than a balance between them.
                    group(ui, "Level", VOICES, |ui| {
                        tinted(ui, Tint::voice(0), |ui| {
                            knob(ui, "V1", &p.voices.level_1, setter)
                        });
                        tinted(ui, Tint::voice(1), |ui| {
                            knob(ui, "V2", &p.voices.level_2, setter)
                        });
                    });
                    // Both in the centre is the mono setting: a detune that is still a
                    // detune after the sides are summed.
                    group(ui, "Pan", VOICES, |ui| {
                        tinted(ui, Tint::voice(0), |ui| {
                            knob(ui, "V1", &p.voices.pan_1, setter)
                        });
                        tinted(ui, Tint::voice(1), |ui| {
                            knob(ui, "V2", &p.voices.pan_2, setter)
                        });
                    });
                });
            });

            row.compact("Output", |ui| {
                knob_row(ui, |ui| {
                    // The component's own blend, not a second one over it.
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

        // The picture is of the detunes themselves, signed, so a pair leaning opposite
        // ways is two curves either side of zero and the depth opens them out. Drawn
        // under the voices rather than beside them because it is about both of them.
        // One drift for both voices, so every track carries both their colours, which is
        // the same thing the picture says.
        section(ui, LFO, None, |ui| {
            let osc = Osc {
                name: "Drift",
                wave: Wave {
                    shape: &p.voices.mod_shape,
                    skew: &p.voices.mod_skew,
                    bias: &p.voices.mod_bias,
                    jitter: &p.voices.mod_jitter,
                },
            };
            let side = |ui: &mut egui::Ui| {
                knob(ui, "Depth", &p.voices.mod_depth, setter);
                knob(ui, "Rate", &p.voices.mod_rate, setter);
            };
            let tint = Some(Tint::shared(&[0, 1]));
            lfo_body(
                ui,
                tint,
                &[osc],
                side,
                |ui| {
                    let trace = detune_trace(&voice_setting(p));
                    let traces: Vec<Trace<'_>> = trace
                        .voices
                        .iter()
                        .enumerate()
                        // Both voices are the subject here: there are two of them and the
                        // point is what they do to each other, so neither fades.
                        .map(|(i, points)| Trace {
                            weight: 1.0,
                            ..Trace::voice(points, i)
                        })
                        .collect();
                    scope(
                        ui,
                        &traces,
                        &Scope {
                            size: egui::vec2(SCOPE_WIDTH, SCOPE_HEIGHT),
                            y_range: (trace.low_cents, trace.high_cents),
                            // Zero, which is where a voice that is not detuned sits.
                            baseline: 0.0,
                            x_span: trace.cycle_ms,
                            y_unit: " \u{a2}",
                        },
                    );
                },
                setter,
            );
        });
    })
}

fn preset_row(
    ui: &mut egui::Ui,
    p: &MicropitchParams,
    setter: &ParamSetter,
    showing: &mut Option<usize>,
) {
    if showing.is_some_and(|i| !PRESETS[i].still_applies(p)) {
        *showing = None;
    }
    if let Some(i) = preset_menu(
        ui,
        "micropitch-presets",
        PRESET_MENU_NARROW,
        PRESETS,
        *showing,
        |x| (x.name, x.note),
    ) {
        PRESETS[i].apply(p, setter);
        *showing = Some(i);
    }
}

pub fn create(params: Arc<MicropitchParams>) -> Option<EguiEditor<MicropitchApp>> {
    create_egui_editor(
        params.editor_state.clone(),
        RepaintNotifier::new(),
        EguiNiceSettings::default().with_resize_hint(
            nice_plug::prelude::ResizeHint::resizable()
                .with_min_logical_size(LogicalSize::new(MIN_SIZE.x, MIN_SIZE.y)),
        ),
        MicropitchApp {
            params,
            gui: None,
            preset: None,
            bank: UserBank::new("micropitch"),
        },
    )
}
