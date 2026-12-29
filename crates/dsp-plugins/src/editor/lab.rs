//! The Lab's panel: every parameter the engine has, a tab a stage under the output band.
//!
//! Density and Decay sit side by side deliberately: Density drives six internal settings
//! and Decay is pointedly not one of them, so the independence is visible.

use nice_plug::context::gui::GuiContext;
use nice_plug::editor::dpi::LogicalSize;
use nice_plug::prelude::*;
use nice_plug_egui::{
    baseview, create_egui_editor, EguiEditor, EguiEditorState, EguiNiceSettings, Frame,
    NiceEguiApp, RepaintNotifier,
};
use std::sync::atomic::Ordering;
use std::sync::Arc;

use super::chrome::{chrome, heading, panel, section, HEADING_GAP};
use super::layout::{knob_grid, Edge, Grid};
use super::lfo::{lfo_body, Osc, Wave, LFO_FIT};
use super::meter::{meter, meter_pair, Detector, MeterOrigin};
use super::metrics::*;
use super::micropitch::{pitch_lfo, pitch_voices};
use super::scope::{scope, Scope, Trace, SCOPE_POINTS};
use super::taps::{engine_box, engine_medium, engine_mod};
use super::theme::Tint;
use super::tremolo::{trem_bands, trem_lfo};
use super::userbank::{user_bank_row, UserBank};
use super::widgets::{
    dropdown, dropdown_compact, group, knob, knob_cell, knob_row, output_mode, quad, secondary,
    tabs, toggle, uncaptioned, voice_quad, KnobCell, QuadDial, KNOB_CELL_HEIGHT, KNOB_WIDTH,
};
use crate::front::lab;
use crate::meters::{BALANCE_RANGE_DB, GR_FLOOR_DB, METER_CEILING_DB, METER_FLOOR_DB};
use crate::params::taps::publish_engine_time;
use crate::params::{LateGroup, SendTargets, TailGroup};
use crate::units::host_tempo;
use crate::LabParams;
use dsp_core::Lfo;

/// How small the window may be dragged, a floor rather than the size it opens at.
pub(crate) const MIN_SIZE: egui::Vec2 = egui::Vec2::new(560.0, 400.0);

/// The editor state the Lab opens with, at the size its layout measures to.
pub fn default_state() -> Arc<EguiEditorState> {
    // Measuring computes the window size, so it cannot be asked for here. Any size will
    // do: the editor state does not move a control.
    let (w, h) = if super::measuring() {
        (MIN_SIZE.x as u32, MIN_SIZE.y as u32)
    } else {
        crate::headless::FrontEnd::Lab.measured_size()
    };
    // A logical size and an explicit zoom factor, so the state carries the host's
    // scaling rather than assuming pixels.
    EguiEditorState::from_size(LogicalSize::new(w as f64, h as f64), 1.0)
}

/// The editor, as a value the framework drives.
///
/// The context arrives once in `build` rather than every frame, so the app holds it and
/// makes a setter from it when it draws.
pub struct LabApp {
    /// A clone of the editor's own notifier, handed to the widgets that move
    /// on their own. `editor/repaint.rs` is why it cannot be asked for later.
    repaint: RepaintNotifier,
    params: Arc<LabParams>,
    presets: Vec<lab::presets::Offered>,
    /// Index of the preset last applied, for the dropdown's label only.
    last_preset: Option<usize>,
    /// The player's own presets, as files rather than a table. Editor state, as
    /// `last_preset` is.
    bank: UserBank,
    gui: Option<GuiContext>,
}

/// The whole panel, as a function of only the parameters.
///
/// Separate from `LabApp::ui` so it can be drawn without a window: `ui` takes a
/// `baseview::Frame` the layout never uses, and with the frame gone an `egui::Context` and
/// a stub `GuiContext` are enough. That is what `headless` provides, what lets a test check
/// the glyphs, and what `cargo xtask render` draws. ADR-0021 is the tofu bug that went
/// unnoticed while nothing here could draw text outside a host.
pub(crate) fn layout(
    ui: &mut egui::Ui,
    params: &LabParams,
    presets: &[lab::presets::Offered],
    last_preset: &mut Option<usize>,
    bank: &mut UserBank,
    setter: &ParamSetter,
) -> egui::Vec2 {
    // The Lab draws its own heading rather than calling `title`: here it shares a panel
    // with the preset picker, which no other front end has.
    chrome(ui, "bitshop-lab", MIN_SIZE, |ui| {
        let p: &LabParams = params;
        let bpm = host_tempo(&p.tempo);
        publish_engine_time(&p.engine_a, bpm);
        publish_engine_time(&p.engine_b, bpm);

        // The title and the preset picker share one panel, the chrome above
        // the controls.
        panel().show(ui, |ui| {
            // Title and the three pickers on one row. Starting points: the
            // parameter space is continuous and mostly unnamed, so without
            // these the only way in is to guess.
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = ROW_SPACING;
                ui.heading(crate::TITLE);
                ui.add_space(24.0);
                let start = secondary(ui, "Start from");
                ui.label(start);
                // Names the preset last applied, which is not a claim that the
                // parameters still match it: every control stays live, and a
                // preset here is a starting point rather than a mode. Empty
                // until one is chosen, reopening included, because the plugin's
                // state holds parameter values and not where they came from.
                egui::ComboBox::from_id_salt("preset")
                    .selected_text(last_preset.map_or("", |i| presets[i].name()))
                    .width(SLIDER_WIDTH)
                    .show_ui(ui, |ui| {
                        let mut heading = None;
                        for (i, preset) in presets.iter().enumerate() {
                            // The presets this plugin plays and another one owns, under
                            // the name of their home, so the menu says where they live.
                            if preset.heading() != heading {
                                heading = preset.heading();
                                if let Some(home) = heading {
                                    ui.separator();
                                    ui.label(secondary(ui, home));
                                }
                            }
                            if ui
                                .selectable_label(*last_preset == Some(i), preset.name())
                                .on_hover_text(preset.note())
                                .clicked()
                            {
                                preset.apply(p, setter);
                                *last_preset = Some(i);
                            }
                        }
                    });

                // The player's own presets, beside the ones that ship. The
                // Lab's whole parameter set is nested, so it has no held
                // groups to add here.
                ui.add_space(24.0);
                let send = SendTargets {
                    mix: Some(&p.output.mix),
                    gain: &p.output.output_gain,
                    dry: None,
                };
                let locked = if p.output_mode.is_send() {
                    send.ptrs()
                } else {
                    Vec::new()
                };
                user_bank_row(ui, bank, &[p as &dyn Params], &[], &locked, setter);

                // Channel Mode lives here rather than in a panel of its own:
                // one drop-down, set once for a session, and the title row
                // had the width spare.
                ui.add_space(24.0);
                ui.label(secondary(ui, "Channels"));
                dropdown_compact(ui, &p.output.channel_mode, setter);
                ui.add_space(24.0);
                output_mode(ui, &p.output_mode, &send, setter);
            });
        });
        ui.add_space(PANEL_GAP);

        // One tab a stage, lit while the stage is in the path, so a tab hides a stage's
        // controls and never that it sounds. `README.md` has why the cut falls here.
        let open = LabTab::from_index(p.tab.load(Ordering::Relaxed));
        let live = stages_in_path(p);
        let dynamics = dynamics_engaged(p);
        let labels = LabTab::ALL.map(|t| {
            let lit = match t {
                LabTab::Dynamics => Some(dynamics),
                _ => t.stage().map(|s| live[s]),
            };
            (t.label(), lit)
        });

        // The band above the tabs: what acts on the wet once it is summed, set while
        // listening to the whole plugin rather than to one stage of it, so it is shown
        // whichever tab is open. The tabs stand beside it on its bottom edge, in the
        // width it leaves, rather than taking a row of their own.
        ui.horizontal_top(|ui| {
            section(ui, "Output", None, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = ROW_SPACING;
                    group(ui, "Wet Filters", 2, |ui| {
                        knob(ui, "High-pass", &p.output.post_highpass, setter);
                        knob(ui, "Low-pass", &p.output.post_lowpass, setter);
                    });
                    uncaptioned(ui, 4, |ui| {
                        knob(ui, "Mix", &p.output.mix, setter);
                        knob(ui, "Out Gain", &p.output.output_gain, setter);
                        knob(ui, "Ceiling", &p.limiter.output_ceiling, setter);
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
            ui.add_space(PANEL_GAP);
            // As tall as the box beside it and no taller, so the tabs sit on its bottom
            // edge without the band reaching for the whole window.
            let band = egui::vec2(ui.available_width(), ui.min_rect().height());
            ui.allocate_ui_with_layout(band, egui::Layout::left_to_right(egui::Align::Max), |ui| {
                // A titled box like the Output beside it, so the bar reads as chrome and
                // not as a row of stray buttons. Not a `section`, whose column runs top
                // down and would stand the box the band's full height: stacked from the
                // bottom, the tabs stay on Output's edge with the title over them.
                panel().show(ui, |ui| {
                    ui.with_layout(egui::Layout::bottom_up(egui::Align::Min), |ui| {
                        if let Some(i) = tabs(ui, open as usize, &labels) {
                            p.tab.store(i as u32, Ordering::Relaxed);
                        }
                        ui.add_space(HEADING_GAP);
                        heading(ui, "Stages");
                    });
                });
            });
        });
        ui.add_space(PANEL_GAP);

        // Still a scroll area, though the window opens big enough to need none: it is
        // what keeps a window dragged smaller than that honest.
        egui::ScrollArea::both().show(ui, |ui| {
            // Every tab is laid out each frame and only the open one is seen, so the area
            // is the largest of them and the window never moves when a tab is chosen.
            // The rest are disabled as well as hidden, so none can take a click.
            let at = ui.available_rect_before_wrap();
            let mut area = egui::Vec2::ZERO;
            for tab in LabTab::ALL {
                let mut builder = egui::UiBuilder::new()
                    .max_rect(at)
                    .id_salt(("lab-tab", tab as usize));
                if tab != open {
                    builder = builder.invisible();
                }
                let mut child = ui.new_child(builder);
                tab_body(&mut child, tab, p, setter, bpm);
                area = area.max(child.min_rect().size());
            }
            ui.allocate_rect(
                egui::Rect::from_min_size(at.min, area),
                egui::Sense::hover(),
            );
        });
    })
}

/// The Lab's tabs: the routing, then each stage with its own oscillator, in the order the
/// signal meets them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LabTab {
    Routing,
    Pitch,
    Early,
    Late,
    Tremolo,
    Dynamics,
}

impl LabTab {
    /// Every tab, in the order the bar draws them.
    pub const ALL: [LabTab; 6] = [
        LabTab::Routing,
        LabTab::Pitch,
        LabTab::Early,
        LabTab::Late,
        LabTab::Tremolo,
        LabTab::Dynamics,
    ];

    /// What the bar calls it.
    pub fn label(self) -> &'static str {
        match self {
            LabTab::Routing => "Routing",
            LabTab::Pitch => "Pitch",
            LabTab::Early => "Early",
            LabTab::Late => "Late",
            LabTab::Tremolo => "Tremolo",
            LabTab::Dynamics => "Dynamics",
        }
    }

    /// The tab a saved index names, the first where it names none.
    pub(crate) fn from_index(i: u32) -> Self {
        Self::ALL
            .get(i as usize)
            .copied()
            .unwrap_or(LabTab::Routing)
    }

    /// Which of `stages_in_path` lights it. The routing is not a stage, and the dynamics
    /// act on the summed wet, which is always in the path, so they are lit by
    /// [`dynamics_engaged`] instead.
    fn stage(self) -> Option<usize> {
        match self {
            LabTab::Pitch => Some(0),
            LabTab::Early => Some(1),
            LabTab::Late => Some(2),
            LabTab::Tremolo => Some(3),
            LabTab::Routing | LabTab::Dynamics => None,
        }
    }
}

/// Which stages are heard: Pitch, Early, Late and Trem.
///
/// A stage is heard when a run of feeds above zero reaches it from the input and another
/// leaves it for the output. Fed and heard nowhere is silent, and so is heard and fed
/// nothing, so neither lights its tab. Read off the same `feed` the grid turns, so the
/// lights and the matrix cannot disagree.
pub(crate) fn stages_in_path(p: &LabParams) -> [bool; 4] {
    let on = |to: usize, from: usize| feed(p, to, from).is_some_and(|f| f.value() > 0.0);
    // Sources are In and the four stages, 0..5. Destinations are the four stages and Out,
    // so stage `s` (1..5 as a source) is destination `s - 1`, and Out is destination 4.
    let mut reached = [true, false, false, false, false];
    for s in 1..5 {
        reached[s] = (0..s).any(|from| reached[from] && on(s - 1, from));
    }
    let mut heard = [false; 5];
    for s in (1..5).rev() {
        heard[s] = on(4, s) || (s + 1..5).any(|to| heard[to] && on(to - 1, s));
    }
    std::array::from_fn(|i| reached[i + 1] && heard[i + 1])
}

/// Whether the gate or the ducker is touching the signal.
///
/// At the off positions the core bypasses at: the gate at 1:1, and the ducker with no duck
/// and no swell. A gate with no range is up but cuts nothing, so it is off here too.
pub(crate) fn dynamics_engaged(p: &LabParams) -> bool {
    use dsp_core::dynamics::{follower::BYPASS_AMOUNT_DB, gate::BYPASS_RATIO};
    let gate = p.gate.gate_ratio.value() > BYPASS_RATIO && p.gate.gate_range.value() > 0.0;
    let duck = p.dynamics.duck_amount.value() > BYPASS_AMOUNT_DB || p.dynamics.swell.value() > 0.0;
    gate || duck
}

/// One tab's controls. Each stage keeps its own oscillator beside it, as the columns did.
fn tab_body(ui: &mut egui::Ui, tab: LabTab, p: &LabParams, setter: &ParamSetter, bpm: f32) {
    match tab {
        LabTab::Routing => {
            section(ui, "Signal path", Some(MATRIX_WIDTH), |ui| {
                let grid = ui.scope(|ui| feed_matrix(ui, p, setter)).response.rect;
                // How much of what the early stage is given is the mono sum. In the
                // corner the triangle leaves, and half a row off it so it reads as no
                // feed: it shapes the Early row.
                let corner = egui::Rect::from_min_size(
                    egui::pos2(
                        grid.right() - KNOB_WIDTH,
                        grid.top() + KNOB_CELL_HEIGHT * 0.5,
                    ),
                    egui::vec2(KNOB_WIDTH, KNOB_CELL_HEIGHT),
                );
                let mut corner = ui.new_child(egui::UiBuilder::new().max_rect(corner));
                knob(
                    &mut corner,
                    "Early Input",
                    &p.early.delay_input_focus,
                    setter,
                );
            });
        }
        LabTab::Pitch => {
            ui.horizontal_top(|ui| {
                section(ui, "Micropitch", Some(PANEL_WIDTH), |ui| {
                    pitch_voices(ui, &p.pitch, setter);
                });
                section(ui, "Pitch LFO", Some(PANEL_WIDTH), |ui| {
                    pitch_lfo(ui, &p.pitch, setter, cells(4, 2));
                });
            });
        }
        // The Mega's two tap engines, one over the other, and
        // never one behind a tab of its own (`../front/DEAD-ENDS.md`).
        LabTab::Early => {
            ui.horizontal_top(|ui| {
                ui.vertical(|ui| {
                    for (label, e, level, near, far, cross) in [
                        (
                            "Engine A",
                            &p.engine_a,
                            &p.early_mix.level_a,
                            "A",
                            "B",
                            &p.cross_a,
                        ),
                        (
                            "Engine B",
                            &p.engine_b,
                            &p.early_mix.level_b,
                            "B",
                            "A",
                            &p.cross_b,
                        ),
                    ] {
                        engine_box(ui, label, e, Some(level), Some((near, far, cross)), setter);
                    }
                });
                ui.vertical(|ui| {
                    engine_mod(ui, "Early LFO", &p.engine_a, &p.sweep, setter, bpm);
                    // The engines' medium, so it is theirs and not the band's.
                    engine_medium(ui, &p.medium, setter);
                });
            });
        }
        LabTab::Late => {
            ui.horizontal_top(|ui| {
                ui.vertical(|ui| {
                    section(ui, "Late Reflections (Reverb)", Some(ENGINE_WIDTH), |ui| {
                        late_reflections(ui, p, setter);
                    });
                    // What the network makes of the partials it holds, under the network:
                    // the Cascade's loop and the Voicing's voices.
                    ui.horizontal_top(|ui| {
                        section(ui, "Lengthen", None, |ui| {
                            knob_row(ui, |ui| {
                                knob(ui, "Length", &p.lengthen.length, setter);
                                knob(ui, "Feedback", &p.lengthen.feedback, setter);
                                knob(ui, "Interval", &p.lengthen.interval, setter);
                            });
                        });
                        // Heard only through this network, which places them, so no pan.
                        section(ui, "Voices", None, |ui| {
                            let rows = p.late_voices.rows();
                            let levels = rows.map(|r| &r.level);
                            knob_row(ui, |ui| {
                                voice_quad(ui, "Level", levels, None, setter);
                                let pitches = rows.map(|r| &r.semitones);
                                voice_quad(ui, "Pitch", pitches, Some(levels), setter);
                                knob(ui, "Shape", &p.late_voices.shape, setter);
                            });
                        });
                    });
                });
                section(ui, "Late LFO", Some(MATRIX_WIDTH), |ui| {
                    late_lfo(ui, &p.tail, &p.late, setter);
                });
            });
        }
        LabTab::Tremolo => {
            ui.horizontal_top(|ui| {
                // No medium of its own, which the Tremolo plugin has: the Medium here is
                // the delays'.
                section(ui, "Tremolo", Some(PANEL_WIDTH), |ui| {
                    trem_bands(ui, &p.tremolo, setter);
                });
                section(ui, "Tremolo LFO", Some(PANEL_WIDTH), |ui| {
                    trem_lfo(ui, &p.tremolo, setter, bpm, cells(4, 3));
                });
            });
        }
        LabTab::Dynamics => {
            ui.horizontal_top(|ui| {
                dynamics(ui, p, setter);
            });
        }
    }
}

/// Ducking and the gate, each a row of cells and a pair of meters.
fn dynamics(ui: &mut egui::Ui, p: &LabParams, setter: &ParamSetter) {
    section(ui, "Ducking", None, |ui| {
        knob_row(ui, |ui| {
            knob(ui, "Duck", &p.dynamics.duck_amount, setter);
            knob(ui, "Swell", &p.dynamics.swell, setter);
            knob(ui, "Threshold", &p.dynamics.duck_threshold, setter);
            knob(ui, "Release", &p.dynamics.duck_release, setter);
            meter_pair(
                ui,
                &Detector {
                    label: "Duck",
                    key_db: p.meters.duck.level_db(),
                    key_window: (METER_FLOOR_DB, METER_CEILING_DB),
                    threshold_db: p.dynamics.duck_threshold.value(),
                    reduction_db: p.meters.duck.reduction_db(),
                    gr_window: (GR_FLOOR_DB, 0.0),
                },
            );
        });
    });
    // The one stage in the suite with no plugin of its own, so the Lab is where it
    // is set or it is set nowhere.
    section(ui, "Gate", None, |ui| {
        knob_row(ui, |ui| {
            knob(ui, "Threshold", &p.gate.gate_threshold, setter);
            knob(ui, "Range", &p.gate.gate_range, setter);
            knob(ui, "Ratio", &p.gate.gate_ratio, setter);
            knob(ui, "Attack", &p.gate.gate_attack, setter);
            knob(ui, "Hold", &p.gate.gate_hold, setter);
            knob(ui, "Release", &p.gate.gate_release, setter);
            // Its reduction reads to the meter floor, Range reaching 80 dB
            // (`crate::meters`).
            meter_pair(
                ui,
                &Detector {
                    label: "Gate",
                    key_db: p.meters.gate.level_db(),
                    key_window: (METER_FLOOR_DB, METER_CEILING_DB),
                    threshold_db: p.gate.gate_threshold.value(),
                    reduction_db: p.meters.gate.reduction_db(),
                    gr_window: (METER_FLOOR_DB, 0.0),
                },
            );
        });
    });
}

/// How wide the Signal path box is inside: its grid, a gutter and five cells.
const MATRIX_WIDTH: f32 = GRID_LABEL_WIDTH + 5.0 * KNOB_WIDTH;

/// How wide an engine box is inside, seven cells with no gap, for the box under them.
const ENGINE_WIDTH: f32 = 7.0 * KNOB_WIDTH;

/// The reverb's controls, wide and short: what is played in a row, what is set under it.
fn late_reflections(ui: &mut egui::Ui, p: &LabParams, setter: &ParamSetter) {
    knob_row(ui, |ui| {
        // Seven cells fill the box, as an engine's do.
        ui.spacing_mut().item_spacing.x = 0.0;
        knob(ui, "Density", &p.continuum.late_density, setter);
        knob(ui, "Decay (T60)", &p.continuum.late_decay, setter);
        knob(ui, "Size", &p.continuum.late_size, setter);
        knob(ui, "Pre-delay", &p.tail.late_predelay, setter);
        knob(ui, "Tone", &p.continuum.late_tone, setter);
        knob(ui, "Low Decay", &p.continuum.late_low_decay, setter);
        knob(ui, "High Decay", &p.continuum.late_high_decay, setter);
    });
    ui.horizontal_top(|ui| {
        ui.vertical(|ui| {
            // What the two knobs beside it leave of the box.
            ui.set_width(ENGINE_WIDTH - 2.0 * (KNOB_WIDTH + ui.spacing().item_spacing.x));
            toggle(ui, "Freeze", &p.late.late_freeze, setter);
            region_row(ui, p);
            go_to_row(ui, p, setter);
            // The network's shape, last because it is set once rather than played. No
            // topology menu and no ring controls: a reverb here scatters, as the Reverb
            // front end's does. The core keeps both walks and `dsp-measure --bin topology`
            // measures them.
            dropdown(ui, "Lines (Max)", &p.continuum.late_lines, setter);
        });
        knob(ui, "Width", &p.late.late_width, setter);
        knob(ui, "Input Focus", &p.network_shape.late_input_focus, setter);
    });
}

/// The stages a feed can leave, in the order the signal meets them: the grid's columns.
const SOURCES: [&str; 5] = ["In", "Pitch", "Early", "Late", "Trem"];

/// Where a feed can arrive: the grid's rows. An arrow on each, so a cell reads across its
/// two edges as the feed it is, "In" and "-> Late".
const DESTINATIONS: [&str; 5] = ["-> Pitch", "-> Early", "-> Late", "-> Trem", "-> Out"];

/// The level from source `from` into destination `to`, where there is one.
///
/// A stage feeds only what comes after it, so the grid is a triangle and the corner above
/// it is empty. A feed the other way would close a loop between two stages that each hold
/// delay, and `no_feed_runs_backwards_through_the_chain` in the core is what keeps there
/// being none to draw.
fn feed(p: &LabParams, to: usize, from: usize) -> Option<&FloatParam> {
    let (f, r, e) = (&p.feeds, &p.routing, &p.early_mix);
    let rows: [&[&FloatParam]; 5] = [
        &[&f.input_to_pitch],
        &[&r.input_to_delay, &f.pitch_to_delay],
        // Early's is the send, taken ahead of the stage's own level: muting the early stage
        // to listen to the tail must not also stop feeding the tail.
        &[&r.input_to_reverb, &f.pitch_to_reverb, &e.delay_send],
        &[
            &f.input_to_trem,
            &f.pitch_to_trem,
            &f.delay_to_trem,
            &f.late_to_trem,
        ],
        &[
            &r.input_to_out,
            &f.pitch_level,
            &e.delay_level,
            &p.late_mix.late_level,
            &f.trem_level,
        ],
    ];
    rows[to].get(from).copied()
}

/// Every feed there is, as one triangle. `feed` is which parameter each cell turns.
///
/// No mutes: a feed turned to zero is the same silence. They are still parameters and the
/// host can still automate them.
fn feed_matrix(ui: &mut egui::Ui, p: &LabParams, setter: &ParamSetter) {
    let edges = |names: [&'static str; 5]| names.map(Edge::new);
    let grid = Grid {
        down: &edges(DESTINATIONS),
        across: &edges(SOURCES),
        transposed: false,
    };
    knob_grid(ui, &grid, |ui, to, from| {
        if let Some(param) = feed(p, to, from) {
            // Every cell runs from silence to unity, so no cell says so.
            knob_cell(ui, param, setter, KnobCell::bare().ends(false));
        }
    });
}

impl NiceEguiApp for LabApp {
    fn build(
        &mut self,
        egui_ctx: egui::Context,
        nice_gui_ctx: GuiContext,
        _frame: &mut Frame,
    ) -> Result<(), baseview::HandlerError> {
        crate::editor::repaint::hold(&egui_ctx, self.repaint.clone());
        // Kept because `ui` is given no context of its own, and every control needs a
        // setter to report its gesture to the host.
        self.gui = Some(nice_gui_ctx);
        Ok(())
    }

    fn editor_closed(&mut self) {
        self.gui = None;
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut Frame) {
        // Split borrows, so the preset list can stay put instead of being cloned once a
        // frame just to satisfy the borrow checker.
        let Self {
            params,
            presets,
            last_preset,
            bank,
            gui,
            repaint: _,
        } = self;
        let Some(gui) = gui.as_ref() else {
            return;
        };
        let setter = gui.param_setter();
        let setter = &setter;
        layout(ui, params, presets, last_preset, bank, setter);
    }
}

/// Where the late settings sit in the region space.
///
/// The brightness axis needs both filters: the tone macro sets the in-loop cutoff, the
/// post low-pass is its own parameter, and the darker of the two is what the space
/// measures. Shared by the map and the region row rather than built twice.
fn late_coord(p: &LabParams) -> dsp_core::instrument::regions::Coord {
    dsp_core::instrument::regions::Coord::new(
        p.continuum.late_density.value(),
        p.continuum.late_size.value(),
        dsp_core::Tone::new(p.continuum.late_tone.value())
            .with_trims(1.0, p.continuum.late_high_decay.value())
            .damping_hz(),
        p.output.post_lowpass.value(),
    )
}

/// Jump the late section to a landmark's centre.
///
/// Beside the region row rather than beside Density, for the reason the row is there: the
/// position is a function of four controls, and this is the thing that writes it.
///
/// Sets only the three axes a region names, which is the restraint
/// `Region::apply_to` already shows about decay. One of the three reaches outside this
/// section, the post low-pass is in Output, so the hover text says so, since a
/// control that silently moves another column's slider is worse than no control.
fn go_to_row(ui: &mut egui::Ui, p: &LabParams, setter: &ParamSetter) {
    let row = ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = ROW_SPACING;
        ui.add_sized([LABEL_WIDTH, ROW_HEIGHT], egui::Label::new("Go to"));
        // Nothing selected, ever. Going to a landmark is an action, and the row above
        // already says where you are, so a box claiming the same thing could contradict
        // it the moment a slider moved.
        egui::ComboBox::from_id_salt("region-go-to")
            .selected_text("")
            .width(SLIDER_WIDTH)
            .show_ui(ui, |ui| {
                for region in dsp_core::instrument::regions::REGIONS {
                    if ui
                        .selectable_label(false, region.name)
                        .on_hover_text(region.note)
                        .clicked()
                    {
                        jump_to(region, p, setter);
                    }
                }
            });
    });
    row.response.on_hover_text(
        "Moves Density, Size and the post low-pass — which is in the Output panel — \
         to a landmark's centre. Tone moves only when the loop has to open to reach it, \
         because below 7 kHz the post filter sets the top on its own and tone also \
         carries the bass character. High Decay goes back to 100 %. Decay, width and pre-delay are left alone.",
    );
}

fn jump_to(region: &dsp_core::instrument::regions::Region, p: &LabParams, setter: &ParamSetter) {
    let set = |param: &FloatParam, value: f32| {
        setter.begin_set_parameter(param);
        setter.set_parameter(param, value);
        setter.end_set_parameter(param);
    };
    let controls = region.brightness_controls();
    set(&p.continuum.late_density, region.centre.density);
    set(&p.continuum.late_size, region.centre.size);
    set(&p.output.post_lowpass, controls.post_lowpass_hz);
    if let Some(tone) = controls.tone {
        set(&p.continuum.late_tone, tone);
    }
    // A landmark's brightness assumes the loop is where Tone alone puts it.
    set(&p.continuum.late_high_decay, 1.0);
}

/// Names the region the late settings land in, as the last row of the section that sets
/// them.
///
/// At the end of "Late Reflections (Reverb)" rather than beside Density: the position is a
/// function of four controls, density, size, the tone macro and the post low-pass, and
/// three of them are in that section. Beside Density it would read as though density
/// decided it. The map below says the same and more; this row exists so that the answer is
/// next to the controls that move it.
fn region_row(ui: &mut egui::Ui, p: &LabParams) {
    let at = late_coord(p);
    let row = ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = ROW_SPACING;
        ui.add_sized([LABEL_WIDTH, ROW_HEIGHT], egui::Label::new("Region"));
        let text = secondary(ui, &dsp_core::instrument::regions::notate(at));
        ui.label(text.strong());
    });
    row.response.on_hover_text(
        "Where Density, Size, Tone and the post low-pass put you in the notated region \
         space. Two names means you are inside both, which is a true statement about a \
         sound. Outside \
         every landmark it reports the two nearest and how far along you are between \
         them. The map at the bottom shows the same position, and whether you are \
         outside the volume those two span.",
    );
}

/// Build the editor.
///
/// `create_egui_editor` returns a concrete `EguiEditor<A>` now rather than a boxed trait
/// object, which is why `Plugin::Editor` exists as an associated type.
pub fn create(params: Arc<LabParams>) -> Option<EguiEditor<LabApp>> {
    let repaint = RepaintNotifier::new();
    create_egui_editor(
        params.editor_state.clone(),
        // The adapter does not repaint every frame on its own, so an idle editor costs
        // nothing. This is how a repaint is asked for, and host-side parameter changes
        // arrive through the poll timer.
        repaint.clone(),
        // Resizability has to be asked for now. The adapter defaults to
        // `ResizeHint::NON_RESIZABLE` to match the old fixed-size behaviour, which was
        // carried over unexamined during the nice-plug migration and left the window
        // unresizable, so a default size that is slightly wrong becomes a default size
        // nobody can correct. The `ResizableWindow` in `ui` only lays the contents out;
        // it is this hint that tells the host it may drag the frame.
        EguiNiceSettings::default().with_resize_hint(
            nice_plug::prelude::ResizeHint::resizable()
                .with_min_logical_size(LogicalSize::new(MIN_SIZE.x, MIN_SIZE.y)),
        ),
        LabApp {
            repaint,
            params,
            presets: lab::presets::offered(),
            bank: UserBank::new("lab"),
            last_preset: None,
            gui: None,
        },
    )
}

/// What each late oscillator's dials are called: its target.
const LATE_TARGETS: [&str; 3] = ["Line", "Matrix", "Spread"];

/// The three late oscillators, each with its own wave, in the order the picture draws them.
fn late_oscs<'a>(tail: &'a TailGroup, late: &'a LateGroup) -> [Osc<'a>; 3] {
    [
        Osc {
            name: LATE_TARGETS[0],
            wave: Wave {
                shape: &tail.late_mod_shape,
                skew: &tail.late_mod_skew,
                bias: &tail.late_mod_bias,
                jitter: &tail.late_mod_jitter,
            },
        },
        Osc {
            name: LATE_TARGETS[1],
            wave: Wave {
                shape: &late.late_matrix_shape,
                skew: &late.late_matrix_skew,
                bias: &late.late_matrix_bias,
                jitter: &late.late_matrix_jitter,
            },
        },
        Osc {
            name: LATE_TARGETS[2],
            wave: Wave {
                shape: &late.late_dist_shape,
                skew: &late.late_dist_skew,
                bias: &late.late_dist_bias,
                jitter: &late.late_dist_jitter,
            },
        },
    ]
}

/// One dial per late oscillator, named by its target and tinted as its trace.
fn late_dials(params: [&FloatParam; 3]) -> [QuadDial<'_, FloatParam>; 3] {
    std::array::from_fn(|i| QuadDial {
        name: LATE_TARGETS[i],
        tint: Tint::voice(i),
        param: params[i],
        enabled: true,
    })
}

/// The three late oscillators in one LFO box: line length, feedback matrix, input spread.
///
/// Shared, because the Lab and the Reverb draw the same three over the same two groups
/// and a second copy of this is a second thing to keep true. The box's title is the
/// caller's, the Lab holding two.
pub(crate) fn late_lfo(
    ui: &mut egui::Ui,
    tail: &TailGroup,
    late: &LateGroup,
    setter: &ParamSetter,
) {
    let depths = [
        &tail.late_mod_depth,
        &late.late_matrix_depth,
        &late.late_dist_depth,
    ];
    let rates = [
        &tail.late_mod_rate,
        &late.late_matrix_rate,
        &late.late_dist_rate,
    ];
    let side = |ui: &mut egui::Ui| {
        quad(ui, "Depth", &late_dials(depths), setter, LFO_FIT);
        quad(ui, "Rate", &late_dials(rates), setter, LFO_FIT);
    };
    lfo_body(
        ui,
        None,
        &late_oscs(tail, late),
        side,
        |ui| {
            let (rows, window_ms) = late_mod_traces(tail, late);
            // All at full weight: none of the three is the subject, and fading the later
            // ones would say there is an ordering among them when there is not.
            let traces: Vec<Trace<'_>> = rows
                .iter()
                .enumerate()
                .map(|(i, points)| Trace {
                    weight: 1.0,
                    ..Trace::voice(points, i)
                })
                .collect();
            scope(
                ui,
                &traces,
                &Scope {
                    size: egui::vec2(ui.available_width().min(SCOPE_WIDTH), SCOPE_HEIGHT),
                    y_range: (-1.0, 1.0),
                    baseline: 0.0,
                    x_span: window_ms,
                    y_unit: "",
                },
            );
        },
        setter,
    );
}

/// The three late modulators as one picture, each through its own wave.
fn late_mod_traces(tail: &TailGroup, late: &LateGroup) -> (Vec<Vec<f32>>, f32) {
    let rates = [
        tail.late_mod_rate.value(),
        late.late_matrix_rate.value(),
        late.late_dist_rate.value(),
    ];
    let depths = [
        tail.late_mod_depth.value(),
        late.late_matrix_depth.value(),
        late.late_dist_depth.value(),
    ];
    // The slowest rate sets the window. A modulator at zero depth is not drawn and so has
    // no say in it; with all three silent any window will do.
    let slowest = rates
        .iter()
        .zip(depths.iter())
        .filter(|(_, d)| **d > 0.0)
        .map(|(r, _)| r.max(1e-4))
        .fold(f32::INFINITY, f32::min);
    let window_secs = if slowest.is_finite() {
        1.0 / slowest
    } else {
        1.0
    };

    let oscs = late_oscs(tail, late);
    let mut rows = Vec::with_capacity(3);
    for (i, (rate, depth)) in rates.iter().zip(depths.iter()).enumerate() {
        let rate = rate.max(1e-4);
        // One sample per scope point across the whole window, whatever the rate, so a fast
        // modulator draws its several cycles inside it.
        let mut lfo = Lfo::new(rate, SCOPE_POINTS as f32 / window_secs);
        let wave = &oscs[i].wave;
        lfo.set_shape_axis(wave.shape.value());
        lfo.set_skew(wave.skew.value());
        lfo.set_bias(wave.bias.value());
        lfo.set_jitter(wave.jitter.value());
        // Scaled by its own depth against the largest in play, so a modulator turned down
        // draws smaller than one turned up and one at zero draws flat.
        let reach = depths.iter().cloned().fold(0.0f32, f32::max).max(1e-6);
        let scale = depth / reach;
        let mut row = Vec::with_capacity(SCOPE_POINTS + 1);
        for _ in 0..=SCOPE_POINTS {
            // The spread sweep is unipolar in the network, so it is unipolar here too.
            let v = if i == 2 {
                0.5 + 0.5 * lfo.value()
            } else {
                lfo.value()
            };
            row.push(v * scale);
            lfo.advance(1);
        }
        rows.push(row);
    }
    (rows, window_secs * 1000.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every cell of the grid turns the feed its two edges say it is.
    ///
    /// The cells carry no name of their own, so a pair swapped in `feed` would draw a panel
    /// that looks right and routes wrong. The parameters name both their ends, which is what
    /// this reads. A host's list says Delay and Reverb where the grid says Early and Late,
    /// and the one feed taken inside a stage says it is a send.
    #[test]
    fn every_cell_of_the_grid_is_the_feed_its_edges_name() {
        let p = LabParams::default();
        let host = |stage: &str| {
            match stage {
                "Early" => "Delay",
                "Late" => "Reverb",
                "Trem" => "Tremolo",
                other => return other.to_owned(),
            }
            .to_owned()
        };

        let mut cells = 0;
        for (to, destination) in DESTINATIONS.iter().enumerate() {
            let destination = host(destination.trim_start_matches("-> "));
            for (from, source) in SOURCES.iter().enumerate() {
                let Some(param) = feed(&p, to, from) else {
                    assert!(from > to, "{source} has no feed into {destination}");
                    continue;
                };
                assert!(from <= to, "{source} feeds backwards into {destination}");
                let name = param.name().trim_end_matches(" Send");
                let name = name.replace("Input ->", "In ->");
                assert_eq!(name, format!("{} -> {destination}", host(source)));
                cells += 1;
            }
        }
        assert_eq!(cells, 15, "a triangle of five has fifteen cells");
    }
}
