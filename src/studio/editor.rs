use super::{files, model::*, raster};
use crate::{gpu, Result, Sample};
use egui::{Event, Modifiers, PointerButton, Pos2};
use std::{collections::BTreeMap, path::PathBuf, sync::Arc};
use vello_gpu::kurbo::{Affine, Point, Rect, Vec2};

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub enum Panel {
    #[default]
    None,
    Files,
    Export,
    Brush,
    Studio,
    Quick,
    Actions,
    Snap,
    Pen,
    Clipboard,
    Layers,
    Color,
    New,
    Artboard,
    RenameLayer,
    SaveBrush,
    View,
    Guide,
    Licenses,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Down,
    Move,
    Up,
    Cancel,
    Hover,
    Leave,
}
#[derive(Clone, Copy, Debug)]
pub struct Contact {
    pub phase: Phase,
    pub finger: bool,
    pub id: i32,
    pub barrel: bool,
    pub sample: Sample,
}
#[derive(Clone)]
pub struct Snapshot {
    pub doc: Document,
    pub layer: usize,
    pub selected: Option<usize>,
}
impl Snapshot {
    pub fn new(doc: Document) -> Self {
        Self {
            doc,
            layer: 0,
            selected: None,
        }
    }
    pub fn current(&self) -> &Layer {
        &self.doc.layers[self.layer]
    }
    pub fn edit(&mut self) -> &mut Layer {
        self.doc.layer(self.layer)
    }
    pub fn selection(&self) -> Option<&Mark> {
        self.selected
            .and_then(|i| self.current().items.get(i).map(|m| m.as_ref()))
    }
}
enum Drag {
    Ink(&'static str, Vec<Sample>),
    Pan(Point, Vec2),
    View(Point, Point, f64, f64),
    Move(Point, Vec2),
    Node(usize, usize, Arc<Mark>),
    Curve(Node, Point),
    Pick(bool),
}
mod autosave;
mod commands;
pub use commands::Workspace;
mod gestures;
mod prediction;
mod snapping;
mod viewport;
mod wheel;
use gestures::{Fingers, Picker};
pub use gestures::{PenSettings, SideButton};
pub use snapping::Snapping;
pub(crate) use wheel::SECTORS;
pub struct Editor {
    saving: Option<std::thread::JoinHandle<Result<()>>>,
    viewport: viewport::Viewport,
    view_next: bool,
    preserve_recovery: bool,
    pub recognize: bool,
    pub delay: f64,
    pub node: usize,
    pub quick_center: Option<Point>,
    deadline: Option<f64>,
    held_at: Option<Point>,
    pub library: super::brush::Library,
    pub state: Snapshot,
    pub history: Vec<Snapshot>,
    pub redo: Vec<Snapshot>,
    pub tool: &'static str,
    pub width: f64,
    pub alpha: f64,
    pub smoothing: f64,
    pub snap: Snapping,
    targets: snapping::Targets,
    pub pen: PenSettings,
    pub prediction_source: &'static str,
    predicted: Option<Sample>,
    predicted_at: f64,
    finger_owner: Option<(i32, Point)>,
    wheel: Option<wheel::Wheel>,
    pub(crate) aim: Option<usize>,
    picker: Option<Picker>,
    original: Option<Drag>,
    rest: Option<Point>,
    ink_moved: bool,
    hover_until: f64,
    temporary_erase: bool,
    pub color: [u8; 3],
    pub zoom: f64,
    pub angle: f64,
    pub offset: Vec2,
    pub stage: Rect,
    pub dark: bool,
    pub device_dark: bool,
    pub renderer_name: &'static str,
    pub space_pan: bool,
    pub workspace: Workspace,
    pub(super) drafts: super::controls::Drafts,
    pub panels: bool,
    pub panel: Panel,
    pub status: String,
    pub dir: PathBuf,
    pub(super) transfer: super::transfers::Transfer,
    pub(super) revision: u64,
    #[cfg(target_os = "android")]
    pub(super) use_picker: bool,
    pub dirty: bool,
    pub dirty_at: f64,
    pub time: f64,
    pub cursor: Option<Point>,
    pub new_size: [u32; 2],
    pub pdf_page: usize,
    pub place: bool,
    pub next_name: String,
    pub finger_ink: bool,
    pub pressure: f64,
    pub clipboard: Option<Layer>,
    pub events: Vec<Event>,
    pub fit_next: bool,
    pub first: Vec<Node>,
    pub preview: Option<Mark>,
    drag: Option<Drag>,
    owner: Option<i32>,
    ui_owner: Option<i32>,
    fingers: Fingers,
    barrel: bool,
}
#[derive(serde::Serialize, serde::Deserialize)]
struct Preferences {
    #[serde(default)]
    workspace: Workspace,
    dark: bool,
    finger_ink: bool,
    pressure: f64,
    recognize: bool,
    delay: f64,
    smoothing: f64,
    width: f64,
    alpha: f64,
    color: [u8; 3],
    #[serde(default, skip_serializing)]
    grid: f64,
    snap: Option<Snapping>,
    #[serde(default)]
    pen: PenSettings,
}
impl Editor {
    pub fn new(dir: PathBuf) -> Self {
        let file = dir.join(".recovery.sketchcraft");
        let mut preserve_recovery = false;
        let (doc, status) = if file.exists() {
            match files::open(&file) {
                Ok(d) => (d, "Recovered".into()),
                Err(e) => {
                    preserve_recovery = true;
                    (Document::sample(), format!("Recovery failed: {e}"))
                }
            }
        } else {
            (Document::sample(), "Ready".into())
        };
        let mut editor = Self {
            state: Snapshot::new(doc),
            saving: None,
            viewport: Default::default(),
            view_next: false,
            preserve_recovery,
            recognize: true,
            delay: 0.45,
            node: 0,
            quick_center: None,
            deadline: None,
            held_at: None,
            library: super::brush::Library::new(&dir),
            history: vec![],
            redo: vec![],
            tool: "ink",
            width: 8.,
            alpha: 1.,
            smoothing: 0.3,
            snap: Snapping::default(),
            targets: Default::default(),
            pen: PenSettings::default(),
            prediction_source: "Waiting for pen",
            predicted: None,
            predicted_at: 0.,
            finger_owner: None,
            wheel: None,
            aim: None,
            picker: None,
            original: None,
            rest: None,
            ink_moved: false,
            hover_until: 0.,
            temporary_erase: false,
            color: [24, 58, 67],
            zoom: 1.,
            angle: 0.,
            offset: Vec2::ZERO,
            stage: Rect::ZERO,
            dark: false,
            device_dark: false,
            renderer_name: "Vulkan · wgpu",
            space_pan: false,
            workspace: Workspace {
                device_theme: true,
                ..Default::default()
            },
            drafts: Default::default(),
            panels: true,
            panel: Panel::None,
            status,
            dir,
            transfer: Default::default(),
            revision: 0,
            #[cfg(target_os = "android")]
            use_picker: true,
            dirty: false,
            dirty_at: 0.,
            time: 0.,
            cursor: None,
            new_size: [1600, 1200],
            pdf_page: 1,
            place: false,
            next_name: "Untitled".into(),
            finger_ink: false,
            pressure: 1.,
            clipboard: None,
            events: vec![],
            fit_next: true,
            first: vec![],
            preview: None,
            drag: None,
            owner: None,
            ui_owner: None,
            fingers: Default::default(),
            barrel: false,
        };
        let prefs = editor.dir.join(".settings.json");
        if let Some(p) = std::fs::read(prefs)
            .ok()
            .and_then(|b| serde_json::from_slice::<Preferences>(&b).ok())
        {
            editor.dark = p.dark;
            editor.workspace = p.workspace;
            editor.finger_ink = p.finger_ink;
            editor.pressure = p.pressure.clamp(0.45, 2.);
            editor.recognize = p.recognize;
            editor.delay = p.delay.clamp(0.25, 0.9);
            editor.smoothing = p.smoothing.clamp(0., 1.);
            editor.width = p.width.clamp(1., 256.);
            editor.alpha = p.alpha.clamp(0.01, 1.);
            editor.color = p.color;
            editor.pen = p.pen;
            editor.snap = p
                .snap
                .unwrap_or_else(|| {
                    let enabled = p.grid > 0.;
                    Snapping {
                        show: enabled,
                        grid: enabled,
                        step: if enabled { p.grid.round() as u16 } else { 25 },
                        ..Default::default()
                    }
                })
                .checked();
        }
        editor
    }
    pub(super) fn outline_preview(&self) -> Option<&[Sample]> {
        if let Some(Drag::Ink("lasso" | "smudge", points)) = &self.drag {
            Some(points)
        } else {
            None
        }
    }
    pub fn hex(&self) -> String {
        let [r, g, b] = self.color;
        format!("#{r:02x}{g:02x}{b:02x}")
    }
    pub fn camera(&self) -> Affine {
        Affine::translate(self.offset) * Affine::rotate(self.angle) * Affine::scale(self.zoom)
    }
    pub fn anchor(&mut self, p: Point, q: Point, z: f64, a: f64) {
        self.zoom = z.clamp(0.01, 128.);
        self.angle = a;
        self.offset += p - self.camera() * q
    }
    pub fn fit(&mut self) {
        let d = &self.state.doc;
        self.zoom = ((self.stage.width() - 42.) / d.width as f64)
            .min((self.stage.height() - 44.) / d.height as f64)
            .max(0.01);
        self.angle = 0.;
        self.offset = self.stage.center().to_vec2()
            - Vec2::new(d.width as f64, d.height as f64) * self.zoom * 0.5;
        self.fit_next = false;
    }
    pub fn tool(&mut self, t: &'static str) {
        self.tool = t;
        self.first.clear();
        self.cancel();
        if t != "select" {
            self.state.selected = None
        }
        self.panel = Panel::None;
    }
    pub fn navigate_once(&mut self) {
        self.cancel();
        self.view_next = true;
        self.panel = Panel::None;
        self.status = "Drag up to zoom, sideways to rotate".into();
    }
    pub fn cancel(&mut self) {
        self.wheel = None;
        self.aim = None;
        self.original = None;
        self.picker = None;
        self.finger_owner = None;
        self.predicted = None;
        self.rest = None;
        self.temporary_erase = false;
        self.view_next = false;
        self.owner = None;
        self.drag = None;
        self.held_at = None;
        self.deadline = None;
        self.preview = None;
        self.fingers = Fingers::default()
    }
    pub(super) fn drawing(&self) -> bool {
        self.drag.is_some() || !self.first.is_empty() && self.tool == "curve"
    }
    fn changed(&mut self) {
        self.revision = self.revision.wrapping_add(1);
        self.targets.take();
        self.cancel();
        self.first.clear();
        self.dirty = true;
        self.dirty_at = self.time + 0.65;
        self.status = "Editing".into()
    }
    pub fn change(&mut self, f: impl FnOnce(&mut Snapshot)) {
        let prev = self.state.clone();
        f(&mut self.state);
        if self.state.doc.layers.len() > 128
            || self
                .state
                .doc
                .layers
                .iter()
                .map(|l| l.items.len())
                .sum::<usize>()
                > 100000
        {
            self.state = prev;
            self.status = "Drawing limit reached".into();
            return;
        }
        self.history.push(prev);
        if self.history.len() > 64 {
            self.history.remove(0);
        }
        self.redo.clear();
        self.changed();
    }
    pub fn undo(&mut self, redo: bool) {
        if !redo && self.tool == "curve" && self.first.len() == 1 {
            self.first.clear();
            self.cancel();
            return;
        }
        let (from, to) = if redo {
            (&mut self.redo, &mut self.history)
        } else {
            (&mut self.history, &mut self.redo)
        };
        if let Some(prev) = from.pop() {
            to.push(std::mem::replace(&mut self.state, prev));
            self.changed();
            if self.tool == "curve" {
                if self
                    .state
                    .selection()
                    .is_some_and(|m| m.kind == "curve" && !m.closed)
                {
                    self.extend_curve()
                } else {
                    self.state.selected = None
                }
            }
        }
    }
    pub fn writable(&mut self) -> bool {
        if self.state.current().off || self.state.current().locked {
            self.status = "Unlock and show this layer first".into();
            false
        } else {
            true
        }
    }
    pub fn append(&mut self, m: Mark) {
        if self.writable() {
            let i = self.state.layer;
            let old = self.state.doc.layers[i].clone();
            self.change(|s| {
                s.selected = Some(s.current().items.len());
                s.edit().items.push(Arc::new(m))
            });
            self.viewport.appended(i, &old, &self.state.doc.layers[i]);
        }
    }
    pub fn place_image(&mut self, d: Document) -> Result<()> {
        if !self.writable() {
            return Err("Choose a visible, unlocked layer".into());
        }
        self.place_mark(Self::prepare_image(d)?)
    }
    pub(super) fn prepare_image(mut d: Document) -> Result<Mark> {
        if d.layers.len() == 1
            && d.layers[0].items.len() == 1
            && d.layers[0].items[0].kind == "image"
            && d.layers[0].opacity == 1.
        {
            Ok(Arc::unwrap_or_clone(d.layer(0).items.pop().unwrap()))
        } else {
            files::image_mark(&raster::render(&d, false)?, 0., 0.)
        }
    }
    pub(super) fn place_mark(&mut self, mut m: Mark) -> Result<()> {
        if !self.writable() {
            return Err("Choose a visible, unlocked layer".into());
        }
        let r = m.rect();
        m.scale *= 1f64
            .min(self.state.doc.width as f64 / r.width())
            .min(self.state.doc.height as f64 / r.height())
            .max(0.01);
        m.x += self.state.doc.width as f64 * 0.5 - r.center().x;
        m.y += self.state.doc.height as f64 * 0.5 - r.center().y;
        m.renew();
        self.append(m);
        self.tool("select");
        Ok(())
    }
    pub fn replace(&mut self, d: Document) {
        self.change(|s| *s = Snapshot::new(d));
        self.tool("ink");
        self.fit_next = true
    }
    pub fn update(&mut self, mut m: Mark) {
        if let Some(i) = self.state.selected {
            if self.writable() {
                m.renew();
                self.change(|s| s.edit().items[i] = Arc::new(m))
            }
        }
    }
    pub fn extend_curve(&mut self) {
        if !self.writable() {
            return;
        }
        if let Some(m) = self
            .state
            .selection()
            .filter(|m| m.kind == "curve" && !m.closed)
        {
            self.first = m.nodes.clone();
            self.tool = "curve";
            self.node = self.first.len() - 1;
            self.panel = Panel::None
        }
    }
    pub fn close_curve(&mut self) {
        if self.first.len() >= 3 {
            if let Some(mut m) = self.state.selection().cloned() {
                m.closed = true;
                if m.curve().is_ok() {
                    self.update(m);
                    self.tool("select")
                }
            }
        }
    }
    fn down(&mut self, s: Sample, barrel: bool, eraser: bool) -> Result<()> {
        let p = Point::new(s[0], s[1]);
        let world = self.camera().inverse() * p;
        let (x, y) = (world.x, world.y);
        if std::mem::take(&mut self.view_next) {
            self.drag = Some(Drag::View(p, world, self.zoom, self.angle));
            return Ok(());
        }
        let t = if self.space_pan {
            "hand"
        } else if eraser {
            self.temporary_erase = true;
            "erase"
        } else if barrel {
            match self.pen.button {
                SideButton::Actions => {
                    self.cancel();
                    self.panel = Panel::Actions;
                    return Ok(());
                }
                SideButton::Pan => "hand",
                SideButton::Picker => "picker",
                SideButton::Erase => {
                    self.temporary_erase = true;
                    "erase"
                }
                SideButton::Ignore => self.tool,
            }
        } else {
            self.tool
        };
        if t == "hand" {
            self.drag = Some(Drag::Pan(p, self.offset));
            return Ok(());
        }
        if t == "picker" || t == "fill" {
            if x < 0.
                || y < 0.
                || x >= self.state.doc.width as f64
                || y >= self.state.doc.height as f64
            {
                return Err("Choose a point on the paper".into());
            }
            if t == "picker" {
                self.begin_sample(p)?;
                self.drag = Some(Drag::Pick(!barrel));
            } else if self.writable() {
                self.append(raster::flood(
                    &self.state.doc,
                    self.state.current(),
                    x as u32,
                    y as u32,
                    self.color,
                    self.alpha,
                )?)
            }
            return Ok(());
        }
        if t != "select" && !self.writable() {
            return Ok(());
        }
        if t.starts_with("mask") && self.state.current().mask_off {
            return Err("Enable this layer’s mask first".into());
        }
        if t == "select" {
            if let Some(m) = self
                .state
                .selected
                .and_then(|j| self.state.current().items.get(j))
            {
                for i in 0..m.nodes.len() {
                    for (j, [x, y]) in m.handles(i, self.zoom).into_iter().enumerate() {
                        let pos = self.camera() * m.transform() * Point::new(x, y);
                        if pos.distance(p) < 9. {
                            self.drag = Some(Drag::Node(i, j, m.clone()));
                            self.node = i;
                            return Ok(());
                        }
                    }
                }
            }
            self.select_at(world);
            if self.state.selected.is_some() {
                self.drag = Some(Drag::Move(world, Vec2::ZERO))
            }
        } else if t == "curve" {
            let transform = if self.first.len() >= 2 {
                self.state
                    .selection()
                    .map_or(Affine::IDENTITY, Mark::transform)
            } else {
                Affine::IDENTITY
            };
            if self.first.len() >= 3
                && (transform * Point::new(self.first[0].p[0], self.first[0].p[1])).distance(world)
                    * self.zoom
                    < 10.
            {
                self.close_curve()
            } else if self.first.len() >= 4096 {
                return Err("Curve limit reached".into());
            } else {
                let target =
                    transform.inverse() * self.magnet(world, self.state.selection().map(|m| m.id));
                self.drag = Some(Drag::Curve(Node::corner([target.x, target.y]), world));
            }
        } else {
            let mut a = s;
            a[0] = x;
            a[1] = y;
            self.held_at = None;
            self.drag = Some(Drag::Ink(t, vec![a]));
            self.rest = Some(p);
            self.ink_moved = false;
            if self.finger_owner.is_none()
                && self.pen.hold
                && !barrel
                && matches!(t, "ink" | "pencil" | "marker" | "paint" | "soft")
            {
                self.deadline = Some(self.time + 0.5)
            }
        }
        Ok(())
    }
    fn advance(&mut self, mut s: Sample, finish: bool) -> Result<()> {
        let point = Point::new(s[0], s[1]);
        let world = self.camera().inverse() * point;
        s[0] = world.x;
        s[1] = world.y;
        if self.held_at.is_some_and(|p| p.distance(point) > 12.) {
            self.drag = self.original.take();
            self.held_at = None;
        }
        let Some(mut drag) = self.drag.take() else {
            return Ok(());
        };
        match &mut drag {
            Drag::View(start, anchor, zoom, angle) => {
                let delta = point - *start;
                self.anchor(
                    *start,
                    *anchor,
                    *zoom * (-delta.y / 150.).exp(),
                    *angle + delta.x / 150.,
                );
                if finish {
                    self.status = "Ready".into()
                }
            }
            Drag::Pick(switch) => {
                self.sample_at(point, finish);
                if finish && *switch {
                    self.tool("ink")
                }
            }
            Drag::Pan(p, o) => self.offset = *o + (point - *p),
            Drag::Move(p, delta) => {
                // A photograph can have megabytes of tiles. Preview translation
                // using its resident texture and copy the object only on commit.
                *delta = world - *p;
                if finish && delta.hypot() * self.zoom > 1. {
                    if let Some(mut next) = self.state.selection().cloned() {
                        next.x += delta.x;
                        next.y += delta.y;
                        self.update(next)
                    }
                }
            }
            Drag::Node(i, h, m) => {
                let mut next = m.as_ref().clone();
                let q = m.transform().inverse() * world;
                let start = m.handles(*i, self.zoom)[*h];
                if q.distance(Point::new(start[0], start[1])) * self.zoom * m.scale < 1.5 {
                    if !finish {
                        self.drag = Some(drag)
                    } else {
                        self.preview = None
                    }
                    return Ok(());
                }
                let q = if *h == 0 {
                    m.transform().inverse() * self.magnet(world, Some(m.id))
                } else {
                    q
                };
                next.nodes[*i].drag(*h, [q.x, q.y]);
                next.curve()?;
                if finish {
                    self.update(next)
                } else {
                    self.preview = Some(next)
                }
            }
            Drag::Curve(node, down) => {
                let original = self
                    .state
                    .selection()
                    .filter(|m| self.first.len() >= 2 && m.kind == "curve");
                let delta = (world - *down) / original.map_or(1., |m| m.scale);
                if world.distance(*down) * self.zoom > 2. {
                    node.smooth = true;
                    node.drag(2, [node.p[0] + delta.x, node.p[1] + delta.y])
                } else {
                    *node = Node::corner(node.p)
                }
                let mut nodes = self.first.clone();
                nodes.push(node.clone());
                if nodes.len() >= 2 {
                    let mut m = if let Some(existing) = original {
                        existing.clone()
                    } else {
                        let mut new = Mark::stroke(
                            "ink",
                            vec![s],
                            &self.hex(),
                            self.width,
                            self.alpha,
                            0.,
                            0.,
                        )?;
                        new.kind = "curve".into();
                        new.points.clear();
                        new
                    };
                    m.nodes = nodes.clone();
                    m.curve()?;
                    if !finish {
                        self.preview = Some(m)
                    } else if self.first.len() == 1 {
                        self.append(m)
                    } else {
                        self.update(m)
                    }
                }
                if finish {
                    self.node = nodes.len() - 1;
                    self.first = nodes;
                }
            }
            Drag::Ink(kind, points) => {
                let last = points.last().unwrap();
                if s[2] <= 0. {
                    s[2] = last[2]
                }
                if self.held_at.is_none_or(|p| p.distance(point) > 12.)
                    && points.len() < 32768
                    && (world.x - last[0]).hypot(world.y - last[1]) * self.zoom > 0.2
                {
                    points.push(s);
                    if self.rest.is_none_or(|p| p.distance(point) > 4.) {
                        self.ink_moved = true;
                        self.rest = Some(point);
                        self.deadline = (self.recognize
                            && matches!(*kind, "ink" | "marker" | "pencil"))
                        .then_some(self.time + self.delay);
                    }
                }
                if finish {
                    let alpha = if *kind == "marker" {
                        self.alpha * 0.4
                    } else {
                        self.alpha
                    };
                    if *kind == "lasso" {
                        let (hole, cut) =
                            raster::lift(&self.state.doc, self.state.current(), points)?;
                        self.change(|s| {
                            s.selected = Some(s.current().items.len() + 1);
                            s.edit().items.extend([Arc::new(hole), Arc::new(cut)])
                        });
                        self.tool("select");
                        return Ok(());
                    }
                    if *kind == "smudge" {
                        let m = raster::smudge(
                            &self.state.doc,
                            self.state.current(),
                            points,
                            self.width,
                            self.alpha,
                        )?;
                        self.append(m);
                        return Ok(());
                    }
                    if *kind == "paint" {
                        let m = self.library.paint(
                            std::mem::take(points),
                            &self.hex(),
                            self.width,
                            self.alpha,
                            self.smoothing,
                        )?;
                        self.append(m);
                        return Ok(());
                    }
                    let pts = if matches!(*kind, "line" | "ellipse" | "rect") {
                        self.fit_shape(kind, points).to_vec()
                    } else {
                        std::mem::take(points)
                    };
                    let m = Mark::stroke(
                        kind,
                        pts,
                        &self.hex(),
                        if self.temporary_erase {
                            38.
                        } else {
                            self.width
                        },
                        if self.temporary_erase { 1. } else { alpha },
                        self.smoothing,
                        0.,
                    )?;
                    self.append(m)
                }
            }
        }
        if !finish {
            self.drag = Some(drag)
        } else {
            self.preview = None
        }
        Ok(())
    }
    pub fn interrupt(&mut self) {
        self.space_pan = false;
        if self.panel == Panel::Quick {
            self.panel = Panel::None
        }
        if let Some(Drag::View(p, q, z, a)) = self.drag {
            self.anchor(p, q, z, a)
        }
        self.hover_until = 0.;
        self.barrel = false;
        self.cursor = None;
        self.cancel();
        if self.ui_owner.take().is_some() {
            self.events.push(Event::PointerButton {
                pos: Pos2::new(-1000., -1000.),
                button: PointerButton::Primary,
                pressed: false,
                modifiers: Modifiers::NONE,
            })
        }
        self.events.push(Event::PointerGone);
    }
    pub fn contact(&mut self, c: Contact) {
        self.input(c, false)
    }
    pub(super) fn input(&mut self, mut c: Contact, eraser: bool) {
        let p = Point::new(c.sample[0], c.sample[1]);
        let pos = Pos2::new(p.x as f32, p.y as f32);
        if c.phase == Phase::Cancel {
            self.interrupt();
            return;
        }
        if c.phase == Phase::Leave {
            self.hover_until = 0.;
            self.cursor = None;
            self.barrel = false;
            self.events.push(Event::PointerGone);
            return;
        }
        if c.phase == Phase::Hover {
            self.cursor = Some(p);
            self.events.push(Event::PointerMoved(pos));
            self.hover_until = self.time + 0.18;
            // Trigger on release so a held button can still modify the next stroke.
            if self.barrel
                && !c.barrel
                && self.pen.radial
                && self.owner.is_none()
                && self.stage.contains(p)
                && self.ui_owner.is_none()
                && self.fingers.points.is_empty()
            {
                if self.panel == Panel::None {
                    self.quick_center = Some(p);
                    self.panel = Panel::Quick
                } else if self.panel == Panel::Quick {
                    self.cancel();
                    self.panel = Panel::None
                }
            }
            self.barrel = c.barrel && self.owner.is_none();
            return;
        }
        if !c.finger && c.phase == Phase::Down {
            self.barrel = false
        }
        if self.panel == Panel::Quick && self.ui_owner.is_none() {
            self.on_wheel(c, p);
            return;
        }
        if self.ui_owner == Some(c.id)
            || (self.owner.is_none()
                && c.phase == Phase::Down
                && (self.panel != Panel::None || !self.stage.contains(p))
                && self.ui_owner.is_none())
        {
            self.events.push(Event::PointerMoved(pos));
            if matches!(c.phase, Phase::Down | Phase::Up) {
                self.ui_owner = (c.phase == Phase::Down).then_some(c.id);
                self.events.push(Event::PointerButton {
                    pos,
                    button: PointerButton::Primary,
                    pressed: c.phase == Phase::Down,
                    modifiers: Modifiers::NONE,
                });
                if c.phase == Phase::Up && c.finger {
                    self.events.push(Event::PointerGone)
                }
            }
            return;
        }
        if self.ui_owner.is_some() {
            return;
        }
        if c.finger {
            if let Some((id, first)) = self.finger_owner {
                if id == c.id && c.phase == Phase::Move {
                    self.finger_owner = Some((id, p))
                }
                if id != c.id {
                    if c.phase == Phase::Down {
                        self.cancel();
                        self.touch(Contact { id, ..c }, first, false);
                        self.touch(c, p, false)
                    }
                    return;
                }
            } else {
                if self.owner.is_some() {
                    return;
                }
                let guarded = self.pen.guard && self.time < self.hover_until;
                if guarded && !self.pen.hover_pan && self.fingers.points.is_empty() {
                    return;
                }
                if guarded || !self.finger_ink || !self.fingers.points.is_empty() {
                    self.touch(c, p, guarded);
                    return;
                }
                if c.phase != Phase::Down {
                    return;
                }
                self.finger_owner = Some((c.id, p))
            }
        } else {
            if c.phase == Phase::Down
                && (self.finger_owner.is_some() || !self.fingers.points.is_empty())
            {
                self.cancel()
            }
            self.cursor = Some(p);
            self.predicted = None;
            if c.phase == Phase::Up {
                self.hover_until = self.time + 0.1
            }
        }
        c.sample[2] = c.sample[2].clamp(0., 1.).powf(self.pressure);
        let result = if c.phase == Phase::Down && self.owner.is_none() {
            self.owner = Some(c.id);
            self.down(c.sample, c.barrel, eraser)
        } else if self.owner == Some(c.id) {
            if c.phase == Phase::Up {
                self.deadline = None;
                self.owner = None
            }
            self.advance(c.sample, c.phase == Phase::Up)
        } else {
            Ok(())
        };
        if c.phase == Phase::Up && self.owner.is_none() {
            self.deadline = None;
            self.finger_owner = None;
            self.temporary_erase = false;
            self.held_at = None;
            self.original = None;
        }
        if let Err(e) = result {
            self.status = e;
            self.cancel()
        }
    }
    pub(super) fn preview_document(&self) -> Document {
        let mut doc = self.state.doc.clone();
        let layer = self.state.layer;
        if self.state.selected.is_none() {
            if let Some(next) = &self.preview {
                doc.layer(layer).items.push(Arc::new(next.clone()))
            }
        }
        if let Some(j) = self.state.selected {
            if let Some(next) = &self.preview {
                doc.layer(layer).items[j] = Arc::new(next.clone());
            } else if self.move_delta() != Vec2::ZERO {
                let mark = Arc::make_mut(&mut doc.layer(layer).items[j]);
                mark.x += self.move_delta().x;
                mark.y += self.move_delta().y;
            }
        }
        if let Some(Drag::Ink(kind, raw)) = &self.drag {
            if matches!(*kind, "lasso" | "smudge") {
                return doc;
            }
            let mut points = raw.clone();
            if let Some(tail) = self.prediction() {
                points.push(tail)
            }
            if matches!(*kind, "rect" | "ellipse" | "line") {
                points = self.fit_shape(kind, &points).to_vec()
            }
            let width = if self.temporary_erase {
                38.
            } else {
                self.width
            };
            let alpha = if self.temporary_erase {
                1.
            } else if *kind == "marker" {
                self.alpha * 0.4
            } else {
                self.alpha
            };
            let m = if *kind == "paint" {
                self.library
                    .paint(points, &self.hex(), width, alpha, self.smoothing)
            } else {
                Mark::stroke(kind, points, &self.hex(), width, alpha, self.smoothing, 0.)
            };
            if let Ok(m) = m {
                doc.layer(layer).items.push(Arc::new(m))
            }
        }
        doc
    }
    pub(super) fn move_delta(&self) -> Vec2 {
        match self.drag {
            Some(Drag::Move(_, delta)) => delta,
            _ => Vec2::ZERO,
        }
    }
    pub(crate) fn frame(&mut self, screen: [f64; 2], renderer: &gpu::Renderer) -> gpu::Frame {
        let mut add = vec![];
        let mut layers = vec![];
        self.viewport.truncate(self.state.doc.layers.len());
        let visible = self
            .camera()
            .inverse()
            .transform_rect_bbox(Rect::new(0., 0., screen[0], screen[1]));
        let delta = self.move_delta();
        let mut moving = None;
        for (i, l) in self.state.doc.layers.iter().enumerate() {
            let mut layer = gpu::Layer {
                opacity: if l.off { 0. } else { l.opacity as f32 },
                blend: l.blend.clone(),
                ids: vec![],
                mask: vec![],
            };
            if !l.off && l.opacity > 0. {
                let selected = self.state.selected.filter(|_| i == self.state.layer);
                for &j in self.viewport.visible(i, l, visible, selected) {
                    let mut m = l.items[j].as_ref();
                    let is_selected = i == self.state.layer && self.state.selected == Some(j);
                    if is_selected {
                        if let Some(next) = self.preview.as_ref() {
                            m = next
                        } else if delta != Vec2::ZERO {
                            moving = Some((m.id, delta.x, delta.y))
                        }
                    }
                    if m.mask() && l.mask_off {
                        continue;
                    }
                    if m.mask() {
                        layer.mask.push(m.id)
                    } else {
                        layer.ids.push(m.id)
                    }
                    if !renderer.resident(m.id) {
                        add.push((m.id, m.object()))
                    }
                }
            }
            if i == self.state.layer && self.state.selected.is_none() {
                if let Some(next) = &self.preview {
                    layer.ids.push(next.id);
                    if !renderer.resident(next.id) {
                        add.push((next.id, next.object()))
                    }
                }
            }
            layers.push(layer)
        }
        let live = if let Some(Drag::Ink("lasso" | "smudge", _)) = &self.drag {
            None
        } else if let Some(Drag::Ink(kind, points)) = &self.drag {
            let d = if matches!(*kind, "line" | "rect" | "ellipse") {
                Mark::stroke(
                    kind,
                    self.fit_shape(kind, points).to_vec(),
                    &self.hex(),
                    self.width,
                    self.alpha,
                    0.,
                    0.,
                )
                .ok()
                .and_then(|m| m.d)
            } else {
                None
            };
            Some(gpu::Live {
                layer: self.state.layer,
                kind: kind.to_string(),
                width: if self.temporary_erase {
                    38.
                } else {
                    self.width
                },
                alpha: if self.temporary_erase {
                    1.
                } else if *kind == "marker" {
                    self.alpha as f32 * 0.4
                } else {
                    self.alpha as f32
                },
                color: self.hex(),
                smoothing: self.smoothing,
                offset: 0,
                seed: 721,
                points: points.clone(),
                prediction: self.prediction(),
                d,
            })
        } else {
            None
        };
        let doc = &self.state.doc;
        gpu::Frame {
            screen,
            top: 0.,
            camera: self.camera().as_coeffs(),
            board: [doc.width as f64, doc.height as f64],
            paper: doc.paper.clone(),
            grain: doc.grain,
            dark: self.dark,
            layers,
            add,
            moving,
            live,
        }
    }
}
