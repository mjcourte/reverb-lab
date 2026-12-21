//! The panel, and the editor that opens it.

use super::params::SettleParams;
use super::plugin::TITLE;
use super::presets::PRESETS;
use crate::editor::{
    band_meters, chrome, group, knob, knob_from_top, knob_row, knobs, meter, preset_menu,
    section_row, title, toggle, user_bank_row, BandMeters, MeterOrigin, UserBank,
    PRESET_MENU_NARROW,
};
use crate::meters::{BALANCE_RANGE_DB, MAX_CUT_BANDS};
use dsp_core::DEPTH_MAX_DB;
use nice_plug::context::gui::GuiContext;
use nice_plug::editor::dpi::LogicalSize;
use nice_plug::prelude::*;
use nice_plug_egui::{
    baseview, create_egui_editor, EguiEditor, EguiEditorState, EguiNiceSettings, Frame,
    NiceEguiApp, RepaintNotifier,
};
use std::sync::Arc;

/// How small the window may be dragged. Below this the knobs start to clip.
///
/// Narrower than most of the suite, because the panel is four knobs and a strip. It has to
/// stay under what the layout actually measures, which
/// `no_front_end_asks_for_a_minimum_bigger_than_it_opens_at` is what enforces.
pub(crate) const MIN_SIZE: egui::Vec2 = egui::Vec2::new(460.0, 300.0);

/// How wide the strip of band bars is drawn.
///
/// Wide, because it is the only thing on the panel that says *where*, and forty-odd bars
/// in a knob's width would be a texture rather than a reading.
const STRIP_WIDTH: f32 = 420.0;

/// The window this front end opens at, which `cargo xtask render` and the glyph test need
/// without building one to ask.
pub fn size() -> (u32, u32) {
    crate::headless::FrontEnd::Settle.measured_size()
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

pub struct SettleApp {
    /// A clone of the editor's own notifier, handed to the widgets that move
    /// on their own. `editor/repaint.rs` is why it cannot be asked for later.
    repaint: RepaintNotifier,
    params: Arc<SettleParams>,
    gui: Option<GuiContext>,
    /// Which preset the picker is showing, which is editor state and not a parameter.
    preset: Option<usize>,
    /// The player's own presets, as files rather than a table. Editor state, as `preset` is.
    bank: UserBank,
}

impl NiceEguiApp for SettleApp {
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
    p: &SettleParams,
    setter: &ParamSetter,
    preset: &mut Option<usize>,
    bank: &mut UserBank,
) -> egui::Vec2 {
    chrome(ui, "bitshop-settle", MIN_SIZE, |ui| {
        title(ui, TITLE, |ui| {
            preset_row(ui, p, setter, preset);
            user_bank_row(ui, bank, &[p as &dyn Params], &[], &[], setter);
        });

        section_row(ui, "settle-top", |row| {
            // The four controls in one box, because they are one gesture: where to look,
            // how hard, how fast. Splitting the bounds from the macro would imply they
            // are set at different times, and they are not.
            row.section("Resonance Suppressor", |ui| {
                // Both pairs captioned, so all four dials sit on one line. A caption over
                // one pair and not the other steps the row by the height of the caption.
                knobs(ui, |ui| {
                    group(ui, "Band", 2, |ui| {
                        knob(ui, "Low", &p.low, setter);
                        // Lit from the top, so each bound draws the part of the spectrum
                        // it takes away: Low the skirt below it, High the skirt above.
                        // Lit from the low end it would draw what it keeps, and the pair
                        // would be saying opposite things with the same mark.
                        knob_from_top(ui, "High", &p.high, setter);
                    });
                    group(ui, "Reduction", 2, |ui| {
                        knob(ui, "Amount", &p.amount, setter);
                        knob(ui, "Speed", &p.speed, setter);
                    });
                });
            });

            row.compact("Output", |ui| {
                // Balance beside the one knob that cannot move it, so a lopsided reading
                // is read as the suppressor's doing: the cut is linked, and a drift here
                // means the material was not.
                knob_row(ui, |ui| {
                    knob(ui, "Out Gain", &p.output_gain, setter);
                    meter(
                        ui,
                        "Balance",
                        p.meters.balance_db(),
                        (-BALANCE_RANGE_DB, BALANCE_RANGE_DB),
                        MeterOrigin::Centre,
                    );
                });
                // On the output, because it changes what leaves and nothing of what is
                // done: the bars below read the same either way.
                toggle(ui, "Delta", &p.delta, setter);
            });
        });

        // What it is doing, band by band, under the controls that decide it. One bar a
        // band: `editor/bands.rs` is why a single reduction figure would be the average
        // of the thing this plugin exists to avoid doing.
        section_row(ui, "settle-bands", |row| {
            row.section("Bands", |ui| {
                let mut bands = [(0.0f32, 0.0f32); MAX_CUT_BANDS];
                let live = p.meters.bands.len().min(MAX_CUT_BANDS);
                for (slot, k) in bands.iter_mut().zip(0..live) {
                    *slot = p.meters.bands.band(k);
                }
                band_meters(
                    ui,
                    &BandMeters {
                        label: "Cut per band",
                        bands: &bands[..live],
                        window: (-DEPTH_MAX_DB, 0.0),
                        acting_hz: (p.low.value(), p.high.value()),
                        width: STRIP_WIDTH,
                    },
                );
            });
        });
    })
}

fn preset_row(
    ui: &mut egui::Ui,
    p: &SettleParams,
    setter: &ParamSetter,
    showing: &mut Option<usize>,
) {
    if showing.is_some_and(|i| !PRESETS[i].still_applies(p)) {
        *showing = None;
    }
    if let Some(i) = preset_menu(
        ui,
        "settle-presets",
        PRESET_MENU_NARROW,
        PRESETS,
        *showing,
        |x| (x.name, x.note),
    ) {
        PRESETS[i].apply(p, setter);
        *showing = Some(i);
    }
}

pub fn create(params: Arc<SettleParams>) -> Option<EguiEditor<SettleApp>> {
    let repaint = RepaintNotifier::new();
    create_egui_editor(
        params.editor_state.clone(),
        repaint.clone(),
        EguiNiceSettings::default().with_resize_hint(
            nice_plug::prelude::ResizeHint::resizable()
                .with_min_logical_size(LogicalSize::new(MIN_SIZE.x, MIN_SIZE.y)),
        ),
        SettleApp {
            repaint,
            params,
            gui: None,
            preset: None,
            bank: UserBank::new("settle"),
        },
    )
}
