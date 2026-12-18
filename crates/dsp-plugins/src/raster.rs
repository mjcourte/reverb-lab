//! A software rasteriser for egui's output, so the editor can be turned into a picture.
//!
//! Small on purpose. egui's own renderers hand triangles to a GPU; this walks them on the
//! CPU, which is slow and perfectly adequate for one frame written to a file. What it
//! supports is what the editor uses: textured and untextured triangle meshes, clipped to
//! their clip rectangle. A paint callback cannot be honoured, being someone else's
//! drawing code, and is skipped rather than guessed at.
//!
//! Blending and texture sampling are done in linear light through [`TO_LINEAR`], which is
//! what egui's shaders do. Doing it in sRGB instead is a visibly different picture: text
//! comes out lighter and thinner, which would make the render useless for judging exactly
//! the thing it exists to judge.

use std::collections::HashMap;
use std::sync::LazyLock;

use egui::epaint::{ClippedPrimitive, Primitive};
use egui::{Color32, Pos2, TextureId};

/// sRGB byte to linear, as a table because every channel of every covered pixel needs it.
static TO_LINEAR: LazyLock<[f32; 256]> = LazyLock::new(|| {
    let mut table = [0.0; 256];
    for (i, slot) in table.iter_mut().enumerate() {
        let s = i as f32 / 255.0;
        *slot = if s <= 0.040_45 {
            s / 12.92
        } else {
            ((s + 0.055) / 1.055).powf(2.4)
        };
    }
    table
});

fn to_srgb(linear: f32) -> u8 {
    let s = if linear <= 0.003_130_8 {
        linear * 12.92
    } else {
        1.055 * linear.powf(1.0 / 2.4) - 0.055
    };
    (s * 255.0 + 0.5).clamp(0.0, 255.0) as u8
}

/// A texture egui asked us to hold, as linear premultiplied RGBA.
struct Texture {
    size: [usize; 2],
    pixels: Vec<[f32; 4]>,
}

impl Texture {
    /// Bilinear, because egui asks for linear filtering and the background is a photograph
    /// scaled to the window: nearest sampling shows as visible stair-stepping on it.
    fn sample(&self, u: f32, v: f32) -> [f32; 4] {
        let (w, h) = (self.size[0], self.size[1]);
        if w == 0 || h == 0 {
            return [0.0; 4];
        }
        let x = (u * w as f32 - 0.5).clamp(0.0, w as f32 - 1.0);
        let y = (v * h as f32 - 0.5).clamp(0.0, h as f32 - 1.0);
        let (x0, y0) = (x.floor() as usize, y.floor() as usize);
        let (x1, y1) = ((x0 + 1).min(w - 1), (y0 + 1).min(h - 1));
        let (fx, fy) = (x - x0 as f32, y - y0 as f32);

        let mut out = [0.0; 4];
        for (px, py, weight) in [
            (x0, y0, (1.0 - fx) * (1.0 - fy)),
            (x1, y0, fx * (1.0 - fy)),
            (x0, y1, (1.0 - fx) * fy),
            (x1, y1, fx * fy),
        ] {
            let p = self.pixels[py * w + px];
            for c in 0..4 {
                out[c] += p[c] * weight;
            }
        }
        out
    }
}

fn linear_premultiplied(c: Color32) -> [f32; 4] {
    // Color32 is premultiplied sRGB. Un-premultiply, linearise the colour, premultiply
    // again: linearising a premultiplied value directly darkens every edge pixel, which
    // on text is the whole of it.
    let a = c.a() as f32 / 255.0;
    if a == 0.0 {
        return [0.0; 4];
    }
    let un = |v: u8| (v as f32 / 255.0 / a).min(1.0);
    let srgb = |v: f32| TO_LINEAR[(v * 255.0 + 0.5).clamp(0.0, 255.0) as usize];
    [
        srgb(un(c.r())) * a,
        srgb(un(c.g())) * a,
        srgb(un(c.b())) * a,
        a,
    ]
}

/// Rasterise one frame's primitives into RGBA bytes, row by row from the top.
///
/// `textures` is the accumulated delta set from the same frame. A primitive naming a
/// texture that is not in it is skipped: that is a missing asset, and a hole in the
/// picture says so more clearly than a panic in a build tool.
pub fn rasterise(
    width: u32,
    height: u32,
    primitives: &[ClippedPrimitive],
    textures: &egui::TexturesDelta,
) -> Vec<u8> {
    let mut held: HashMap<TextureId, Texture> = HashMap::new();
    for (id, deltas) in &textures.set {
        for delta in deltas {
            let egui::epaint::ImageData::Color(image) = &delta.image;
            let pixels: Vec<[f32; 4]> = image
                .pixels
                .iter()
                .copied()
                .map(linear_premultiplied)
                .collect();
            match delta.pos {
                // A whole texture, which replaces whatever was there.
                None => {
                    held.insert(
                        *id,
                        Texture {
                            size: image.size,
                            pixels,
                        },
                    );
                }
                // A patch. The font atlas grows this way as glyphs are first used, so a
                // render that ignored these would be missing exactly the characters the
                // editor had not drawn before.
                Some([x, y]) => {
                    if let Some(target) = held.get_mut(id) {
                        for row in 0..image.size[1] {
                            for col in 0..image.size[0] {
                                let (tx, ty) = (x + col, y + row);
                                if tx < target.size[0] && ty < target.size[1] {
                                    target.pixels[ty * target.size[0] + tx] =
                                        pixels[row * image.size[0] + col];
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    let (w, h) = (width as usize, height as usize);
    // Opaque black, so an uncovered pixel reads as a gap rather than as whatever the
    // viewer puts behind transparency.
    let mut buffer = vec![[0.0f32, 0.0, 0.0, 1.0]; w * h];

    for clipped in primitives {
        let Primitive::Mesh(mesh) = &clipped.primitive else {
            continue;
        };
        let Some(texture) = held.get(&mesh.texture_id) else {
            continue;
        };
        let clip = clipped.clip_rect;

        for triangle in mesh.indices.as_chunks::<3>().0 {
            let v: Vec<_> = triangle
                .iter()
                .map(|&i| &mesh.vertices[i as usize])
                .collect();
            let (a, b, c) = (v[0], v[1], v[2]);

            // The triangle's own bounds, intersected with its clip rectangle.
            let min_x = a
                .pos
                .x
                .min(b.pos.x)
                .min(c.pos.x)
                .max(clip.min.x)
                .floor()
                .max(0.0) as usize;
            let min_y = a
                .pos
                .y
                .min(b.pos.y)
                .min(c.pos.y)
                .max(clip.min.y)
                .floor()
                .max(0.0) as usize;
            let max_x = (a
                .pos
                .x
                .max(b.pos.x)
                .max(c.pos.x)
                .min(clip.max.x)
                .ceil()
                .max(0.0) as usize)
                .min(w);
            let max_y = (a
                .pos
                .y
                .max(b.pos.y)
                .max(c.pos.y)
                .min(clip.max.y)
                .ceil()
                .max(0.0) as usize)
                .min(h);

            let area = edge(a.pos, b.pos, c.pos);
            if area == 0.0 {
                continue;
            }

            for y in min_y..max_y {
                for x in min_x..max_x {
                    // Pixel centres, so a triangle edge falling exactly on an integer
                    // boundary covers one side of it and not both.
                    let p = Pos2::new(x as f32 + 0.5, y as f32 + 0.5);
                    let (w0, w1, w2) = (
                        edge(b.pos, c.pos, p) / area,
                        edge(c.pos, a.pos, p) / area,
                        edge(a.pos, b.pos, p) / area,
                    );
                    if w0 < 0.0 || w1 < 0.0 || w2 < 0.0 {
                        continue;
                    }

                    let u = w0 * a.uv.x + w1 * b.uv.x + w2 * c.uv.x;
                    let vv = w0 * a.uv.y + w1 * b.uv.y + w2 * c.uv.y;
                    let tex = texture.sample(u, vv);

                    let (ca, cb, cc) = (
                        linear_premultiplied(a.color),
                        linear_premultiplied(b.color),
                        linear_premultiplied(c.color),
                    );
                    let dst = &mut buffer[y * w + x];
                    let mut src = [0.0f32; 4];
                    for k in 0..4 {
                        src[k] = (w0 * ca[k] + w1 * cb[k] + w2 * cc[k]) * tex[k];
                    }
                    let keep = 1.0 - src[3];
                    for k in 0..4 {
                        dst[k] = src[k] + dst[k] * keep;
                    }
                }
            }
        }
    }

    let mut out = Vec::with_capacity(w * h * 4);
    for p in &buffer {
        let a = p[3].clamp(0.0, 1.0);
        // Un-premultiply on the way out: a PNG holds straight alpha.
        let straight = |v: f32| {
            if a == 0.0 {
                0.0
            } else {
                (v / a).clamp(0.0, 1.0)
            }
        };
        out.extend_from_slice(&[
            to_srgb(straight(p[0])),
            to_srgb(straight(p[1])),
            to_srgb(straight(p[2])),
            (a * 255.0 + 0.5) as u8,
        ]);
    }
    out
}

/// Twice the signed area of the triangle `(a, b, p)`; positive when `p` is to one side.
fn edge(a: Pos2, b: Pos2, p: Pos2) -> f32 {
    (b.x - a.x) * (p.y - a.y) - (b.y - a.y) * (p.x - a.x)
}

/// RGBA bytes as a PNG.
pub fn encode_png(width: u32, height: u32, rgba: &[u8]) -> Result<Vec<u8>, png::EncodingError> {
    let mut out = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut out, width, height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header()?;
        writer.write_image_data(rgba)?;
    }
    Ok(out)
}
