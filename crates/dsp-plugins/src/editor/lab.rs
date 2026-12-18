//! The Lab's panel: every parameter the engine has, laid out by signal flow.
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
use std::sync::Arc;

use super::chrome::{chrome, column, panel, section};
use super::meter::{meter, meter_pair, Detector, MeterOrigin};
use super::metrics::*;
use super::scope::{scope, Scope, Trace, SCOPE_POINTS};
use super::theme::{tinted, Tint};
use super::userbank::{user_bank_row, UserBank};
use super::widgets::{
    dropdown, dropdown_compact, group, knob, knob_linked, knob_switched, knobs, secondary, toggle,
    KNOB_WIDTH,
};
use crate::front::lab;
use crate::meters::{BALANCE_RANGE_DB, GR_FLOOR_DB, METER_CEILING_DB, METER_FLOOR_DB};
use crate::params::{LateGroup, TailGroup};
use crate::{presets, LabParams};
use dsp_core::Lfo;

pub fn default_state() -> Arc<EguiEditorState> {
    // A logical size and an explicit zoom factor, so the state carries the host's
    // scaling rather than assuming pixels.
    EguiEditorState::from_size(LogicalSize::new(WIDTH as f64, HEIGHT as f64), 1.0)
}

/// The editor, as a value the framework drives.
///
/// The context arrives once in `build` rather than every frame, so the app holds it and
/// makes a setter from it when it draws.
pub struct LabApp {
    params: Arc<LabParams>,
    presets: Vec<presets::Preset>,
    /// Index of the preset last applied, for the dropdown's label only.
    last_preset: Option<usize>,
    /// The player's own presets, as files rather than a table. Editor state, as
    /// `last_preset` is.
    bank: UserBank,
    gui: Option<GuiContext>,
}

/// The whole panel, as a function of the parameters and nothing else.
///
/// Separate from `LabApp::ui` so it can be drawn without a window: `ui` takes a
/// `baseview::Frame` the layout never uses, and with the frame gone an `egui::Context` and
/// a stub `GuiContext` are enough. That is what `headless` provides, what lets a test check
/// the glyphs, and what `cargo xtask render` draws. ADR-0021 is the tofu bug that went
/// unnoticed while nothing here could draw text outside a host.
pub(crate) fn layout(
    ui: &mut egui::Ui,
    params: &LabParams,
    presets: &[presets::Preset],
    last_preset: &mut Option<usize>,
    bank: &mut UserBank,
    setter: &ParamSetter,
) -> egui::Vec2 {
    // What the columns actually came to, measured rather than modelled. The arithmetic
    // model in `metrics.rs` still catches a row added without updating it, but it is
    // optimistic by about a row, and a guard that fails permissively is worse than none.
    // A `Cell` because the scroll area is several closures deep and cannot return
    // through them.
    let content = std::cell::Cell::new(egui::Vec2::ZERO);

    // The Lab draws its own heading rather than calling `title`: here it shares a panel
    // with the preset picker, which no other front end has.
    chrome(ui, "bitshop-lab", egui::Vec2::new(420.0, 320.0), |ui| {
        let p: &LabParams = params;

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
                    .selected_text(last_preset.map_or("", |i| presets[i].name))
                    .width(SLIDER_WIDTH)
                    .show_ui(ui, |ui| {
                        for (i, preset) in presets.iter().enumerate() {
                            if ui
                                .selectable_label(*last_preset == Some(i), preset.name)
                                .on_hover_text(preset.note)
                                .clicked()
                            {
                                lab::presets::apply(preset, p, setter);
                                *last_preset = Some(i);
                            }
                        }
                    });

                // The player's own presets, beside the ones that ship. The
                // Lab's whole parameter set is nested, so it has no held
                // groups to add here.
                ui.add_space(24.0);
                user_bank_row(ui, bank, &[p as &dyn Params], &[], setter);

                // Channel Mode lives here rather than in a panel of its own:
                // one drop-down, set once for a session, and the title row
                // had the width spare.
                ui.add_space(24.0);
                ui.label(secondary(ui, "Channels"));
                dropdown_compact(ui, &p.output.channel_mode, setter);
            });
        });
        ui.add_space(PANEL_GAP);

        // The band across the top: what the signal does on the way through,
        // and what happens to it on the way out. Both are set while listening
        // to the whole plugin rather than to one half of it, which is why they
        // sit above the columns. Here *instead of* in their sections, never as
        // well as, a control in two places being a value to check twice. Each
        // panel is sized to its contents, since they sit side by side.
        ui.horizontal_top(|ui| {
            section(ui, "Signal path", None, |ui| {
                // The feed matrix, in one row, in signal order: the dry first
                // at the corner the signal enters, then each insert's feeds
                // followed by its own output level. No feed runs backwards,
                // which would close a loop between two modules that each hold
                // delay and whose stability nobody can guarantee;
                // `no_feed_runs_backwards_through_the_chain` enforces it.
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = ROW_SPACING;
                    knob(ui, "In -> Early", &p.routing.input_to_delay, setter);
                    knob(ui, "In -> Late", &p.routing.input_to_reverb, setter);
                    // Pre-fader, which is the one fact about this knob that the
                    // name cannot carry: muting the early stage to listen to the
                    // tail must not also stop feeding the tail.
                    knob(ui, "Early -> Late", &p.early_mix.delay_send, setter);
                    knob(ui, "Early -> Out", &p.early_mix.delay_level, setter);
                    knob(ui, "Late -> Out", &p.late_mix.late_level, setter);
                    // The dry path, last because it is the one feed that
                    // touches neither stage, and named for where it goes.
                    knob(ui, "In -> Out", &p.routing.input_to_out, setter);

                    // No mutes: a feed turned to zero is the same silence, and
                    // the row costs more than the click saves. They are still
                    // parameters and the host can still automate them.
                });
            });
            // One panel, because both are the same stage: everything here
            // happens after the wet sum, on the way out.
            section(ui, "Output", None, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = ROW_SPACING;
                    knob(ui, "High-pass", &p.output.post_highpass, setter);
                    knob(ui, "Low-pass", &p.output.post_lowpass, setter);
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

        let scrolled = egui::ScrollArea::both().show(ui, |ui| {
            ui.horizontal_top(|ui| {
                column(ui, |ui| {
                    // Above the delay rather than away in the last column: ducking is
                    // set against the dry signal going in, which is what the panel
                    // under it is the start of.
                    section(ui, "Ducking", Some(PANEL_WIDTH), |ui| {
                        knobs(ui, |ui| {
                            knob(ui, "Duck", &p.dynamics.duck_amount, setter);
                            knob(ui, "Swell", &p.dynamics.swell, setter);
                            knob(ui, "Threshold", &p.dynamics.duck_threshold, setter);
                            knob(ui, "Release", &p.dynamics.duck_release, setter);
                            // Onto a second row, four knobs being the whole of one here:
                            // a column is a panel wide and a panel is four cells.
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

                    section(ui, "Early Reflections (Delay)", Some(PANEL_WIDTH), |ui| {
                        // Every switch in the corner of the knob it governs,
                        // which is how the Delay front end draws the same
                        // three. The dial is a circle in a square cell, so its
                        // corners are space the layout has already paid for.
                        knobs(ui, |ui| {
                            // The caption carries the mode, so the knobs stay
                            // L and R in both: Time or Division is a fact
                            // about the pair, not about either side of it.
                            let synced = p.early.delay_sync.value();
                            group(ui, if synced { "Division" } else { "Time" }, 2, |ui| {
                                knob_switched(
                                    ui,
                                    "L",
                                    &p.early.delay_time_l,
                                    &p.early.delay_div_l,
                                    &p.early.delay_sync,
                                    setter,
                                );
                                // Linked as well as switched: R follows L when
                                // the link holds, and the dial greys out
                                // because the number it shows is then computed.
                                if p.early.delay_link.value() {
                                    knob_linked(
                                        ui,
                                        "R",
                                        &p.early.delay_time_r,
                                        &p.early.delay_link,
                                        setter,
                                    );
                                } else {
                                    knob_switched(
                                        ui,
                                        "R",
                                        &p.early.delay_time_r,
                                        &p.early.delay_div_r,
                                        &p.early.delay_link,
                                        setter,
                                    );
                                }
                            });
                            group(ui, "Offset", 2, |ui| {
                                knob(ui, "L", &p.early.delay_offset_l, setter);
                                knob(ui, "R", &p.early.delay_offset_r, setter);
                            });
                        });
                        knobs(ui, |ui| {
                            group(ui, "Feedback", 2, |ui| {
                                knob(ui, "L", &p.early.delay_feedback, setter);
                                knob_linked(
                                    ui,
                                    "R",
                                    &p.early.delay_feedback_r,
                                    &p.early.delay_fb_link,
                                    setter,
                                );
                            });
                        });
                        knobs(ui, |ui| {
                            knob(ui, "Delay Input", &p.early.delay_input_focus, setter);
                            knob(ui, "Cross-feed", &p.early.delay_crossfeed, setter);
                            knob(ui, "Damping", &p.early.delay_damping, setter);
                            knob(ui, "Sweep Phase", &p.early.mod_stereo_phase, setter);
                        });
                        // No tap train: one tap a side is what a dual delay is,
                        // and the trains are the Multitap's and the Mega's
                        // subject (`../front/README.md`).
                    });

                    // The box every delay front end draws beside its line: what
                    // the repeats are made of, and how much of it. A drop-down
                    // where the suite uses a segmented row, for the reason
                    // `metrics.rs` gives: a column here is counted, and a set of
                    // six that wraps on its own text cannot be.
                    section(ui, "Medium", Some(PANEL_WIDTH), |ui| {
                        ui.horizontal_top(|ui| {
                            dropdown(ui, "Device", &p.early.delay_device, setter);
                            knobs(ui, |ui| {
                                knob(ui, "Character", &p.early.delay_character, setter);
                            });
                        });
                    });
                });

                column(ui, |ui| {
                    section(ui, "Late Reflections (Reverb)", Some(PANEL_WIDTH), |ui| {
                        toggle(ui, "Freeze", &p.late.late_freeze, setter);
                        knobs(ui, |ui| {
                            knob(ui, "Density", &p.continuum.late_density, setter);
                            knob(ui, "Decay (T60)", &p.continuum.late_decay, setter);
                            knob(ui, "Size", &p.continuum.late_size, setter);
                            knob(ui, "Width", &p.late.late_width, setter);
                            knob(ui, "Pre-delay", &p.tail.late_predelay, setter);
                            knob(ui, "Tone", &p.continuum.late_tone, setter);
                        });
                        region_row(ui, p);
                        go_to_row(ui, p, setter);
                    });

                    // Under the reverb it shapes: every control on it is a
                    // late_* one.
                    section(ui, "Structure", Some(PANEL_WIDTH), |ui| {
                        dropdown(ui, "Lines (Max)", &p.continuum.late_lines, setter);
                        // No topology menu and no ring controls: what this panel
                        // is is a delay into a reverb, and a reverb here
                        // scatters, as the Reverb front end's does. The core
                        // keeps both walks and `dsp-measure --bin topology`
                        // measures them.
                        knobs(ui, |ui| {
                            group(ui, "Input", 1, |ui| {
                                knob(ui, "Focus", &p.network_shape.late_input_focus, setter);
                            });
                        });
                    });

                    // The one stage in the suite with no plugin of its own, so the Lab
                    // is where it is set or it is set nowhere. Under Structure because
                    // what it gates is the wet output, at the end of it and ahead of the
                    // blend with the dry.
                    section(ui, "Gate", Some(PANEL_WIDTH), |ui| {
                        knobs(ui, |ui| {
                            knob(ui, "Threshold", &p.gate.gate_threshold, setter);
                            knob(ui, "Range", &p.gate.gate_range, setter);
                            knob(ui, "Ratio", &p.gate.gate_ratio, setter);
                            knob(ui, "Attack", &p.gate.gate_attack, setter);
                            knob(ui, "Hold", &p.gate.gate_hold, setter);
                            knob(ui, "Release", &p.gate.gate_release, setter);
                            // The seventh cell of a run that already wrapped at four, so
                            // it costs the column nothing. Its reduction reads to the
                            // meter floor, Range reaching 80 dB (`crate::meters`).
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

                    // Every control here is a `late_*` one: this shapes the
                    // FDN and nothing else.
                });

                column(ui, |ui| {
                    // Here rather than beside the rest of the network: these
                    // four are the group the Reverb front end holds, so the Lab
                    // is the only panel that draws them. Both modulators under
                    // one heading, the delay's sweep and the reverb's being the
                    // same kind of control over two stages, and each keeps its
                    // stage's name because "Depth" alone would be four knobs
                    // with one word between them.
                    section(ui, "Modulation", Some(PANEL_WIDTH), |ui| {
                        knobs(ui, |ui| {
                            group(ui, "Early Sweep", 2, |ui| {
                                knob(ui, "Depth", &p.early.mod_depth, setter);
                                knob(ui, "Rate", &p.early.mod_rate, setter);
                            });
                            // Shape beside Skew, as the late sweep draws its own
                            // wave. The sweep's stereo phase sits with the delay's
                            // own stereo controls.
                            group(ui, "Early Wave", 2, |ui| {
                                knob(ui, "Shape", &p.early.mod_shape, setter);
                                knob(ui, "Skew", &p.early.mod_skew, setter);
                            });
                        });
                        // The picture of the three late modulators, above the
                        // three pairs that set them and below the early sweep
                        // it does not show. Without it nothing says that line
                        // length, matrix and spread are the same kind of thing.
                        let (rows, window_ms) = late_mod_traces(&p.tail, &p.late);
                        let traces: Vec<Trace<'_>> = rows
                            .iter()
                            .enumerate()
                            .map(|(i, points)| Trace {
                                weight: 1.0,
                                ..Trace::voice(points, i)
                            })
                            .collect();
                        // Given the knob row's exact width rather than the
                        // available one: a layout that centres by filling what
                        // it is offered measures four thousand points wide
                        // during the headless pass, where nothing bounds it.
                        let row_width = 4.0 * KNOB_WIDTH + 3.0 * ROW_SPACING;
                        ui.allocate_ui_with_layout(
                            egui::vec2(row_width, SCOPE_HEIGHT),
                            egui::Layout::top_down(egui::Align::Center),
                            |ui| {
                                scope(
                                    ui,
                                    &traces,
                                    &Scope {
                                        size: egui::vec2(SCOPE_WIDTH, SCOPE_HEIGHT),
                                        y_range: (-1.0, 1.0),
                                        baseline: 0.0,
                                        x_span: window_ms,
                                        y_unit: "",
                                    },
                                );
                            },
                        );
                        ui.add_space(SCOPE_KNOB_GAP);
                        // Each pair carries the colour of its own curve above.
                        knobs(ui, |ui| {
                            tinted(ui, Tint::voice(0), |ui| {
                                group(ui, "Line Length", 2, |ui| {
                                    knob(ui, "Depth", &p.tail.late_mod_depth, setter);
                                    knob(ui, "Rate", &p.tail.late_mod_rate, setter);
                                })
                            });
                            tinted(ui, Tint::voice(1), |ui| {
                                group(ui, "Feedback Matrix", 2, |ui| {
                                    knob(ui, "Depth", &p.late.late_matrix_depth, setter);
                                    knob(ui, "Rate", &p.late.late_matrix_rate, setter);
                                })
                            });
                        });
                        knobs(ui, |ui| {
                            tinted(ui, Tint::voice(2), |ui| {
                                group(ui, "Input Spread", 2, |ui| {
                                    knob(ui, "Depth", &p.late.late_dist_depth, setter);
                                    knob(ui, "Rate", &p.late.late_dist_rate, setter);
                                })
                            });
                        });
                        // Two captions rather than one repeated: these four
                        // shape one oscillator, but Wave is what the cycle
                        // looks like and Drift is where it sits and how
                        // steadily it keeps time. The line length's
                        // oscillator, so both carry its colour.
                        knobs(ui, |ui| {
                            tinted(ui, Tint::voice(0), |ui| {
                                group(ui, "Late Wave", 2, |ui| {
                                    knob(ui, "Shape", &p.tail.late_mod_shape, setter);
                                    knob(ui, "Skew", &p.tail.late_mod_skew, setter);
                                });
                                group(ui, "Late Drift", 2, |ui| {
                                    knob(ui, "Bias", &p.tail.late_mod_bias, setter);
                                    knob(ui, "Jitter", &p.tail.late_mod_jitter, setter);
                                });
                            });
                        });
                    });

                    // Last, in the column with the most room under it: a paragraph has
                    // no stage of its own and goes wherever the layout can carry it.
                    section(ui, "Notes", Some(PANEL_WIDTH), |ui| {
                        ui.label(secondary(
                            ui,
                            "Hover any control to read what it does. \
                             Double-click or Ctrl+click to reset it, \
                             Shift+drag for fine adjustment, or click a \
                             value to type one. Knobs also turn to the \
                             wheel, without clicking them first.",
                        ));
                        ui.add_space(8.0);
                    });
                });
            });
        });
        content.set(scrolled.content_size);
    });
    content.get()
}

impl NiceEguiApp for LabApp {
    fn build(
        &mut self,
        _egui_ctx: egui::Context,
        nice_gui_ctx: GuiContext,
        _frame: &mut Frame,
    ) -> Result<(), baseview::HandlerError> {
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
        dsp_core::Tone::new(p.continuum.late_tone.value()).damping_hz(),
        p.output.post_lowpass.value(),
    )
}

/// Jump the late section to a landmark's centre.
///
/// Beside the region row rather than beside Density, for the reason the row is there: the
/// position is a function of four controls, and this is the thing that writes it.
///
/// Sets the three axes a region names and nothing else, which is the restraint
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
         carries the bass character. Decay, width and pre-delay are left alone.",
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
    create_egui_editor(
        params.editor_state.clone(),
        // The adapter no longer repaints every frame on its own. This is how a repaint is
        // asked for, and host-side parameter changes arrive through the poll timer, so an
        // idle editor is no longer burning a core redrawing an unchanged window.
        RepaintNotifier::new(),
        // Resizability has to be asked for now. The adapter defaults to
        // `ResizeHint::NON_RESIZABLE` to match the old fixed-size behaviour, which was
        // carried over unexamined during the nice-plug migration and left the window
        // unresizable, so a default size that is slightly wrong becomes a default size
        // nobody can correct. The `ResizableWindow` in `ui` only lays the contents out;
        // it is this hint that tells the host it may drag the frame.
        EguiNiceSettings::default().with_resize_hint(
            nice_plug::prelude::ResizeHint::resizable()
                .with_min_logical_size(LogicalSize::new(560.0, 400.0)),
        ),
        LabApp {
            params,
            presets: lab::presets::all(),
            bank: UserBank::new("lab"),
            last_preset: None,
            gui: None,
        },
    )
}

/// The three late modulators as one picture: line length, feedback matrix, input spread.
///
/// Shared, because the Lab and the Reverb draw the same three over the same two groups
/// and a second copy of this is a second thing to keep true.
pub(crate) fn late_mod_traces(tail: &TailGroup, late: &LateGroup) -> (Vec<Vec<f32>>, f32) {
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

    let mut rows = Vec::with_capacity(3);
    for (i, (rate, depth)) in rates.iter().zip(depths.iter()).enumerate() {
        let rate = rate.max(1e-4);
        // One sample per scope point across the whole window, whatever the rate, so a fast
        // modulator draws its several cycles inside it.
        let mut lfo = Lfo::new(rate, SCOPE_POINTS as f32 / window_secs);
        if i == 0 {
            lfo.set_shape_axis(tail.late_mod_shape.value());
            lfo.set_skew(tail.late_mod_skew.value());
            lfo.set_bias(tail.late_mod_bias.value());
            lfo.set_jitter(tail.late_mod_jitter.value());
        }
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
