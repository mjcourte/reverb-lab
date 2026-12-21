//! The panel, and the editor that opens it.

use super::params::MegaParams;
use super::plugin::TITLE;
use super::presets::OFFERED;
use crate::editor::{
    chrome, engine_box, engine_medium, engine_mod, group, knob, knob_enabled, knob_row, knobs,
    meter, meter_pair, output_mode, picker, preset_menu_headed, section_row, title, uncaptioned,
    user_bank_row, Detector, MeterOrigin, UserBank, LFO, PRESET_MENU_WIDTH,
};
use crate::meters::{BALANCE_RANGE_DB, GR_FLOOR_DB, METER_CEILING_DB, METER_FLOOR_DB};
use crate::params::taps::publish_engine_time;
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

/// How small the window may be dragged, which is a floor rather than the size it opens at:
/// two tap grids stand side by side with the shared boxes beside them, so the panel wants
/// far more width than this, and below this height the grids start to clip.
pub(crate) const MIN_SIZE: egui::Vec2 = egui::Vec2::new(860.0, 720.0);

pub struct MegaApp {
    /// A clone of the editor's own notifier, handed to the widgets that move
    /// on their own. `editor/repaint.rs` is why it cannot be asked for later.
    repaint: RepaintNotifier,
    params: Arc<MegaParams>,
    gui: Option<GuiContext>,
    preset: Option<usize>,
    /// The player's own presets, as files rather than a table. Editor state, as `preset` is.
    bank: UserBank,
}

impl NiceEguiApp for MegaApp {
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
            // Everything the plugin has one of, before either engine: the ducker they
            // share and the output they land in. How much of each engine comes out is in
            // its own box, beside the time and the feedback it belongs with.
            section_row(ui, "mega-top", |row| {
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

            // One box per engine, stacked, with everything the two share beside them. A
            // label on each rather than a tab, because both grids are the patch and a
            // patch half of which is behind a tab is one nobody can read at a glance.
            ui.horizontal_top(|ui| {
                ui.vertical(|ui| {
                    // Each engine's grid names the two sends for where they land, so the
                    // far one reads as "into the other engine" rather than as a second
                    // amount of the same thing.
                    for (label, e, level, near, far, cross) in [
                        ("Engine A", &p.a, &p.level_a, "A", "B", &p.a_cross),
                        ("Engine B", &p.b, &p.level_b, "B", "A", &p.b_cross),
                    ] {
                        engine_box(ui, label, e, Some(level), Some((near, far, cross)), setter);
                    }
                });

                // The medium and the sweep are shared, so they are drawn once rather than
                // inside each engine, which would say the two had their own. They sit in a
                // column beside the engines rather than in a row above them: two engine
                // boxes come to more height than these do, so beside them they cost the
                // panel nothing.
                ui.vertical(|ui| {
                    engine_medium(ui, &p.medium, setter);
                    engine_mod(ui, LFO, &p.a, &p.sweep, setter, bpm);
                });
            });
        });
    })
}

fn preset_row(
    ui: &mut egui::Ui,
    p: &MegaParams,
    setter: &ParamSetter,
    showing: &mut Option<usize>,
) {
    if showing.is_some_and(|i| !OFFERED[i].preset.still_applies(p)) {
        *showing = None;
    }
    if let Some(i) = preset_menu_headed(
        ui,
        "bitshop-mega-presets",
        PRESET_MENU_WIDTH,
        &OFFERED,
        *showing,
        |x| (x.preset.name, x.preset.note),
        |x| x.heading,
    ) {
        OFFERED[i].preset.apply(p, setter);
        *showing = Some(i);
    }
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
    let repaint = RepaintNotifier::new();
    create_egui_editor(
        params.editor_state.clone(),
        repaint.clone(),
        EguiNiceSettings::default().with_resize_hint(
            nice_plug::prelude::ResizeHint::resizable()
                .with_min_logical_size(LogicalSize::new(MIN_SIZE.x, MIN_SIZE.y)),
        ),
        MegaApp {
            repaint,
            params,
            gui: None,
            preset: None,
            bank: UserBank::new("mega"),
        },
    )
}
