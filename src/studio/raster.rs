//! Paper-space compositing for export, sampling and pixel tools.
use super::{files, model::*};
use crate::Result;
use base64::{engine::general_purpose::STANDARD, Engine};
use image::RgbaImage;
use tiny_skia::*;
use vello_gpu::kurbo::{Affine, BezPath, PathEl};

fn canvas(d: &Document) -> Result<Pixmap> {
    if d.width as u64 * d.height as u64 > 16_777_216 {
        return Err("Limit is 16 megapixels".into());
    }
    Pixmap::new(d.width, d.height).ok_or_else(|| "Invalid dimensions".into())
}
fn transform(matrix: Affine) -> Transform {
    let [a, b, c, d, e, f] = matrix.as_coeffs().map(|x| x as f32);
    Transform::from_row(a, b, c, d, e, f)
}
fn mark(p: &mut Pixmap, m: &Mark, camera: Affine) -> Result<()> {
    let t = transform(camera * m.transform());
    let blend_mode = if matches!(m.kind.as_str(), "erase" | "maskRestore") {
        BlendMode::DestinationOut
    } else {
        BlendMode::SourceOver
    };
    if let Some(path) = &m.d {
        let mut builder = PathBuilder::new();
        for cmd in BezPath::from_svg(path).map_err(|_| "Invalid object path")? {
            match cmd {
                PathEl::MoveTo(q) => builder.move_to(q.x as f32, q.y as f32),
                PathEl::LineTo(q) => builder.line_to(q.x as f32, q.y as f32),
                PathEl::QuadTo(r, q) => {
                    builder.quad_to(r.x as f32, r.y as f32, q.x as f32, q.y as f32)
                }
                PathEl::CurveTo(r, s, q) => builder.cubic_to(
                    r.x as f32, r.y as f32, s.x as f32, s.y as f32, q.x as f32, q.y as f32,
                ),
                PathEl::ClosePath => builder.close(),
            }
        }
        if let Some(path) = builder.finish() {
            let [r, g, b] = rgb(&m.color)?;
            let mut paint = Paint {
                blend_mode,
                ..Default::default()
            };
            paint.set_color_rgba8(r, g, b, (255. * m.alpha).round() as u8);
            if m.vector() {
                p.stroke_path(
                    &path,
                    &paint,
                    &Stroke {
                        width: m.width.unwrap_or(1.) as f32,
                        line_cap: LineCap::Round,
                        line_join: LineJoin::Round,
                        ..Default::default()
                    },
                    t,
                    None,
                )
            } else if m.kind == "pencil" {
                let mut grain = Pixmap::new(96, 96).unwrap();
                let mut n = m.seed.unwrap_or(0);
                for pixel in grain.pixels_mut() {
                    n = n.wrapping_mul(1664525).wrapping_add(1013904223);
                    let alpha = if n >> 24 < 45 {
                        0
                    } else {
                        80 + ((n >> 16) as u8 & 167)
                    };
                    *pixel = ColorU8::from_rgba(r, g, b, alpha).premultiply()
                }
                paint.shader = Pattern::new(
                    grain.as_ref(),
                    SpreadMode::Repeat,
                    FilterQuality::Nearest,
                    m.alpha as f32,
                    Transform::identity(),
                );
                p.fill_path(&path, &paint, FillRule::Winding, t, None)
            } else {
                p.fill_path(&path, &paint, FillRule::Winding, t, None)
            }
        }
    }
    for (x, y, data) in &m.tiles {
        let bytes = STANDARD.decode(data).map_err(|_| "Invalid pixels")?;
        let pix = Pixmap::decode_png(&bytes).map_err(|e| e.to_string())?;
        let paint = PixmapPaint {
            opacity: m.alpha as f32,
            blend_mode,
            quality: FilterQuality::Bilinear,
        };
        p.draw_pixmap(
            0,
            0,
            pix.as_ref(),
            &paint,
            t.pre_translate(*x as f32, *y as f32),
            None,
        )
    }
    Ok(())
}
pub fn layer(d: &Document, l: &Layer) -> Result<Pixmap> {
    layer_at(d, l, Affine::IDENTITY)
}
fn layer_at(d: &Document, l: &Layer, camera: Affine) -> Result<Pixmap> {
    let mut p = canvas(d)?;
    let bounds = camera
        .inverse()
        .transform_rect_bbox(vello_gpu::kurbo::Rect::new(
            0.,
            0.,
            d.width as f64,
            d.height as f64,
        ));
    for m in l
        .items
        .iter()
        .filter(|m| !m.mask() && m.rect().overlaps(bounds))
    {
        mark(&mut p, m, camera)?
    }
    if !l.mask_off && l.items.iter().any(|m| m.mask()) {
        let mut mask = canvas(d)?;
        for m in l
            .items
            .iter()
            .filter(|m| m.mask() && m.rect().overlaps(bounds))
        {
            mark(&mut mask, m, camera)?
        }
        p.draw_pixmap(
            0,
            0,
            mask.as_ref(),
            &PixmapPaint {
                blend_mode: BlendMode::DestinationOut,
                ..Default::default()
            },
            Transform::identity(),
            None,
        )
    }
    Ok(p)
}
pub fn rgba(p: Pixmap) -> RgbaImage {
    let mut img = RgbaImage::new(p.width(), p.height());
    for (px, v) in img.pixels_mut().zip(p.pixels()) {
        let c = v.demultiply();
        px.0 = [c.red(), c.green(), c.blue(), c.alpha()]
    }
    img
}
pub fn render(d: &Document, paper: bool) -> Result<RgbaImage> {
    Ok(rgba(composite(
        d,
        paper,
        Affine::IDENTITY,
        [d.width, d.height],
        None,
    )?))
}
pub(super) fn composite(
    d: &Document,
    paper: bool,
    camera: Affine,
    size: [u32; 2],
    dark: Option<bool>,
) -> Result<Pixmap> {
    let screen = Document::blank("", size[0], size[1]);
    let mut page = canvas(&screen)?;
    let board =
        Rect::from_xywh(0., 0., d.width as f32, d.height as f32).ok_or("Invalid paper size")?;
    if let Some(night) = dark {
        page.fill(if night {
            Color::from_rgba8(21, 25, 29, 255)
        } else {
            Color::from_rgba8(241, 242, 238, 255)
        })
    }
    if paper {
        let [r, g, b] = rgb(&d.paper)?;
        let mut base = Paint::default();
        base.set_color_rgba8(r, g, b, 255);
        page.fill_rect(board, &base, transform(camera), None)
    }
    for l in d.layers.iter().rev().filter(|l| !l.off && l.opacity > 0.) {
        let pix = layer_at(&screen, l, camera)?;
        let blend_mode = match l.blend.as_str() {
            "multiply" => BlendMode::Multiply,
            "screen" => BlendMode::Screen,
            "overlay" => BlendMode::Overlay,
            "soft-light" => BlendMode::SoftLight,
            "darken" => BlendMode::Darken,
            "lighten" => BlendMode::Lighten,
            "difference" => BlendMode::Difference,
            _ => BlendMode::SourceOver,
        };
        page.draw_pixmap(
            0,
            0,
            pix.as_ref(),
            &PixmapPaint {
                blend_mode,
                opacity: l.opacity as f32,
                ..Default::default()
            },
            Transform::identity(),
            None,
        )
    }
    if paper && d.grain {
        let mut noise = Pixmap::new(180, 180).unwrap();
        let mut n = 582u32;
        for pixel in noise.pixels_mut() {
            n = n.wrapping_mul(1664525).wrapping_add(1013904223);
            let c = (n >> 24) as u8;
            *pixel = ColorU8::from_rgba(c, c, c, 40).premultiply()
        }
        let paint = Paint {
            shader: Pattern::new(
                noise.as_ref(),
                SpreadMode::Repeat,
                FilterQuality::Nearest,
                1.,
                Transform::identity(),
            ),
            blend_mode: BlendMode::Overlay,
            ..Default::default()
        };
        page.fill_rect(board, &paint, transform(camera), None)
    }
    Ok(page)
}
pub fn flood(d: &Document, l: &Layer, x: u32, y: u32, col: [u8; 3], alpha: f64) -> Result<Mark> {
    let p = layer(d, l)?;
    let (w, h) = (d.width, d.height);
    if x >= w || y >= h || w * h > 8388608 {
        return Err("Fill inside a paper of up to 8 megapixels".into());
    }
    let mut out = RgbaImage::new(w, h);
    let mut pending = vec![y * w + x];
    let mut visited = vec![false; (w * h) as usize];
    let target = p.pixels()[(y * w + x) as usize];
    let mut bbox = [x, y, x, y];
    while let Some(i) = pending.pop() {
        if std::mem::replace(&mut visited[i as usize], true) || p.pixels()[i as usize] != target {
            continue;
        }
        let (x, y) = (i % w, i / w);
        out.put_pixel(x, y, image::Rgba([col[0], col[1], col[2], 255]));
        bbox = [
            bbox[0].min(x),
            bbox[1].min(y),
            bbox[2].max(x),
            bbox[3].max(y),
        ];
        if x > 0 {
            pending.push(i - 1)
        }
        if x + 1 < w {
            pending.push(i + 1)
        }
        if y > 0 {
            pending.push(i - w)
        }
        if y + 1 < h {
            pending.push(i + w)
        }
    }
    let [x, y, u, v] = bbox;
    let img = image::imageops::crop_imm(&out, x, y, u - x + 1, v - y + 1).to_image();
    let mut m = files::image_mark(&img, x as f64, y as f64)?;
    m.alpha = alpha;
    Ok(m)
}
// Keep the selection and a matching knockout as two marks. Undo restores both
// in one operation. Sampling before the layer mask avoids applying it twice.
pub fn lift(d: &Document, l: &Layer, points: &[crate::Sample]) -> Result<(Mark, Mark)> {
    if points.len() < 3 {
        return Err("Draw a closed selection".into());
    }
    let mut path = PathBuilder::new();
    path.move_to(points[0][0] as f32, points[0][1] as f32);
    for s in points.iter().skip(1) {
        path.line_to(s[0] as f32, s[1] as f32)
    }
    path.close();
    let path = path.finish().ok_or("Invalid lasso")?;
    let b = path.bounds();
    let x = b.left().floor().max(0.) as u32;
    let y = b.top().floor().max(0.) as u32;
    let w = (b.right().ceil() as u32).min(d.width).saturating_sub(x);
    let h = (b.bottom().ceil() as u32).min(d.height).saturating_sub(y);
    if w == 0 || h == 0 || w * h > 8388608 {
        return Err("Select up to 8 megapixels on the paper".into());
    }
    let mut selection = Pixmap::new(w, h).ok_or("Invalid lasso size")?;
    selection.fill_path(
        &path,
        &Paint {
            anti_alias: false,
            ..Default::default()
        },
        FillRule::EvenOdd,
        Transform::from_translate(-(x as f32), -(y as f32)),
        None,
    );
    let mut raw = l.clone();
    raw.mask_off = true;
    let src = layer(d, &raw)?;
    let mut cut = RgbaImage::new(w, h);
    let mut any = false;
    for (i, p) in cut.pixels_mut().enumerate() {
        if selection.pixels()[i].alpha() != 0 {
            let (u, v) = (x + i as u32 % w, y + i as u32 / w);
            let c = src.pixels()[(v * d.width + u) as usize].demultiply();
            p.0 = [c.red(), c.green(), c.blue(), c.alpha()];
            any |= c.alpha() > 0;
        }
    }
    if !any {
        return Err("Nothing selected".into());
    }
    let mut hole = files::image_mark(&rgba(selection), x.into(), y.into())?;
    hole.kind = "erase".into();
    Ok((hole, files::image_mark(&cut, x.into(), y.into())?))
}
// Interpolate pickup centers to keep density independent of stylus sampling.
pub fn smudge(
    d: &Document,
    l: &Layer,
    points: &[crate::Sample],
    width: f64,
    strength: f64,
) -> Result<Mark> {
    let mut raw = l.clone();
    raw.mask_off = true;
    let mut pigments = layer(d, &raw)?;
    let mut patch = canvas(d)?;
    let radius = (width * 0.5).max(2.);
    let mut work = 0usize;
    let mut bounds = [d.width, d.height, 0, 0];
    let press = |x: f64,
                 y: f64,
                 src: PremultipliedColorU8,
                 alpha: f64,
                 pigments: &mut Pixmap,
                 patch: &mut Pixmap| {
        if src.alpha() == 0 {
            return;
        }
        let color = src.demultiply();
        let a = (alpha * src.alpha() as f64).round() as u8;
        let mut paint = Paint::default();
        paint.set_color_rgba8(color.red(), color.green(), color.blue(), a);
        if let Some(path) = PathBuilder::from_circle(x as f32, y as f32, radius as f32) {
            for pix in [pigments, patch] {
                pix.fill_path(
                    &path,
                    &paint,
                    FillRule::Winding,
                    Transform::identity(),
                    None,
                )
            }
        }
    };
    let mut src = PremultipliedColorU8::TRANSPARENT;
    for pair in points.windows(2) {
        let [x, y, _, _, _, _] = pair[0];
        let (dx, dy) = (pair[1][0] - x, pair[1][1] - y);
        let n = (dx.hypot(dy) / (radius * 0.22).max(1.)).ceil() as usize;
        if n > 50000 {
            return Err("Use a shorter smudge".into());
        }
        work += n * (radius * radius) as usize;
        if work > 12_000_000 {
            return Err("Use a shorter smudge".into());
        }
        for i in 0..n {
            let f = i as f64 / n as f64;
            let (px, py) = (x + f * dx, y + f * dy);
            if !(0.0..d.width as f64).contains(&px) || !(0.0..d.height as f64).contains(&py) {
                continue;
            }
            let pickup = pigments.pixels()[py as usize * d.width as usize + px as usize];
            if src.alpha() == 0 {
                src = pickup
            }
            if src.alpha() == 0 {
                continue;
            }
            press(px, py, src, strength * 0.42, &mut pigments, &mut patch);
            let mix = |a: u8, b: u8| ((a as u16 * 7 + b as u16) / 8) as u8;
            src = PremultipliedColorU8::from_rgba(
                mix(src.red(), pickup.red()),
                mix(src.green(), pickup.green()),
                mix(src.blue(), pickup.blue()),
                mix(src.alpha(), pickup.alpha()),
            )
            .unwrap();
            bounds = [
                bounds[0].min((px - radius) as u32),
                bounds[1].min((py - radius) as u32),
                bounds[2].max((px + radius).ceil() as u32),
                bounds[3].max((py + radius).ceil() as u32),
            ]
        }
    }
    let [x, y, u, v] = bounds;
    let rect = IntRect::from_ltrb(
        x as i32,
        y as i32,
        u.min(d.width) as i32,
        v.min(d.height) as i32,
    )
    .ok_or("Smudge over pigment")?;
    if rect.width() * rect.height() > 2097152 {
        return Err("Use a smaller smudge".into());
    }
    files::image_mark(
        &rgba(patch.clone_rect(rect).ok_or("No pixels")?),
        x.into(),
        y.into(),
    )
}
