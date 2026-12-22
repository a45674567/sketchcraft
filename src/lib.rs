//! Shared Android JNI / browser WebAssembly geometry and paint kernel.
//! All public geometry is in document units. Paint is always sampled at 1 px/unit.
use base64::{engine::general_purpose::STANDARD, Engine};
use craft_geom::{shapes, snap, Point, Rect};
use photocraft_color::PixelFormat;
use photocraft_geom::TILE_SIZE;
use photocraft_paint::{
    brush::{BrushSettings, Pattern, PatternStyle, Texture},
    dynamics::smoothing_pull,
    render::render_stroke,
    StrokePoint,
};
use photocraft_raster::Surface;
use rstar::{RTree, RTreeObject, AABB};
use serde::Deserialize;
use serde_json::{json, Value};
use std::{cell::RefCell, fmt::Write};

const LIMIT: f64 = 1e12;
type Sample = [f64; 6]; // x, y, pressure, tiltX, tiltY, time in ms
type Result<T> = std::result::Result<T, String>;

// Studio settings use the same percent and degree units as the sliders.
#[derive(Clone, serde::Serialize, Deserialize)]
struct Tip {
    hardness: u8,
    flow: u8,
    spacing: u8,
    roundness: u8,
    angle: i16,
    texture: Option<PatternStyle>,
    depth: u8,
    scale: u16,
    pressure: bool,
    transfer: bool,
}
impl Tip {
    fn apply(&self, brush: &mut BrushSettings) -> Result<()> {
        if self.hardness > 100
            || self.depth > 100
            || !(1..=100).contains(&self.flow)
            || !(5..=150).contains(&self.spacing)
            || !(10..=100).contains(&self.roundness)
            || !(-90..=90).contains(&self.angle)
            || !(25..=300).contains(&self.scale)
        {
            return Err("Invalid brush settings".into());
        }
        brush.hardness = f32::from(self.hardness) / 100.;
        brush.flow = f32::from(self.flow) / 100.;
        brush.spacing = f32::from(self.spacing) / 100.;
        brush.roundness = f32::from(self.roundness) / 100.;
        brush.angle = f32::from(self.angle);
        brush.pressure_size = self.pressure;
        brush.pressure_opacity = self.transfer;
        if let Some(style) = self.texture {
            brush.texture = Texture {
                enabled: true,
                pattern: Pattern::Procedural {
                    style,
                    size: 128,
                    seed: 721,
                },
                depth: f32::from(self.depth) / 100.,
                scale: f32::from(self.scale) / 100.,
                ..Texture::default()
            };
        }
        Ok(())
    }
}
#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
enum Command {
    Index {
        boxes: Vec<[f64; 4]>,
    },
    Patch {
        updates: Vec<(usize, [f64; 4])>,
    },
    Query {
        rect: [f64; 4],
    },
    Shape {
        kind: String,
        rect: [f64; 4],
        grid: f64,
    },
    Stroke {
        kind: String,
        points: Vec<Sample>,
        width: f64,
        smoothing: f64,
        rgb: [u8; 3],
        seed: u32,
        tip: Option<Tip>,
    },
}
#[derive(Clone, PartialEq)]
struct Entry(usize, AABB<[f64; 2]>);
impl RTreeObject for Entry {
    type Envelope = AABB<[f64; 2]>;
    fn envelope(&self) -> Self::Envelope {
        self.1
    }
}
#[derive(Default)]
pub struct Kernel {
    index: RTree<Entry>,
    envelopes: Vec<AABB<[f64; 2]>>,
}

fn bounds([x, y, u, v]: [f64; 4]) -> Result<AABB<[f64; 2]>> {
    if [x, y, u, v].iter().any(|c| c.abs() > LIMIT + 10000.) {
        return Err("Coordinate out of range".into());
    }
    Ok(AABB::from_corners([x, y], [u, v]))
}
impl Kernel {
    pub fn run(&mut self, input: &str) -> Result<Value> {
        if input.len() > 16_000_000 {
            return Err("Command too large".into());
        }
        let cmd: Command = serde_json::from_str(input).map_err(|e| e.to_string())?;
        self.command(cmd)
    }
    fn command(&mut self, cmd: Command) -> Result<Value> {
        match cmd {
            Command::Index { boxes } => {
                let entries = boxes
                    .into_iter()
                    .enumerate()
                    .map(|(i, b)| Ok(Entry(i, bounds(b)?)))
                    .collect::<Result<Vec<_>>>()?;
                self.envelopes = entries.iter().map(|e| e.1).collect();
                self.index = RTree::bulk_load(entries);
                Ok(json!(true))
            }
            Command::Patch { updates } => {
                // Validate the complete batch before changing the index. Existing slots
                // are replaced, and new slots must be dense and consecutive.
                let mut len = self.envelopes.len();
                let entries = updates
                    .into_iter()
                    .map(|(i, b)| {
                        if i > len || i >= 100000 {
                            return Err("Invalid index slot".into());
                        }
                        if i == len {
                            len += 1
                        }
                        Ok(Entry(i, bounds(b)?))
                    })
                    .collect::<Result<Vec<_>>>()?;
                for entry in entries {
                    let i = entry.0;
                    if i == self.envelopes.len() {
                        self.envelopes.push(entry.1)
                    } else {
                        let old = self.envelopes[i];
                        if old == entry.1 {
                            continue;
                        }
                        self.index.remove(&Entry(i, old));
                        self.envelopes[i] = entry.1;
                    }
                    self.index.insert(entry);
                }
                Ok(json!(true))
            }
            Command::Query { rect } => Ok(json!(self
                .index
                .locate_in_envelope_intersecting(&bounds(rect)?)
                .map(|i| i.0)
                .collect::<Vec<_>>())),
            Command::Shape { kind, rect, grid } => {
                bounds(rect)?;
                let f = |x, y| snap::snap_point_to_grid(Point::new(x, y), grid.clamp(0., 1024.));
                let (a, b) = (f(rect[0], rect[1]), f(rect[2], rect[3]));
                let r = Rect::from_points(a, b);
                let d = match kind.as_str() {
                    "line" => format!("M{} {}L{} {}", a.x, a.y, b.x, b.y),
                    "rect" => shapes::rectangle(r).to_bezpath().to_svg(),
                    "ellipse" => shapes::ellipse(r).to_bezpath().to_svg(),
                    _ => return Err("Unknown geometry".into()),
                };
                Ok(json!({"d":d,"box":[r.x0,r.y0,r.x1,r.y1]}))
            }
            Command::Stroke {
                kind,
                mut points,
                width,
                smoothing,
                rgb,
                seed,
                tip,
            } => {
                if points.is_empty()
                    || points.len() > 32768
                    || !(0.1..=256.).contains(&width)
                    || !(0.0..=1.).contains(&smoothing)
                {
                    return Err("Invalid stroke parameters".into());
                }
                let mut length = 0.;
                let mut bbox = [LIMIT, LIMIT, -LIMIT, -LIMIT];
                let mut prev = points[0];
                let n = points.len();
                let pull = smoothing_pull(smoothing);
                for (i, p) in points.iter_mut().enumerate() {
                    if p[0].abs() > LIMIT || p[1].abs() > LIMIT || p[5].abs() > 1e15 {
                        return Err("Stroke out of range".into());
                    }
                    for j in 0..2 {
                        if i + 1 < n {
                            p[j] = prev[j] + pull * (p[j] - prev[j])
                        }
                        bbox[j] = bbox[j].min(p[j] - width);
                        bbox[j + 2] = bbox[j + 2].max(p[j] + width);
                    }
                    p[2] = p[2].clamp(0., 1.);
                    p[3] = p[3].clamp(-90., 90.);
                    p[4] = p[4].clamp(-90., 90.);
                    length += (prev[0] - p[0]).hypot(prev[1] - p[1]);
                    prev = *p;
                }
                match kind.as_str() {
                    "paint" | "soft" | "erase" => {
                        // Cap both storage and CPU work before invoking the rasterizer.
                        let tiles = (0..2)
                            .map(|i| (bbox[i + 2] / 256.).floor() - (bbox[i] / 256.).floor() + 1.)
                            .product::<f64>();
                        if tiles > 128. || length * width > 2_000_000. || length > 120000. {
                            return Err(
                                "Brush mark too large. Zoom in or use shorter strokes.".into()
                            );
                        }
                        paint(
                            &points,
                            bbox,
                            width,
                            rgb,
                            kind == "soft",
                            seed,
                            tip.as_ref(),
                        )
                    }
                    "ink" | "pencil" | "marker" => {
                        Ok(json!({"d":outline(&points,width,&kind), "box":bbox}))
                    }
                    _ => Err("Unknown brush".into()),
                }
            }
        }
    }
}
// Keep committed SVGs and live GPU paths on the same pressure and tilt curve.
enum OutlinePart {
    Quad([(f64, f64); 4]),
    Dot(f64, f64, f64),
}
fn emit_outline(points: &[Sample], width: f64, kind: &str, mut emit: impl FnMut(OutlinePart)) {
    let mut last = None;
    for p in points {
        let tilt = p[3].hypot(p[4]).min(90.) / 90.;
        let r = width
            * 0.5
            * match kind {
                "marker" => 0.8 + 0.2 * p[2],
                "pencil" => (0.16 + 0.84 * p[2]) * (1. + tilt),
                _ => 0.18 + 0.82 * p[2],
            };
        let (x, y) = (p[0], p[1]);
        // Circles and clockwise connecting quads form a single nonzero fill.
        if let Some((u, v, s)) = last {
            let (dx, dy): (f64, f64) = (x - u, y - v);
            let l = dx.hypot(dy);
            if l > 0.0001 {
                let (a, b) = (-dy / l, dx / l);
                emit(OutlinePart::Quad([
                    (u + a * s, v + b * s),
                    (u - a * s, v - b * s),
                    (x - a * r, y - b * r),
                    (x + a * r, y + b * r),
                ]));
            }
        }
        emit(OutlinePart::Dot(x, y, r));
        last = Some((x, y, r));
    }
}
fn outline(points: &[Sample], width: f64, kind: &str) -> String {
    let mut path = String::new();
    emit_outline(points, width, kind, |part| match part {
        OutlinePart::Quad([(a, b), (c, d), (e, f), (g, h)]) => {
            let _ = write!(
                path,
                "M{a:.4} {b:.4}L{c:.4} {d:.4}L{e:.4} {f:.4}L{g:.4} {h:.4}Z"
            );
        }
        OutlinePart::Dot(x, y, r) => {
            let _ = write!(
                path,
                "M{:.4} {y:.4}a{r:.4} {r:.4} 0 1 1 {:.4} 0a{r:.4} {r:.4} 0 1 1 {:.4} 0Z",
                x - r,
                r * 2.,
                -r * 2.
            );
        }
    });
    path
}
fn paint(
    pts: &[Sample],
    bbox: [f64; 4],
    width: f64,
    rgb: [u8; 3],
    soft: bool,
    seed: u32,
    tip: Option<&Tip>,
) -> Result<Value> {
    // Rebase around an aligned origin so PhotoCraft's i32 addresses remain local.
    let z = TILE_SIZE as i64;
    let ox = (pts[0][0].floor() as i64).div_euclid(z) * z;
    let oy = (pts[0][1].floor() as i64).div_euclid(z) * z;
    let samples: Vec<_> = pts
        .iter()
        .map(|p| {
            let mut s = StrokePoint::new(p[0] - ox as f64, p[1] - oy as f64, p[2] as f32);
            s.tilt_x = p[3] as f32;
            s.tilt_y = p[4] as f32;
            s.time = p[5];
            s
        })
        .collect();
    let [r, g, b] = rgb.map(|v| v as f32 / 255.);
    let mut brush = BrushSettings {
        size: width as f32,
        hardness: if soft { 0.05 } else { 1. },
        color: [r, g, b, 1.],
        pressure_size: true,
        seed: u64::from(seed),
        ..Default::default()
    };
    if let Some(tip) = tip {
        tip.apply(&mut brush)?;
    }
    let mut surface = Surface::new(PixelFormat::RGBA8);
    render_stroke(&mut surface, &brush, &samples, None, false, 1.);
    surface.prune();
    let mut tiles = Vec::new();
    for (key, tile) in surface.tiles() {
        let mut buf = Vec::new();
        let mut enc = png::Encoder::new(&mut buf, z as u32, z as u32);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        enc.set_compression(png::Compression::Fast);
        enc.write_header()
            .and_then(|mut w| w.write_image_data(&tile.bytes()))
            .map_err(|e| e.to_string())?;
        tiles.push(json!([
            ox + i64::from(key.tx) * z,
            oy + i64::from(key.ty) * z,
            STANDARD.encode(buf)
        ]));
    }
    Ok(json!({"tiles":tiles,"box":bbox}))
}

thread_local! {
    static ENGINE:RefCell<Kernel>=RefCell::new(Kernel::default());
}
pub fn execute(input: &str) -> String {
    ENGINE
        .with(|k| {
            k.borrow_mut()
                .run(input)
                .unwrap_or_else(|error| json!({"error":error}))
        })
        .to_string()
}
#[cfg(all(target_os = "android", not(feature = "studio")))]
#[no_mangle]
pub extern "system" fn Java_org_sketchcraft_Studio_kernel(
    mut env: jni::JNIEnv,
    _: jni::objects::JClass,
    input: jni::objects::JString,
) -> jni::sys::jstring {
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let text: String = env.get_string(&input).map_err(|_| ())?.into();
        env.new_string(execute(&text))
            .map(|s| s.into_raw())
            .map_err(|_| ())
    }));
    result
        .ok()
        .and_then(|r| r.ok())
        .unwrap_or(std::ptr::null_mut())
}
#[cfg(target_arch = "wasm32")]
mod wasm {
    use super::*;
    thread_local! {static BUFFER:RefCell<Vec<u8>>=const{RefCell::new(Vec::new())};}
    #[no_mangle]
    pub extern "C" fn reserve(n: usize) -> *mut u8 {
        BUFFER.with(|b| {
            let mut v = b.borrow_mut();
            v.resize(n, 0);
            v.as_mut_ptr()
        })
    }
    #[no_mangle]
    pub extern "C" fn invoke() -> usize {
        BUFFER.with(|b| {
            let mut v = b.borrow_mut();
            *v = execute(std::str::from_utf8(&v).unwrap_or("")).into_bytes();
            v.len()
        })
    }
    #[no_mangle]
    pub extern "C" fn result() -> *const u8 {
        BUFFER.with(|b| b.borrow().as_ptr())
    }
}

#[cfg(all(target_os = "android", not(feature = "studio")))]
mod android;
#[cfg(not(target_arch = "wasm32"))]
pub mod gpu;

#[cfg(all(feature = "studio", any(target_os = "android", target_os = "linux")))]
pub mod studio;
