//! The panel, and the editor that opens it.

use super::params::FlutterParams;
use super::plugin::TITLE;
use super::presets::PRESETS;
use crate::editor::{
    chrome, group, knob, knobs, lfo_cycle, meter, scope, section, title, user_bank_row,
    MeterOrigin, Trace, UserBank, KNOB_WIDTH, ROW_SPACING,
};
use crate::meters::{METER_CEILING_DB, METER_FLOOR_DB};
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
    p: &FlutterParams,
    setter: &ParamSetter,
    preset: &mut Option<usize>,
    bank: &mut UserBank,
) -> egui::Vec2 {
    chrome(ui, "bitshop-flutter", MIN_SIZE, |ui| {
        title(ui, TITLE, |ui| {
            preset_row(ui, p, setter, preset);
            user_bank_row(ui, bank, &[p as &dyn Params], &[], setter);
        });

        ui.horizontal_top(|ui| {
            // The ordinary compressor, which has to be a good one first: the flutter is
            // worth nothing on top of a compressor nobody would otherwise use.
            section(ui, "Compressor", None, |ui| {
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
                });
            });

            section(ui, "Output", None, |ui| {
                // The two bars in the row with the two knobs that move them: Out Gain
                // raises the level bar directly, and Mix decides how much of the
                // compressed signal, and so how much of the reduction, reaches the bar. A
                // meter section of its own would have put the readings a panel away from
                // the controls they answer to.
                knobs(ui, |ui| {
                    knob(ui, "Mix", &p.mix, setter);
                    knob(ui, "Out Gain", &p.output_gain, setter);
                    meter(
                        ui,
                        "Out",
                        p.meters.level_db(),
                        (METER_FLOOR_DB, METER_CEILING_DB),
                        MeterOrigin::Bottom,
                    );
                    meter(
                        ui,
                        "Reduction",
                        p.meters.reduction_db(),
                        (GR_FLOOR_DB, 0.0),
                        MeterOrigin::Top,
                    );
                });
            });
        });

        // Sweep first and alone in its group, because it is the one that does the work:
        // Release Flutter measures as almost nothing (`--bin flutter`) and sits beside it
        // so that the pair reads as two depths on one oscillator rather than as a choice.
        section(ui, "Flutter", None, |ui| {
            // The threshold against time, in decibels, which is the thing the sweep
            // actually moves: the shape controls are abstract until something shows what
            // they do to it. The box spans the sweep's whole range rather than the sweep
            // in play, so depth reads as the height of the trace -- a box that fitted
            // itself to its contents would make every depth look the same.
            //
            // With the sweep shut the trace is flat, and that is the honest picture
            // rather than a broken one: nothing is moving. It is also why Release
            // Flutter has no trace here. It moves a rate rather than a level, and
            // drawing it would be claiming an effect `--bin flutter` says it does not
            // have.
            let (points, window_ms) = sweep_trace(p);
            let reach = p.flutter_sweep.preview_plain(1.0);
            let rest = p.threshold.value();
            let row_width = 4.0 * KNOB_WIDTH + 3.0 * ROW_SPACING;
            ui.allocate_ui_with_layout(
                egui::vec2(row_width, SCOPE_HEIGHT),
                egui::Layout::top_down(egui::Align::Center),
                |ui| {
                    scope(
                        ui,
                        egui::vec2(SCOPE_WIDTH, SCOPE_HEIGHT),
                        &[Trace {
                            points: &points,
                            weight: 1.0,
                        }],
                        (rest - reach, rest + reach),
                        rest,
                        window_ms,
                        " dB",
                    );
                },
            );
            ui.add_space(SCOPE_KNOB_GAP);
            knobs(ui, |ui| {
                group(ui, "Destination", 2, |ui| {
                    knob(ui, "Sweep", &p.flutter_sweep, setter);
                    knob(ui, "Release", &p.flutter_release, setter);
                });
                group(ui, "Oscillator", 1, |ui| {
                    knob(ui, "Rate", &p.flutter_rate, setter);
                });
            });
            // The bare cycle beside the four knobs that shape it, because the trace
            // above is the threshold and the threshold stops moving when Sweep is shut.
            // These four still do something there, the oscillator drives Release
            // Flutter as well, and this is the only picture that shows it. Minus one
            // to one, which is the oscillator's own range: what the two destinations
            // make of it is their scale, not this one.
            ui.horizontal(|ui| {
                knobs(ui, |ui| {
                    group(ui, "Waveform", 4, |ui| {
                        knob(ui, "Shape", &p.flutter_shape, setter);
                        knob(ui, "Skew", &p.flutter_skew, setter);
                        knob(ui, "Bias", &p.flutter_bias, setter);
                        knob(ui, "Jitter", &p.flutter_jitter, setter);
                    });
                });
                ui.add_space(SCOPE_KNOB_GAP);
                let (wave, window_ms) = wave(p);
                scope(
                    ui,
                    egui::vec2(WAVE_WIDTH, WAVE_HEIGHT),
                    &[Trace {
                        points: &wave,
                        weight: 1.0,
                    }],
                    (-1.0, 1.0),
                    0.0,
                    window_ms,
                    "",
                );
            });
        });
    })
}

/// How deep the reduction bar goes.
///
/// Twenty-four decibels is past where this compressor is being used as a compressor and
/// into where it is being used as an effect, so a bar on the floor is a statement rather
/// than a scale that ran out. The level bar keeps the meter module\x27s own floor, which is a
/// level and not a reduction.
const GR_FLOOR_DB: f32 = -24.0;

const SCOPE_WIDTH: f32 = 300.0;

/// The waveform picture beside the shape knobs, which is smaller than the trace above it
/// because it is a reference and not the subject: the threshold is what the panel is for.
const WAVE_WIDTH: f32 = 180.0;

const WAVE_HEIGHT: f32 = 96.0;

const SCOPE_HEIGHT: f32 = 128.0;

/// Between the picture and the controls under it, so the two read as one block rather
/// than as a box that happens to sit above some knobs.
const SCOPE_KNOB_GAP: f32 = 10.0;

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

    ui.label("Presets");
    egui::ComboBox::from_id_salt("flutter-presets")
        .selected_text(showing.map_or("", |i| PRESETS[i].name))
        .width(180.0)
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

pub fn create(params: Arc<FlutterParams>) -> Option<EguiEditor<FlutterApp>> {
    create_egui_editor(
        params.editor_state.clone(),
        RepaintNotifier::new(),
        EguiNiceSettings::default().with_resize_hint(
            nice_plug::prelude::ResizeHint::resizable()
                .with_min_logical_size(LogicalSize::new(MIN_SIZE.x, MIN_SIZE.y)),
        ),
        FlutterApp {
            params,
            gui: None,
            preset: None,
            bank: UserBank::new("flutter"),
        },
    )
}
