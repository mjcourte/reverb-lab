//! The panel, and the editor that opens it.

use super::params::{
    engine_time, live_taps, publish_time, sweep_ceiling_ms, MultitapParams, TapCross, TapEngine,
    TapMedium, TapRefs, TapSweep, SWEEP_MAPPING, UNIT_MS, UNIT_MULTIPLE,
};
use super::plugin::TITLE;
use super::presets::PRESETS;
use crate::editor::{
    cell_width, cells, centred, choice, chrome, grid_row, knob, knob_enabled, knob_switched, knobs,
    meter, picker, pills, preset_menu, section, sweep_view, tinted, title, user_bank_row,
    MeterOrigin, Sweep, SweepVoice, Tint, UserBank, PRESET_MENU_WIDTH, SCOPE_KNOB_GAP, SHAPE_KNOBS,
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
use std::sync::atomic::Ordering;
use std::sync::Arc;

/// How small the window may be dragged. Below this the grid starts to clip.
pub(crate) const MIN_SIZE: egui::Vec2 = egui::Vec2::new(900.0, 560.0);

/// The window this front end opens at, for `cargo xtask render` and the glyph test.
pub fn size() -> (u32, u32) {
    crate::headless::FrontEnd::Multitap.measured_size()
}

/// How wide the sweep picture is drawn, and how tall.
const SCOPE_SIZE: egui::Vec2 = cells(4, 2);

pub fn default_state() -> Arc<EguiEditorState> {
    let (w, h) = if crate::editor::measuring() {
        (MIN_SIZE.x as u32, MIN_SIZE.y as u32)
    } else {
        size()
    };
    EguiEditorState::from_size(LogicalSize::new(w as f64, h as f64), 1.0)
}

pub struct MultitapApp {
    params: Arc<MultitapParams>,
    gui: Option<GuiContext>,
    preset: Option<usize>,
    /// The player's own presets, as files rather than a table. Editor state, as `preset` is.
    bank: UserBank,
}

impl NiceEguiApp for MultitapApp {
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
    p: &MultitapParams,
    setter: &ParamSetter,
    preset: &mut Option<usize>,
    bank: &mut UserBank,
) -> egui::Vec2 {
    publish_time(p);

    chrome(ui, "bitshop-multitap", MIN_SIZE, |ui| {
        title(ui, TITLE, |ui| {
            preset_row(ui, p, setter, preset);
            user_bank_row(ui, bank, &[p as &dyn Params], &[], setter);
            picker(ui, "Input", &p.input, setter);
        });

        ui.vertical(|ui| {
            // Not a `section_row`: `engine_medium` draws the box between these two, and
            // the Mega draws that same helper in a column, so it cannot take a row. A row
            // levels what it draws itself, and this one would level two boxes of three.
            ui.horizontal_top(|ui| {
                section(ui, "Ducking", None, |ui| {
                    knobs(ui, |ui| {
                        knob(ui, "Duck", &p.duck_amount, setter);
                        let ducking = p.duck_amount.value() > 0.0;
                        knob_enabled(ui, "Threshold", &p.duck_threshold, setter, ducking);
                        knob_enabled(ui, "Release", &p.duck_release, setter, ducking);
                    });
                });

                engine_medium(ui, &p.medium, setter);

                section(ui, "Output", None, |ui| {
                    knobs(ui, |ui| {
                        knob(ui, "Wet HP", &p.post_highpass, setter);
                        knob(ui, "Wet LP", &p.post_lowpass, setter);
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

            ui.horizontal_top(|ui| {
                engine_body(ui, &p.engine, &p.sweep, setter, host_tempo(&p.tempo));
            });
        });
    })
}

/// The medium section, which both plugins that own a [`TapEngine`] draw.
pub(crate) fn engine_medium(ui: &mut egui::Ui, m: &TapMedium, setter: &ParamSetter) {
    // Damping and Diffusion are NOT here, which is where this parts company with the
    // other delay panels. They moved to the Line box so the Mega can share one of these
    // across two engines and still let each keep its own tone: `Near and Far` is bright
    // against dark, and that difference is a damping cutoff.
    section(ui, "Medium", None, |ui| {
        ui.horizontal_top(|ui| {
            choice(ui, "Device", &m.device, setter);
            ui.vertical(|ui| {
                knobs(ui, |ui| {
                    knob(ui, "Character", &m.character, setter);
                });
            });
        });
    });
}

/// One engine's line, grid and sweep, drawn the same way wherever the engine lives.
///
/// The Mega Delay draws this twice and the Multitap once, which is what makes the two
/// plugins the same engine rather than the same code typed twice (`../README.md`).
/// One engine's line: the time it rests at, the offset and what comes back.
/// The line's own controls, under whatever the caller wants the box called.
///
/// The title is the caller's because the Mega draws two of these in a column and has to
/// say which engine each belongs to; wrapping them in a second `section` to do that drew
/// a box inside a box with "Engine A" over "Line".
pub(crate) fn engine_line(ui: &mut egui::Ui, title: &str, e: &TapEngine, setter: &ParamSetter) {
    section(ui, title, None, |ui| {
        knobs(ui, |ui| {
            knob_switched(ui, "Time", &e.time, &e.div, &e.sync, setter);
            knob(ui, "Offset", &e.offset, setter);
        });
        knobs(ui, |ui| {
            knob(ui, "Feedback", &e.feedback, setter);
            knob(ui, "Damping", &e.damping, setter);
            knob(ui, "Diffusion", &e.diffusion, setter);
        });
    });

    // A column per tap, a row per thing a tap has, the Modulation front end's
    // voice grid, for the same reason: the layout is the sound here, and four
    // taps described one at a time is the only way to say what it is.
}

/// The unit the spacing row reads in, as two words you click between.
///
/// Not a `steps` row and not a parameter: it changes nothing in the signal path and
/// nothing a preset or a host should carry. It sits directly above the row it governs, so
/// the cause is next to the effect, and it is drawn at the label height the grid rows
/// already use rather than as a control of its own.
fn tap_unit_toggle(ui: &mut egui::Ui, e: &TapEngine) {
    let units = [UNIT_MULTIPLE, UNIT_MS];
    let unit = e.unit_state.load(Ordering::Relaxed);
    let shown = units.iter().position(|&u| u == unit).unwrap_or(0);
    grid_row(ui, 0.0, |ui| {
        ui.horizontal(|ui| {
            if let Some(i) = pills(ui, shown, ["multiple", "ms"]) {
                e.unit_state.store(units[i], Ordering::Relaxed);
            }
        });
    });
}

/// One engine's grid, which is the tall one: six rows and a footer.
/// The tap grid, under whatever the caller wants the box called. See [`engine_line`].
pub(crate) fn engine_taps(
    ui: &mut egui::Ui,
    title: &str,
    e: &TapEngine,
    cross: Option<(&str, &str, &TapCross)>,
    setter: &ParamSetter,
) {
    section(ui, title, None, |ui| {
        ui.vertical(|ui| {
            let taps = e.taps();
            // Level is the on switch. There is no Count row, because a count and four
            // levels are two ways of saying one thing and they can disagree: a count of
            // two with the third tap at 80 % drew a knob that was set, lit and silent.
            // What `tap_engine_setting` reads is the same thing this draws.
            let live = live_taps(e);
            let row = |ui: &mut egui::Ui,
                       label: Option<&str>,
                       pick: for<'a> fn(&'a TapRefs<'a>) -> &'a FloatParam| {
                grid_row(ui, 0.0, |ui| {
                    for (i, tap) in taps.iter().enumerate() {
                        let text = label
                            .map(|l| l.to_string())
                            .unwrap_or_else(|| format!("T{}", i + 1));
                        // A column is a tap, and the trace above it is the same tap.
                        tinted(ui, Tint::voice(i), |ui| {
                            knob_enabled(ui, &text, pick(tap), setter, i < live);
                        });
                    }
                });
            };
            // Level first, since it is now the control that decides whether the column
            // under it is live at all.
            row(ui, Some("Level"), |t| t.1);
            tap_unit_toggle(ui, e);
            row(ui, None, |t| t.0);
            row(ui, Some("Pan"), |t| t.2);
            // With a second engine to send to, the one Send becomes a pair and each is
            // named for where it lands. They are shares of one budget, not two gains:
            // raising the far one takes from the near one rather than adding. See
            // `dsp-core/src/primitives/multitap/README.md`.
            match cross {
                Some((near, far, c)) => {
                    row(ui, Some(&format!("Send {near}")), |t| t.3);
                    grid_row(ui, 0.0, |ui| {
                        for (i, send) in c.sends().into_iter().enumerate() {
                            tinted(ui, Tint::voice(i), |ui| {
                                knob_enabled(ui, &format!("Send {far}"), send, setter, i < live);
                            });
                        }
                    });
                }
                None => row(ui, Some("Send"), |t| t.3),
            }
            // The two a tap has that the old four-row grid could not fit. They
            // are what turns a train of echoes into three machines fed from one
            // input, which is what a tri-chorus is.
            row(ui, Some("Depth"), |t| t.4);
            row(ui, Some("Phase"), |t| t.5);
            // Under the grid rather than beside the count: it decides whether
            // the row of pans above is heard at all, so it reads as the grid's
            // own footer.
            grid_row(ui, 0.0, |ui| {
                // It decides whether the row of pans above is heard at all, so it moves
                // every tap and shows a band for each.
                tinted(ui, Tint::shared(&[0, 1, 2, 3]), |ui| {
                    knob(ui, "Spread", &e.tap_spread, setter);
                });
            });
        });
    });
}

/// One engine's sweep, and the picture of it.
pub(crate) fn engine_mod(
    ui: &mut egui::Ui,
    e: &TapEngine,
    s: &TapSweep,
    setter: &ParamSetter,
    bpm: f32,
) {
    section(ui, "Modulation", None, |ui| {
        // Depth and Rate beside the picture they describe, the four that shape
        // the curve underneath it, as the Dual Delay and Modulation lay them
        // out. No Stereo here: the Phase row in the grid is where a tap says
        // where it reads the sweep.
        // One oscillator, read by every tap at its own phase, so this box carries a band
        // per tap and the per-tap Depth and Phase rows in the grid carry one each.
        tinted(ui, Tint::shared(&[0, 1, 2, 3]), |ui| {
            ui.horizontal_top(|ui| {
                ui.vertical(|ui| {
                    knob(ui, "Depth", &s.mod_depth, setter);
                    knob(ui, "Rate", &s.mod_rate, setter);
                });
                ui.vertical(|ui| {
                    tap_sweep(ui, e, s, bpm);
                    ui.add_space(SCOPE_KNOB_GAP);
                    centred(ui, SCOPE_SIZE.x, cell_width(SHAPE_KNOBS), |ui| {
                        knob(ui, "Shape", &s.mod_shape, setter);
                        knob(ui, "Skew", &s.mod_skew, setter);
                        knob(ui, "Bias", &s.mod_bias, setter);
                        knob(ui, "Jitter", &s.mod_jitter, setter);
                    });
                });
            });
        });
    });
}

/// One engine's line, grid and sweep, laid out the way both plugins want them.
///
/// The short boxes stack in a column beside the grid, which is six rows tall: side by side
/// they left a hole under the short ones as deep as the grid.
pub(crate) fn engine_body(
    ui: &mut egui::Ui,
    e: &TapEngine,
    s: &TapSweep,
    setter: &ParamSetter,
    bpm: f32,
) {
    ui.vertical(|ui| {
        engine_line(ui, "Line", e, setter);
        engine_mod(ui, e, s, setter, bpm);
    });
    engine_taps(ui, "Taps", e, None, setter);
}

/// The picture: what the sweep does to each tap, in milliseconds about where it rests.
///
/// One trace per tap that is heard, because each has its own depth and its own place in the
/// cycle, which is the whole of what the two new rows buy, and the only way to see at a
/// glance whether four voices are spread around the turn or stacked on top of each other.
fn tap_sweep(ui: &mut egui::Ui, e: &TapEngine, s: &TapSweep, bpm: f32) {
    let time = engine_time(e, bpm);
    let live = live_taps(e);

    let voices: Vec<SweepVoice> = e
        .taps()
        .iter()
        .take(live)
        .filter(|(_, level, ..)| level.value() > 0.0)
        .map(|(spacing, _, _, _, depth_scale, phase)| SweepVoice {
            centre_ms: time * (1.0 + spacing.value()),
            depth_scale: depth_scale.value(),
            phase_turns: phase.value(),
        })
        .collect();

    // A pattern with every tap silenced still gets a box, drawn for the base read, rather
    // than a panel that loses a section because a level reached zero.
    let voices = if voices.is_empty() {
        vec![SweepVoice {
            centre_ms: time,
            depth_scale: 1.0,
            phase_turns: 0.0,
        }]
    } else {
        voices
    };

    sweep_view(
        ui,
        SCOPE_SIZE,
        &voices,
        &Sweep {
            depth_ms: s.mod_depth.value() * sweep_ceiling_ms(time),
            rate_hz: s.mod_rate.value(),
            shape: s.mod_shape.value(),
            skew: s.mod_skew.value(),
            bias: s.mod_bias.value(),
            jitter: s.mod_jitter.value(),
            mapping: SWEEP_MAPPING,
        },
    );
}

fn preset_row(
    ui: &mut egui::Ui,
    p: &MultitapParams,
    setter: &ParamSetter,
    showing: &mut Option<usize>,
) {
    if showing.is_some_and(|i| !PRESETS[i].still_applies(p)) {
        *showing = None;
    }
    if let Some(i) = preset_menu(
        ui,
        "bitshop-multitap-presets",
        PRESET_MENU_WIDTH,
        PRESETS,
        *showing,
        |x| (x.name, x.note),
    ) {
        PRESETS[i].apply(p, setter);
        *showing = Some(i);
    }
}

pub fn create(params: Arc<MultitapParams>) -> Option<EguiEditor<MultitapApp>> {
    create_egui_editor(
        params.editor_state.clone(),
        RepaintNotifier::new(),
        EguiNiceSettings::default().with_resize_hint(
            nice_plug::prelude::ResizeHint::resizable()
                .with_min_logical_size(LogicalSize::new(MIN_SIZE.x, MIN_SIZE.y)),
        ),
        MultitapApp {
            params,
            gui: None,
            preset: None,
            bank: UserBank::new("multitap"),
        },
    )
}
