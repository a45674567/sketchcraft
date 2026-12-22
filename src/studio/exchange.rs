//! Static SVG and single page PDF interchange without external file resolvers.
use super::{layered::flat, model::*, raster};
use crate::Result;
use base64::{engine::general_purpose::STANDARD, Engine};
use flate2::{
    read::GzDecoder,
    write::{GzEncoder, ZlibEncoder},
    Compression,
};
use resvg::usvg;
use serde_json::json;
use std::fmt::Write as _;
use std::{
    io::{Read, Write},
    sync::Arc,
};
fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}
pub fn pdf_page(name: &str, bytes: Vec<u8>, number: usize) -> Result<Document> {
    let pdf = hayro::hayro_syntax::Pdf::new(bytes).map_err(|_| "Unreadable or encrypted PDF")?;
    let pages = pdf.pages();
    let page = pages
        .get(number.saturating_sub(1))
        .ok_or_else(|| format!("Choose a page from 1 to {}", pages.len()))?;
    let (w, h) = page.render_dimensions();
    let scale = 2f32
        .min(8192. / w)
        .min(8192. / h)
        .min((16_000_000. / (w * h)).sqrt());
    if !(1.0..=8192.).contains(&(w * scale)) || !(1.0..=8192.).contains(&(h * scale)) {
        return Err("Invalid PDF page dimensions".into());
    }
    let pix = hayro::render(
        page,
        &hayro::RenderCache::new(),
        &Default::default(),
        &Default::default(),
        &hayro::PixmapSettings {
            x_scale: scale,
            y_scale: scale,
            bg_color: hayro::vello_cpu::color::palette::css::WHITE,
        },
    );
    flat(
        name,
        image::RgbaImage::from_raw(
            pix.width().into(),
            pix.height().into(),
            pix.data_as_u8_slice().to_vec(),
        )
        .ok_or("Invalid page")?,
    )
}
pub fn pdf(d: &Document) -> Result<Vec<u8>> {
    let img = raster::render(d, true)?;
    let mut z = ZlibEncoder::new(Vec::new(), Compression::fast());
    for p in img.pixels() {
        z.write_all(&p.0[..3]).map_err(err)?
    }
    let data = z.finish().map_err(err)?;
    let (w, h) = (d.width as f64 / 2., d.height as f64 / 2.);
    let content = format!("q {w} 0 0 {h} 0 0 cm /Im Do Q\n");
    let mut out = b"%PDF-1.4\n%\xe2\xe3\xcf\xd3\n".to_vec();
    let mut offsets = vec![];
    let mut object = |header: &str, stream: Option<&[u8]>| {
        offsets.push(out.len());
        writeln!(out, "{} 0 obj", offsets.len()).unwrap();
        if let Some(bytes) = stream {
            writeln!(out, "<< {header} /Length {} >>\nstream", bytes.len()).unwrap();
            out.extend(bytes);
            out.extend(b"\nendstream\n")
        } else {
            writeln!(out, "<< {header} >>").unwrap()
        }
        out.extend(b"endobj\n");
    };
    object("/Type /Catalog /Pages 2 0 R", None);
    object("/Type /Pages /Kids [3 0 R] /Count 1", None);
    object(&format!("/Type /Page /Parent 2 0 R /MediaBox [0 0 {w} {h}] /Resources << /XObject << /Im 4 0 R >> >> /Contents 5 0 R"),None);
    object(&format!("/Type /XObject /Subtype /Image /Width {} /Height {} /ColorSpace /DeviceRGB /BitsPerComponent 8 /Filter /FlateDecode",d.width,d.height),Some(&data));
    object("", Some(content.as_bytes()));
    let xref = out.len();
    out.extend(b"xref\n0 6\n0000000000 65535 f \n");
    for n in offsets {
        writeln!(out, "{n:010} 00000 n ").unwrap()
    }
    writeln!(
        out,
        "trailer\n<< /Size 6 /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF"
    )
    .unwrap();
    Ok(out)
}
pub fn svg(d: &Document, compressed: bool) -> Result<Vec<u8>> {
    let (w, h) = (d.width, d.height);
    let mut s = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{h}" viewBox="0 0 {w} {h}"><rect id="sketchcraft-paper" width="100%" height="100%" fill="{}"/>"#,
        d.paper
    );
    for l in d.layers.iter().rev().filter(|l| !l.off) {
        write!(
            s,
            r#"<g style="mix-blend-mode:{}" opacity="{}">"#,
            l.blend, l.opacity
        )
        .unwrap();
        if l.items
            .iter()
            .any(|m| m.mask() || matches!(m.kind.as_str(), "erase" | "pencil"))
        {
            let png = raster::layer(d, l)?.encode_png().map_err(err)?;
            write!(
                s,
                r#"<image width="{w}" height="{h}" href="data:image/png;base64,{}"/>"#,
                STANDARD.encode(png)
            )
            .unwrap()
        } else {
            for m in &l.items {
                let [a, b, c, e, f, g] = m.transform().as_coeffs();
                write!(
                    s,
                    r#"<g opacity="{}" transform="matrix({a} {b} {c} {e} {f} {g})">"#,
                    m.alpha
                )
                .unwrap();
                if let Some(path) = &m.d {
                    if !path
                        .bytes()
                        .all(|v| v.is_ascii_alphanumeric() || b" .,+-".contains(&v))
                    {
                        return Err("Invalid SVG path".into());
                    }
                    if m.vector() {
                        write!(s,r#"<path d="{path}" fill="none" stroke="{}" stroke-width="{}" stroke-linecap="round" stroke-linejoin="round"/>"#,m.color,m.width.unwrap_or(1.)).unwrap()
                    } else {
                        write!(s, r#"<path d="{path}" fill="{}"/>"#, m.color).unwrap()
                    }
                }
                for (x, y, t) in &m.tiles {
                    let bytes = STANDARD.decode(t).map_err(err)?;
                    let (w, h) = png::Decoder::new(bytes.as_slice())
                        .read_info()
                        .map_err(err)?
                        .info()
                        .size();
                    write!(s,r#"<image x="{x}" y="{y}" width="{w}" height="{h}" href="data:image/png;base64,{t}"/>"#).unwrap()
                }
                s += "</g>";
            }
        }
        s += "</g>";
    }
    s += "</svg>";
    if !compressed {
        return Ok(s.into_bytes());
    }
    let mut z = GzEncoder::new(Vec::new(), Compression::fast());
    z.write_all(s.as_bytes()).map_err(err)?;
    z.finish().map_err(err)
}
fn vectors(g: &usvg::Group, d: &mut Document, opacity: f64) -> Option<()> {
    if g.clip_path().is_some()
        || g.mask().is_some()
        || !g.filters().is_empty()
        || g.blend_mode() != usvg::BlendMode::Normal
        || g.opacity().get() != 1. && g.children().len() != 1
    {
        return None;
    }
    let opacity = opacity * g.opacity().get() as f64;
    for item in g.children() {
        let path = match item {
            usvg::Node::Group(group) => {
                vectors(group, d, opacity)?;
                continue;
            }
            usvg::Node::Path(p) => p,
            _ => return None,
        };
        if !path.is_visible() {
            continue;
        }
        let t = path.abs_transform();
        let scale = t.sx.hypot(t.ky);
        let (paint, a, width) = match (path.stroke(), path.fill()) {
            (Some(s), None)
                if s.dasharray().is_none()
                    && (scale - t.kx.hypot(t.sy)).abs() < 1e-5
                    && (t.sx * t.kx + t.ky * t.sy).abs() < 1e-5 =>
            {
                (s.paint(), s.opacity(), Some(s.width().get() * scale))
            }
            (None, Some(f)) if f.rule() == usvg::FillRule::NonZero => {
                (f.paint(), f.opacity(), None)
            }
            _ => return None,
        };
        let usvg::Paint::Color(c) = paint else {
            return None;
        };
        let color = format!("#{:02x}{:02x}{:02x}", c.red, c.green, c.blue);
        if path.id() == "sketchcraft-paper"
            && width.is_none()
            && d.layers[0].items.is_empty()
            && a.get() == 1.
            && opacity == 1.
        {
            let r = path.abs_bounding_box()?;
            if r.x() == 0.
                && r.y() == 0.
                && r.width() == d.width as f32
                && r.height() == d.height as f32
            {
                d.paper = color;
                continue;
            }
        }
        let map = |mut p: tiny_skia::Point| {
            t.map_point(&mut p);
            [p.x as f64, p.y as f64]
        };
        let mut nodes: Vec<Node> = vec![];
        let mut closed = false;
        use tiny_skia::PathSegment::*;
        for seg in path.data().segments() {
            if closed || nodes.len() > 4096 {
                return None;
            }
            match seg {
                MoveTo(p) if nodes.is_empty() => nodes.push(Node::corner(map(p))),
                LineTo(p) => nodes.push(Node::corner(map(p))),
                CubicTo(q, r, p) => {
                    nodes.last_mut()?.b = map(q);
                    let mut n = Node::corner(map(p));
                    n.a = map(r);
                    nodes.push(n)
                }
                QuadTo(q, p) => {
                    let q = map(q);
                    let mut next = Node::corner(map(p));
                    let prev = nodes.last_mut()?;
                    for (i, v) in q.iter().enumerate() {
                        prev.b[i] = (prev.p[i] + 2. * v) / 3.;
                        next.a[i] = (next.p[i] + 2. * v) / 3.
                    }
                    nodes.push(next)
                }
                Close => {
                    closed = true;
                    if nodes.len() > 3 && nodes.first()?.p == nodes.last()?.p {
                        nodes[0].a = nodes.pop()?.a
                    }
                }
                _ => return None,
            }
        }
        let mut m:Mark=serde_json::from_value(json!({"kind":"curve","color":color,"alpha":opacity*a.get()as f64,"width":width.unwrap_or(1.),"box":[0.,0.,0.,0.]})).ok()?;
        m.nodes = nodes;
        m.closed = closed || width.is_none();
        m.curve().ok()?;
        if width.is_none() {
            m.kind = "path".into();
            m.width = None;
            m.nodes.clear();
            m.closed = false
        }
        d.layer(0).items.push(Arc::new(m));
    }
    Some(())
}
pub fn read_svg(name: &str, data: &[u8]) -> Result<Document> {
    let mut plain = Vec::new();
    let data = if data.starts_with(&[31, 139]) {
        GzDecoder::new(data)
            .take(32_000_001)
            .read_to_end(&mut plain)
            .map_err(err)?;
        &plain[..]
    } else {
        data
    };
    if data.len() > 32_000_000 {
        return Err("SVG exceeds 32 MB".into());
    }
    let xml = std::str::from_utf8(data).map_err(err)?;
    if xml.contains("<!ENTITY") || xml.contains("<script") || xml.contains("<foreignObject") {
        return Err("Choose a static SVG".into());
    }
    let mut resolvers = usvg::Resolvers::default();
    resolvers.image_href.resolve_string = Box::new(|_, _, _| None);
    let tree = usvg::Tree::from_str(xml, &Default::default(), &resolvers).map_err(err)?;
    let size = tree.size().to_int_size();
    let (w, h) = (size.width(), size.height());
    if w > 8192 || h > 8192 || w * h > 16_777_216 {
        return Err("SVG dimensions exceed 16 megapixels".into());
    }
    let mut doc = Document::blank(name, w, h);
    if vectors(tree.root(), &mut doc, 1.).is_some()
        && !doc.layers[0].items.is_empty()
        && doc.validate().is_ok()
    {
        return Ok(doc);
    }
    let mut pix = tiny_skia::Pixmap::new(w, h).ok_or("Invalid SVG page")?;
    resvg::render(&tree, tiny_skia::Transform::identity(), &mut pix.as_mut());
    flat(name, raster::rgba(pix))
}
