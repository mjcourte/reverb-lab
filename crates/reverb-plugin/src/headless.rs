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

use crate::{assets, editor, presets, raster, ReverbLabParams};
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
    params: &ReverbLabParams,
    size: (f32, f32),
) -> (egui::Context, egui::FullOutput, egui::Vec2) {
    let ctx = egui::Context::default();
    let gui = GuiContext::new(Arc::new(OfflineGui::default()));
    let presets = presets::all();
    let mut last_preset = None;
    let mut background = assets::Background::default();

    let input = || egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(size.0, size.1),
        )),
        ..Default::default()
    };

    // The columns' measured extent, which is what `the_layout_fits_the_artwork` asks
    // about. Taken from the second pass, since the first is a window still settling.
    let content = std::cell::Cell::new(egui::Vec2::ZERO);

    let run = |last: &mut Option<usize>, background: &mut assets::Background| {
        ctx.run_ui(input(), |ui| {
            let setter = gui.param_setter();
            content.set(editor::layout(
                ui, params, &presets, last, &setter, background,
            ));
        })
    };

    // The frame runs twice, and both outputs matter. egui is a two-pass layout for
    // anything that sizes itself from its contents, and `ResizableWindow` does, so one
    // pass returns a window still settling — a picture with the columns in the wrong
    // places. The font atlas, meanwhile, arrives as a texture delta on the *first* pass
    // and is not repeated on the second, so the two deltas are merged rather than the
    // first discarded. epaint panics on a dropped unapplied delta, which is how a
    // thrown-away first pass announces itself instead of silently losing the atlas.
    let first = run(&mut last_preset, &mut background);
    let mut output = run(&mut last_preset, &mut background);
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
pub fn render_png(
    params: &ReverbLabParams,
    size: (u32, u32),
) -> Result<(u32, u32, Vec<u8>), String> {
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

/// Every string the editor can draw, gathered from the places it draws them from.
///
/// Assembled rather than listed, because a hand-written list of labels is a list that
/// rots: it would be correct on the day it was written and silently incomplete after the
/// next control was added. The literals come out of `editor.rs` itself, which is the same
/// trick the column-count test uses — nothing enumerates the labels at run time, so the
/// source is the only honest enumeration.
pub fn drawable_text(params: &ReverbLabParams) -> Vec<String> {
    let mut out = vec![
        // Not reachable from the parameters or the source scan: the window title is
        // passed to `ResizableWindow`, and the value column renders whatever a
        // parameter's formatter produces.
        "Reverb Lab".to_string(),
    ];

    for (_, ptr, _) in params.param_map() {
        // Safe: `params` outlives this function, which is the whole requirement.
        let name = unsafe { ptr.name() };
        out.push(name.to_string());
        if let Some(text) = crate::help::help(name) {
            out.push(text.to_string());
        }
        // Both ends of the range and the default, since a formatter can introduce
        // characters the label never had: a unit, a sign, an exponent.
        for normalized in [0.0, 0.5, 1.0] {
            out.push(unsafe { ptr.normalized_value_to_string(normalized, true) });
        }
    }

    for preset in presets::all() {
        out.push(preset.name.to_string());
        out.push(preset.note.to_string());
    }

    // Section headings, row labels and the notes paragraph, taken from the layout's own
    // source. Any `"..."` literal in it is something that can reach a label.
    let source = include_str!("editor.rs");
    let mut chars = source.char_indices().peekable();
    while let Some((i, c)) = chars.next() {
        if c != '"' {
            continue;
        }
        let mut text = String::new();
        let mut escaped = false;
        for (j, c) in chars.by_ref() {
            if escaped {
                escaped = false;
                continue;
            }
            match c {
                '\\' => escaped = true,
                '"' => break,
                _ => text.push(c),
            }
            let _ = (i, j);
        }
        out.push(text);
    }

    out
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
        let params = ReverbLabParams::default();
        let size = crate::DEFAULT_EDITOR_SIZE;
        let (ctx, out, _) = frame(&params, (size.0 as f32, size.1 as f32));
        let mut textures = out.textures_delta;
        textures.clear();

        let text = drawable_text(&params);
        assert!(
            text.iter().any(|s| s.contains("Reverb Lab")),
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
        let params = ReverbLabParams::default();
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
        let params = ReverbLabParams::default();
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
}
