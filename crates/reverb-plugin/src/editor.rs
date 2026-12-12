//! The plugin editor.
//!
//! Laid out by signal flow rather than parameter id. `nice_plug_egui` ships only
//! `ParamSlider`, so there are four primitives here, and which one a parameter gets is a
//! rule nothing enforces:
//!
//! * `row` — a slider, for continuous parameters, where dragging is the point.
//! * `toggle` — a switch, for bools. Two states should not look like a range.
//! * `choice` — segmented buttons, for enums with exactly **two** options.
//! * `dropdown` — a combo box, for three or more. One row at any count, where segmented
//!   buttons wrap and a wrapped selector once pushed a section off the bottom.
//!
//! All four make the host's begin/set/end gesture calls, so automation records every
//! control, painted or not.
//!
//! Density and Decay sit side by side deliberately: Density drives six internal settings
//! and Decay is pointedly not one of them, so the independence is visible.
//!
//! ## Sizing
//!
//! Labels are added with `add_sized` at a fixed `LABEL_WIDTH` and every column is the same
//! computed `COLUMN_WIDTH`. Both rules exist because the first version picked widths by
//! eye and clipped the Tone column's sliders: `set_min_width` on an inner column cannot
//! widen the window, so content is cut off rather than the window growing to suit.

use egui;
use nice_plug::context::gui::GuiContext;
use nice_plug::editor::dpi::LogicalSize;
use nice_plug::prelude::*;
use nice_plug_egui::{
    baseview, create_egui_editor, resizable_window::ResizableWindow, widgets, EguiEditor,
    EguiEditorState, EguiNiceSettings, Frame, NiceEguiApp, RepaintNotifier,
};
use std::sync::Arc;

use crate::{presets, ReverbLabParams};

/// Widest label is "Bass Crossover"; this leaves room for it without wrapping.
const LABEL_WIDTH: f32 = 116.0;
const SLIDER_WIDTH: f32 = 150.0;
/// The switch pill. Narrow, because its whole job is to not look like a slider.
const TOGGLE_WIDTH: f32 = 36.0;
/// Explanatory text: the notes, the subtitle, the map axis labels.
///
/// egui's own `.small().weak()` was the obvious thing to reach for and is wrong here on
/// both counts. `.weak()` is roughly 45 % of the text colour, which on this dark
/// background is grey on grey; `.small()` is about 9 pt. Those defaults suit a desktop
/// app read up close, not a plugin window across a desk on a second monitor. Secondary
/// text keeps the full text colour and separates itself by size alone.
const SECONDARY_SIZE: f32 = 11.5;
const ROW_HEIGHT: f32 = 20.0;
const ROW_SPACING: f32 = 6.0;

/// What one row actually needs, plus a little slack.
const COLUMN_WIDTH: f32 = LABEL_WIDTH + ROW_SPACING + SLIDER_WIDTH + 8.0;

/// Three columns, two separators, window margins, and room for a scrollbar.
const WIDTH: u32 = (COLUMN_WIDTH * 3.0) as u32 + 80;

/// Row slots in the tallest column, counted rather than guessed.
///
/// Still the third column, counted by script rather than by eye, but now only just.
/// Re-counted after R18 put the seven Gate rows in the second column: columns 1, 2 and 3
/// hold 20, 20 and 15 rows over 1, 3 and 5 headings, which is 546, 598 and 520 pixels
/// before the Notes block puts another 88 on the third.
///
/// That makes the third column 608 against the second's 598 — tallest by ten pixels,
/// where before R14 and R18 it led by 154. The margin is now smaller than one row, so the
/// next row added to the second column takes the lead and this constant stops describing
/// the right column. Run the count rather than assume, and if the second column wins,
/// model that one: nothing here reads the columns at run time.
///
/// This figure has now been wrong twice, both times because rows were added to a column
/// without re-counting — tempo sync put the Modulation heading off the bottom, and
/// micropitch left the window 52 pixels short. The count is one `awk` line over this
/// file; the lesson is to run it rather than to reason about which column grew.
///
/// Every multi-row selector is one row now that the enums are drop-downs, which is where
/// the space for the three new delay rows came from: Range was four rows, Channel Mode
/// four, Mix Topology three.
const TALLEST_COLUMN_ROWS: f32 = 15.0;
/// Section headings in that column, each a label plus its separator.
const HEADINGS: f32 = 5.0;
const HEADING_HEIGHT: f32 = 26.0;
/// The Notes block, which is one wrapped paragraph since R14 moved the other two onto
/// the controls they describe. At SECONDARY_SIZE rather than egui's
/// 9 pt small, which makes them taller as well as legible.
const NOTES_HEIGHT: f32 = 88.0;
/// The preset row and its separator, plus the window's own margins. The title row is not
/// counted here and never was; `SLACK` absorbs it.
///
/// The presets were a wrapped grid of fixed-width buttons, eighteen of them at
/// `PRESET_BUTTON_WIDTH`, which ran to three rows inside this width — the 96 this held
/// before. One dropdown is one row: 20 for the row, 10 for the separator and about 17 of
/// margin, rounded up. Worth fifty pixels of window height.
const CHROME_HEIGHT: f32 = 50.0;
/// The region map, its separator and the notation line beneath it. Kept as a named
/// constant rather than folded into SLACK so that changing the map does not quietly make
/// the window the wrong size.
const MAP_HEIGHT: f32 = 112.0 + 10.0 + 22.0;
/// Slack, because these are estimates of what egui will lay out and the cost of being a
/// little too tall is nothing while the cost of being short is a hidden section.
const SLACK: f32 = 40.0;
const HEIGHT: u32 = (TALLEST_COLUMN_ROWS * (ROW_HEIGHT + ROW_SPACING)
    + HEADINGS * HEADING_HEIGHT
    + NOTES_HEIGHT
    + CHROME_HEIGHT
    + MAP_HEIGHT
    + SLACK) as u32;

pub fn default_state() -> Arc<EguiEditorState> {
    // A logical size and an explicit zoom factor, so the state carries the host's
    // scaling rather than assuming pixels.
    EguiEditorState::from_size(LogicalSize::new(WIDTH as f64, HEIGHT as f64), 1.0)
}

/// One labelled control row.
///
/// The label is given a fixed size so that every slider in the editor starts at the same
/// offset and gets its full width, whatever the label says.
fn row<P: Param>(ui: &mut egui::Ui, label: &str, param: &P, setter: &ParamSetter) {
    let row = ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = ROW_SPACING;
        ui.add_sized([LABEL_WIDTH, ROW_HEIGHT], egui::Label::new(label));
        ui.add(widgets::ParamSlider::for_param(param, setter).with_width(SLIDER_WIDTH));
    });
    explain(row.response, param.name());
}

/// A row of segmented buttons for an enum parameter.
///
/// `nice_plug_egui` ships only `ParamSlider`, and a slider is a poor fit for a handful of
/// named choices: you cannot see the options without dragging through them. These are
/// ordinary egui selectable labels driven through `ParamSetter`, with the begin/set/end
/// gesture calls the host needs in order to record the change as automation.
/// `Enum::variants` supplies the names and `from_index` the values, so this works for any
/// enum parameter without naming its variants here.
///
/// Used only where there are **two** options, where seeing both at once beats opening a
/// list to pick between them. Three or more go to `dropdown`: segmented buttons wrap, and
/// a wrapped selector is what pushed a section off the bottom of the window once already.
fn choice<T>(ui: &mut egui::Ui, label: &str, param: &EnumParam<T>, setter: &ParamSetter)
where
    T: Enum + PartialEq + Copy + 'static,
{
    let row = ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = ROW_SPACING;
        ui.add_sized([LABEL_WIDTH, ROW_HEIGHT], egui::Label::new(label));
        ui.vertical(|ui| {
            // Bounded so a long variant name wraps instead of widening the column.
            ui.set_max_width(SLIDER_WIDTH);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = egui::Vec2::new(4.0, 3.0);
                let current = param.value();
                for (i, name) in T::variants().iter().enumerate() {
                    let variant = T::from_index(i);
                    if ui.selectable_label(current == variant, *name).clicked() {
                        setter.begin_set_parameter(param);
                        setter.set_parameter(param, variant);
                        setter.end_set_parameter(param);
                    }
                }
            });
        });
    });
    explain(row.response, param.name());
}

/// A bool parameter as a switch.
///
/// Bools were going through `row`, which meant a `ParamSlider`: a full-width track with
/// "On" or "Off" written in it, draggable, and looking exactly like the twenty continuous
/// controls around it. Nothing about it said *two states*. This is a switch — a pill with
/// a knob that slides — so a glance tells them apart.
///
/// Painted rather than assembled from widgets because egui has no switch, but the
/// gesture plumbing is the same as everywhere else: begin, set, end, so the host records
/// the change as automation.
fn toggle(ui: &mut egui::Ui, label: &str, param: &BoolParam, setter: &ParamSetter) {
    let row = ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = ROW_SPACING;
        ui.add_sized([LABEL_WIDTH, ROW_HEIGHT], egui::Label::new(label));
        let on = param.value();
        let size = egui::vec2(TOGGLE_WIDTH, ROW_HEIGHT - 4.0);
        let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click());
        if response.clicked() {
            setter.begin_set_parameter(param);
            setter.set_parameter(param, !on);
            setter.end_set_parameter(param);
        }
        if ui.is_rect_visible(rect) {
            // Animated, so the knob slides and the eye follows which way it went.
            let how = ui.ctx().animate_bool(response.id, on);
            let visuals = ui.style().interact_selectable(&response, on);
            let radius = rect.height() * 0.5;
            ui.painter().rect_filled(
                rect,
                egui::CornerRadius::same(radius as u8),
                visuals.bg_fill,
            );
            let centre = egui::pos2(
                egui::lerp((rect.left() + radius)..=(rect.right() - radius), how),
                rect.center().y,
            );
            ui.painter()
                .circle_filled(centre, radius * 0.72, visuals.fg_stroke.color);
        }
        let state = secondary(ui, if on { "On" } else { "Off" });
        ui.label(state);
    });
    explain(row.response, param.name());
}

/// An enum parameter as a drop-down.
///
/// The segmented buttons below are fine for two options and bad for more. Range has four
/// and took four rows; Channel Mode four and took four; Mix Topology five and took three;
/// the tempo divisions have thirteen and were left as sliders precisely because thirteen
/// buttons wrapped into five rows and pushed a whole section off the bottom of the
/// window. A drop-down is one row whatever the count, and unlike a slider it shows the
/// options without dragging through them.
fn dropdown<T>(ui: &mut egui::Ui, label: &str, param: &EnumParam<T>, setter: &ParamSetter)
where
    T: Enum + PartialEq + Copy + 'static,
{
    let row = ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = ROW_SPACING;
        ui.add_sized([LABEL_WIDTH, ROW_HEIGHT], egui::Label::new(label));
        let current = param.value();
        let names = T::variants();
        egui::ComboBox::from_id_salt(label)
            .selected_text(names[current.to_index()])
            .width(SLIDER_WIDTH)
            .show_ui(ui, |ui| {
                for (i, name) in names.iter().enumerate() {
                    let variant = T::from_index(i);
                    if ui.selectable_label(current == variant, *name).clicked() {
                        setter.begin_set_parameter(param);
                        setter.set_parameter(param, variant);
                        setter.end_set_parameter(param);
                    }
                }
            });
    });
    explain(row.response, param.name());
}

/// A titled group of rows.
/// A titled group of rows.
fn section(ui: &mut egui::Ui, title: &str, body: impl FnOnce(&mut egui::Ui)) {
    ui.label(egui::RichText::new(title).strong());
    ui.add_space(2.0);
    body(ui);
    ui.add_space(12.0);
}

/// One of the three equal-width columns.
fn column(ui: &mut egui::Ui, body: impl FnOnce(&mut egui::Ui)) {
    ui.vertical(|ui| {
        // Both bounds, not just the minimum: the maximum is what stops a wrapped
        // paragraph from pushing a column wider than its share and clipping a neighbour.
        ui.set_min_width(COLUMN_WIDTH);
        ui.set_max_width(COLUMN_WIDTH);
        body(ui);
    });
}

/// The editor, as a value the framework drives.
///
/// The context arrives once in `build` rather than every frame, so the app holds it and
/// makes a setter from it when it draws.
pub struct ReverbLabApp {
    params: Arc<ReverbLabParams>,
    presets: Vec<presets::Preset>,
    /// Index of the preset last applied, for the dropdown's label only.
    last_preset: Option<usize>,
    gui: Option<GuiContext>,
}

impl NiceEguiApp for ReverbLabApp {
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
            gui,
        } = self;
        let Some(gui) = gui.as_ref() else {
            return;
        };
        let setter = gui.param_setter();
        let setter = &setter;
        {
            ResizableWindow::new("reverb-lab")
                .min_size(egui::Vec2::new(420.0, 320.0))
                .show(ui, |ui| {
                    let p: &ReverbLabParams = params;

                    ui.horizontal(|ui| {
                        ui.heading("Reverb Lab");
                        ui.add_space(12.0);
                        let subtitle = secondary(
                            ui,
                            "Density walks a continuum from one delay to a diffuse cloud.",
                        );
                        ui.label(subtitle);
                    });
                    ui.separator();

                    // Starting points. The parameter space is continuous and mostly
                    // unnamed, so without these the only way in is to guess.
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = ROW_SPACING;
                        let start = secondary(ui, "Start from");
                        ui.label(start);
                        // Names the preset last applied, which is not a claim that the
                        // parameters still match it: every control stays live afterwards,
                        // and a preset here is a starting point rather than a mode. Hence
                        // "Start from". Empty until one is chosen, including after
                        // reopening the editor, because the plugin's state holds
                        // parameter values and not where they came from.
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
                                        preset.apply(p, setter);
                                        *last_preset = Some(i);
                                    }
                                }
                            });
                    });
                    ui.separator();

                    egui::ScrollArea::both().show(ui, |ui| {
                        ui.horizontal_top(|ui| {
                            column(ui, |ui| {
                                section(ui, "Delay", |ui| {
                                    dropdown(ui, "Range", &p.range, setter);
                                    row(ui, "Time L", &p.delay_time_l, setter);
                                    row(ui, "Time R", &p.delay_time_r, setter);
                                    row(ui, "Offset L", &p.delay_offset_l, setter);
                                    row(ui, "Offset R", &p.delay_offset_r, setter);
                                    toggle(ui, "Link R to L", &p.delay_link, setter);
                                    toggle(ui, "Tempo Sync", &p.delay_sync, setter);
                                    // Sliders, not segmented buttons: thirteen
                                    // note lengths wrap to five rows each as
                                    // buttons, and they are an ordered scale
                                    // anyway, which a slider reads as.
                                    dropdown(ui, "Div L", &p.delay_div_l, setter);
                                    dropdown(ui, "Div R", &p.delay_div_r, setter);
                                    row(ui, "Feedback", &p.delay_feedback, setter);
                                    row(ui, "Feedback R", &p.delay_feedback_r, setter);
                                    toggle(ui, "Feedback Link", &p.delay_fb_link, setter);
                                    row(ui, "Delay Input", &p.delay_input_focus, setter);
                                    row(ui, "Cross-feed", &p.delay_crossfeed, setter);
                                    row(ui, "Damping", &p.delay_damping, setter);
                                    row(ui, "Character", &p.delay_character, setter);
                                    dropdown(ui, "Flavour", &p.delay_flavour, setter);
                                    toggle(ui, "Char In Loop", &p.delay_char_in_loop, setter);
                                    row(ui, "Level", &p.delay_level, setter);
                                    row(ui, "Send to Late", &p.delay_send, setter);
                                });
                            });

                            ui.separator();

                            column(ui, |ui| {
                                section(ui, "Late (reverb)", |ui| {
                                    toggle(ui, "Freeze", &p.late_freeze, setter);
                                    row(ui, "Density", &p.late_density, setter);
                                    row(ui, "Decay (T60)", &p.late_decay, setter);
                                    row(ui, "Size", &p.late_size, setter);
                                    row(ui, "Width", &p.late_width, setter);
                                    row(ui, "Pre-delay", &p.late_predelay, setter);
                                    row(ui, "Tone", &p.late_tone, setter);
                                    row(ui, "Level", &p.late_level, setter);
                                });
                                section(ui, "Structure", |ui| {
                                    dropdown(ui, "Lines (Max)", &p.late_lines, setter);
                                    dropdown(ui, "Mix Topology", &p.late_topology, setter);
                                    row(ui, "Input Focus", &p.late_input_focus, setter);
                                    row(ui, "Ring Amount", &p.late_ring_amount, setter);
                                    row(ui, "Ring Separation", &p.late_group_separation, setter);
                                });
                                section(ui, "Gate", |ui| {
                                    dropdown(ui, "Position", &p.gate_position, setter);
                                    row(ui, "Threshold", &p.gate_threshold, setter);
                                    row(ui, "Range", &p.gate_range, setter);
                                    row(ui, "Ratio", &p.gate_ratio, setter);
                                    row(ui, "Attack", &p.gate_attack, setter);
                                    row(ui, "Hold", &p.gate_hold, setter);
                                    row(ui, "Release", &p.gate_release, setter);
                                });
                            });

                            ui.separator();

                            column(ui, |ui| {
                                section(ui, "Modulation", |ui| {
                                    row(ui, "Delay Depth", &p.mod_depth, setter);
                                    row(ui, "Delay Rate", &p.mod_rate, setter);
                                    choice(ui, "Shape", &p.mod_shape, setter);
                                    row(ui, "Stereo Phase", &p.mod_stereo_phase, setter);
                                    row(ui, "Reverb Depth", &p.late_mod_depth, setter);
                                    row(ui, "Reverb Rate", &p.late_mod_rate, setter);
                                    row(ui, "Matrix Depth", &p.late_matrix_depth, setter);
                                    row(ui, "Matrix Rate", &p.late_matrix_rate, setter);
                                });
                                section(ui, "Channels", |ui| {
                                    dropdown(ui, "Mode", &p.channel_mode, setter);
                                });
                                section(ui, "Tone (post)", |ui| {
                                    row(ui, "Micropitch", &p.micropitch_cents, setter);
                                    row(ui, "Micro Mix", &p.micropitch_mix, setter);
                                    row(ui, "High-pass", &p.post_highpass, setter);
                                    row(ui, "Low-pass", &p.post_lowpass, setter);
                                });
                                section(ui, "Output", |ui| {
                                    row(ui, "Mix", &p.mix, setter);
                                    row(ui, "Out Gain", &p.output_gain, setter);
                                });
                                section(ui, "Notes", |ui| {
                                    let note = |ui: &mut egui::Ui, text: &str| {
                                        ui.label(secondary(ui, text));
                                        ui.add_space(8.0);
                                    };
                                    note(
                                        ui,
                                        "Hover any control to read what it does. \
                                         Double-click or Ctrl+click a slider to reset \
                                         it, Shift+drag for fine adjustment, or click \
                                         the value to type one.",
                                    );
                                });
                            });
                        });
                    });

                    ui.separator();
                    region_map(ui, p);
                });
        }
    }
}

/// Where you are in the region space, as a picture (the M4 item).
///
/// # Why the notation was not enough
///
/// `regions::notate` can describe any point in words, but outside every landmark it
/// projects onto the two nearest centres and reports progress between them. That form
/// cannot say "outside the volume those two span" — it reads the same whether you are on
/// the line between Room and Hall or a long way off it in a third direction.
///
/// # The projection is a lie, so the colour tells the truth
///
/// The space has three axes — density, size in octaves, damping in octaves — and a map
/// has two. Dropping damping onto a side strip means a point can sit inside a region's
/// **ellipse** while being nowhere near the region, because it is outside in the axis the
/// main panel does not show.
///
/// Rather than pretend otherwise, membership is decided by the real three-axis distance
/// and used to colour the outline: a filled region is one you are actually inside, an
/// outlined one is not, however close the ellipse looks. The picture can mislead about
/// position; it cannot mislead about membership.
fn region_map(ui: &mut egui::Ui, p: &ReverbLabParams) {
    use reverb_core::regions::{self, Coord, REGIONS};

    let at = Coord {
        density: p.late_density.value(),
        size: p.late_size.value(),
        damping_hz: reverb_core::Tone::new(p.late_tone.value()).damping_hz(),
    };

    // Bounds from the landmarks themselves, padded, so adding a region cannot put it off
    // the edge of its own map.
    let (mut y_lo, mut y_hi) = (f32::INFINITY, f32::NEG_INFINITY);
    let (mut d_lo, mut d_hi) = (f32::INFINITY, f32::NEG_INFINITY);
    for r in REGIONS {
        let (s, d) = (r.centre.size.log2(), r.centre.damping_hz.log2());
        y_lo = y_lo.min(s - r.extent.size_oct);
        y_hi = y_hi.max(s + r.extent.size_oct);
        d_lo = d_lo.min(d - r.extent.damping_oct);
        d_hi = d_hi.max(d + r.extent.damping_oct);
    }
    let pad = 0.35;
    y_lo -= pad;
    y_hi += pad;
    d_lo -= pad;
    d_hi += pad;

    let strip_width = 54.0;
    let height = 112.0;
    let (rect, _) = ui.allocate_exact_size(
        egui::Vec2::new(ui.available_width().max(360.0), height),
        egui::Sense::hover(),
    );
    let painter = ui.painter_at(rect);
    let vis = ui.visuals();
    let faint = vis.weak_text_color();
    let strong = vis.strong_text_color();

    let main = egui::Rect::from_min_max(
        rect.min,
        egui::pos2(rect.max.x - strip_width - 10.0, rect.max.y),
    );
    let strip =
        egui::Rect::from_min_max(egui::pos2(rect.max.x - strip_width, rect.min.y), rect.max);
    for r in [main, strip] {
        painter.rect_stroke(
            r,
            2.0,
            egui::Stroke::new(1.0, faint.gamma_multiply(0.5)),
            egui::StrokeKind::Inside,
        );
    }

    let to_main = |density: f32, size_oct: f32| {
        egui::pos2(
            main.min.x + density.clamp(-0.1, 1.1) * main.width(),
            main.max.y - ((size_oct - y_lo) / (y_hi - y_lo)).clamp(-0.1, 1.1) * main.height(),
        )
    };
    let to_strip = |damping_oct: f32| {
        strip.max.y - ((damping_oct - d_lo) / (d_hi - d_lo)).clamp(-0.1, 1.1) * strip.height()
    };

    let inside: Vec<(&regions::Region, f32)> =
        REGIONS.iter().map(|r| (r, r.distance(at))).collect();

    for (r, dist) in &inside {
        let c = to_main(r.centre.density, r.centre.size.log2());
        let rx = r.extent.density * main.width();
        let ry = r.extent.size_oct / (y_hi - y_lo) * main.height();
        let pts: Vec<egui::Pos2> = (0..40)
            .map(|i| {
                let a = std::f32::consts::TAU * i as f32 / 40.0;
                egui::pos2(c.x + rx * a.cos(), c.y + ry * a.sin())
            })
            .collect();
        // Membership is the real three-axis distance, not whether the ellipse contains
        // the marker. See the note on the projection above.
        let here = *dist <= 1.0;
        if here {
            painter.add(egui::Shape::convex_polygon(
                pts.clone(),
                strong.gamma_multiply(0.14),
                egui::Stroke::new(1.3, strong),
            ));
        } else {
            painter.add(egui::Shape::closed_line(
                pts,
                egui::Stroke::new(1.0, faint.gamma_multiply(0.55)),
            ));
        }
        painter.text(
            egui::pos2(c.x, c.y),
            egui::Align2::CENTER_CENTER,
            r.name,
            egui::FontId::proportional(10.5),
            if here { strong } else { faint },
        );
        // Each region's damping band on the side strip, so the dropped axis is visible
        // rather than merely absent.
        let d = r.centre.damping_hz.log2();
        let (top, bot) = (
            to_strip(d + r.extent.damping_oct),
            to_strip(d - r.extent.damping_oct),
        );
        painter.rect_filled(
            egui::Rect::from_min_max(
                egui::pos2(strip.min.x + 3.0, top),
                egui::pos2(strip.max.x - 3.0, bot),
            ),
            1.0,
            if here {
                strong.gamma_multiply(0.18)
            } else {
                faint.gamma_multiply(0.07)
            },
        );
    }

    let marker = to_main(at.density, at.size.log2());
    let accent = vis.selection.bg_fill;
    painter.line_segment(
        [
            egui::pos2(main.min.x, marker.y),
            egui::pos2(main.max.x, marker.y),
        ],
        egui::Stroke::new(0.6, accent.gamma_multiply(0.45)),
    );
    painter.line_segment(
        [
            egui::pos2(marker.x, main.min.y),
            egui::pos2(marker.x, main.max.y),
        ],
        egui::Stroke::new(0.6, accent.gamma_multiply(0.45)),
    );
    painter.circle_filled(marker, 4.0, accent);
    painter.circle_stroke(marker, 4.0, egui::Stroke::new(1.0, strong));

    let my = to_strip(at.damping_hz.log2());
    painter.line_segment(
        [egui::pos2(strip.min.x, my), egui::pos2(strip.max.x, my)],
        egui::Stroke::new(1.5, accent),
    );

    painter.text(
        egui::pos2(main.min.x + 4.0, main.max.y - 2.0),
        egui::Align2::LEFT_BOTTOM,
        "density \u{2192}",
        egui::FontId::proportional(10.5),
        faint,
    );
    painter.text(
        egui::pos2(main.min.x + 4.0, main.min.y + 2.0),
        egui::Align2::LEFT_TOP,
        "\u{2191} size",
        egui::FontId::proportional(10.5),
        faint,
    );
    painter.text(
        egui::pos2(strip.center().x, strip.min.y + 2.0),
        egui::Align2::CENTER_TOP,
        "damping",
        egui::FontId::proportional(10.5),
        faint,
    );

    ui.horizontal(|ui| {
        ui.label(
            egui::RichText::new(regions::notate(at))
                .size(SECONDARY_SIZE)
                .strong(),
        );
        let (near, dist) = regions::nearest(at);
        if dist > 1.0 {
            ui.label(
                egui::RichText::new(format!(
                    "— outside every landmark, {dist:.2} of the way out from {}",
                    near.name
                ))
                .size(SECONDARY_SIZE),
            );
        }
    });
}
/// Explanatory text at a size and contrast that can actually be read. See SECONDARY_SIZE.
fn secondary(ui: &egui::Ui, text: &str) -> egui::RichText {
    egui::RichText::new(text)
        .size(SECONDARY_SIZE)
        .color(ui.visuals().text_color())
}

/// Build the editor.
///
/// `create_egui_editor` returns a concrete `EguiEditor<A>` now rather than a boxed trait
/// object, which is why `Plugin::Editor` exists as an associated type.
pub fn create(params: Arc<ReverbLabParams>) -> Option<EguiEditor<ReverbLabApp>> {
    create_egui_editor(
        params.editor_state.clone(),
        // The adapter no longer repaints every frame on its own. This is how a repaint is
        // asked for, and host-side parameter changes arrive through the poll timer, so an
        // idle editor is no longer burning a core redrawing an unchanged window.
        RepaintNotifier::new(),
        // Resizability has to be asked for now. The adapter defaults to
        // `ResizeHint::NON_RESIZABLE` to match the old fixed-size behaviour, which was
        // carried over unexamined during the nice-plug migration and left the window
        // unresizable — so a default size that is slightly wrong becomes a default size
        // nobody can correct. The `ResizableWindow` in `ui` only lays the contents out;
        // it is this hint that tells the host it may drag the frame.
        EguiNiceSettings::default().with_resize_hint(
            nice_plug::prelude::ResizeHint::resizable()
                .with_min_logical_size(LogicalSize::new(560.0, 400.0)),
        ),
        ReverbLabApp {
            params,
            presets: presets::all(),
            last_preset: None,
            gui: None,
        },
    )
}

/// Attach a parameter's explanation to a whole control row (the R14 item).
///
/// On the row rather than on the label, so hovering the control explains it too — the
/// label is the smaller target and not the one the hand is already heading for.
///
/// Silent when a parameter has no entry. The test that would otherwise belong here lives
/// beside the table in `help`, where it can see every parameter the host knows about
/// rather than only the ones some call site happened to reach.
fn explain(response: egui::Response, name: &str) {
    if let Some(text) = crate::help::help(name) {
        response.on_hover_text(text);
    }
}
