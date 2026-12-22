//! Native document model. Untouched objects are shared by history snapshots.
//! Extra fields are preserved for round trips through the v1 editor.
use crate::{gpu, Command, Kernel, Result, Sample};
use base64::{engine::general_purpose::STANDARD, Engine};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::sync::{
    atomic::{AtomicU32, Ordering},
    Arc,
};
use vello_gpu::kurbo::{Affine, BezPath, Point, Rect, Shape};

fn id() -> u32 {
    static NEXT: AtomicU32 = AtomicU32::new(1);
    NEXT.fetch_add(1, Ordering::Relaxed)
}
fn one() -> f64 {
    1.
}
pub fn rgb(s: &str) -> Result<[u8; 3]> {
    if s.len() != 7 || !s.starts_with('#') || !s.is_ascii() {
        return Err("Invalid color".into());
    }
    let v = u32::from_str_radix(&s[1..], 16).map_err(|_| "Invalid color")?;
    Ok([(v >> 16) as u8, (v >> 8) as u8, v as u8])
}
pub const BLENDS: [&str; 8] = [
    "normal",
    "multiply",
    "screen",
    "overlay",
    "darken",
    "lighten",
    "soft-light",
    "difference",
];
#[derive(Clone, Serialize, Deserialize, Debug)]
pub struct Node {
    pub p: [f64; 2],
    pub a: [f64; 2],
    pub b: [f64; 2],
    pub smooth: bool,
}
impl Node {
    pub fn corner(p: [f64; 2]) -> Self {
        Self {
            p,
            a: p,
            b: p,
            smooth: false,
        }
    }
    pub fn drag(&mut self, handle: usize, p: [f64; 2]) {
        if handle == 0 {
            for (i, val) in p.iter().enumerate() {
                let d = val - self.p[i];
                self.a[i] += d;
                self.b[i] += d
            }
            self.p = p
        } else {
            let (active, other) = if handle == 1 {
                (&mut self.a, &mut self.b)
            } else {
                (&mut self.b, &mut self.a)
            };
            *active = p;
            if self.smooth {
                *other = [2. * self.p[0] - p[0], 2. * self.p[1] - p[1]]
            }
        }
    }
}
#[derive(Clone, Serialize, Deserialize, Debug)]
pub struct Mark {
    #[serde(skip, default = "id")]
    pub id: u32,
    pub kind: String,
    pub color: String,
    pub alpha: f64,
    #[serde(rename = "box")]
    pub bounds: [f64; 4],
    #[serde(default)]
    pub x: f64,
    #[serde(default)]
    pub y: f64,
    #[serde(default = "one")]
    pub scale: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub width: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub seed: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub d: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tiles: Vec<(f64, f64, String)>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub points: Vec<Sample>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub nodes: Vec<Node>,
    #[serde(default)]
    pub closed: bool,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}
impl Mark {
    pub fn renew(&mut self) {
        self.id = id()
    }
    pub fn mask(&self) -> bool {
        matches!(self.kind.as_str(), "maskHide" | "maskRestore")
    }
    pub fn vector(&self) -> bool {
        matches!(self.kind.as_str(), "rect" | "line" | "ellipse" | "curve")
    }
    pub fn transform(&self) -> Affine {
        let [x, y, u, v] = self.bounds;
        let f = (1. - self.scale) * 0.5;
        Affine::new([
            self.scale,
            0.,
            0.,
            self.scale,
            self.x + (x + u) * f,
            self.y + (y + v) * f,
        ])
    }
    pub fn rect(&self) -> Rect {
        let [x, y, u, v] = self.bounds;
        self.transform().transform_rect_bbox(Rect::new(x, y, u, v))
    }
    pub(crate) fn object(&self) -> gpu::Object {
        gpu::Object {
            kind: self.kind.clone(),
            color: self.color.clone(),
            alpha: self.alpha as f32,
            transform: self.transform().as_coeffs(),
            width: self.width,
            d: self.d.clone(),
            seed: self.seed,
            tiles: self.tiles.clone(),
        }
    }
    pub fn curve(&mut self) -> Result<()> {
        if self.nodes.len() < if self.closed { 3 } else { 2 } || self.nodes.len() > 4096 {
            return Err("Invalid curve".into());
        }
        let mut path = BezPath::new();
        let old = self.transform().as_coeffs();
        let [x, y] = self.nodes[0].p;
        let mut d = format!("M{x} {y}");
        path.move_to((x, y));
        for i in 1..self.nodes.len() + usize::from(self.closed) {
            let [a, b] = self.nodes[i - 1].b;
            let next = &self.nodes[i % self.nodes.len()];
            let [c, e] = next.a;
            let [x, y] = next.p;
            d += &format!("C{a} {b} {c} {e} {x} {y}");
            path.curve_to((a, b), (c, e), (x, y));
        }
        if self.closed {
            d.push('Z')
        }
        let r = path
            .bounding_box()
            .inflate(self.width.unwrap_or(1.) / 2., self.width.unwrap_or(1.) / 2.);
        self.bounds = [r.x0, r.y0, r.x1, r.y1];
        let new = self.transform().as_coeffs();
        self.x += old[4] - new[4];
        self.y += old[5] - new[5];
        self.d = Some(d);
        self.renew();
        Ok(())
    }
    pub fn stroke(
        kind: &str,
        points: Vec<Sample>,
        color: &str,
        width: f64,
        alpha: f64,
        smoothing: f64,
        grid: f64,
    ) -> Result<Self> {
        let a = points.first().ok_or("Missing stroke")?;
        let b = points.last().unwrap();
        let seed = id();
        let geometry = matches!(kind, "rect" | "ellipse" | "line");
        let cmd = if geometry {
            Command::Shape {
                kind: kind.into(),
                rect: [a[0], a[1], b[0], b[1]],
                grid,
            }
        } else {
            Command::Stroke {
                kind: if kind.starts_with("mask") {
                    "ink"
                } else {
                    kind
                }
                .into(),
                points: points.clone(),
                width,
                smoothing,
                rgb: rgb(color)?,
                seed,
                tip: None,
            }
        };
        let mut raw = Kernel::default().command(cmd)?;
        raw["kind"] = kind.into();
        raw["color"] = color.into();
        raw["alpha"] = alpha.into();
        raw["width"] = width.into();
        raw["seed"] = seed.into();
        raw["smoothing"] = smoothing.into();
        let mut m: Mark = serde_json::from_value(raw).map_err(|e| e.to_string())?;
        if geometry {
            for (i, z) in m.bounds.iter_mut().enumerate() {
                *z += if i < 2 { -width / 2. } else { width / 2. }
            }
        }
        m.points = points;
        Ok(m)
    }
    pub(crate) fn covers(&self, p: Point) -> bool {
        let q = self.transform().inverse() * p;
        if let Some(d) = &self.d {
            return BezPath::from_svg(d).is_ok_and(|path| path.winding(q) != 0);
        }
        self.tiles.iter().any(|(x, y, encoded)| {
            let (u, v) = (q.x - x, q.y - y);
            if u < 0. || v < 0. {
                return false;
            }
            let Ok(bytes) = STANDARD.decode(encoded) else {
                return false;
            };
            let Ok(mut decoder) = png::Decoder::new(bytes.as_slice()).read_info() else {
                return false;
            };
            let (w, h) = decoder.info().size();
            if u >= w as f64 || v >= h as f64 {
                return false;
            }
            if decoder.info().color_type == png::ColorType::Rgb {
                return true;
            }
            for _ in 0..v as u32 {
                if !matches!(decoder.next_row(), Ok(Some(_))) {
                    return false;
                }
            }
            decoder
                .next_row()
                .ok()
                .flatten()
                .and_then(|row| row.data().get(u as usize * 4 + 3).copied())
                .is_some_and(|a| a > 0)
        })
    }
    pub fn hit(&self, p: Point, r: f64) -> bool {
        if self.mask() || self.kind == "erase" || !self.rect().inflate(r, r).contains(p) {
            return false;
        }
        let Some(d) = &self.d else {
            return self.covers(p);
        };
        let Ok(path) = BezPath::from_svg(d) else {
            return false;
        };
        let q = self.transform().inverse() * p;
        if !self.vector() && path.winding(q) != 0 {
            return true;
        }
        use vello_gpu::kurbo::ParamCurveNearest;
        let tolerance = r / self.scale + self.width.unwrap_or_default() * 0.5;
        let hit = path
            .segments()
            .any(|s| s.nearest(q, 0.5).distance_sq <= tolerance * tolerance);
        hit
    }
}
#[derive(Clone, Serialize, Deserialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Layer {
    pub name: String,
    pub opacity: f64,
    #[serde(default)]
    pub off: bool,
    #[serde(default)]
    pub locked: bool,
    #[serde(default)]
    pub mask_off: bool,
    #[serde(default = "normal")]
    pub blend: String,
    pub items: Vec<Arc<Mark>>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}
fn normal() -> String {
    "normal".into()
}
impl Layer {
    pub fn new(name: &str) -> Self {
        Self {
            name: name.into(),
            opacity: 1.,
            off: false,
            locked: false,
            mask_off: false,
            blend: normal(),
            items: vec![],
            extra: Map::new(),
        }
    }
}
#[derive(Clone, Serialize, Deserialize, Debug)]
pub struct Document {
    pub version: u32,
    pub name: String,
    pub width: u32,
    pub height: u32,
    pub paper: String,
    #[serde(default)]
    pub grain: bool,
    pub layers: Vec<Arc<Layer>>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}
impl Document {
    pub fn blank(name: &str, width: u32, height: u32) -> Self {
        Self {
            version: 1,
            name: name.into(),
            width,
            height,
            paper: "#ffffff".into(),
            grain: false,
            layers: vec![Arc::new(Layer::new("Layer 1"))],
            extra: Map::new(),
        }
    }
    pub fn sample() -> Self {
        serde_json::from_str(include_str!("../../assets/alpine.json")).expect("Alpine Lake asset")
    }
    pub fn layer(&mut self, i: usize) -> &mut Layer {
        Arc::make_mut(&mut self.layers[i])
    }
    pub fn validate(&self) -> Result<()> {
        rgb(&self.paper)?;
        if self.version != 1
            || self.name.encode_utf16().count() > 100
            || !(1..=8192).contains(&self.width)
            || !(1..=8192).contains(&self.height)
            || !(1..=128).contains(&self.layers.len())
        {
            return Err("Unsupported project dimensions, layers or version".into());
        }
        let mut count = 0;
        let mut pixels = 0u64;
        for l in &self.layers {
            if !BLENDS.contains(&l.blend.as_str())
                || !(0.0..=1.0).contains(&l.opacity)
                || l.name.encode_utf16().count() > 100
            {
                return Err("Invalid layer".into());
            }
            for m in &l.items {
                count += 1;
                rgb(&m.color)?;
                if count > 100000
                    || !(0.0..=1.).contains(&m.alpha)
                    || !(0.01..=100.).contains(&m.scale)
                    || m.x.abs() > 1e12
                    || m.y.abs() > 1e12
                    || m.bounds.iter().any(|x| x.abs() > 1.01e12)
                    || m.points.len() > 32768
                    || m.tiles.len() > 128
                    || m.width.is_some_and(|w| !(0.1..=256.).contains(&w))
                    || !matches!(
                        m.kind.as_str(),
                        "ink"
                            | "pencil"
                            | "marker"
                            | "paint"
                            | "soft"
                            | "erase"
                            | "maskHide"
                            | "maskRestore"
                            | "line"
                            | "curve"
                            | "ellipse"
                            | "rect"
                            | "path"
                            | "image"
                    )
                {
                    return Err("Invalid drawing object".into());
                }
                if m.kind == "pencil" && m.seed.is_none() {
                    return Err("Pencil needs a seed".into());
                }
                if let Some(raw) = m.extra.get("tip") {
                    let tip: crate::Tip = serde_json::from_value(raw.clone())
                        .map_err(|_| "Invalid brush settings")?;
                    tip.apply(&mut Default::default())?;
                    if m.kind != "paint"
                        || m.extra
                            .get("brushName")
                            .and_then(Value::as_str)
                            .is_none_or(|s| s.encode_utf16().count() > 30)
                    {
                        return Err("Invalid brush".into());
                    }
                }
                if m.kind == "curve" {
                    let mut checked = (**m).clone();
                    checked.curve()?;
                    if checked.d.as_deref().and_then(|p| BezPath::from_svg(p).ok())
                        != m.d.as_deref().and_then(|p| BezPath::from_svg(p).ok())
                    {
                        return Err("Inconsistent curve".into());
                    }
                }
                if let Some(d) = &m.d {
                    BezPath::from_svg(d).map_err(|_| "Invalid path")?;
                } else if m.tiles.is_empty() {
                    return Err("Missing pixels".into());
                }
                for (x, y, t) in &m.tiles {
                    if x.abs() > 1.01e12 || y.abs() > 1.01e12 {
                        return Err("Invalid tile".into());
                    }
                    let data = STANDARD.decode(t).map_err(|_| "Invalid image")?;
                    let decoder = png::Decoder::new(data.as_slice())
                        .read_info()
                        .map_err(|_| "Invalid PNG")?;
                    let (w, h) = decoder.info().size();
                    pixels += u64::from(w) * u64::from(h);
                    if w > 8192 || h > 8192 || pixels > 48000000 {
                        return Err("Project image limit".into());
                    }
                }
            }
        }
        Ok(())
    }
}
impl Mark {
    /// Give coincident handles a screen-space target without moving a control point.
    pub fn handles(&self, i: usize, zoom: f64) -> [[f64; 2]; 3] {
        let n = &self.nodes[i];
        let mut targets = [n.p, n.a, n.b];
        for (j, dir) in [(1, -1isize), (2, 1)] {
            if targets[j] != n.p {
                continue;
            }
            let k = i as isize + dir;
            let v = if self.closed || k >= 0 && (k as usize) < self.nodes.len() {
                let other = self.nodes[k.rem_euclid(self.nodes.len() as isize) as usize].p;
                [other[0] - n.p[0], other[1] - n.p[1]]
            } else {
                [dir as f64, 0.]
            };
            let distance = v[0].hypot(v[1]).max(1e-6);
            let f = 25. / (zoom * self.scale * distance);
            targets[j] = [n.p[0] + v[0] * f, n.p[1] + v[1] * f];
        }
        targets
    }
    pub fn convert_shape(&mut self) -> Result<()> {
        if !matches!(self.kind.as_str(), "rect" | "line" | "ellipse") {
            return Err("Choose a geometric shape".into());
        }
        let [mut x, mut y, mut u, mut v] = self.bounds;
        let w = self.width.unwrap_or(1.) / 2.;
        x += w;
        y += w;
        u -= w;
        v -= w;
        let (a, b) = ((x + u) / 2., (y + v) / 2.);
        self.closed = self.kind != "line";
        self.nodes = match self.kind.as_str() {
            "line" => {
                let path = BezPath::from_svg(self.d.as_ref().ok_or("Line missing")?)
                    .map_err(|_| "Invalid line")?;
                path.elements()
                    .iter()
                    .filter_map(|e| match e {
                        vello_gpu::kurbo::PathEl::MoveTo(p)
                        | vello_gpu::kurbo::PathEl::LineTo(p) => Some(Node::corner([p.x, p.y])),
                        _ => None,
                    })
                    .collect()
            }
            "rect" => [[x, y], [u, y], [u, v], [x, v]].map(Node::corner).to_vec(),
            _ => {
                let k = 0.5522847498307936;
                let (dx, dy) = ((u - a) * k, (v - b) * k);
                [
                    ([a, y], dx, 0.),
                    ([u, b], 0., dy),
                    ([a, v], -dx, 0.),
                    ([x, b], 0., -dy),
                ]
                .map(|(p, h, j)| Node {
                    p,
                    a: [p[0] - h, p[1] - j],
                    b: [p[0] + h, p[1] + j],
                    smooth: true,
                })
                .to_vec()
            }
        };
        self.kind = "curve".into();
        self.points.clear();
        self.curve()
    }
    pub(super) fn toggle_smooth(&mut self, i: usize) {
        if self.nodes[i].smooth {
            self.nodes[i].smooth = false;
            return;
        }
        let n = self.nodes.len();
        let a = if i > 0 {
            i - 1
        } else if self.closed {
            n - 1
        } else {
            0
        };
        let b = if i + 1 < n {
            i + 1
        } else if self.closed {
            0
        } else {
            i
        };
        let divisor = if i == a || i == b { 3. } else { 6. };
        for k in 0..2 {
            let delta = (self.nodes[b].p[k] - self.nodes[a].p[k]) / divisor;
            let node = &mut self.nodes[i];
            node.smooth = true;
            node.a[k] = node.p[k] - delta;
            node.b[k] = node.p[k] + delta;
        }
    }
    pub fn split(&mut self, i: usize) -> Result<()> {
        if i >= self.nodes.len() || i + 1 == self.nodes.len() && !self.closed {
            return Err("Choose a segment".into());
        }
        let j = (i + 1) % self.nodes.len();
        let mid = |a: [f64; 2], b: [f64; 2]| [(a[0] + b[0]) / 2., (a[1] + b[1]) / 2.];
        let (a, b) = (&self.nodes[i], &self.nodes[j]);
        let (p, q, r) = (mid(a.p, a.b), mid(a.b, b.a), mid(b.a, b.p));
        let (u, v) = (mid(p, q), mid(q, r));
        self.nodes[i].b = p;
        self.nodes[j].a = r;
        self.nodes.insert(
            i + 1,
            Node {
                p: mid(u, v),
                a: u,
                b: v,
                smooth: true,
            },
        );
        self.curve()
    }
}
