//! Retained native viewport. Only visible object IDs cross the bridge each frame.
//! Pixels are premultiplied for Vello. Colors and blending are in display sRGB.
use crate::{OutlinePart, Result, Sample};
use base64::{engine::general_purpose::STANDARD, Engine};
use serde::Deserialize;
use std::{
    collections::{HashMap, HashSet},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
};
use vello_gpu::{
    kurbo::{Affine, BezPath, Cap, Join, Rect, Stroke},
    peniko::{BlendMode, Color, Compose, Extend, Mix},
    Image, ImageSource, Scene, TextureBindings, TextureId, TextureRegion,
};
use wgpu::{Device, Queue, TextureFormat, TextureView};

const IMAGE_LIMIT: usize = 128 * 1024 * 1024;
const GEOMETRY_LIMIT: usize = 96 * 1024 * 1024;
#[derive(Deserialize)]
pub(crate) struct Frame {
    // CSS display size, top offset of the canvas, artboard size, camera matrix
    pub(crate) screen: [f64; 2],
    pub(crate) top: f64,
    pub(crate) paper: String,
    pub(crate) board: [f64; 2],
    pub(crate) camera: [f64; 6],
    #[serde(default)]
    pub(crate) grain: bool,
    #[serde(default)]
    pub(crate) dark: bool,
    pub(crate) layers: Vec<Layer>,
    #[serde(default)]
    pub(crate) add: Vec<(u32, Object)>,
    pub(crate) moving: Option<(u32, f64, f64)>,
    pub(crate) live: Option<Live>,
}
#[derive(Deserialize)]
pub(crate) struct Layer {
    pub(crate) ids: Vec<u32>,
    #[serde(default)]
    pub(crate) mask: Vec<u32>,
    pub(crate) opacity: f32,
    pub(crate) blend: String,
}
#[derive(Deserialize)]
pub(crate) struct Object {
    pub(crate) kind: String,
    pub(crate) color: String,
    pub(crate) alpha: f32,
    pub(crate) transform: [f64; 6],
    pub(crate) width: Option<f64>,
    pub(crate) d: Option<String>,
    pub(crate) seed: Option<u32>,
    #[serde(default)]
    pub(crate) tiles: Vec<(f64, f64, String)>,
}
#[derive(Deserialize)]
pub(crate) struct Live {
    pub(crate) layer: usize,
    pub(crate) kind: String,
    pub(crate) color: String,
    pub(crate) alpha: f32,
    pub(crate) width: f64,
    pub(crate) seed: u32,
    pub(crate) smoothing: f64,
    pub(crate) points: Vec<Sample>,
    #[serde(default)]
    pub(crate) offset: usize,
    pub(crate) prediction: Option<Sample>,
    pub(crate) d: Option<String>,
}
struct Tile {
    x: f64,
    y: f64,
    w: u32,
    h: u32,
    id: TextureId,
    view: TextureView,
}
impl Tile {
    fn paint(&self, repeat: bool, alpha: f32) -> Image {
        Image {
            image: ImageSource::external_texture(self.id, TextureRegion::Full, true),
            sampler: Default::default(),
        }
        .with_alpha(alpha)
        .with_extend(if repeat { Extend::Repeat } else { Extend::Pad })
    }
}
struct Cached {
    path: Option<BezPath>,
    color: Color,
    transform: Affine,
    stroke: Option<Stroke>,
    clip: bool,
    erase: bool,
    alpha: f32,
    tiles: Vec<Tile>,
    pattern: Option<Tile>,
}
fn rgb(hex: &str) -> Result<[u8; 3]> {
    let val = u32::from_str_radix(hex.strip_prefix('#').ok_or("Expected hex color")?, 16)
        .map_err(|e| e.to_string())?;
    Ok([(val >> 16) as u8, (val >> 8) as u8, val as u8])
}
fn color(hex: &str, alpha: f32) -> Result<Color> {
    let [r, g, b] = rgb(hex)?;
    Ok(Color::from_rgba8(r, g, b, (alpha * 255.).round() as u8))
}
fn mix(s: &str) -> Result<Mix> {
    Ok(match s {
        "normal" => Mix::Normal,
        "multiply" => Mix::Multiply,
        "screen" => Mix::Screen,
        "overlay" => Mix::Overlay,
        "darken" => Mix::Darken,
        "lighten" => Mix::Lighten,
        "soft-light" => Mix::SoftLight,
        "difference" => Mix::Difference,
        _ => return Err("Unsupported blend".into()),
    })
}
fn stroke(width: f64) -> Stroke {
    Stroke::new(width)
        .with_caps(Cap::Round)
        .with_join(Join::Round)
}
fn erase(scene: &mut Scene, yes: bool) {
    scene.set_blend_mode(BlendMode::new(
        Mix::Normal,
        if yes {
            Compose::DestOut
        } else {
            Compose::SrcOver
        },
    ))
}

impl Cached {
    fn draw(
        &self,
        scene: &mut Scene,
        bindings: &mut TextureBindings,
        camera: Affine,
        board: &Rect,
    ) {
        if self.clip {
            scene.set_transform(camera);
            scene.push_clip_rect(board)
        }
        let transform = camera * self.transform;
        scene.set_transform(transform);
        erase(scene, self.erase);
        if let Some(path) = &self.path {
            if let Some(texture) = &self.pattern {
                bindings.insert(texture.id, texture.view.clone());
                scene.set_paint(texture.paint(true, self.alpha));
            } else {
                scene.set_paint(self.color)
            }
            if let Some(style) = &self.stroke {
                scene.set_stroke(style.clone());
                scene.stroke_path(path);
            } else {
                scene.fill_path(path)
            }
        }
        for tile in &self.tiles {
            bindings.insert(tile.id, tile.view.clone());
            scene.set_transform(transform * Affine::translate((tile.x, tile.y)));
            scene.set_paint(tile.paint(false, self.alpha));
            scene.fill_rect(&Rect::new(0., 0., tile.w as f64, tile.h as f64));
        }
        erase(scene, false);
        if self.clip {
            scene.pop_clip()
        }
    }
    fn costs(&self) -> (usize, usize) {
        let bytes = self
            .tiles
            .iter()
            .chain(self.pattern.iter())
            .map(|t| t.w as usize * t.h as usize * 4)
            .sum();
        let geometry = self
            .path
            .as_ref()
            .map_or(0, |p| std::mem::size_of_val(p.elements()));
        (bytes, geometry)
    }
}
/// A Vulkan device and its persistent Vello resources. No platform window ownership.
pub struct Renderer {
    pub device: Device,
    pub queue: Queue,
    renderer: vello_gpu::Renderer,
    resources: vello_gpu::Resources,
    cache: HashMap<u32, Cached>,
    next_texture: u64,
    failed: Arc<AtomicBool>,
    grain: Option<Tile>,
    pencil: Option<(u32, [u8; 3], Tile)>,
    ink: Vec<Sample>,
}
pub fn instance() -> wgpu::Instance {
    let mut desc = wgpu::InstanceDescriptor::new_without_display_handle();
    desc.backends = wgpu::Backends::VULKAN;
    wgpu::Instance::new(desc)
}
pub fn adapter(
    instance: &wgpu::Instance,
    surface: Option<&wgpu::Surface<'_>>,
) -> Result<wgpu::Adapter> {
    pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        compatible_surface: surface,
        power_preference: wgpu::PowerPreference::HighPerformance,
        ..Default::default()
    }))
    .map_err(|e| e.to_string())
}
impl Renderer {
    pub fn new(
        adapter: &wgpu::Adapter,
        format: TextureFormat,
        width: u32,
        height: u32,
    ) -> Result<Self> {
        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("SketchCraft"),
            ..Default::default()
        }))
        .map_err(|e| e.to_string())?;
        let failed = Arc::new(AtomicBool::new(false));
        let error = failed.clone();
        device.on_uncaptured_error(Arc::new(move |e: wgpu::Error| {
            eprintln!("Graphics error: {e}");
            error.store(true, Ordering::Release)
        }));
        let lost = failed.clone();
        device.set_device_lost_callback(move |_, _| lost.store(true, Ordering::Release));
        let (renderer, resources) = vello_gpu::Renderer::new(
            &device,
            &queue,
            &vello_gpu::RenderTargetConfig {
                format,
                width: width as u16,
                height: height as u16,
            },
        );
        if failed.load(Ordering::Acquire) {
            return Err("GPU setup failed".into());
        }
        Ok(Self {
            device,
            queue,
            renderer,
            resources,
            failed,
            cache: Default::default(),
            next_texture: 0,
            grain: None,
            pencil: None,
            ink: Vec::new(),
        })
    }
    fn upload(&mut self, w: u32, h: u32, mut data: Vec<u8>, x: f64, y: f64) -> Tile {
        for px in data.as_chunks_mut::<4>().0 {
            let a = u16::from(px[3]);
            for c in &mut px[..3] {
                *c = ((u16::from(*c) * a + 127) / 255) as u8;
            }
        }
        let size = wgpu::Extent3d {
            width: w,
            height: h,
            depth_or_array_layers: 1,
        };
        let texture = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("SketchCraft RGBA"),
            size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::COPY_DST | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        self.queue.write_texture(
            texture.as_image_copy(),
            &data,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(4 * w),
                rows_per_image: None,
            },
            size,
        );
        self.next_texture += 1;
        Tile {
            x,
            y,
            w,
            h,
            id: TextureId(self.next_texture),
            view: texture.create_view(&Default::default()),
        }
    }
    fn noise(&mut self, mut seed: u32, pencil: Option<[u8; 3]>) -> Tile {
        let size = if pencil.is_some() { 96 } else { 180 };
        let mut bytes = Vec::with_capacity(size * size * 4);
        for _ in 0..size * size {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            let n = (seed >> 24) as u8;
            if let Some(rgb) = pencil {
                bytes.extend(rgb);
                bytes.push(if n < 45 {
                    0
                } else {
                    80 + ((seed >> 16) as u8 & 167)
                });
            } else {
                bytes.extend([n, n, n, 40])
            }
        }
        self.upload(size as u32, size as u32, bytes, 0., 0.)
    }
    fn prepare(&mut self, o: Object, used: &mut (usize, usize)) -> Result<Cached> {
        let path =
            o.d.as_deref()
                .map(BezPath::from_svg)
                .transpose()
                .map_err(|e| e.to_string())?;
        let mut tiles = vec![];
        for (x, y, b64) in o.tiles {
            let bytes = STANDARD.decode(b64).map_err(|e| e.to_string())?;
            let mut decoder = png::Decoder::new(bytes.as_slice());
            decoder
                .set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
            let mut png = decoder.read_info().map_err(|e| e.to_string())?;
            let (w, h) = png.info().size();
            if w > 8192
                || h > 8192
                || w == 0
                || h == 0
                || used.0 + w as usize * h as usize * 4 > IMAGE_LIMIT
            {
                return Err("GPU image limit".into());
            }
            let mut data = vec![0; png.output_buffer_size()];
            let info = png.next_frame(&mut data).map_err(|e| e.to_string())?;
            if info.color_type == png::ColorType::Rgb {
                data = data
                    .as_chunks::<3>()
                    .0
                    .iter()
                    .flat_map(|c| [c[0], c[1], c[2], 255])
                    .collect();
            } else if info.color_type != png::ColorType::Rgba {
                return Err("Unsupported PNG".into());
            }
            used.0 += data.len();
            tiles.push(self.upload(w, h, data, x, y));
        }
        let pattern = if o.kind == "pencil" {
            Some(self.noise(o.seed.unwrap_or(0), Some(rgb(&o.color)?)))
        } else {
            None
        };
        let entry = Cached {
            path,
            tiles,
            pattern,
            color: color(&o.color, o.alpha)?,
            alpha: o.alpha,
            transform: Affine::new(o.transform),
            stroke: matches!(o.kind.as_str(), "rect" | "ellipse" | "line" | "curve")
                .then(|| stroke(o.width.unwrap_or(1.))),
            clip: o.kind == "path",
            erase: matches!(o.kind.as_str(), "erase" | "maskRestore"),
        };
        used.1 += entry.costs().1;
        if entry.pattern.is_some() {
            used.0 += 96 * 96 * 4
        }
        if used.0 > IMAGE_LIMIT || used.1 > GEOMETRY_LIMIT {
            return Err("GPU scene limit".into());
        }
        Ok(entry)
    }
    fn begin_mask(
        &self,
        l: &Layer,
        scene: &mut Scene,
        bindings: &mut TextureBindings,
        camera: Affine,
        board: &Rect,
    ) -> Result<()> {
        scene.reset_transform();
        scene.push_blend_layer(BlendMode::new(Mix::Normal, Compose::DestOut));
        for id in &l.mask {
            self.cache
                .get(id)
                .ok_or("Missing mask")?
                .draw(scene, bindings, camera, board);
        }
        Ok(())
    }
    pub fn render(&mut self, target: &TextureView, input: &str) -> Result<()> {
        let mut frame: Frame = serde_json::from_str(input).map_err(|e| e.to_string())?;
        // The web layer advances offset only after a successful presentation.
        // Keep raw samples separate from smoothing and speculative preview tails.
        if let Some(live) = frame.live.as_mut().filter(|l| l.d.is_none()) {
            if live.offset > self.ink.len() || live.offset + live.points.len() > 32768 {
                return Err("Invalid ink delta".into());
            }
            self.ink.truncate(live.offset);
            self.ink.append(&mut live.points);
            live.points.clone_from(&self.ink);
        } else {
            self.ink.clear();
        }
        self.render_frame(target, frame)
    }
    #[cfg(all(feature = "studio", any(target_os = "android", target_os = "linux")))]
    pub(crate) fn resident(&self, id: u32) -> bool {
        self.cache.contains_key(&id)
    }
    pub(crate) fn render_frame(&mut self, target: &TextureView, mut frame: Frame) -> Result<()> {
        // Native frames already contain all samples. Only the compatibility
        // client needs the delta accumulator above.
        if let Some(live) = frame.live.as_mut().filter(|l| l.d.is_none()) {
            if let Some(tail) = live.prediction {
                live.points.push(tail)
            }
        }
        let (w, h) = (target.texture().width(), target.texture().height());
        if w > 8192 || h > 8192 || frame.screen.iter().any(|x| *x <= 0.) {
            return Err("Invalid viewport".into());
        }
        let visible: HashSet<_> = frame
            .layers
            .iter()
            .flat_map(|l| l.ids.iter().chain(&l.mask).copied())
            .collect();
        let mut used = (0, 0);
        self.cache.retain(|id, entry| {
            if !visible.contains(id) {
                return false;
            }
            let (i, p) = entry.costs();
            used.0 += i;
            used.1 += p;
            true
        });
        for (id, obj) in frame.add {
            if !self.cache.contains_key(&id) {
                let entry = self.prepare(obj, &mut used)?;
                self.cache.insert(id, entry);
            }
        }
        let mut scene = Scene::new(w as u16, h as u16);
        let mut bindings = TextureBindings::new();
        let screen =
            Affine::scale_non_uniform(w as f64 / frame.screen[0], h as f64 / frame.screen[1])
                * Affine::translate((0., frame.top));
        let camera = screen * Affine::new(frame.camera);
        scene.set_paint(if frame.dark {
            Color::from_rgb8(21, 25, 29)
        } else {
            Color::from_rgb8(241, 242, 238)
        });
        scene.fill_rect(&Rect::new(0., 0., w as f64, h as f64));
        let board = Rect::new(0., 0., frame.board[0], frame.board[1]);
        scene.set_transform(camera);
        scene.set_paint(color(&frame.paper, 1.)?);
        scene.fill_rect(&board);
        for (i, l) in frame.layers.iter().enumerate().rev() {
            let live = frame.live.as_mut().filter(|v| v.layer == i);
            if l.opacity == 0. || (l.ids.is_empty() && live.is_none()) {
                continue;
            }
            scene.reset_transform();
            scene.push_layer(
                None,
                Some(BlendMode::new(mix(&l.blend)?, Compose::SrcOver)),
                Some(l.opacity),
                None,
                None,
            );
            for id in &l.ids {
                let obj = self.cache.get(id).ok_or("Missing visible object")?;
                let mut tr = camera;
                if let Some((m, dx, dy)) = frame.moving {
                    if m == *id {
                        tr *= Affine::translate((dx, dy));
                    }
                }
                obj.draw(&mut scene, &mut bindings, tr, &board);
            }
            let is_mask = live
                .as_ref()
                .is_some_and(|v| matches!(v.kind.as_str(), "maskHide" | "maskRestore"));
            let masked = !l.mask.is_empty() || is_mask;
            // Accumulate hidden coverage separately. Restoring removes coverage
            // from this inner layer without modifying any underlying mark.
            if is_mask {
                self.begin_mask(l, &mut scene, &mut bindings, camera, &board)?;
            }
            if let Some(live) = live {
                let paint = if live.kind == "pencil" {
                    let pigment = rgb(&live.color)?;
                    if !matches!(&self.pencil,Some((seed,c,_)) if *seed==live.seed && *c==pigment) {
                        self.pencil =
                            Some((live.seed, pigment, self.noise(live.seed, Some(pigment))));
                    }
                    let tile = &self.pencil.as_ref().unwrap().2;
                    bindings.insert(tile.id, tile.view.clone());
                    Some(tile.paint(true, live.alpha))
                } else {
                    None
                };
                live.draw(&mut scene, camera, paint)?;
            }
            if masked {
                if !is_mask {
                    self.begin_mask(l, &mut scene, &mut bindings, camera, &board)?;
                }
                scene.pop_layer();
            }
            scene.pop_layer();
        }
        if frame.grain {
            if self.grain.is_none() {
                self.grain = Some(self.noise(582, None))
            }
            let tile = self.grain.as_ref().unwrap();
            bindings.insert(tile.id, tile.view.clone());
            scene.set_transform(camera);
            scene.push_blend_layer(BlendMode::new(Mix::Overlay, Compose::SrcOver));
            scene.set_paint(tile.paint(true, 1.));
            scene.fill_rect(&board);
            scene.pop_layer();
        }
        let mut encoder = self.device.create_command_encoder(&Default::default());
        self.renderer
            .render(
                &scene,
                &mut self.resources,
                &mut encoder,
                vello_gpu::RenderTarget {
                    view: target,
                    depth_view: None,
                },
                &bindings,
                Default::default(),
            )
            .map_err(|e| e.to_string())?;
        self.queue.submit([encoder.finish()]);
        if self.failed.load(Ordering::Acquire) {
            return Err("GPU rejected frame".into());
        }
        Ok(())
    }
}
impl Live {
    fn draw(&mut self, scene: &mut Scene, camera: Affine, paint: Option<Image>) -> Result<()> {
        scene.set_transform(camera);
        if let Some(pattern) = paint {
            scene.set_paint(pattern)
        } else {
            scene.set_paint(color(
                &self.color,
                if self.kind == "soft" {
                    self.alpha * 0.6
                } else {
                    self.alpha
                },
            )?)
        }
        if let Some(d) = &self.d {
            scene.set_stroke(stroke(self.width));
            scene.stroke_path(&BezPath::from_svg(d).map_err(|e| e.to_string())?);
            return Ok(());
        }
        let samples = &mut self.points;
        let pull = smoothing_pull(self.smoothing);
        for i in 1..samples.len().saturating_sub(1) {
            for j in 0..2 {
                samples[i][j] = samples[i - 1][j] + pull * (samples[i][j] - samples[i - 1][j]);
            }
        }
        // Build directly into Kurbo instead of formatting and reparsing SVG on every move.
        let mut path = BezPath::new();
        crate::emit_outline(samples, self.width, &self.kind, |part| match part {
            OutlinePart::Quad([a, b, c, d]) => {
                path.move_to(a);
                path.line_to(b);
                path.line_to(c);
                path.line_to(d);
                path.close_path();
            }
            OutlinePart::Dot(x, y, r) => {
                let k = 0.5522847498307936 * r;
                path.move_to((x - r, y));
                path.curve_to((x - r, y - k), (x - k, y - r), (x, y - r));
                path.curve_to((x + k, y - r), (x + r, y - k), (x + r, y));
                path.curve_to((x + r, y + k), (x + k, y + r), (x, y + r));
                path.curve_to((x - k, y + r), (x - r, y + k), (x - r, y));
                path.close_path();
            }
        });
        erase(scene, matches!(self.kind.as_str(), "erase" | "maskRestore"));
        scene.fill_path(&path);
        erase(scene, false);
        Ok(())
    }
}
use photocraft_paint::dynamics::smoothing_pull;
