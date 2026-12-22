//! Every panel in the suite, and what each one draws.

use super::lab::frame_with;
use super::text::{literals_under, param_text};
use crate::{editor, presets, raster};

/// Every panel in the suite, the Lab first.
///
/// ADR-0053 splits the plugin into front ends with panels of their own, rather than views
/// of the Lab reached through a selector. Until this existed, `cargo xtask render` iterated
/// that selector and so could only ever draw the Lab's columns: the Delay, Tremolo and
/// Micropitch panels had never been drawn by anything, which is the same gap ADR-0021 is
/// about, reopened by the split.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FrontEnd {
    Lab,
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
    Settle,
    Voicing,
    Cascade,
    Character,
}

/// The tallest a panel may open, in points: what a 1080-line screen has.
pub const MAX_HEIGHT: u32 = 1080;

/// Past this a panel is worth a second look, and `cargo xtask render` and `check` say so.
pub const TALL: u32 = 720;

impl FrontEnd {
    pub const ALL: [FrontEnd; 17] = [
        FrontEnd::Lab,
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
        FrontEnd::Settle,
        FrontEnd::Voicing,
        FrontEnd::Cascade,
        FrontEnd::Character,
    ];

    /// What to type on the command line, and what the test calls it when it fails.
    pub fn label(self) -> &'static str {
        match self {
            FrontEnd::Lab => "lab",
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
            FrontEnd::Settle => "settle",
            FrontEnd::Voicing => "voicing",
            FrontEnd::Cascade => "cascade",
            FrontEnd::Character => "character",
        }
    }

    /// The size its own window opens at.
    pub fn default_size(self) -> (u32, u32) {
        self.measured_size()
    }

    /// What to say about a panel that opens taller than [`TALL`], if this one does.
    pub fn tall_warning(self) -> Option<String> {
        let (_, h) = self.measured_size();
        (h > TALL).then(|| {
            format!(
                "warning: the {} panel opens {h} tall, over {TALL} (the limit is {MAX_HEIGHT})",
                self.label()
            )
        })
    }

    /// The smallest this front end may be dragged to.
    ///
    /// One number per front end, reported here so a test can hold it against the size the
    /// panel actually opens at. One, because two, a `MIN_SIZE` for the layout and a separate
    /// figure for the host, let three front ends declare a minimum *larger* than the window
    /// they open at.
    pub fn min_size(self) -> (u32, u32) {
        let v = match self {
            FrontEnd::Lab => crate::editor::LAB_MIN_SIZE,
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
            FrontEnd::Settle => crate::front::settle::MIN_SIZE,
            FrontEnd::Voicing => crate::front::voicing::MIN_SIZE,
            FrontEnd::Cascade => crate::front::cascade::MIN_SIZE,
            FrontEnd::Character => crate::front::character::MIN_SIZE,
        };
        (v.x as u32, v.y as u32)
    }

    /// The editor state this front end opens with, as its own module builds it.
    ///
    /// Read rather than assumed, so `every_front_end_opens_at_the_size_its_layout_asks_for`
    /// sees what the plugin will actually be given.
    pub fn editor_state(self) -> std::sync::Arc<nice_plug_egui::EguiEditorState> {
        match self {
            FrontEnd::Lab => crate::editor::default_state(),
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
            FrontEnd::Settle => crate::front::settle::default_state(),
            FrontEnd::Voicing => crate::front::voicing::default_state(),
            FrontEnd::Cascade => crate::front::cascade::default_state(),
            FrontEnd::Character => crate::front::character::default_state(),
        }
    }

    /// The window this front end needs, computed by laying its panel out and measuring it.
    ///
    /// Not a written-down number, and not arithmetic over row counts. A selector is a
    /// wrapped grid of `selectable_label`, and those wrap on the width of each variant's
    /// *text*. Thirteen note divisions come to five rows, six topologies to four, and no
    /// constant in this crate knows that. It is the same thing the Lab's own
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
            // Its own frame, which already carries the presets and the measured extent.
            FrontEnd::Lab => {
                let params = crate::LabParams::default();
                let (ctx, output, measured) = super::lab::frame(&params, size);
                content.set(measured);
                (ctx, output, measured)
            }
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
                let presets = presets::reverb();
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
            FrontEnd::Settle => {
                let params = crate::front::settle::SettleParams::default();
                frame_with(size, |ui, setter| {
                    content.set(crate::front::settle::panel(
                        ui,
                        &params,
                        setter,
                        &mut None,
                        &mut crate::editor::UserBank::detached(),
                    ));
                })
            }
            FrontEnd::Voicing => {
                let params = crate::front::voicing::VoicingParams::default();
                frame_with(size, |ui, setter| {
                    content.set(crate::front::voicing::panel(
                        ui,
                        &params,
                        setter,
                        &mut None,
                        &mut crate::editor::UserBank::detached(),
                    ));
                })
            }
            FrontEnd::Cascade => {
                let params = crate::front::cascade::CascadeParams::default();
                frame_with(size, |ui, setter| {
                    content.set(crate::front::cascade::panel(
                        ui,
                        &params,
                        setter,
                        &mut None,
                        &mut crate::editor::UserBank::detached(),
                    ));
                })
            }
            FrontEnd::Character => {
                let params = crate::front::character::CharacterParams::default();
                frame_with(size, |ui, setter| {
                    content.set(crate::front::character::panel(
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
        let (ctx, output, _) = self.frame((size.0 as f32, size.1 as f32));
        picture(&ctx, output, size)
    }
}

/// One of the Lab's tabs as a PNG, as `FrontEnd::render_png` draws the one it opens on.
pub fn render_lab_tab_png(
    tab: crate::editor::LabTab,
    size: (u32, u32),
) -> Result<(u32, u32, Vec<u8>), String> {
    let params = crate::LabParams::default();
    params
        .tab
        .store(tab as u32, std::sync::atomic::Ordering::Relaxed);
    let (ctx, output, _) = super::lab::frame(&params, (size.0 as f32, size.1 as f32));
    picture(&ctx, output, size)
}

/// A frame rasterised and encoded.
fn picture(
    ctx: &egui::Context,
    output: egui::FullOutput,
    (width, height): (u32, u32),
) -> Result<(u32, u32, Vec<u8>), String> {
    let primitives = ctx.tessellate(output.shapes, output.pixels_per_point);
    let rgba = raster::rasterise(width, height, &primitives, &output.textures_delta);

    // The delta has been consumed into the picture, so say so: epaint panics on a
    // dropped delta it believes was never applied.
    let mut textures = output.textures_delta;
    textures.clear();

    let png = raster::encode_png(width, height, &rgba).map_err(|e| e.to_string())?;
    Ok((width, height, png))
}

impl FrontEnd {
    /// Every string this front end's panel can draw, harvested the same way the Lab's is:
    /// from its parameters and from the string literals in its own source.
    pub fn drawable_text(self) -> Vec<String> {
        let mut out = Vec::new();
        match self {
            // Harvested whole by `text::drawable_text`, the editor scan included.
            FrontEnd::Lab => return super::text::drawable_text(&crate::LabParams::default()),
            FrontEnd::Delay => {
                out.extend(param_text(&crate::front::delay::DelayParams::default()));
                for preset in crate::front::delay::PRESETS {
                    out.push(preset.name.to_string());
                    out.push(preset.note.to_string());
                }
            }
            FrontEnd::Reverb => {
                let params = crate::front::reverb::ReverbParams::default();
                out.extend(param_text(&params));
                for preset in presets::reverb() {
                    out.push(preset.name.to_string());
                    out.push(preset.note.to_string());
                }
            }
            FrontEnd::Tremolo => {
                out.extend(param_text(&crate::front::tremolo::TremoloParams::default()));
                for preset in crate::front::tremolo::PRESETS {
                    out.push(preset.name.to_string());
                    out.push(preset.note.to_string());
                }
            }
            FrontEnd::Micropitch => {
                out.extend(param_text(
                    &crate::front::micropitch::MicropitchParams::default(),
                ));
            }
            FrontEnd::Mega => {
                out.extend(param_text(&crate::front::mega::MegaParams::default()));
                for o in crate::front::mega::OFFERED.iter() {
                    let preset = o.preset;
                    out.extend(o.heading.map(str::to_string));
                    out.push(preset.name.to_string());
                    out.push(preset.note.to_string());
                }
            }
            FrontEnd::Mono => {
                out.extend(param_text(&crate::front::mono::MonoParams::default()));
                for preset in crate::front::mono::PRESETS {
                    out.push(preset.name.to_string());
                    out.push(preset.note.to_string());
                }
            }
            FrontEnd::Multitap => {
                out.extend(param_text(
                    &crate::front::multitap::MultitapParams::default(),
                ));
                for o in crate::front::multitap::OFFERED.iter() {
                    let preset = o.preset;
                    out.extend(o.heading.map(str::to_string));
                    out.push(preset.name.to_string());
                    out.push(preset.note.to_string());
                }
            }
            FrontEnd::Modulation => {
                out.extend(param_text(
                    &crate::front::modulation::ModulationParams::default(),
                ));
            }
            FrontEnd::Phaser => {
                out.extend(param_text(&crate::front::phaser::PhaserParams::default()));
            }
            FrontEnd::Spring => {
                out.extend(param_text(&crate::front::spring::SpringParams::default()));
            }
            FrontEnd::Flutter => {
                out.extend(param_text(&crate::front::flutter::FlutterParams::default()));
            }
            FrontEnd::Ring => {
                out.extend(param_text(&crate::front::ring::RingParams::default()));
            }
            FrontEnd::Settle => {
                out.extend(param_text(&crate::front::settle::SettleParams::default()));
            }
            FrontEnd::Voicing => {
                out.extend(param_text(&crate::front::voicing::VoicingParams::default()));
            }
            FrontEnd::Cascade => {
                out.extend(param_text(&crate::front::cascade::CascadeParams::default()));
            }
            FrontEnd::Character => {
                out.extend(param_text(
                    &crate::front::character::CharacterParams::default(),
                ));
            }
        }
        // This panel's own source, then the shared helpers: every panel is built from the
        // same ones, so their labels can reach any of it regardless of whose source the
        // control is written in.
        out.extend(literals_under(&format!("front/{}/", self.label())));
        out.extend(literals_under("editor/"));
        out
    }
}
