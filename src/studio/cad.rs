//! Planar ASCII DXF. CAD uses a Y-up axis, drawing coordinates are Y-down.
use super::model::*;
use crate::Result;
use std::{collections::BTreeMap, fmt::Write, sync::Arc};
use vello_gpu::kurbo::{flatten, BezPath, PathEl};

pub fn write(d: &Document) -> Result<Vec<u8>> {
    let mut text = String::from(
        "0\nSECTION\n2\nHEADER\n9\n$ACADVER\n1\nAC1009\n0\nENDSEC\n0\nSECTION\n2\nENTITIES\n",
    );
    let mut total = 0;
    for (i, l) in d
        .layers
        .iter()
        .enumerate()
        .filter(|(_, l)| !l.off && l.opacity > 0.)
    {
        let label: String = l
            .name
            .chars()
            .take(24)
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
            .collect();
        let name = format!("L{}_{label}", i + 1);
        for m in l.items.iter().filter(|m| m.vector() && m.alpha > 0.) {
            let path = BezPath::from_svg(m.d.as_deref().ok_or("Missing vector")?)
                .map_err(|_| "Invalid path")?;
            let mut points = Vec::new();
            let mut closed = false;
            flatten(m.transform() * path, 0.25, |el| match el {
                PathEl::MoveTo(p) | PathEl::LineTo(p) => {
                    if points.len() <= 4096 {
                        points.push(p)
                    }
                }
                PathEl::ClosePath => closed = true,
                _ => (),
            });
            if closed && points.first() == points.last() {
                points.pop();
            }
            total += points.len();
            if points.len() > 4096 || total > 150000 {
                return Err("Too many DXF vertices".into());
            }
            writeln!(
                text,
                "0\nPOLYLINE\n8\n{name}\n66\n1\n10\n0\n20\n0\n30\n0\n70\n{}",
                u8::from(closed)
            )
            .unwrap();
            for p in points {
                writeln!(
                    text,
                    "0\nVERTEX\n8\n{name}\n10\n{:.6}\n20\n{:.6}\n30\n0",
                    p.x,
                    d.height as f64 - p.y
                )
                .unwrap()
            }
            writeln!(text, "0\nSEQEND\n8\n{name}").unwrap();
        }
    }
    if total == 0 {
        return Err("DXF requires visible linework".into());
    }
    text += "0\nENDSEC\n0\nEOF\n";
    Ok(text.replace('\n', "\r\n").into_bytes())
}
#[derive(Default)]
struct Poly {
    layer: String,
    closed: bool,
    pts: Vec<[f64; 2]>,
}
pub fn read(name: &str, data: &[u8]) -> Result<Document> {
    if data.len() > 12_000_000 || data.contains(&0) {
        return Err("Use an ASCII DXF up to 12 MB".into());
    }
    let text = std::str::from_utf8(data).map_err(|_| "Invalid DXF encoding")?;
    let mut lines = text.lines().map(str::trim);
    let mut pairs = vec![];
    while let Some(code) = lines.next() {
        if code.is_empty() {
            continue;
        }
        let code = code.parse::<u16>().map_err(|_| "Invalid DXF group")?;
        pairs.push((code, lines.next().ok_or("Missing DXF value")?));
        if pairs.len() > 800000 {
            return Err("DXF too large".into());
        }
    }
    let mut inside = false;
    let mut poly = None::<Poly>;
    let mut items = vec![];
    let mut i = 0;
    let mut total = 0;
    while i < pairs.len() {
        let (code, kind) = pairs[i];
        i += 1;
        if code != 0 {
            continue;
        }
        let start = i;
        while i < pairs.len() && pairs[i].0 != 0 {
            i += 1
        }
        let fields = &pairs[start..i];
        let get = |k| fields.iter().find(|(c, _)| *c == k).map(|(_, v)| *v);
        if kind == "SECTION" {
            inside = get(2) == Some("ENTITIES");
            continue;
        }
        if kind == "ENDSEC" {
            inside = false;
            continue;
        }
        if !inside {
            continue;
        }
        let num = |s: &str| {
            s.parse::<f64>()
                .ok()
                .filter(|v| v.abs() <= 1e10)
                .ok_or("Invalid DXF coordinate")
        };
        let n = |k| num(get(k).unwrap_or(""));
        let mut p = Poly {
            layer: get(8).unwrap_or("0").chars().take(50).collect(),
            closed: n(70).unwrap_or(0.) as i32 & 1 != 0,
            pts: vec![],
        };
        if matches!(kind, "LWPOLYLINE" | "VERTEX")
            && fields.iter().any(|(k, v)| *k == 42 && num(v) != Ok(0.))
        {
            return Err("Expand bulged polylines into arcs first".into());
        }
        match kind {
            "LINE" => p.pts = vec![[n(10)?, n(20)?], [n(11)?, n(21)?]],
            "POLYLINE" => {
                poly = Some(p);
                continue;
            }
            "VERTEX" => {
                if let Some(ref mut path) = poly {
                    path.pts.push([n(10)?, n(20)?]);
                    if path.pts.len() > 4096 {
                        return Err("DXF polyline too long".into());
                    }
                }
                continue;
            }
            "SEQEND" => {
                if let Some(path) = poly.take() {
                    p = path
                } else {
                    continue;
                }
            }
            "LWPOLYLINE" => {
                let mut x = None;
                for (k, s) in fields {
                    match k {
                        10 => x = Some(num(s)?),
                        20 => p.pts.push([x.take().ok_or("Missing X")?, num(s)?]),
                        _ => (),
                    }
                }
            }
            "CIRCLE" | "ARC" => {
                p.closed = kind == "CIRCLE";
                let r = n(40)?;
                let (x, y) = (n(10)?, n(20)?);
                let start = if p.closed { 0. } else { n(50)? };
                let sweep = if p.closed {
                    360.
                } else {
                    (n(51)? - start).rem_euclid(360.)
                };
                let segments = (sweep / 5.).ceil().max(2.) as usize;
                for j in 0..segments + usize::from(!p.closed) {
                    let angle = (start + sweep * j as f64 / segments as f64).to_radians();
                    p.pts.push([x + r * angle.cos(), y + r * angle.sin()])
                }
            }
            _ => continue,
        }
        total += p.pts.len();
        if total > 150000 || !(2..=4096).contains(&p.pts.len()) {
            return Err("Invalid DXF vertex count".into());
        }
        items.push(p);
    }
    if items.is_empty() {
        return Err("No supported 2D linework".into());
    }
    let (mut min, mut max) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
    for p in items.iter().flat_map(|e| &e.pts) {
        for j in 0..2 {
            min[j] = min[j].min(p[j]);
            max[j] = max[j].max(p[j]);
        }
    }
    let scale = 1f64.min(4063. / (max[0] - min[0]).max(max[1] - min[1]));
    let mut doc = Document::blank(
        name,
        32 + ((max[0] - min[0]) * scale).ceil() as u32,
        32 + ((max[1] - min[1]) * scale).ceil() as u32,
    );
    let mut layers = BTreeMap::new();
    doc.layers.clear();
    for p in items {
        let index = *layers.entry(p.layer.clone()).or_insert_with(|| {
            doc.layers.push(Arc::new(Layer::new(&p.layer)));
            doc.layers.len() - 1
        });
        let mut m:Mark=serde_json::from_value(serde_json::json!({"kind":"curve","box":[0,0,0,0],"width":1,"color":"#152633","alpha":1})).map_err(|e|e.to_string())?;
        m.closed = p.closed && p.pts.len() > 2;
        m.nodes = p
            .pts
            .into_iter()
            .map(|[x, y]| Node::corner([16. + (x - min[0]) * scale, 16. + (max[1] - y) * scale]))
            .collect();
        m.curve()?;
        doc.layer(index).items.push(Arc::new(m));
    }
    doc.validate()?;
    Ok(doc)
}
