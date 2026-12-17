//! Every state of one widget, side by side, belonging to no plugin.

use super::lab::frame_with;
use crate::raster;

/// One widget in each state it has, side by side.
///
/// `cargo xtask render swatch`. A control whose appearance depends on another control's
/// value cannot be judged from a panel render, which shows one state per picture, and a
/// panel costs a rebuild of the front end that holds it. This draws the states together
/// and belongs to no plugin, so placing a switch inside a knob is a loop of seconds
/// rather than minutes, which is the argument `cargo xtask render` already makes for
/// panels.
///
/// Add a row here when a shared widget grows a state worth looking at. Nothing reads this
/// but the eye, so it has no test beyond compiling.
pub fn render_swatch_png(size: (u32, u32)) -> Result<(u32, u32, Vec<u8>), String> {
    use crate::editor::{knob, knob_switched, knobs, section};
    use nice_plug::params::InternalParamMut;

    let free = crate::front::phaser::PhaserParams::default();
    let synced = crate::front::phaser::PhaserParams::default();
    // SAFETY: there is no host here and nothing is listening, which is the whole of what
    // the unsafety is about, a parameter moved without telling one.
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
