//! The panel, and the editor that opens it.

use super::params::MegaParams;
use super::plugin::TITLE;
use super::presets::PRESETS;
use crate::editor::{
    chrome, knob, knob_enabled, knobs, picker, section, title, user_bank_row, UserBank,
};
use crate::front::multitap::{
    engine_line, engine_medium, engine_mod, engine_taps, publish_engine_time,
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

/// Tall, because two engines stack and each one's grid is six rows. The natural height is
/// most of two thousand points; this is the floor a host may shrink it to, not the size it
/// opens at.
pub(crate) const MIN_SIZE: egui::Vec2 = egui::Vec2::new(860.0, 900.0);

pub struct MegaApp {
    params: Arc<MegaParams>,
    gui: Option<GuiContext>,
    preset: Option<usize>,
    /// The player's own presets, as files rather than a table. Editor state, as `preset` is.
    bank: UserBank,
}

impl NiceEguiApp for MegaApp {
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
    p: &MegaParams,
    setter: &ParamSetter,
    preset: &mut Option<usize>,
    bank: &mut UserBank,
) -> egui::Vec2 {
    let bpm = host_tempo(&p.tempo);
    publish_engine_time(&p.a, bpm);
    publish_engine_time(&p.b, bpm);

    chrome(ui, "bitshop-mega", MIN_SIZE, |ui| {
        title(ui, TITLE, |ui| {
            preset_row(ui, p, setter, preset);
            user_bank_row(ui, bank, &[p as &dyn Params], &[], setter);
            picker(ui, "Input", &p.input, setter);
        });

        ui.vertical(|ui| {
            // Everything the plugin has one of, before either engine: the two levels that
            // balance them, the ducker they share and the output they land in.
            ui.horizontal_top(|ui| {
                section(ui, "Balance", None, |ui| {
                    knobs(ui, |ui| {
                        knob(ui, "A Level", &p.level_a, setter);
                        knob(ui, "B Level", &p.level_b, setter);
                    });
                });

                section(ui, "Ducking", None, |ui| {
                    knobs(ui, |ui| {
                        knob(ui, "Duck", &p.duck_amount, setter);
                        let ducking = p.duck_amount.value() > 0.0;
                        knob_enabled(ui, "Threshold", &p.duck_threshold, setter, ducking);
                        knob_enabled(ui, "Release", &p.duck_release, setter, ducking);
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

            // One block per engine: its line and its grid, which is all that is left once
            // the shared boxes have gone. A label above each rather than a tab, because
            // both grids are the patch and a patch half of which is behind a tab is one
            // nobody can read at a glance.
            ui.add_space(SECTION_GAP);
            ui.horizontal_top(|ui| {
                // Each engine's grid names the two sends for where they land, so the
                // far one reads as "into the other engine" rather than as a second
                // amount of the same thing.
                // The two line boxes stacked in a column of their own, with the two tap
                // grids beside it. Line-above-grid put each engine's line controls on top
                // of a six-row grid, so the panel stood as tall as both together and
                // wanted 1404 points of screen. A line box is three knob rows against the
                // grid's six, so stacking the two of them comes to the grid's own height
                // and the column costs nothing below it.
                ui.vertical(|ui| {
                    for (label, e) in [("Engine A", &p.a), ("Engine B", &p.b)] {
                        engine_line(ui, label, e, setter);
                    }
                });

                // Each engine's grid names the two sends for where they land, so the far
                // one reads as "into the other engine" rather than as a second amount of
                // the same thing.
                for (label, e, near, far, cross) in [
                    ("A Taps", &p.a, "A", "B", &p.a_cross),
                    ("B Taps", &p.b, "B", "A", &p.b_cross),
                ] {
                    engine_taps(ui, label, e, Some((near, far, cross)), setter);
                }

                // The medium and the sweep are shared, so they are drawn once rather than
                // inside each engine, which would say the two had their own. They sit in
                // a third column beside the engines rather than in a row above them: a
                // tap grid is six knob rows deep and the shared boxes are not, so above
                // the engines they cost the panel their full height and beside them they
                // cost it nothing.
                ui.vertical(|ui| {
                    engine_medium(ui, &p.medium, setter);
                    engine_mod(ui, &p.a, &p.sweep, setter, bpm);
                });
            });
        });
    })
}

/// The space between the two engine blocks, so they read as two and not as one tall one.
const SECTION_GAP: f32 = 6.0;

/// As wide as the Multitap's, so the two plugins' headers line up.
const PRESET_MENU_WIDTH: f32 = 4.0 * crate::editor::KNOB_WIDTH;

fn preset_row(
    ui: &mut egui::Ui,
    p: &MegaParams,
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
    egui::ComboBox::from_id_salt("bitshop-mega-presets")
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

/// The window this front end opens at, which `cargo xtask render` and the glyph test need
/// without building one to ask.
pub fn size() -> (u32, u32) {
    crate::headless::FrontEnd::Mega.measured_size()
}

/// The editor state this front end opens with.
///
/// Its own, not `crate::editor::default_state`, which is the Lab's window: this panel
/// was opening at 1672 by 1080 when it wanted 1192 by 1404. Wider than it needs and
/// shorter, so the bottom of the tap grids was cut off and the frame fought the content.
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

pub fn create(params: Arc<MegaParams>) -> Option<EguiEditor<MegaApp>> {
    create_egui_editor(
        params.editor_state.clone(),
        RepaintNotifier::new(),
        EguiNiceSettings::default().with_resize_hint(
            nice_plug::prelude::ResizeHint::resizable()
                .with_min_logical_size(LogicalSize::new(MIN_SIZE.x, MIN_SIZE.y)),
        ),
        MegaApp {
            params,
            gui: None,
            preset: None,
            bank: UserBank::new("mega"),
        },
    )
}
