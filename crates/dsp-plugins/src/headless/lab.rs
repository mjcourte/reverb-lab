//! One frame of the Lab's panel, and that frame as a PNG.
//!
//! `NiceEguiApp::ui` is handed a `baseview::Frame`, which wraps a live window and cannot be
//! constructed off one. `editor::layout` takes only what it uses, and `ui` is the thin
//! wrapper that supplies the frame.

use nice_plug::context::gui::GuiContext;
use std::sync::Arc;

use super::gui::OfflineGui;
use crate::{editor, raster, LabParams};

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
    let presets = crate::front::lab::presets::all();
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
/// `draw` is `FnMut` because it runs twice and may carry state between the passes, the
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
    // pass returns a window still settling, a picture with the columns in the wrong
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
