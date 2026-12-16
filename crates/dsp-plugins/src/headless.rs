//! Drawing the editor without a host, a window, or a GPU.
//!
//! Nothing in this project could render a glyph, so every layout change was checked by
//! arithmetic and by eye in a DAW — and the tofu-box bug in ADR-0021 is what that cost: a
//! correct layout with no text in it, found by dogfooding because no test could see it.
//! This module closes that gap. [`frame()`] runs one real frame of the real layout against a
//! bare [`egui::Context`], which is enough to ask what the editor would draw and whether
//! the font it needs is actually there.
//!
//! Two obstructions had to go, and neither was in the layout itself:
//!
//! * `NiceEguiApp::ui` is handed a `baseview::Frame`, which wraps a live window and cannot
//!   be constructed off one. The layout ignores it, so `editor::layout` now takes only
//!   what it uses and `ui` is the thin wrapper that supplies it.
//! * Every control needs a `ParamSetter` to report its gesture, and a setter comes from a
//!   `GuiContext`, which the framework builds from the host. `GuiContext::new` is public
//!   and `GuiContextInner` is an ordinary trait, so [`OfflineGui`] stands in for the host
//!   and counts the gestures instead of forwarding them.
//!
//! Not a mock of the editor: the layout that runs here is the one that ships, down to the
//! widget. What is stubbed is the host on the other side of it.

use crate::{editor, presets, raster, LabParams};
use nice_plug::context::gui::{GuiContext, GuiContextInner};
use nice_plug::context::PluginApi;
use nice_plug::params::internals::ParamPtr;
use nice_plug::plugin::PluginState;
use nice_plug::prelude::Params;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

/// A `GuiContext` with no host behind it.
///
/// Parameter gestures are counted rather than applied. Counting is not decoration: a
/// control that never calls `begin_set_parameter` is invisible to host automation, which
/// is a real bug this project has already had, and the count is how a test can see that
/// the gesture calls exist at all without a host to receive them.
#[derive(Default)]
pub struct OfflineGui {
    pub begins: AtomicUsize,
    pub sets: AtomicUsize,
    pub ends: AtomicUsize,
}

impl GuiContextInner for OfflineGui {
    fn plugin_api(&self) -> PluginApi {
        // Standalone is the honest answer: there is no host of any kind here.
        PluginApi::Standalone
    }

    unsafe fn raw_begin_set_parameter(&self, _param: ParamPtr) {
        self.begins.fetch_add(1, Ordering::Relaxed);
    }

    unsafe fn raw_set_parameter_normalized(&self, _param: ParamPtr, _normalized: f32) {
        self.sets.fetch_add(1, Ordering::Relaxed);
    }

    unsafe fn raw_end_set_parameter(&self, _param: ParamPtr) {
        self.ends.fetch_add(1, Ordering::Relaxed);
    }

    fn get_state(&self) -> PluginState {
        PluginState {
            version: env!("CARGO_PKG_VERSION").to_string(),
            params: Default::default(),
            fields: Default::default(),
        }
    }

    fn set_state(&self, _state: PluginState) {}

    fn request_restart(&self) {}
}

/// One frame of the editor, laid out and tessellated.
///
/// Returns the context alongside the output, because the font atlas and the glyph tables
/// live in the context and both callers need them: the renderer to find the texture, the
/// test to ask which characters resolved.
///
pub fn frame(
    params: &LabParams,
    size: (f32, f32),
) -> (egui::Context, egui::FullOutput, egui::Vec2) {
    let presets = presets::all();
    let mut last_preset = None;

    // The columns' measured extent, which is what `the_layout_fits_the_artwork` asks
    // about. A cell because the closure runs twice and the second pass is the answer.
    let content = std::cell::Cell::new(egui::Vec2::ZERO);

    let (ctx, output, _) = frame_with(size, |ui, setter| {
        content.set(editor::layout(
            ui,
            params,
            &presets,
            &mut last_preset,
            &mut editor::UserBank::detached(),
            setter,
        ));
    });
    (ctx, output, content.get())
}

/// One frame of any panel, laid out and tessellated.
///
/// The Lab's panel is not the only one any more: ADR-0053 splits the plugin into front ends
/// with panels of their own, and a panel no test can draw is exactly the gap this module was
/// written to close. So the two-pass dance lives here once and every panel runs through it.
///
/// `draw` is `FnMut` because it runs twice and may carry state between the passes — the
/// Lab's does, which is how its background and preset selection survive the first pass.
pub fn frame_with(
    size: (f32, f32),
    mut draw: impl FnMut(&mut egui::Ui, &nice_plug::prelude::ParamSetter),
) -> (egui::Context, egui::FullOutput, egui::Vec2) {
    let ctx = egui::Context::default();
    let gui = GuiContext::new(Arc::new(OfflineGui::default()));

    let input = || egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(size.0, size.1),
        )),
        ..Default::default()
    };

    // What the panel actually took, which is the only way to ask whether it fits the
    // window it asks for. Measured on every pass; the second is the answer.
    let content = std::cell::Cell::new(egui::Vec2::ZERO);

    let mut run = || {
        ctx.run_ui(input(), |ui| {
            let setter = gui.param_setter();
            draw(ui, &setter);
            content.set(ui.min_rect().size());
        })
    };

    // The frame runs twice, and both outputs matter. egui is a two-pass layout for
    // anything that sizes itself from its contents, and `ResizableWindow` does, so one
    // pass returns a window still settling — a picture with the columns in the wrong
    // places. The font atlas, meanwhile, arrives as a texture delta on the *first* pass
    // and is not repeated on the second, so the two deltas are merged rather than the
    // first discarded. epaint panics on a dropped unapplied delta, which is how a
    // thrown-away first pass announces itself instead of silently losing the atlas.
    let first = run();
    let mut output = run();
    let mut textures = first.textures_delta;
    textures.append(output.textures_delta);
    output.textures_delta = textures;
    (ctx, output, content.get())
}

/// The editor as a PNG, at `size` in points, one pixel per point.
///
/// This is `cargo xtask render`'s whole job, and the reason it is here rather than in
/// `xtask`: the frame has to be produced where egui and the editor are, so it leaves here
/// as bytes a build tool can write to a file without knowing anything about either.
///
/// `size` is settable rather than fixed at the window's own, because the editor is
/// resizable and what it does at another size is the question a picture answers best.
pub fn render_png(params: &LabParams, size: (u32, u32)) -> Result<(u32, u32, Vec<u8>), String> {
    let (width, height) = size;
    let (ctx, output, _) = frame(params, (width as f32, height as f32));
    let primitives = ctx.tessellate(output.shapes, output.pixels_per_point);
    let rgba = raster::rasterise(width, height, &primitives, &output.textures_delta);

    // The delta has been consumed into the picture, so say so: epaint panics on a dropped
    // delta it believes was never applied, and that is a real guard worth not defeating
    // by holding the frame open.
    let mut textures = output.textures_delta;
    textures.clear();

    let png = raster::encode_png(width, height, &rgba).map_err(|e| e.to_string())?;
    Ok((width, height, png))
}

/// The panels that are not views of the Lab.
///
/// ADR-0053 splits the plugin into front ends, and three of them have panels of their own
/// rather than being reachable through [`crate::Application`]. Until this existed, `cargo
/// xtask render` iterated `Application::ALL` and so could only ever draw the Lab's columns:
/// the Delay, Tremolo and Micropitch panels had never been drawn by anything, which is the
/// same gap ADR-0021 is about, reopened by the split.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FrontEnd {
    Delay,
    Reverb,
    Tremolo,
    Micropitch,
    Mega,
    Mono,
    Multitap,
    Modulation,
    Phaser,
    Spring,
    Flutter,
    Ring,
}

impl FrontEnd {
    pub const ALL: [FrontEnd; 12] = [
        FrontEnd::Delay,
        FrontEnd::Reverb,
        FrontEnd::Tremolo,
        FrontEnd::Micropitch,
        FrontEnd::Mega,
        FrontEnd::Mono,
        FrontEnd::Multitap,
        FrontEnd::Modulation,
        FrontEnd::Phaser,
        FrontEnd::Spring,
        FrontEnd::Flutter,
        FrontEnd::Ring,
    ];

    /// What to type on the command line, and what the test calls it when it fails.
    pub fn label(self) -> &'static str {
        match self {
            FrontEnd::Delay => "delay",
            FrontEnd::Reverb => "reverb",
            FrontEnd::Tremolo => "tremolo",
            FrontEnd::Micropitch => "micropitch",
            FrontEnd::Mega => "mega",
            FrontEnd::Mono => "mono",
            FrontEnd::Multitap => "multitap",
            FrontEnd::Modulation => "modulation",
            FrontEnd::Phaser => "phaser",
            FrontEnd::Spring => "spring",
            FrontEnd::Flutter => "flutter",
            FrontEnd::Ring => "ring",
        }
    }

    /// The size its own window opens at.
    pub fn default_size(self) -> (u32, u32) {
        self.measured_size()
    }

    /// The smallest this front end may be dragged to.
    ///
    /// One number per front end, reported here so a test can hold it against the size the
    /// panel actually opens at. It used to be two — a `MIN_SIZE` for the layout and a
    /// separate figure written into `with_min_logical_size` for the host — and three front
    /// ends drifted into declaring a minimum *larger* than the window they open at.
    pub fn min_size(self) -> (u32, u32) {
        let v = match self {
            FrontEnd::Delay => crate::front::delay::MIN_SIZE,
            FrontEnd::Reverb => crate::front::reverb::MIN_SIZE,
            FrontEnd::Tremolo => crate::front::tremolo::MIN_SIZE,
            FrontEnd::Micropitch => crate::front::micropitch::MIN_SIZE,
            FrontEnd::Mega => crate::front::mega::MIN_SIZE,
            FrontEnd::Mono => crate::front::mono::MIN_SIZE,
            FrontEnd::Multitap => crate::front::multitap::MIN_SIZE,
            FrontEnd::Modulation => crate::front::modulation::MIN_SIZE,
            FrontEnd::Phaser => crate::front::phaser::MIN_SIZE,
            FrontEnd::Spring => crate::front::spring::MIN_SIZE,
            FrontEnd::Flutter => crate::front::flutter::MIN_SIZE,
            FrontEnd::Ring => crate::front::ring::MIN_SIZE,
        };
        (v.x as u32, v.y as u32)
    }

    /// The editor state this front end opens with, as its own module builds it.
    ///
    /// Read rather than assumed, so `every_front_end_opens_at_the_size_its_layout_asks_for`
    /// sees what the plugin will actually be given.
    pub fn editor_state(self) -> std::sync::Arc<nice_plug_egui::EguiEditorState> {
        match self {
            FrontEnd::Delay => crate::front::delay::default_state(),
            FrontEnd::Reverb => crate::front::reverb::default_state(),
            FrontEnd::Tremolo => crate::front::tremolo::default_state(),
            FrontEnd::Micropitch => crate::front::micropitch::default_state(),
            FrontEnd::Mega => crate::front::mega::default_state(),
            FrontEnd::Mono => crate::front::mono::default_state(),
            FrontEnd::Multitap => crate::front::multitap::default_state(),
            FrontEnd::Modulation => crate::front::modulation::default_state(),
            FrontEnd::Phaser => crate::front::phaser::default_state(),
            FrontEnd::Spring => crate::front::spring::default_state(),
            FrontEnd::Flutter => crate::front::flutter::default_state(),
            FrontEnd::Ring => crate::front::ring::default_state(),
        }
    }

    /// The window this front end needs, computed by laying its panel out and measuring it.
    ///
    /// Not a written-down number, and not arithmetic over row counts the way the Lab sizes
    /// itself. The Lab can count: it turned its multi-row selectors into drop-downs, so
    /// "every multi-row selector is one row" holds and a column is a sum. These panels keep
    /// theirs as wrapped grids of `selectable_label`, and those wrap on the width of each
    /// variant's *text* — thirteen note divisions come to five rows, six topologies to
    /// four, and no constant in this crate knows that. It is the same thing the Lab's own
    /// `PANEL_WIDTH` gives up on, in the same words: measured rather than added up.
    ///
    /// So the layout is the source and the number is derived from it, which is what a model
    /// would have been for. Laid out once per process behind a `OnceLock`, with the ground
    /// skipped, and rounded up so a window is never a fraction of a point short.
    pub fn measured_size(self) -> (u32, u32) {
        // Length taken from `ALL` rather than written down, because a sixth front end
        // once found this array still holding five and the panic it gave said nothing
        // about which list was short.
        static MEASURED: [std::sync::OnceLock<(u32, u32)>; FrontEnd::ALL.len()] =
            [const { std::sync::OnceLock::new() }; FrontEnd::ALL.len()];
        *MEASURED[self as usize].get_or_init(|| self.measure())
    }

    fn measure(self) -> (u32, u32) {
        // Room enough that nothing wraps for want of space: a panel laid out in a window
        // too small reports the size it was squeezed into, not the one it wants. The
        // columns and the selectors both bound their own width, so more room than they
        // ask for changes nothing.
        const ROOM: (f32, f32) = (4000.0, 4000.0);

        let (_, out, content) = editor::while_measuring(|| self.frame(ROOM));
        let mut textures = out.textures_delta;
        textures.clear();

        (content.x.ceil() as u32, content.y.ceil() as u32)
    }

    /// One frame of this front end's panel.
    ///
    /// The panel that ships, chrome and all: each `panel` function is what its `ui` calls,
    /// and each one opens with `editor::chrome`, so the ground and the frame are in the
    /// picture rather than only in the plugin.
    ///
    /// The third value is what the panel came to, which is no longer what `frame_with`
    /// measures: `chrome` puts a `ResizableWindow` in the way, and that is a `CentralPanel`
    /// which fills its rect, so the outer `ui` now reports the window and not the contents.
    /// `chrome` returns the honest figure and the panels pass it back.
    pub fn frame(self, size: (f32, f32)) -> (egui::Context, egui::FullOutput, egui::Vec2) {
        let content = std::cell::Cell::new(egui::Vec2::ZERO);

        let (ctx, output, _) = match self {
            FrontEnd::Delay => {
                let params = crate::front::delay::DelayParams::default();
                frame_with(size, |ui, setter| {
                    content.set(crate::front::delay::panel(
                        ui,
                        &params,
                        setter,
                        &mut None,
                        &mut crate::editor::UserBank::detached(),
                    ));
                })
            }
            FrontEnd::Reverb => {
                let params = crate::front::reverb::ReverbParams::default();
                let presets: Vec<_> = presets::all()
                    .into_iter()
                    .filter(|preset| preset.family == dsp_core::Family::Reverb)
                    .collect();
                frame_with(size, |ui, setter| {
                    content.set(crate::front::reverb::panel(
                        ui,
                        &params,
                        &presets,
                        setter,
                        &mut None,
                        &mut crate::editor::UserBank::detached(),
                    ));
                })
            }
            FrontEnd::Tremolo => {
                let params = crate::front::tremolo::TremoloParams::default();
                frame_with(size, |ui, setter| {
                    content.set(crate::front::tremolo::panel(
                        ui,
                        &params,
                        setter,
                        &mut None,
                        &mut crate::editor::UserBank::detached(),
                    ));
                })
            }
            FrontEnd::Micropitch => {
                let params = crate::front::micropitch::MicropitchParams::default();
                frame_with(size, |ui, setter| {
                    content.set(crate::front::micropitch::panel(
                        ui,
                        &params,
                        setter,
                        &mut None,
                        &mut crate::editor::UserBank::detached(),
                    ));
                })
            }
            FrontEnd::Mega => {
                let params = crate::front::mega::MegaParams::default();
                frame_with(size, |ui, setter| {
                    content.set(crate::front::mega::panel(
                        ui,
                        &params,
                        setter,
                        &mut None,
                        &mut crate::editor::UserBank::detached(),
                    ))
                })
            }
            FrontEnd::Mono => {
                let params = crate::front::mono::MonoParams::default();
                frame_with(size, |ui, setter| {
                    content.set(crate::front::mono::panel(
                        ui,
                        &params,
                        setter,
                        &mut None,
                        &mut crate::editor::UserBank::detached(),
                    ))
                })
            }
            FrontEnd::Multitap => {
                let params = crate::front::multitap::MultitapParams::default();
                frame_with(size, |ui, setter| {
                    content.set(crate::front::multitap::panel(
                        ui,
                        &params,
                        setter,
                        &mut None,
                        &mut crate::editor::UserBank::detached(),
                    ));
                })
            }
            FrontEnd::Modulation => {
                let params = crate::front::modulation::ModulationParams::default();
                frame_with(size, |ui, setter| {
                    content.set(crate::front::modulation::panel(
                        ui,
                        &params,
                        setter,
                        &mut None,
                        &mut crate::editor::UserBank::detached(),
                    ));
                })
            }
            FrontEnd::Phaser => {
                let params = crate::front::phaser::PhaserParams::default();
                frame_with(size, |ui, setter| {
                    content.set(crate::front::phaser::panel(
                        ui,
                        &params,
                        setter,
                        &mut None,
                        &mut crate::editor::UserBank::detached(),
                    ));
                })
            }
            FrontEnd::Spring => {
                let params = crate::front::spring::SpringParams::default();
                frame_with(size, |ui, setter| {
                    content.set(crate::front::spring::panel(
                        ui,
                        &params,
                        setter,
                        &mut None,
                        &mut crate::editor::UserBank::detached(),
                    ));
                })
            }
            FrontEnd::Flutter => {
                let params = crate::front::flutter::FlutterParams::default();
                frame_with(size, |ui, setter| {
                    content.set(crate::front::flutter::panel(
                        ui,
                        &params,
                        setter,
                        &mut None,
                        &mut crate::editor::UserBank::detached(),
                    ));
                })
            }
            FrontEnd::Ring => {
                let params = crate::front::ring::RingParams::default();
                frame_with(size, |ui, setter| {
                    content.set(crate::front::ring::panel(
                        ui,
                        &params,
                        setter,
                        &mut None,
                        &mut crate::editor::UserBank::detached(),
                    ));
                })
            }
        };

        (ctx, output, content.get())
    }

    /// This front end's panel as a PNG, at `size` in points, one pixel per point.
    pub fn render_png(self, size: (u32, u32)) -> Result<(u32, u32, Vec<u8>), String> {
        let (width, height) = size;
        let (ctx, output, _) = self.frame((width as f32, height as f32));
        let primitives = ctx.tessellate(output.shapes, output.pixels_per_point);
        let rgba = raster::rasterise(width, height, &primitives, &output.textures_delta);

        // The delta has been consumed into the picture, so say so: epaint panics on a
        // dropped delta it believes was never applied.
        let mut textures = output.textures_delta;
        textures.clear();

        let png = raster::encode_png(width, height, &rgba).map_err(|e| e.to_string())?;
        Ok((width, height, png))
    }

    /// Every string this front end's panel can draw, harvested the same way the Lab's is:
    /// from its parameters and from the string literals in its own source.
    pub fn drawable_text(self) -> Vec<String> {
        let mut out = Vec::new();
        match self {
            FrontEnd::Delay => {
                out.extend(param_text(&crate::front::delay::DelayParams::default()));
                out.extend(literals(include_str!("front/delay/mod.rs")));
                out.extend(literals(include_str!("front/delay/presets.rs")));
                for preset in crate::front::delay::PRESETS {
                    out.push(preset.name.to_string());
                    out.push(preset.note.to_string());
                }
            }
            FrontEnd::Reverb => {
                let params = crate::front::reverb::ReverbParams::default();
                out.extend(param_text(&params));
                out.extend(literals(include_str!("front/reverb/mod.rs")));
                for preset in presets::all() {
                    if preset.family == dsp_core::Family::Reverb {
                        out.push(preset.name.to_string());
                        out.push(preset.note.to_string());
                    }
                }
            }
            FrontEnd::Tremolo => {
                out.extend(param_text(&crate::front::tremolo::TremoloParams::default()));
                out.extend(literals(include_str!("front/tremolo/mod.rs")));
                out.extend(literals(include_str!("front/tremolo/cycle.rs")));
                out.extend(literals(include_str!("front/tremolo/presets.rs")));
                for preset in crate::front::tremolo::PRESETS {
                    out.push(preset.name.to_string());
                    out.push(preset.note.to_string());
                }
            }
            FrontEnd::Micropitch => {
                out.extend(param_text(
                    &crate::front::micropitch::MicropitchParams::default(),
                ));
                out.extend(literals(include_str!("front/micropitch/mod.rs")));
                out.extend(literals(include_str!("front/micropitch/presets.rs")));
                out.extend(literals(include_str!("front/micropitch/voices.rs")));
            }
            FrontEnd::Mega => {
                out.extend(param_text(&crate::front::mega::MegaParams::default()));
                out.extend(literals(include_str!("front/mega/mod.rs")));
                out.extend(literals(include_str!("front/mega/presets.rs")));
                for preset in crate::front::mega::PRESETS {
                    out.push(preset.name.to_string());
                    out.push(preset.note.to_string());
                }
            }
            FrontEnd::Mono => {
                out.extend(param_text(&crate::front::mono::MonoParams::default()));
                out.extend(literals(include_str!("front/mono/mod.rs")));
                out.extend(literals(include_str!("front/mono/presets.rs")));
                for preset in crate::front::mono::PRESETS {
                    out.push(preset.name.to_string());
                    out.push(preset.note.to_string());
                }
            }
            FrontEnd::Multitap => {
                out.extend(param_text(
                    &crate::front::multitap::MultitapParams::default(),
                ));
                out.extend(literals(include_str!("front/multitap/mod.rs")));
                out.extend(literals(include_str!("front/multitap/presets.rs")));
                for preset in crate::front::multitap::PRESETS {
                    out.push(preset.name.to_string());
                    out.push(preset.note.to_string());
                }
            }
            FrontEnd::Modulation => {
                out.extend(param_text(
                    &crate::front::modulation::ModulationParams::default(),
                ));
                out.extend(literals(include_str!("front/modulation/mod.rs")));
                out.extend(literals(include_str!("front/modulation/sweep.rs")));
                out.extend(literals(include_str!("front/modulation/presets.rs")));
            }
            FrontEnd::Phaser => {
                out.extend(param_text(&crate::front::phaser::PhaserParams::default()));
                out.extend(literals(include_str!("front/phaser/mod.rs")));
                out.extend(literals(include_str!("front/phaser/notch.rs")));
                out.extend(literals(include_str!("front/phaser/presets.rs")));
            }
            FrontEnd::Spring => {
                out.extend(param_text(&crate::front::spring::SpringParams::default()));
                out.extend(literals(include_str!("front/spring/mod.rs")));
                out.extend(literals(include_str!("front/spring/presets.rs")));
            }
            FrontEnd::Flutter => {
                out.extend(param_text(&crate::front::flutter::FlutterParams::default()));
                out.extend(literals(include_str!("front/flutter/mod.rs")));
                out.extend(literals(include_str!("front/flutter/presets.rs")));
            }
            FrontEnd::Ring => {
                out.extend(param_text(&crate::front::ring::RingParams::default()));
                out.extend(literals(include_str!("front/ring/mod.rs")));
                out.extend(literals(include_str!("front/ring/presets.rs")));
            }
        }
        // Every panel is built from the same helpers, so their labels can reach any of
        // them regardless of whose source the control is written in.
        out.extend(literals(include_str!("editor/mod.rs")));
        out.extend(literals(include_str!("editor/knob.rs")));
        out.extend(literals(include_str!("editor/scope.rs")));
        out
    }
}

/// Every name, help string and formatted value a parameter set can put on screen.
fn param_text(params: &impl Params) -> Vec<String> {
    let mut out = Vec::new();
    for (_, ptr, _) in params.param_map() {
        // Safe: `params` outlives this function, which is the whole requirement.
        let name = unsafe { ptr.name() };
        out.push(name.to_string());
        if let Some(text) = crate::help::help(name) {
            out.push(text.to_string());
        }
        // Both ends of the range and the middle, since a formatter can introduce
        // characters the label never had: a unit, a sign, an exponent.
        for normalized in [0.0, 0.5, 1.0] {
            out.push(unsafe { ptr.normalized_value_to_string(normalized, true) });
        }
    }
    out
}

/// Every `"..."` literal in a source file.
///
/// Assembled rather than listed, because a hand-written list of labels is a list that
/// rots: it would be correct on the day it was written and silently incomplete after the
/// next control was added. Nothing enumerates the labels at run time, so the source is the
/// only honest enumeration.
fn literals(source: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut chars = source.char_indices().peekable();
    while let Some((_, c)) = chars.next() {
        if c != '"' {
            continue;
        }
        let mut text = String::new();
        let mut escaped = false;
        for (_, c) in chars.by_ref() {
            if escaped {
                escaped = false;
                continue;
            }
            match c {
                '\\' => escaped = true,
                '"' => break,
                _ => text.push(c),
            }
        }
        out.push(text);
    }
    out
}

/// Every string the editor can draw, gathered from the places it draws them from.
///
/// Assembled rather than listed, because a hand-written list of labels is a list that
/// rots: it would be correct on the day it was written and silently incomplete after the
/// next control was added. The literals come out of `editor.rs` itself, which is the same
/// trick the column-count test uses — nothing enumerates the labels at run time, so the
/// source is the only honest enumeration.
pub fn drawable_text(params: &LabParams) -> Vec<String> {
    let mut out = vec![
        // Not reachable from the parameters or the source scan: the window title is
        // passed to `ResizableWindow`, and the value column renders whatever a
        // parameter's formatter produces.
        crate::TITLE.to_string(),
    ];

    out.extend(param_text(params));

    for preset in presets::all() {
        out.push(preset.name.to_string());
        out.push(preset.note.to_string());
    }

    // Section headings, row labels and the notes paragraph, taken from the layout's own
    // source. Any `"..."` literal in it is something that can reach a label.
    out.extend(literals(include_str!("editor/mod.rs")));
    out.extend(literals(include_str!("editor/knob.rs")));
    out.extend(literals(include_str!("editor/scope.rs")));

    out
}

/// One widget in each state it has, side by side.
///
/// `cargo xtask render swatch`. A control whose appearance depends on another control's
/// value cannot be judged from a panel render, which shows one state per picture, and a
/// panel costs a rebuild of the front end that holds it. This draws the states together
/// and belongs to no plugin, so placing a switch inside a knob is a loop of seconds
/// rather than minutes (R48, which made the same argument for panels).
///
/// Add a row here when a shared widget grows a state worth looking at. Nothing reads this
/// but the eye, so it has no test beyond compiling.
pub fn render_swatch_png(size: (u32, u32)) -> Result<(u32, u32, Vec<u8>), String> {
    use crate::editor::{knob, knob_switched, knobs, section};
    use nice_plug::params::InternalParamMut;

    let free = crate::front::phaser::PhaserParams::default();
    let synced = crate::front::phaser::PhaserParams::default();
    // SAFETY: there is no host here and nothing is listening, which is the whole of what
    // the unsafety is about — a parameter moved without telling one.
    unsafe {
        synced.sync._internal_set_plain_value(true);
    }

    let (width, height) = size;
    let (ctx, output, _) = frame_with((width as f32, height as f32), |ui, setter| {
        ui.vertical(|ui| {
            section(ui, "knob_switched — off, on", None, |ui| {
                knobs(ui, |ui| {
                    knob_switched(ui, "Rate", &free.rate, &free.rate_div, &free.sync, setter);
                    knob_switched(
                        ui,
                        "Rate",
                        &synced.rate,
                        &synced.rate_div,
                        &synced.sync,
                        setter,
                    );
                });
            });
            section(ui, "knob — the same cell without one", None, |ui| {
                knobs(ui, |ui| {
                    knob(ui, "Rate", &free.rate, setter);
                    knob(ui, "Centre", &free.centre, setter);
                });
            });
        });
    });

    let primitives = ctx.tessellate(output.shapes, output.pixels_per_point);
    let rgba = raster::rasterise(width, height, &primitives, &output.textures_delta);
    let mut textures = output.textures_delta;
    textures.clear();
    raster::encode_png(width, height, &rgba)
        .map(|png| (width, height, png))
        .map_err(|e| e.to_string())
}
#[cfg(test)]
mod tests {
    use super::*;

    /// The editor can actually draw its text.
    ///
    /// This is the test ADR-0021 did not have. `default_fonts` is not a default feature of
    /// egui, nothing else in the graph turns it on, and without it the whole panel renders
    /// as tofu boxes — a correct layout with no text in it, which dogfooding found and no
    /// test could see.
    ///
    /// Vertex counts cannot see it either, and that is worth recording: without the fonts
    /// the frame has *more* vertices, not fewer, because a tofu box is a rectangle. Only
    /// glyph coverage distinguishes the two, so that is what this asks.
    #[test]
    fn every_character_the_editor_draws_has_a_glyph() {
        let params = LabParams::default();
        let size = crate::DEFAULT_EDITOR_SIZE;
        let (ctx, out, _) = frame(&params, (size.0 as f32, size.1 as f32));
        let mut textures = out.textures_delta;
        textures.clear();

        let text = drawable_text(&params);
        assert!(
            text.iter().any(|s| s.contains(crate::TITLE)),
            "the harvester found nothing, so this test proves nothing"
        );

        let font = egui::TextStyle::Body.resolve(&ctx.global_style());
        let mut missing: Vec<char> = Vec::new();
        ctx.fonts_mut(|fonts| {
            for s in &text {
                for c in s.chars() {
                    if c.is_control() || missing.contains(&c) {
                        continue;
                    }
                    if !fonts.has_glyph(&font, c) {
                        missing.push(c);
                    }
                }
            }
        });

        assert!(
            missing.is_empty(),
            "{} characters have no glyph: {:?}. If that is most of them, `default_fonts` \
             has come off the egui dependency again — see ADR-0021.",
            missing.len(),
            missing
        );
    }
    /// Nothing in the editor tessellates to a non-finite vertex.
    ///
    /// Written after a real one. `egui::Shape::line` takes a normal from each segment,
    /// and a polyline whose points are all identical has zero-length segments: the
    /// normals come out NaN and the shape rasterises as a filled square over the whole
    /// widget. Every knob sitting at its minimum drew as a black box, and nothing in the
    /// project could see it, because the layout was correct and the arithmetic was
    /// correct and the only symptom was in the pixels.
    #[test]
    fn no_shape_tessellates_to_a_non_finite_vertex() {
        let params = LabParams::default();
        let size = crate::DEFAULT_EDITOR_SIZE;
        let (ctx, out, _) = frame(&params, (size.0 as f32, size.1 as f32));
        let primitives = ctx.tessellate(out.shapes, out.pixels_per_point);
        let mut textures = out.textures_delta;
        textures.clear();

        let mut checked = 0usize;
        for clipped in &primitives {
            let egui::epaint::Primitive::Mesh(mesh) = &clipped.primitive else {
                continue;
            };
            for v in &mesh.vertices {
                checked += 1;
                assert!(
                    v.pos.x.is_finite() && v.pos.y.is_finite(),
                    "vertex at {:?} is not finite",
                    v.pos
                );
                assert!(v.uv.x.is_finite() && v.uv.y.is_finite());
            }
        }
        assert!(
            checked > 1000,
            "only {checked} vertices: the frame is near-empty"
        );
    }

    /// The render is a picture of something.
    ///
    /// Cheap to fool and still worth having: every way the rasteriser has broken so far
    /// produced a flat field, because that is what a dropped texture, an inverted edge
    /// test or an empty primitive list all look like. A smaller window than the editor
    /// opens at, because the cost is per pixel and the question is not about the size.
    #[test]
    fn the_render_is_not_a_blank_field() {
        let params = LabParams::default();
        let (width, height, png) = render_png(&params, (640, 480)).expect("the render failed");
        assert_eq!((width, height), (640, 480));

        let mut reader = png::Decoder::new(png.as_slice())
            .read_info()
            .expect("the output is not a PNG");
        let mut buf = vec![0; reader.output_buffer_size()];
        let info = reader
            .next_frame(&mut buf)
            .expect("the PNG will not decode");
        assert_eq!((info.width, info.height), (640, 480));

        // The bar was 1000 while the background was a photograph. It is generated now,
        // and two bits deep by design, so it contributes four colours instead of
        // thousands and the whole render came to 774. The claim has not changed — a
        // dropped texture or an empty primitive list gives one colour, or a handful —
        // so the bar is set well above that and well below what the UI alone draws.
        let distinct: std::collections::HashSet<&[u8]> =
            buf[..info.buffer_size()].chunks_exact(4).collect();
        assert!(
            distinct.len() > 400,
            "only {} distinct colours: the render is a flat field, not a picture",
            distinct.len()
        );
    }

    /// Every front end's panel can actually draw its text.
    ///
    /// The Lab's panel has been checked since R48; these three never had been. ADR-0053
    /// gave them panels of their own and `cargo xtask render` only walked
    /// `Application::ALL`, so nothing in the project had ever drawn them — the same shape
    /// of gap as ADR-0021, reopened by the split rather than by a dependency.
    #[test]
    fn every_character_every_front_end_draws_has_a_glyph() {
        for front_end in FrontEnd::ALL {
            let name = front_end.label();
            let size = front_end.default_size();
            let (ctx, out, _) = front_end.frame((size.0 as f32, size.1 as f32));
            let mut textures = out.textures_delta;
            textures.clear();

            let text = front_end.drawable_text();
            assert!(
                text.len() > 20,
                "{name}: the harvester found {} strings, so this proves nothing",
                text.len()
            );

            let font = egui::TextStyle::Body.resolve(&ctx.global_style());
            let mut missing: Vec<char> = Vec::new();
            ctx.fonts_mut(|fonts| {
                for s in &text {
                    for c in s.chars() {
                        if c.is_control() || missing.contains(&c) {
                            continue;
                        }
                        if !fonts.has_glyph(&font, c) {
                            missing.push(c);
                        }
                    }
                }
            });

            assert!(
                missing.is_empty(),
                "{name}: {} characters have no glyph: {:?}. If that is most of them, \
                 `default_fonts` has come off the egui dependency again — see ADR-0021.",
                missing.len(),
                missing
            );
        }
    }

    /// Every front end opens at the size its own layout asks for.
    ///
    /// The Mega did not. It imported `crate::editor::default_state`, which is the *Lab's*
    /// window — 1672 by 1080 against the 1192 by 1404 its own panel wants — so it opened
    /// wider than it needed and shorter, with the bottom of the tap grids cut off. Nothing
    /// caught it, because every other front end happened to write its own and the shared
    /// one is a perfectly good function with the wrong number in it.
    ///
    /// The editor state is read rather than the function named, so a front end that writes
    /// its own and then fills it from the wrong source fails this too.
    #[test]
    fn every_front_end_opens_at_the_size_its_layout_asks_for() {
        for front_end in FrontEnd::ALL {
            let state = front_end.editor_state();
            let want = front_end.measured_size();
            let got = state.logical_size();
            assert_eq!(
                (got.width.round() as u32, got.height.round() as u32),
                want,
                "{} opens at a window its panel did not ask for",
                front_end.label()
            );
        }
    }

    /// Nothing in any front end's panel tessellates to a non-finite vertex.
    ///
    /// The bug this guards is in a shared widget: `paint_knob` is what produced the NaN
    /// normals, and every one of these panels is built from it. A panel that was never
    /// tessellated could carry the next one of those without anything noticing.
    #[test]
    fn no_front_end_tessellates_to_a_non_finite_vertex() {
        for front_end in FrontEnd::ALL {
            let name = front_end.label();
            let size = front_end.default_size();
            let (ctx, out, _) = front_end.frame((size.0 as f32, size.1 as f32));
            let primitives = ctx.tessellate(out.shapes, out.pixels_per_point);
            let mut textures = out.textures_delta;
            textures.clear();

            let mut checked = 0usize;
            for clipped in &primitives {
                let egui::epaint::Primitive::Mesh(mesh) = &clipped.primitive else {
                    continue;
                };
                for v in &mesh.vertices {
                    checked += 1;
                    assert!(
                        v.pos.x.is_finite() && v.pos.y.is_finite(),
                        "{name}: vertex at {:?} is not finite",
                        v.pos
                    );
                    assert!(v.uv.x.is_finite() && v.uv.y.is_finite());
                }
            }
            // Lower than the Lab's bar of 1000, because Micropitch is three knobs and a
            // heading. Still far above what a panel that drew nothing would reach.
            assert!(
                checked > 200,
                "{name}: only {checked} vertices, so the panel is near-empty"
            );
        }
    }

    /// Every front end renders a picture of something.
    #[test]
    fn no_front_end_renders_a_blank_field() {
        for front_end in FrontEnd::ALL {
            let name = front_end.label();
            let (width, height, png) = front_end
                .render_png((640, 480))
                .unwrap_or_else(|e| panic!("{name}: the render failed: {e}"));
            assert_eq!((width, height), (640, 480));

            let mut reader = png::Decoder::new(png.as_slice())
                .read_info()
                .unwrap_or_else(|_| panic!("{name}: the output is not a PNG"));
            let mut buf = vec![0; reader.output_buffer_size()];
            let info = reader
                .next_frame(&mut buf)
                .unwrap_or_else(|_| panic!("{name}: the PNG will not decode"));

            // A far lower bar than the Lab's 400: these panels have no background
            // artwork behind them, so their colour count is what the widgets alone
            // produce. A dropped texture or an empty primitive list still gives a
            // handful, which is what this is set above.
            let distinct: std::collections::HashSet<&[u8]> =
                buf[..info.buffer_size()].chunks_exact(4).collect();
            assert!(
                distinct.len() > 40,
                "{name}: only {} distinct colours, so the render is a flat field",
                distinct.len()
            );
        }
    }

    /// Each computed window is a fixed point: the panel laid out *at* that size still
    /// comes to that size.
    ///
    /// Not the tautology it looks like. `measure` lays the panel out in four thousand
    /// points of room so that nothing wraps for want of space, and then the window is cut
    /// down to what the panel came to. If any part of the panel wraps differently in the
    /// smaller window — a selector that had room for four variants across taking five rows
    /// at the tighter width — the number is a measurement of a layout that no longer
    /// exists, and the shipped window would clip.
    ///
    /// This is what replaced the test that caught Tremolo's 420x260: that one compared a
    /// written-down number against the layout, and there is no written-down number left to
    /// be wrong. This asks the question that survived the change.
    #[test]
    fn every_computed_window_is_a_fixed_point() {
        let mut wrong = Vec::new();

        for front_end in FrontEnd::ALL {
            let name = front_end.label();
            let (w, h) = front_end.measured_size();

            // Sane before exact: a panel that measures nothing, or measures the room it
            // was given, is a broken measurement rather than a tight window.
            assert!(
                (100..3000).contains(&w) && (100..3000).contains(&h),
                "{name}: computed a {w}x{h} window, which is not a panel"
            );

            let (_, out, content) =
                editor::while_measuring(|| front_end.frame((w as f32, h as f32)));
            let mut textures = out.textures_delta;
            textures.clear();

            if content.x.ceil() as u32 > w || content.y.ceil() as u32 > h {
                wrong.push(format!(
                    "{name} computed {w}x{h} but lays out to {:.0}x{:.0} at that size",
                    content.x, content.y
                ));
            }
        }

        assert!(
            wrong.is_empty(),
            "these panels wrap differently in their own windows:\n  {}",
            wrong.join("\n  ")
        );
    }

    /// No front end declares a minimum larger than the window it opens at.
    ///
    /// The host is told both numbers: open at *this* size, and never go below *that* one.
    /// When the second exceeds the first the two instructions contradict, and what a host
    /// does with that is its own business rather than something this crate can rely on.
    ///
    /// Three front ends had drifted into it — micropitch opening 584 wide against a
    /// declared 620, modulation 886 against 900, spring 206 tall against 240 — because the
    /// layout minimum and the host minimum were two separate numbers written in two
    /// places. They are one number now, and this is what keeps them one: a panel that
    /// grows a row, or a minimum typed a little too generously, fails here.
    #[test]
    fn no_front_end_asks_for_a_minimum_bigger_than_it_opens_at() {
        for front in FrontEnd::ALL {
            let opens = front.measured_size();
            let min = front.min_size();
            assert!(
                opens.0 >= min.0 && opens.1 >= min.1,
                "{} opens at {}x{} but declares a minimum of {}x{}",
                front.label(),
                opens.0,
                opens.1,
                min.0,
                min.1
            );
        }
    }
}
