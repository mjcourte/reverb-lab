//! The editor's visual assets: the background artwork, decoded on demand.
//!
//! Baked in with `include_bytes!` rather than read from a path, because a plugin has no
//! reliable working directory — the host's is whatever the host chose, and a VST3 bundle's
//! `Resources` directory is not where a CLAP build looks. The cost is binary size; the
//! benefit is that a bundle is one file that cannot arrive with its artwork missing.
//!
//! Decoding happens when the editor opens, which is not the audio thread. Nothing here is
//! reachable from `process`.

/// The artwork, and with it the window's size.
///
/// The two files are the same dimensions, and [`Finish::decode`] enforces that, because a
//  pair that disagreed would make the window resize when the finish changed.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Finish {
    Light,
    Dark,
}

/// The size of the artwork, in pixels, and therefore the editor's default size.
///
/// Written here rather than measured, so that it is a claim the tests check against the
/// files rather than whatever the files happen to be. Changing the artwork to a different
/// size is a deliberate act that has to come through here, and the layout's own computed
/// height is checked against it in `editor`.
pub const SIZE: (u32, u32) = (1672, 1080);

impl Finish {
    const LIGHT: &'static [u8] = include_bytes!("../res/bg-light.png");
    const DARK: &'static [u8] = include_bytes!("../res/bg-dark.png");

    pub fn bytes(self) -> &'static [u8] {
        match self {
            Self::Light => Self::LIGHT,
            Self::Dark => Self::DARK,
        }
    }

    /// The artwork as premultiplied RGBA, ready for [`egui::ColorImage`].
    ///
    /// Returns `None` rather than panicking on a file that will not decode: a plugin that
    /// draws a plain background is a worse plugin, while one that takes the host down on
    /// opening its window is a bug report. The artwork is opaque, so premultiplying is
    /// the identity — it is still done, because an asset that gains an alpha channel
    /// later should not quietly render wrong.
    pub fn decode(self) -> Option<egui::ColorImage> {
        let decoder = png::Decoder::new(self.bytes());
        let mut reader = decoder.read_info().ok()?;
        let mut buf = vec![0; reader.output_buffer_size()];
        let info = reader.next_frame(&mut buf).ok()?;

        if (info.width, info.height) != SIZE {
            return None;
        }

        let channels = match info.color_type {
            png::ColorType::Rgb => 3,
            png::ColorType::Rgba => 4,
            _ => return None,
        };
        if info.bit_depth != png::BitDepth::Eight {
            return None;
        }

        let pixels = buf[..info.buffer_size()]
            .chunks_exact(channels)
            .map(|p| {
                let alpha = if channels == 4 { p[3] } else { 255 };
                egui::Color32::from_rgba_unmultiplied(p[0], p[1], p[2], alpha)
            })
            .collect();

        Some(egui::ColorImage::new(
            [info.width as usize, info.height as usize],
            pixels,
        ))
    }
}

/// The artwork, uploaded to a texture the first time it is asked for.
///
/// Lazily, and one finish at a time: each is 1672 x 941 pixels, so decoding both costs
/// about 12 MB of texture for a window that shows one of them. Held across frames because
/// re-uploading six megabytes every frame would be the most expensive thing the editor
/// does, by a wide margin.
#[derive(Default)]
pub struct Background {
    light: Option<egui::TextureHandle>,
    dark: Option<egui::TextureHandle>,
}

impl Background {
    /// Fill `ui`'s window with the artwork, or leave it to the theme if it will not load.
    ///
    /// Drawn into the current layer before anything else, so every widget lands on top of
    /// it; there is no separate background layer to manage. The whole screen rect rather
    /// than the available one, because the panel's margin should have artwork under it
    /// too. `content_rect` is the window inside whatever insets the host reports.
    pub fn paint(&mut self, ui: &mut egui::Ui, finish: Finish) {
        let rect = ui.ctx().content_rect();
        let slot = match finish {
            Finish::Light => &mut self.light,
            Finish::Dark => &mut self.dark,
        };
        let texture = slot.get_or_insert_with(|| {
            let image = finish.decode().unwrap_or_else(|| {
                // One grey pixel, stretched. A missing background should cost the look of
                // the thing and nothing else, so this keeps the texture id valid and lets
                // the rest of the editor draw normally.
                egui::ColorImage::new([1, 1], vec![egui::Color32::from_gray(32)])
            });
            ui.ctx().load_texture(
                match finish {
                    Finish::Light => "bg-light",
                    Finish::Dark => "bg-dark",
                },
                image,
                egui::TextureOptions::LINEAR,
            )
        });
        ui.painter().image(
            texture.id(),
            rect,
            egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
            egui::Color32::WHITE,
        );
    }
}

impl Finish {
    /// Which finish the host's theme asks for.
    ///
    /// R49 is where this becomes a choice the user can make; until then the editor follows
    /// egui's own light/dark flag, which is what a host that tells us its theme sets.
    pub fn from_visuals(visuals: &egui::Visuals) -> Self {
        if visuals.dark_mode {
            Self::Dark
        } else {
            Self::Light
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Both finishes decode, and both are the size the window is built for.
    ///
    /// `decode` swallows a bad file so the editor still opens, which means a corrupt or
    /// resized asset would otherwise ship silently and show as a missing background in a
    /// host. This is the check that it cannot.
    #[test]
    fn both_finishes_decode_at_the_window_size() {
        for finish in [Finish::Light, Finish::Dark] {
            let image = finish
                .decode()
                .unwrap_or_else(|| panic!("{finish:?} did not decode"));
            assert_eq!(
                image.size,
                [SIZE.0 as usize, SIZE.1 as usize],
                "{finish:?} is {:?} but the window is built for {SIZE:?}",
                image.size
            );
            assert_eq!(image.pixels.len(), (SIZE.0 * SIZE.1) as usize);
        }
    }

    /// The artwork is opaque.
    ///
    /// The background is drawn under everything, so a transparent patch would show the
    /// host's own window behind the panel rather than anything of ours.
    #[test]
    fn the_artwork_has_no_transparent_pixels() {
        for finish in [Finish::Light, Finish::Dark] {
            let image = finish.decode().unwrap();
            let clear = image.pixels.iter().filter(|p| p.a() != 255).count();
            assert_eq!(clear, 0, "{finish:?} has {clear} non-opaque pixels");
        }
    }
}
