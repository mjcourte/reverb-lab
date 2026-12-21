//! The panel, and the editor that opens it.

use super::params::{IntervalParams, VoicingParams};
use super::plugin::TITLE;
use super::presets::PRESETS;
use crate::editor::{
    chrome, knob, knob_row, knobs, meter, output_mode, picker, preset_menu, quad, section_row,
    title, user_bank_row, MeterOrigin, QuadDial, QuadFit, Tint, UserBank, PRESET_MENU_NARROW,
};
use crate::meters::BALANCE_RANGE_DB;
use crate::params::SendTargets;
use dsp_core::MAX_INTERVALS;
use nice_plug::context::gui::GuiContext;
use nice_plug::editor::dpi::LogicalSize;
use nice_plug::prelude::*;
use nice_plug_egui::{
    baseview, create_egui_editor, EguiEditor, EguiEditorState, EguiNiceSettings, Frame,
    NiceEguiApp, RepaintNotifier,
};
use std::sync::Arc;

/// What a quad's readout calls each of its dials: the interval the dial belongs to.
const VOICE_NAMES: [&str; MAX_INTERVALS] = ["1", "2", "3", "4"];

/// How small the window may be dragged. Below this the knobs start to clip.
///
/// It has to stay under what the layout actually measures, which
/// `no_front_end_asks_for_a_minimum_bigger_than_it_opens_at` is what enforces.
pub(crate) const MIN_SIZE: egui::Vec2 = egui::Vec2::new(460.0, 200.0);

/// The window this front end opens at, which `cargo xtask render` and the glyph test need
/// without building one to ask.
pub fn size() -> (u32, u32) {
    crate::headless::FrontEnd::Voicing.measured_size()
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

pub struct VoicingApp {
    /// A clone of the editor's own notifier. `editor/repaint.rs` is why it cannot be asked
    /// for later.
    repaint: RepaintNotifier,
    params: Arc<VoicingParams>,
    gui: Option<GuiContext>,
    /// Which preset the picker is showing, which is editor state and not a parameter.
    preset: Option<usize>,
    /// The player's own presets, as files rather than a table.
    bank: UserBank,
}

impl NiceEguiApp for VoicingApp {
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
    p: &VoicingParams,
    setter: &ParamSetter,
    preset: &mut Option<usize>,
    bank: &mut UserBank,
) -> egui::Vec2 {
    chrome(ui, "bitshop-voicing", MIN_SIZE, |ui| {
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

        section_row(ui, "voicing-top", |row| {
            // One control over four voices in one cell, as the multitap's taps are: each
            // quad names the control once and the tint says which voice an arc belongs to.
            row.section("Voices", |ui| {
                let rows = p.intervals();
                let quads = |ui: &mut egui::Ui,
                             label: &str,
                             gated: bool,
                             pick: fn(&IntervalParams) -> &FloatParam| {
                    let dials: [QuadDial<'_, FloatParam>; MAX_INTERVALS] =
                        std::array::from_fn(|i| QuadDial {
                            name: VOICE_NAMES[i],
                            tint: Tint::voice(i),
                            param: pick(rows[i]),
                            enabled: !gated || rows[i].level.value() > 0.0,
                        });
                    quad(ui, label, &dials, setter, QuadFit::Roomy);
                };
                knobs(ui, |ui| {
                    // Level is how a voice is brought in, so it always turns; the pitch and
                    // pan of a silent voice are drawn dead and still read.
                    quads(ui, "Level", false, |i| &i.level);
                    quads(ui, "Pitch", true, |i| &i.semitones);
                    quads(ui, "Pan", true, |i| &i.pan);
                });
            });

            // What the voices are heard through, and the only way they are heard.
            row.compact("Rooms", |ui| {
                knob_row(ui, |ui| {
                    knob(ui, "Decay", &p.decay, setter);
                    knob(ui, "Damping", &p.damping, setter);
                });
            });

            row.compact("Output", |ui| {
                knob_row(ui, |ui| {
                    knob(ui, "Mix", &p.mix, setter);
                    knob(ui, "Out Gain", &p.output_gain, setter);
                    // The source and wherever the pans and the image put the voices.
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
    p: &VoicingParams,
    setter: &ParamSetter,
    showing: &mut Option<usize>,
) {
    if showing.is_some_and(|i| !PRESETS[i].still_applies(p)) {
        *showing = None;
    }
    if let Some(i) = preset_menu(
        ui,
        "voicing-presets",
        PRESET_MENU_NARROW,
        PRESETS,
        *showing,
        |x| (x.name, x.note),
    ) {
        PRESETS[i].apply(p, setter);
        *showing = Some(i);
    }
}

pub fn create(params: Arc<VoicingParams>) -> Option<EguiEditor<VoicingApp>> {
    let repaint = RepaintNotifier::new();
    create_egui_editor(
        params.editor_state.clone(),
        repaint.clone(),
        EguiNiceSettings::default().with_resize_hint(
            nice_plug::prelude::ResizeHint::resizable()
                .with_min_logical_size(LogicalSize::new(MIN_SIZE.x, MIN_SIZE.y)),
        ),
        VoicingApp {
            repaint,
            params,
            gui: None,
            preset: None,
            bank: UserBank::new("voicing"),
        },
    )
}
