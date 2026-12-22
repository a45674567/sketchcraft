//! Compatibility display for tablets without a working Vulkan driver.
//! Rasterize the same editor and egui meshes directly into an RGBA buffer.
use super::{editor::Editor, raster};
use crate::Result;
use egui::{epaint::Primitive, ColorImage, TextureId};
use std::collections::HashMap;
use vello_gpu::kurbo::Affine;

#[derive(Default)]
pub struct Software {
    context: egui::Context,
    textures: HashMap<TextureId, ColorImage>,
}
impl Software {
    pub fn render(
        &mut self,
        e: &mut Editor,
        w: u32,
        h: u32,
        scale: f32,
    ) -> Result<(tiny_skia::Pixmap, bool)> {
        let size = egui::vec2(w as f32, h as f32) / scale;
        let mut input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
            time: Some(e.time),
            events: std::mem::take(&mut e.events),
            ..Default::default()
        };
        input
            .viewports
            .get_mut(&egui::ViewportId::ROOT)
            .unwrap()
            .native_pixels_per_point = Some(scale);
        let mut out = self.context.run_ui(input, |ui| e.ui(ui));
        let again = self.context.has_requested_repaint();
        for (id, changes) in out.textures_delta.set.drain() {
            for change in changes {
                let egui::ImageData::Color(image) = change.image;
                if let Some([x, y]) = change.pos {
                    let tex = self.textures.get_mut(&id).ok_or("Missing UI texture")?;
                    let [sw, sh] = image.resolution();
                    let [tw, th] = tex.resolution();
                    if x + sw > tw || y + sh > th {
                        return Err("Invalid texture patch".into());
                    }
                    for row in 0..sh {
                        let i = (y + row) * tw + x;
                        tex.pixels_mut()[i..i + sw]
                            .copy_from_slice(&image.pixels()[row * sw..(row + 1) * sw]);
                    }
                } else {
                    self.textures.insert(id, (*image).clone());
                }
            }
        }
        let doc = e.preview_document();
        let camera = Affine::scale(scale as f64) * e.camera();
        let mut canvas = match raster::composite(&doc, true, camera, [w, h], Some(e.dark)) {
            Ok(page) => page,
            Err(msg) => {
                e.status = msg;
                tiny_skia::Pixmap::new(w, h).ok_or("Display too large")?
            }
        };
        for job in self.context.tessellate(out.shapes, out.pixels_per_point) {
            if let Primitive::Mesh(mesh) = job.primitive {
                if let Some(tex) = self.textures.get(&mesh.texture_id) {
                    paint(&mut canvas, tex, &mesh, job.clip_rect, out.pixels_per_point);
                }
            }
        }
        for id in out.textures_delta.free.drain() {
            self.textures.remove(&id);
        }
        Ok((canvas, again))
    }
}

// egui stores premultiplied sRGBA. Interpolate vertex colors and UVs
// in screen space, then composite with the document using source-over.
fn paint(
    canvas: &mut tiny_skia::Pixmap,
    tex: &ColorImage,
    mesh: &egui::Mesh,
    clip: egui::Rect,
    scale: f32,
) {
    let [tw, th] = tex.resolution();
    let (w, h) = (canvas.width() as usize, canvas.height() as usize);
    let clip = egui::Rect::from_min_max(clip.min * scale, clip.max * scale);
    let pixels = canvas.data_mut();
    for tri in mesh.indices.as_chunks::<3>().0 {
        let [a, b, c] = [0, 1, 2].map(|i| mesh.vertices[tri[i] as usize]);
        let (p, q, r) = (a.pos * scale, b.pos * scale, c.pos * scale);
        let (v, t) = (q - p, r - p);
        let area = v.x * t.y - v.y * t.x;
        if area.abs() < 1e-6 {
            continue;
        }
        let lo = p.min(q).min(r).max(clip.min);
        let hi = p.max(q).max(r).min(clip.max);
        let colors = [a, b, c].map(|s| s.color.to_array().map(f32::from));
        for y in lo.y.floor() as usize..(hi.y.ceil() as usize).min(h) {
            for x in lo.x.floor() as usize..(hi.x.ceil() as usize).min(w) {
                let d = egui::pos2(x as f32 + 0.5, y as f32 + 0.5) - p;
                let j = (d.x * t.y - d.y * t.x) / area;
                let k = (v.x * d.y - v.y * d.x) / area;
                let i = 1. - j - k;
                if i < 0. || j < 0. || k < 0. {
                    continue;
                }
                let uv = a.uv + (b.uv - a.uv) * j + (c.uv - a.uv) * k;
                let index = (
                    ((uv.x * tw as f32) as usize).min(tw - 1),
                    ((uv.y * th as f32) as usize).min(th - 1),
                );
                let mut src = tex[index].to_array().map(f32::from);
                for n in 0..4 {
                    src[n] *= (colors[0][n] * i + colors[1][n] * j + colors[2][n] * k) / 255.;
                }
                let at = (y * w + x) * 4;
                for n in 0..4 {
                    pixels[at + n] =
                        (src[n] + pixels[at + n] as f32 * (1. - src[3] / 255.)).round() as u8;
                }
            }
        }
    }
}

#[cfg(target_os = "android")]
impl Software {
    pub fn present(
        &mut self,
        window: &android_activity::ndk::native_window::NativeWindow,
        e: &mut Editor,
        scale: f32,
    ) -> Result<bool> {
        use android_activity::ndk::hardware_buffer_format::HardwareBufferFormat;
        let mut buffer = window.lock(None).map_err(|e| e.to_string())?;
        if !matches!(
            buffer.format(),
            HardwareBufferFormat::R8G8B8A8_UNORM | HardwareBufferFormat::R8G8B8X8_UNORM
        ) {
            return Err("Unsupported display format".into());
        }
        let (frame, again) =
            self.render(e, buffer.width() as u32, buffer.height() as u32, scale)?;
        let rows = buffer.lines().ok_or("Missing display buffer")?;
        for (row, data) in rows.zip(frame.data().chunks_exact(frame.width() as usize * 4)) {
            row.write_copy_of_slice(data);
        }
        Ok(again)
    }
}
