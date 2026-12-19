//! The panel, and the editor that opens it.

use super::params::{Medium, TremoloParams};
use super::plugin::TITLE;
use super::presets::PRESETS;

use crate::editor::{
    choice, chrome, knob, knob_enabled, knob_row, meter, preset_menu, section, section_row, title,
    trem_bands, trem_lfo, user_bank_row, MeterOrigin, UserBank, LFO, PRESET_MENU_NARROW,
};
use crate::meters::BALANCE_RANGE_DB;
use crate::units::host_tempo;
use nice_plug::context::gui::GuiContext;
use nice_plug::editor::dpi::LogicalSize;
use nice_plug::prelude::*;
use nice_plug_egui::{
    baseview, create_egui_editor, EguiEditor, EguiEditorState, EguiNiceSettings, Frame,
    NiceEguiApp, RepaintNotifier,
};
use std::sync::Arc;

/// How small the window may be dragged. Below this the scope starts to clip.
pub(crate) const MIN_SIZE: egui::Vec2 = egui::Vec2::new(720.0, 500.0);

/// The window this front end opens at, which `cargo xtask render` and the glyph test need
/// without building one to ask.
pub fn size() -> (u32, u32) {
    crate::headless::FrontEnd::Tremolo.measured_size()
}

/// The scope's box, in points.
///
/// Wide, because two cycles of a rhythm need room to read as two, and because this is the
/// one part of the panel that says what the other four controls add up to. The figure is
/// not a taste: it is what makes the LFO panel's edges line up with the row of sections
/// above it, and `the_scope_is_as_wide_as_the_row_of_sections_above_it` is both where it
/// came from and what holds it there. Changing a knob in that row moves this number, and
/// the test says by how much.
const SCOPE_WIDTH: f32 = 605.0;

const SCOPE_HEIGHT: f32 = 240.0;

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

pub struct TremoloApp {
    /// A clone of the editor's own notifier, handed to the widgets that move
    /// on their own. `editor/repaint.rs` is why it cannot be asked for later.
    repaint: RepaintNotifier,
    params: Arc<TremoloParams>,
    gui: Option<GuiContext>,
    /// Which preset the picker is showing, if the patch is still that preset. Editor
    /// state rather than a parameter, for the reason `modulation::ModulationApp` gives.
    preset: Option<usize>,
    /// The player's own presets, as files rather than a table. Editor state, as `preset` is.
    bank: UserBank,
}

impl NiceEguiApp for TremoloApp {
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

/// The panel itself, taking only what it draws from.
///
/// Separate from `ui` because `ui` is handed a `baseview::Frame`, which wraps a live window
/// and cannot be built off one, so a panel that is reachable without a host has to be
/// reachable without that argument. This is what `cargo xtask render` and the glyph test
/// run, the panel that ships, not a copy of it.
pub fn panel(
    ui: &mut egui::Ui,
    p: &TremoloParams,
    setter: &ParamSetter,
    preset: &mut Option<usize>,
    bank: &mut UserBank,
) -> egui::Vec2 {
    chrome(ui, "bitshop-tremolo", MIN_SIZE, |ui| {
        title(ui, TITLE, |ui| {
            preset_row(ui, p, setter, preset);
            // Beside the factory picker, not under it: they answer one question.
            user_bank_row(ui, bank, &[p as &dyn Params], &[], &[], setter);
        });

        section_row(ui, "tremolo-top", |row| {
            // Its own section rather than two more knobs in the LFO box: these two are
            // about how the signal is divided before the cycle reaches it, and the box is
            // about the cycle itself.
            row.section("Bands", |ui| trem_bands(ui, &p.tremolo, setter));
            row.section("Medium", |ui| {
                ui.horizontal_top(|ui| {
                    choice(ui, "Flavour", &p.medium, setter);
                    // Clean is no medium at all, so Character has nothing to drive.
                    let has_medium = p.medium.value() != Medium::Clean;
                    knob_enabled(ui, "Character", &p.character, setter, has_medium);
                });
            });
            row.section("Output", |ui| {
                knob_row(ui, |ui| {
                    knob(ui, "Mix", &p.mix, setter);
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

        // The oscillator is the effect, so its box is the LFO box every panel has, and the
        // signal's level is the one target Depth names.
        section(ui, LFO, None, |ui| {
            let size = egui::vec2(SCOPE_WIDTH, SCOPE_HEIGHT);
            trem_lfo(ui, &p.tremolo, setter, host_tempo(&p.tempo), size);
        });
    })
}

/// The picker, showing the loaded preset for as long as the patch is still that preset.
///
/// `showing` is read back through [`Preset::still_applies`] rather than trusted, so the
/// name disappears the moment any control the preset set is moved. Clearing it on an edit
/// needs no hook in the knobs: the check is a comparison, and the picker is redrawn every
/// frame anyway.
fn preset_row(
    ui: &mut egui::Ui,
    p: &TremoloParams,
    setter: &ParamSetter,
    showing: &mut Option<usize>,
) {
    if showing.is_some_and(|i| !PRESETS[i].still_applies(p)) {
        *showing = None;
    }
    if let Some(i) = preset_menu(
        ui,
        "tremolo-presets",
        PRESET_MENU_NARROW,
        PRESETS,
        *showing,
        |x| (x.name, x.note),
    ) {
        PRESETS[i].apply(p, setter);
        *showing = Some(i);
    }
}

pub fn create(params: Arc<TremoloParams>) -> Option<EguiEditor<TremoloApp>> {
    let repaint = RepaintNotifier::new();
    create_egui_editor(
        params.editor_state.clone(),
        repaint.clone(),
        EguiNiceSettings::default().with_resize_hint(
            nice_plug::prelude::ResizeHint::resizable()
                .with_min_logical_size(LogicalSize::new(MIN_SIZE.x, MIN_SIZE.y)),
        ),
        TremoloApp {
            repaint,
            params,
            gui: None,
            preset: None,
            bank: UserBank::new("tremolo"),
        },
    )
}
