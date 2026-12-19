//! The panel, and the editor that opens it.

use super::params::{carrier_hz, configure, region, RingParams};
use super::plugin::TITLE;
use super::presets::PRESETS;
use crate::editor::{
    chrome, knob, knob_row, knob_switched, lfo_body, meter, preset_menu, scope, section_row, title,
    user_bank_row, MeterOrigin, Osc, Scope, Trace, UserBank, Wave, LFO, PRESET_MENU_NARROW,
    SCOPE_POINTS,
};
use crate::meters::BALANCE_RANGE_DB;
use dsp_core::RingMod;
use nice_plug::context::gui::GuiContext;
use nice_plug::editor::dpi::LogicalSize;
use nice_plug::prelude::*;
use nice_plug_egui::{
    baseview, create_egui_editor, EguiEditor, EguiEditorState, EguiNiceSettings, Frame,
    NiceEguiApp, RepaintNotifier,
};
use std::sync::Arc;

/// How small the window may be dragged. Below this the knob rows start to wrap.
pub(crate) const MIN_SIZE: egui::Vec2 = egui::Vec2::new(560.0, 200.0);

/// The window this front end opens at, which `cargo xtask render` and the glyph test need
/// without building one to ask.
pub fn size() -> (u32, u32) {
    crate::headless::FrontEnd::Ring.measured_size()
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

/// The gain one cycle of the carrier applies, for both channels.
///
/// Not a drawing of the oscillator: a unit signal through [`RingMod::process_in_place`],
/// which is the audio path itself. The curve is therefore the gain law, the stereo phase
/// and the shape all at once, and there is no second idea of any of them to drift from the
/// first. At zero depth the path leaves the ones alone and the trace is flat at one, which
/// is exactly what that setting does.
///
/// Returns both channels and the window in milliseconds. The right is drawn behind the
/// left, so a stereo phase reads as one shape with a shadow.
pub(super) fn carrier_trace(p: &RingParams) -> (Vec<f32>, Vec<f32>, f32) {
    let hz = carrier_hz(p).max(1e-4);
    // A sample rate of one cycle per `SCOPE_POINTS`, so the box holds exactly one cycle
    // whether the carrier is a two-second tremolo or a kilohertz ring.
    let mut ring = RingMod::new(SCOPE_POINTS as f32 * hz);
    configure(&mut ring, p);
    let mut left = vec![1.0; SCOPE_POINTS + 1];
    let mut right = vec![1.0; SCOPE_POINTS + 1];
    ring.process_in_place(&mut left, &mut right);
    (left, right, 1000.0 / hz)
}

/// How much of the panel the carrier picture takes.
///
/// Wider than it is tall, because what it is read for is the shape of one cycle rather
/// than a level, and shorter than the Lab's traces because this panel is one row of
/// sections and a tall box would set the height of all three.
const SCOPE_WIDTH: f32 = 240.0;

const SCOPE_HEIGHT: f32 = 110.0;

pub struct RingApp {
    /// A clone of the editor's own notifier, handed to the widgets that move
    /// on their own. `editor/repaint.rs` is why it cannot be asked for later.
    repaint: RepaintNotifier,
    params: Arc<RingParams>,
    gui: Option<GuiContext>,
    /// Which preset the picker is showing, which is editor state and not a parameter.
    preset: Option<usize>,
    /// The player's own presets, as files rather than a table. Editor state, as `preset` is.
    bank: UserBank,
}

impl NiceEguiApp for RingApp {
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
    p: &RingParams,
    setter: &ParamSetter,
    preset: &mut Option<usize>,
    bank: &mut UserBank,
) -> egui::Vec2 {
    chrome(ui, "bitshop-ring", MIN_SIZE, |ui| {
        title(ui, TITLE, |ui| {
            preset_row(ui, p, setter, preset);
            user_bank_row(ui, bank, &[p as &dyn Params], &[], &[], setter);
        });

        section_row(ui, "ring-top", |row| {
            // The carrier is the oscillator, so the box that holds it is the LFO box every
            // panel has, and the signal is the one target Depth names.
            row.section(LFO, |ui| {
                let osc = Osc {
                    name: "Carrier",
                    wave: Wave {
                        shape: &p.shape,
                        skew: &p.skew,
                        bias: &p.bias,
                        jitter: &p.jitter,
                    },
                };
                lfo_body(
                    ui,
                    None,
                    &[osc],
                    |ui| {
                        knob(ui, "Depth", &p.depth, setter);
                        knob_switched(ui, "Rate", &p.carrier, &p.carrier_div, &p.sync, setter);
                        knob(ui, "Stereo", &p.stereo_phase, setter);
                    },
                    |ui| {
                        // The carrier as the signal meets it: the gain law, not the
                        // oscillator, because what this panel is about is the one curve
                        // Depth and the shape make together. A trace through zero is the
                        // ring region happening rather than being claimed.
                        let (left, right, window_ms) = carrier_trace(p);
                        scope(
                            ui,
                            &[
                                Trace {
                                    weight: 0.45,
                                    ..Trace::plain(&right)
                                },
                                Trace::plain(&left),
                            ],
                            &Scope {
                                size: egui::vec2(SCOPE_WIDTH, SCOPE_HEIGHT),
                                y_range: (-1.0, 1.0),
                                baseline: 1.0 - p.depth.value(),
                                x_span: window_ms,
                                y_unit: "",
                            },
                        );
                        // The region, under the picture of it. A readout and not a
                        // control: the three names are places on Depth and Rate, and a
                        // menu of them would be the mode switch the design avoids.
                        ui.label(egui::RichText::new(region(p).label()).weak());
                    },
                    setter,
                );
            });

            row.compact("Output", |ui| {
                knob_row(ui, |ui| {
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
    })
}

/// The picker, showing the loaded preset for as long as the patch is still that preset.
fn preset_row(
    ui: &mut egui::Ui,
    p: &RingParams,
    setter: &ParamSetter,
    showing: &mut Option<usize>,
) {
    if showing.is_some_and(|i| !PRESETS[i].still_applies(p)) {
        *showing = None;
    }
    if let Some(i) = preset_menu(
        ui,
        "ring-presets",
        PRESET_MENU_NARROW,
        PRESETS,
        *showing,
        |x| (x.name, x.note),
    ) {
        PRESETS[i].apply(p, setter);
        *showing = Some(i);
    }
}

pub fn create(params: Arc<RingParams>) -> Option<EguiEditor<RingApp>> {
    let repaint = RepaintNotifier::new();
    create_egui_editor(
        params.editor_state.clone(),
        repaint.clone(),
        EguiNiceSettings::default().with_resize_hint(
            nice_plug::prelude::ResizeHint::resizable()
                .with_min_logical_size(LogicalSize::new(MIN_SIZE.x, MIN_SIZE.y)),
        ),
        RingApp {
            repaint,
            params,
            gui: None,
            preset: None,
            bank: UserBank::new("ring"),
        },
    )
}
