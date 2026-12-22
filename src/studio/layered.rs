//! Pixel-layer exchange. Documents use top-to-bottom stacking, PSD uses the reverse.
use super::{files::*, model::*, raster};
use crate::Result;
use ag_psd::{
    psd::{BlendMode as B, Layer as PsdLayer, Psd, ReadOptions, WriteOptions},
    PixelData,
};
use image::{ImageFormat::Png, RgbaImage};
use std::{io::Cursor, sync::Arc};
use zip::{ZipArchive, ZipWriter};
fn size(w: u32, h: u32) -> Result<()> {
    if w == 0 || h == 0 || w > 8192 || h > 8192 || w as u64 * h as u64 > 16_777_216 {
        Err("Use an image up to 16 megapixels".into())
    } else {
        Ok(())
    }
}
pub fn flat(name: &str, img: RgbaImage) -> Result<Document> {
    let mut d = Document::blank(name, img.width(), img.height());
    d.layer(0).items.push(Arc::new(image_mark(&img, 0., 0.)?));
    d.validate()?;
    Ok(d)
}
fn add(
    d: &mut Document,
    mut layer: Layer,
    img: Option<RgbaImage>,
    x: f64,
    y: f64,
    last: bool,
) -> Result<()> {
    if let Some(img) = img {
        if last
            && !d.layers.is_empty()
            && x == 0.
            && y == 0.
            && !layer.off
            && layer.opacity == 1.
            && layer.blend == "normal"
            && img.dimensions() == (d.width, d.height)
        {
            if let Some(hex) = layer.name.strip_prefix("SketchCraft Paper ") {
                if let Ok([r, g, b]) = rgb(hex) {
                    if img.pixels().all(|p| p.0 == [r, g, b, 255]) {
                        d.paper = hex.into();
                        return Ok(());
                    }
                }
            }
        }
        layer.items.push(Arc::new(image_mark(&img, x, y)?))
    }
    d.layers.push(Arc::new(layer));
    Ok(())
}
fn blend(mode: &str) -> B {
    match mode {
        "multiply" => B::Multiply,
        "screen" => B::Screen,
        "soft-light" => B::SoftLight,
        "darken" => B::Darken,
        "lighten" => B::Lighten,
        "difference" => B::Difference,
        "overlay" => B::Overlay,
        _ => B::Normal,
    }
}
fn pixel(p: PixelData) -> Result<RgbaImage> {
    size(p.width, p.height)?;
    RgbaImage::from_raw(p.width, p.height, p.data).ok_or_else(|| "Invalid PSD pixels".into())
}
pub fn read_psd(name: &str, bytes: &[u8]) -> Result<Document> {
    if bytes.len() < 26 {
        return Err("Incomplete PSD".into());
    }
    let at = |i| u32::from_be_bytes(bytes[i..i + 4].try_into().unwrap());
    size(at(18), at(14))?;
    let mut psd = ag_psd::read_psd(
        bytes,
        &ReadOptions {
            skip_thumbnail: Some(true),
            skip_linked_files_data: Some(true),
            total_memory_limit: Some(128_000_000),
            use_image_data: Some(true),
            ..Default::default()
        },
    )
    .map_err(|e| e.to_string())?;
    let mut d = Document::blank(name, psd.width as u32, psd.height as u32);
    d.layers.clear();
    let layers = psd.children.take().unwrap_or_default();
    let n = layers.len();
    let mode = |l: &PsdLayer| {
        BLENDS
            .into_iter()
            .find(|s| Some(blend(s)) == l.blend_mode || l.blend_mode.is_none())
    };
    if n == 0
        || n > 129
        || layers.iter().any(|l| {
            let a = &l.additional_info;
            l.children.is_some()
                || a.mask.is_some()
                || a.real_mask.is_some()
                || a.effects.is_some()
                || a.vector_mask.is_some()
                || a.adjustment.is_some()
                || a.fill_opacity.unwrap_or(1.) < 1.
                || l.clipping == Some(true)
                || mode(l).is_none()
        })
    {
        return flat(
            name,
            pixel(
                psd.image_data
                    .or(psd.canvas)
                    .ok_or("PSD requires a merged composite")?,
            )?,
        );
    }
    for (i, l) in layers.into_iter().rev().enumerate() {
        let mut layer = Layer::new(l.additional_info.name.as_deref().unwrap_or("Layer"));
        layer.opacity = l.opacity.unwrap_or(1.);
        layer.off = l.hidden.unwrap_or(false);
        layer.blend = mode(&l).unwrap_or("normal").into();
        let img = l
            .image_data
            .or(l.canvas)
            .filter(|p| p.width > 0 && p.height > 0)
            .map(pixel)
            .transpose()?;
        add(
            &mut d,
            layer,
            img,
            l.left.unwrap_or_default(),
            l.top.unwrap_or_default(),
            i + 1 == n,
        )?
    }
    d.validate()?;
    Ok(d)
}
fn pixels(img: RgbaImage) -> PixelData {
    PixelData {
        width: img.width(),
        height: img.height(),
        data: img.into_raw(),
    }
}
fn paper(d: &Document) -> Result<RgbaImage> {
    let [r, g, b] = rgb(&d.paper)?;
    Ok(RgbaImage::from_pixel(
        d.width,
        d.height,
        image::Rgba([r, g, b, 255]),
    ))
}
fn cropped(d: &Document, l: &Layer) -> Result<(u32, u32, RgbaImage)> {
    let p = raster::layer(d, l)?;
    let (mut left, mut top, mut right, mut bottom) = (d.width, d.height, 0, 0);
    for (i, px) in p.pixels().iter().enumerate() {
        if px.alpha() != 0 {
            let x = i as u32 % d.width;
            let y = i as u32 / d.width;
            left = left.min(x);
            top = top.min(y);
            right = right.max(x + 1);
            bottom = bottom.max(y + 1)
        }
    }
    if left >= right || top >= bottom {
        return Ok((0, 0, RgbaImage::new(1, 1)));
    }
    let rect = tiny_skia::IntRect::from_ltrb(left as i32, top as i32, right as i32, bottom as i32)
        .ok_or("Layer bounds")?;
    Ok((
        left,
        top,
        raster::rgba(p.clone_rect(rect).ok_or("Layer crop")?),
    ))
}
pub fn psd(d: &Document) -> Result<Vec<u8>> {
    size(d.width, d.height)?;
    let mut count = 2 * d.width * d.height;
    let mut layers = vec![];
    let mut bg = PsdLayer {
        image_data: Some(pixels(paper(d)?)),
        ..Default::default()
    };
    bg.additional_info.name = Some(format!("SketchCraft Paper {}", d.paper));
    layers.push(bg);
    for l in d.layers.iter().rev() {
        let (x, y, img) = cropped(d, l)?;
        count += img.width() * img.height();
        if count > 36_000_000 {
            return Err("PSD exceeds memory limit. Try ORA.".into());
        }
        let mut out = PsdLayer {
            left: Some(x as f64),
            top: Some(y as f64),
            image_data: Some(pixels(img)),
            hidden: Some(l.off),
            opacity: Some(l.opacity),
            blend_mode: Some(blend(&l.blend)),
            ..Default::default()
        };
        out.additional_info.name = Some(l.name.clone());
        layers.push(out)
    }
    let psd = Psd {
        width: d.width as f64,
        height: d.height as f64,
        image_data: Some(pixels(raster::render(d, true)?)),
        children: Some(layers),
        ..Default::default()
    };
    Ok(ag_psd::write_psd(
        &psd,
        &WriteOptions {
            no_background: Some(true),
            compress: Some(true),
            ..Default::default()
        },
    ))
}
fn xml(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('"', "&quot;")
        .replace('>', "&gt;")
}
pub fn ora(d: &Document) -> Result<Vec<u8>> {
    size(d.width, d.height)?;
    let mut z = ZipWriter::new(Cursor::new(vec![]));
    add_file(&mut z, "mimetype", b"image/openraster")?;
    let mut stack = format!(
        r#"<image version="0.0.3" w="{}" h="{}" name="{}"><stack>"#,
        d.width,
        d.height,
        xml(&d.name)
    );
    let bg = Arc::new(Layer::new(&format!("SketchCraft Paper {}", d.paper)));
    let mut total = 0;
    for (i, l) in d.layers.iter().chain([&bg]).enumerate() {
        let (x, y, img) = if i == d.layers.len() {
            (0, 0, paper(d)?)
        } else {
            cropped(d, l)?
        };
        let path = format!("data/layer{i}.png");
        let png = encode(&img, Png)?;
        total += png.len();
        if total > 64_000_000 {
            return Err("OpenRaster exceeds 64 MB".into());
        }
        add_file(&mut z, &path, &png)?;
        stack += &format!(
            r#"<layer name="{}" x="{x}" y="{y}" opacity="{}" visibility="{}" edit-locked="{}" composite-op="svg:{}" src="{path}"/>"#,
            xml(&l.name),
            l.opacity,
            if l.off { "hidden" } else { "visible" },
            l.locked,
            if l.blend == "normal" {
                "src-over"
            } else {
                &l.blend
            }
        );
    }
    stack += "</stack></image>";
    add_file(&mut z, "stack.xml", stack.as_bytes())?;
    let page = raster::render(d, true)?;
    add_file(&mut z, "mergedimage.png", &encode(&page, Png)?)?;
    add_file(
        &mut z,
        "Thumbnails/thumbnail.png",
        &encode(&image::imageops::thumbnail(&page, 256, 256), Png)?,
    )?;
    Ok(z.finish().map_err(|e| e.to_string())?.into_inner())
}
pub fn archive(name: &str, bytes: &[u8]) -> Result<Document> {
    let mut z = ZipArchive::new(Cursor::new(bytes)).map_err(|e| e.to_string())?;
    if z.len() > 4096 {
        return Err("Too many files".into());
    }
    if z.index_for_name("manifest.json").is_some() {
        return unpack(bytes);
    }
    if entry(&mut z, "mimetype", 128).unwrap_or_default() == b"application/x-krita" {
        return flat(
            name,
            decode(&entry(&mut z, "mergedimage.png", 64_000_000)?, "png")?,
        );
    }
    let xml = entry(&mut z, "stack.xml", 1_000_000)?;
    let tree = roxmltree::Document::parse(
        std::str::from_utf8(&xml).map_err(|_| "Invalid OpenRaster XML")?,
    )
    .map_err(|e| e.to_string())?;
    let root = tree.root_element();
    let val = |k| {
        root.attribute(k)
            .and_then(|s| s.parse().ok())
            .unwrap_or(0u32)
    };
    let (w, h) = (val("w"), val("h"));
    size(w, h)?;
    let mut d = Document::blank(name, w, h);
    d.layers.clear();
    let nodes: Vec<_> = root
        .children()
        .find(|n| n.has_tag_name("stack"))
        .ok_or("No layer stack")?
        .children()
        .filter(|n| n.is_element())
        .collect();
    let mut total = 0u64;
    for (i, node) in nodes.iter().enumerate() {
        let op = node
            .attribute("composite-op")
            .unwrap_or("svg:src-over")
            .trim_start_matches("svg:");
        let op = if op == "src-over" { "normal" } else { op };
        if nodes.len() > 129
            || !node.has_tag_name("layer")
            || !BLENDS.contains(&op)
            || node.children().any(|n| n.has_tag_name("mask"))
        {
            return flat(
                name,
                decode(&entry(&mut z, "mergedimage.png", 64_000_000)?, "png")?,
            );
        }
        let mut l = Layer::new(node.attribute("name").unwrap_or("Layer"));
        let number = |k, default| {
            node.attribute(k).map_or(Ok(default), |v| {
                v.parse::<f64>().map_err(|_| "Invalid layer value")
            })
        };
        l.opacity = number("opacity", 1.)?;
        l.off = node.attribute("visibility") == Some("hidden");
        l.locked = node.attribute("edit-locked") == Some("true");
        l.blend = op.into();
        let img = decode(
            &entry(
                &mut z,
                node.attribute("src").ok_or("Missing image")?,
                64_000_000,
            )?,
            "png",
        )?;
        total += img.width() as u64 * img.height() as u64;
        if total > 48_000_000 {
            return Err("Too many layer pixels".into());
        }
        add(
            &mut d,
            l,
            Some(img),
            number("x", 0.)?,
            number("y", 0.)?,
            i + 1 == nodes.len(),
        )?
    }
    d.validate()?;
    Ok(d)
}
