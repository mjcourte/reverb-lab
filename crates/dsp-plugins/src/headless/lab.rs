//! One frame of the Lab's panel, and the two-pass frame every panel is drawn through.
//!
//! `NiceEguiApp::ui` is handed a `baseview::Frame`, which wraps a live window and cannot be
//! constructed off one. `editor::layout` takes only what it uses, and `ui` is the thin
//! wrapper that supplies the frame.

use nice_plug::context::gui::GuiContext;
use std::sync::Arc;

use super::gui::OfflineGui;
use crate::{editor, LabParams};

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
    let presets = crate::front::lab::presets::offered();
    let mut last_preset = None;

    // What the panel came to, which is what the window is sized from. A cell because the
    // closure runs twice and the second pass is the answer.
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
