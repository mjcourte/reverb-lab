//! The panel, and the editor that opens it.

use super::params::FlutterParams;
use super::plugin::TITLE;
use super::presets::PRESETS;
use crate::editor::{
    centred, chrome, group, knob, knob_row, knobs, lfo_body, lfo_cycle, meter, meter_pair,
    preset_menu, scope, section, section_row, title, user_bank_row, Detector, MeterOrigin, Osc,
    Scope, Trace, UserBank, Wave, LFO, PRESET_MENU_NARROW, SCOPE_KNOB_GAP,
};
use crate::meters::{BALANCE_RANGE_DB, GR_FLOOR_DB, METER_CEILING_DB, METER_FLOOR_DB};
use nice_plug::context::gui::GuiContext;
use nice_plug::editor::dpi::LogicalSize;
use nice_plug::prelude::*;
use nice_plug_egui::{
    baseview, create_egui_editor, EguiEditor, EguiEditorState, EguiNiceSettings, Frame,
    NiceEguiApp, RepaintNotifier,
};
use std::sync::Arc;

/// How small the window may be dragged. Below this the knobs start to clip.
pub(crate) const MIN_SIZE: egui::Vec2 = egui::Vec2::new(520.0, 300.0);

/// The window this front end opens at, which `cargo xtask render` and the glyph test need
/// without building one to ask.
pub fn size() -> (u32, u32) {
    crate::headless::FrontEnd::Flutter.measured_size()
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

pub struct FlutterApp {
    /// A clone of the editor's own notifier, handed to the widgets that move
    /// on their own. `editor/repaint.rs` is why it cannot be asked for later.
    repaint: RepaintNotifier,
    params: Arc<FlutterParams>,
    gui: Option<GuiContext>,
    /// Which preset the picker is showing, which is editor state and not a parameter.
    preset: Option<usize>,
    /// The player's own presets, as files rather than a table. Editor state, as `preset` is.
    bank: UserBank,
}

impl NiceEguiApp for FlutterApp {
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
        let setter = gui.param_setter();
        panel(ui, &self.params, &setter, &mut self.preset, &mut self.bank);
    }
}

/// The panel itself, taking only what it draws from, so it is reachable without a host.
/// `tremolo::panel` is why `ui` cannot be that entry point.
pub fn panel(
    ui: &mut egui::Ui,
    p: &FlutterParams,
    setter: &ParamSetter,
    preset: &mut Option<usize>,
    bank: &mut UserBank,
) -> egui::Vec2 {
    chrome(ui, "bitshop-flutter", MIN_SIZE, |ui| {
        title(ui, TITLE, |ui| {
            preset_row(ui, p, setter, preset);
            user_bank_row(ui, bank, &[p as &dyn Params], &[], &[], setter);
        });

        section_row(ui, "flutter-top", |row| {
            // The ordinary compressor, which has to be a good one first: the flutter is
            // worth nothing on top of a compressor nobody would otherwise use.
            row.section("Compressor", |ui| {
                knobs(ui, |ui| {
                    knob(ui, "Threshold", &p.threshold, setter);
                    knob(ui, "Ratio", &p.ratio, setter);
                    knob(ui, "Knee", &p.knee, setter);
                    knob(ui, "Makeup", &p.makeup, setter);
                });
                knobs(ui, |ui| {
                    group(ui, "Ballistics", 2, |ui| {
                        knob(ui, "Attack", &p.attack, setter);
                        knob(ui, "Release", &p.release, setter);
                    });
                    // In the box whose knobs it answers to, as a gate's and a ducker's
                    // are. The tick is the threshold at rest: Sweep walks the one in
                    // force about it, which the LFO box draws.
                    meter_pair(
                        ui,
                        &Detector {
                            label: "Comp",
                            key_db: p.meters.comp.level_db(),
                            key_window: (METER_FLOOR_DB, METER_CEILING_DB),
                            threshold_db: p.threshold.value(),
                            reduction_db: p.meters.comp.reduction_db(),
                            gr_window: (GR_FLOOR_DB, 0.0),
                        },
                    );
                });
            });

            row.compact("Output", |ui| {
                // Balance in the row with the two knobs that move it: Out Gain directly,
                // and Mix by deciding how much of the compressed signal reaches it.
                knob_row(ui, |ui| {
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

        // Sweep first and alone in its group, because it is the one that does the work:
        // Release Flutter measures as almost nothing (`--bin flutter`) and sits beside it
        // so that the pair reads as two depths on one oscillator rather than as a choice.
        section(ui, LFO, None, |ui| {
            let osc = Osc {
                name: "Flutter",
                wave: Wave {
                    shape: &p.flutter_shape,
                    skew: &p.flutter_skew,
                    bias: &p.flutter_bias,
                    jitter: &p.flutter_jitter,
                },
            };
            // Two depths, because the oscillator has two targets: the threshold and the
            // release time.
            let side = |ui: &mut egui::Ui| {
                knob(ui, "Sweep", &p.flutter_sweep, setter);
                knob(ui, "Release", &p.flutter_release, setter);
                knob(ui, "Rate", &p.flutter_rate, setter);
            };
            lfo_body(
                ui,
                None,
                &[osc],
                side,
                |ui| {
                    // The threshold against time, in decibels, which is the thing the sweep
                    // actually moves. The box spans the sweep's whole range rather than the
                    // sweep in play, so depth reads as the height of the trace.
                    //
                    // With the sweep shut the trace is flat, and that is the honest picture:
                    // nothing is moving. It is also why Release Flutter has no trace here. It
                    // moves a rate rather than a level, and drawing it would be claiming an
                    // effect `--bin flutter` says it does not have.
                    let (points, window_ms) = sweep_trace(p);
                    let reach = p.flutter_sweep.preview_plain(1.0);
                    let rest = p.threshold.value();
                    scope(
                        ui,
                        &[Trace::plain(&points)],
                        &Scope {
                            size: egui::vec2(SCOPE_WIDTH, SCOPE_HEIGHT),
                            y_range: (rest - reach, rest + reach),
                            baseline: rest,
                            x_span: window_ms,
                            y_unit: " dB",
                        },
                    );
                    // The bare cycle under it, because the threshold stops moving when Sweep
                    // is shut and the oscillator still drives Release Flutter. Minus one to
                    // one, the oscillator's own range: what the two targets make of it is
                    // their scale, not this one.
                    ui.add_space(SCOPE_KNOB_GAP);
                    let (wave, window_ms) = wave(p);
                    centred(ui, SCOPE_WIDTH, WAVE_WIDTH, |ui| {
                        scope(
                            ui,
                            &[Trace::plain(&wave)],
                            &Scope {
                                size: egui::vec2(WAVE_WIDTH, WAVE_HEIGHT),
                                y_range: (-1.0, 1.0),
                                baseline: 0.0,
                                x_span: window_ms,
                                y_unit: "",
                            },
                        );
                    });
                },
                setter,
            );
        });
    })
}

const SCOPE_WIDTH: f32 = 300.0;

/// The waveform picture beside the shape knobs, which is smaller than the trace above it
/// because it is a reference and not the subject: the threshold is what the panel is for.
const WAVE_WIDTH: f32 = 180.0;

const WAVE_HEIGHT: f32 = 96.0;

const SCOPE_HEIGHT: f32 = 128.0;

/// The bare oscillator over one cycle, and the window it spans in milliseconds.
///
/// The panel's own shape settings through [`lfo_cycle`], so the curve comes from the code
/// the audio runs through rather than from a second idea of what the waveform is. Jitter
/// makes each cycle differ from the last, which is the point of it, so the picture is one
/// cycle of many rather than the cycle.
pub(super) fn wave(p: &FlutterParams) -> (Vec<f32>, f32) {
    lfo_cycle(
        p.flutter_rate.value(),
        p.flutter_shape.value(),
        p.flutter_skew.value(),
        p.flutter_bias.value(),
        p.flutter_jitter.value(),
    )
}

/// The swept threshold over one cycle, in decibels: the wave through the law the
/// compressor evaluates, about the threshold it rests at.
pub(super) fn sweep_trace(p: &FlutterParams) -> (Vec<f32>, f32) {
    let (wave, window_ms) = wave(p);
    let rest = p.threshold.value();
    let sweep = p.flutter_sweep.value();
    // The same expression `Compressor::threshold_now_db` evaluates.
    (
        wave.into_iter().map(|v| rest + sweep * v).collect(),
        window_ms,
    )
}

fn preset_row(
    ui: &mut egui::Ui,
    p: &FlutterParams,
    setter: &ParamSetter,
    showing: &mut Option<usize>,
) {
    if showing.is_some_and(|i| !PRESETS[i].still_applies(p)) {
        *showing = None;
    }
    if let Some(i) = preset_menu(
        ui,
        "flutter-presets",
        PRESET_MENU_NARROW,
        PRESETS,
        *showing,
        |x| (x.name, x.note),
    ) {
        PRESETS[i].apply(p, setter);
        *showing = Some(i);
    }
}

pub fn create(params: Arc<FlutterParams>) -> Option<EguiEditor<FlutterApp>> {
    let repaint = RepaintNotifier::new();
    create_egui_editor(
        params.editor_state.clone(),
        repaint.clone(),
        EguiNiceSettings::default().with_resize_hint(
            nice_plug::prelude::ResizeHint::resizable()
                .with_min_logical_size(LogicalSize::new(MIN_SIZE.x, MIN_SIZE.y)),
        ),
        FlutterApp {
            repaint,
            params,
            gui: None,
            preset: None,
            bank: UserBank::new("flutter"),
        },
    )
}
