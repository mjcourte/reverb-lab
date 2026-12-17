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
    use crate::editor::{
        choice_row, knob, knob_switched, knobs, meter, section, steps, tinted, toggle, visuals,
        MeterOrigin, Tint,
    };
    use crate::meters::{BALANCE_RANGE_DB, METER_CEILING_DB, METER_FLOOR_DB};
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
        // The same palette the panels are drawn under, which `chrome` installs and this
        // does not go through. Without it the swatch shows egui's stock accent beside the
        // editor's and the two are not the same blue.
        *ui.visuals_mut() = visuals();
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
            // Every pill set side by side, because one routine paints all of them and
            // the gap between two pills is the thing that has to look the same here,
            // in a wrapped set of names and in a run of counts.
            section(
                ui,
                "pills — a count, a switch, a set of names",
                None,
                |ui| {
                    steps(ui, "Notches", &free.notches, setter);
                    choice_row(ui, "Div", &free.rate_div, setter);
                    toggle(ui, "Sync", &free.sync, setter);
                },
            );
            // The three bars together, because they differ only in where the fill grows
            // from and that is the whole of what a reader has to tell apart. The balance
            // appears four times: with nothing measured, over, under, and past the end of
            // its own scale, which are the four states it has.
            section(
                ui,
                "meter — a level, a reduction, a difference",
                None,
                |ui| {
                    knobs(ui, |ui| {
                        meter(
                            ui,
                            "Out",
                            -8.0,
                            (METER_FLOOR_DB, METER_CEILING_DB),
                            MeterOrigin::Bottom,
                        );
                        meter(ui, "Reduction", -6.0, (-24.0, 0.0), MeterOrigin::Top);
                        let window = (-BALANCE_RANGE_DB, BALANCE_RANGE_DB);
                        meter(ui, "Balance", f32::NAN, window, MeterOrigin::Centre);
                        meter(ui, "Balance", 3.5, window, MeterOrigin::Centre);
                        meter(ui, "Balance", -7.2, window, MeterOrigin::Centre);
                        meter(ui, "Balance", 40.0, window, MeterOrigin::Centre);
                    });
                },
            );
            // A band is one track divided by how many there are, so the state worth
            // looking at is four of them beside the one band they are read against. The
            // same parameter throughout, because the value is not what is being compared.
            section(ui, "tint — one voice, two, four", None, |ui| {
                knobs(ui, |ui| {
                    tinted(ui, Tint::voice(0), |ui| {
                        knob(ui, "V1", &free.depth, setter);
                    });
                    tinted(ui, Tint::voice(1), |ui| {
                        knob(ui, "V2", &free.depth, setter);
                    });
                    tinted(ui, Tint::shared(&[0, 1]), |ui| {
                        knob(ui, "Both", &free.depth, setter);
                    });
                    tinted(ui, Tint::shared(&[0, 1, 2, 3]), |ui| {
                        knob(ui, "All", &free.depth, setter);
                    });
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
