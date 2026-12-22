use super::{files, model::*, raster};
use crate::{gpu, Result, Sample};
use egui::{Event, Modifiers, PointerButton, Pos2};
use std::{
    collections::{BTreeMap, HashSet},
    path::PathBuf,
    sync::Arc,
};
use vello_gpu::kurbo::{Affine, Point, Rect, Vec2};

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub enum Panel {
    #[default]
    None,
    Files,
    Export,
    Brush,
    Quick,
    Layers,
    Color,
    New,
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
    Move(Point, Mark),
    Node(usize, usize, Mark),
    Curve(Node),
}
#[derive(Default)]
struct Fingers {
    points: BTreeMap<i32, Point>,
    max: usize,
    peak: f64,
    turns: usize,
    displacement: Vec2,
    next_repeat: f64,
    repeated: bool,
    moved: bool,
    start: f64,
    origin: Point,
    anchor: Point,
    span: Vec2,
    zoom: f64,
    angle: f64,
}
pub struct Editor {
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
    pub grid: f64,
    pub color: [u8; 3],
    pub zoom: f64,
    pub angle: f64,
    pub offset: Vec2,
    pub stage: Rect,
    pub dark: bool,
    pub panels: bool,
    pub panel: Panel,
    pub status: String,
    pub dir: PathBuf,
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
    pub clipboard: Option<Vec<Arc<Mark>>>,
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
    dark: bool,
    finger_ink: bool,
    pressure: f64,
    recognize: bool,
    delay: f64,
    smoothing: f64,
    width: f64,
    alpha: f64,
    color: [u8; 3],
    grid: f64,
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
            grid: 0.,
            color: [24, 58, 67],
            zoom: 1.,
            angle: 0.,
            offset: Vec2::ZERO,
            stage: Rect::ZERO,
            dark: false,
            panels: true,
            panel: Panel::None,
            status,
            dir,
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
            editor.finger_ink = p.finger_ink;
            editor.pressure = p.pressure.clamp(0.45, 2.);
            editor.recognize = p.recognize;
            editor.delay = p.delay.clamp(0.25, 0.9);
            editor.smoothing = p.smoothing.clamp(0., 1.);
            editor.width = p.width.clamp(1., 256.);
            editor.alpha = p.alpha.clamp(0.01, 1.);
            editor.color = p.color;
            editor.grid = p.grid.clamp(0., 1024.).round();
        }
        editor
    }
    pub fn save(&mut self) {
        let prefs = Preferences {
            dark: self.dark,
            finger_ink: self.finger_ink,
            pressure: self.pressure,
            recognize: self.recognize,
            delay: self.delay,
            smoothing: self.smoothing,
            width: self.width,
            alpha: self.alpha,
            color: self.color,
            grid: self.grid,
        };
        if let Ok(data) = serde_json::to_vec(&prefs) {
            let _ = files::save(&self.dir.join(".settings.json"), &data);
        }
        if !self.dirty {
            return;
        }
        let recovery = self.dir.join(".recovery.sketchcraft");
        match files::pack(&self.state.doc).and_then(|data| {
            // Keep the unreadable original available for repair before replacing it.
            if self.preserve_recovery {
                let original = std::fs::File::open(&recovery).map_err(|err| err.to_string())?;
                files::export_stream(&self.dir, "Recovery backup", "sketchcraft", original)?;
                self.preserve_recovery = false;
            }
            files::save(&recovery, &data)
        }) {
            Ok(()) => {
                self.dirty = false;
                self.status = "Saved".into()
            }
            Err(e) => {
                self.status = format!("Save failed: {e}");
                self.dirty_at = self.time + 5.
            }
        }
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
        self.view_next = false;
        self.owner = None;
        self.drag = None;
        self.held_at = None;
        self.deadline = None;
        self.preview = None;
        self.fingers = Fingers::default()
    }
    fn changed(&mut self) {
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
        let (from, to) = if redo {
            (&mut self.redo, &mut self.history)
        } else {
            (&mut self.history, &mut self.redo)
        };
        if let Some(prev) = from.pop() {
            to.push(std::mem::replace(&mut self.state, prev));
            self.changed();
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
            self.change(|s| {
                s.selected = Some(s.current().items.len());
                s.edit().items.push(Arc::new(m))
            })
        }
    }
    pub fn place_image(&mut self, d: Document) -> Result<()> {
        if !self.writable() {
            return Err("Choose a visible, unlocked layer".into());
        }
        let mut m = if d.layers.len() == 1
            && d.layers[0].items.len() == 1
            && d.layers[0].items[0].kind == "image"
            && d.layers[0].opacity == 1.
        {
            (*d.layers[0].items[0]).clone()
        } else {
            files::image_mark(&raster::render(&d, false)?, 0., 0.)?
        };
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
    fn down(&mut self, s: Sample, barrel: bool) -> Result<()> {
        let p = Point::new(s[0], s[1]);
        let world = self.camera().inverse() * p;
        let (x, y) = (world.x, world.y);
        if std::mem::take(&mut self.view_next) {
            self.drag = Some(Drag::View(p, world, self.zoom, self.angle));
            return Ok(());
        }
        let t = if barrel { "erase" } else { self.tool };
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
                let img = raster::render(&self.state.doc, true)?;
                self.color
                    .copy_from_slice(&img.get_pixel(x as u32, y as u32).0[..3]);
                self.tool("ink")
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
        if !self.writable() {
            return Ok(());
        }
        if t == "select" {
            if let Some(m) = self.state.selection() {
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
            let hit = self
                .state
                .current()
                .items
                .iter()
                .rposition(|m| m.hit(world, 5. / self.zoom));
            self.state.selected = hit;
            self.node = 0;
            if let Some(m) = self.state.selection() {
                self.drag = Some(Drag::Move(world, m.clone()))
            }
        } else if t == "curve" {
            if self.first.len() >= 3
                && Point::new(self.first[0].p[0], self.first[0].p[1]).distance(world) * self.zoom
                    < 10.
            {
                self.close_curve()
            } else {
                self.drag = Some(Drag::Curve(Node::corner([x, y])))
            }
        } else {
            let mut a = s;
            a[0] = x;
            a[1] = y;
            self.held_at = None;
            self.drag = Some(Drag::Ink(t, vec![a]));
            if matches!(t, "ink" | "pencil" | "marker" | "paint" | "soft") {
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
            Drag::Pan(p, o) => self.offset = *o + (point - *p),
            Drag::Move(p, m) => {
                let mut next = m.clone();
                next.x += world.x - p.x;
                next.y += world.y - p.y;
                if finish {
                    if p.distance(world) * self.zoom > 1. {
                        self.update(next)
                    }
                } else {
                    self.preview = Some(next)
                }
            }
            Drag::Node(i, h, m) => {
                let mut next = m.clone();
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
                next.nodes[*i].drag(*h, [q.x, q.y]);
                next.curve()?;
                if finish {
                    self.update(next)
                } else {
                    self.preview = Some(next)
                }
            }
            Drag::Curve(node) => {
                if Point::new(node.p[0], node.p[1]).distance(world) * self.zoom > 2. {
                    node.smooth = true;
                    node.drag(2, [world.x, world.y])
                }
                if finish {
                    let mut nodes = self.first.clone();
                    nodes.push(node.clone());
                    if nodes.len() >= 2 {
                        let mut m = Mark::stroke(
                            "ink",
                            vec![s],
                            &self.hex(),
                            self.width,
                            self.alpha,
                            0.,
                            0.,
                        )?;
                        m.kind = "curve".into();
                        m.points.clear();
                        m.nodes = nodes.clone();
                        m.curve()?;
                        if self.first.len() == 1 {
                            self.append(m)
                        } else {
                            self.update(m)
                        }
                    }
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
                    if self.recognize && matches!(*kind, "ink" | "marker" | "pencil") {
                        self.deadline = Some(self.time + self.delay)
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
                    let m = Mark::stroke(
                        kind,
                        std::mem::take(points),
                        &self.hex(),
                        self.width,
                        alpha,
                        self.smoothing,
                        self.grid,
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
    pub fn timed(&self) -> bool {
        self.deadline.is_some()
            || (!self.fingers.moved
                && self.fingers.max > 0
                && !(self.fingers.max == 1 && self.fingers.repeated)
                && self.fingers.max == self.fingers.points.len())
    }
    pub fn tick(&mut self, now: f64) -> bool {
        self.time = now;
        if self.deadline.is_some_and(|deadline| now >= deadline) {
            self.deadline = None;
            if let Some(Drag::Ink(kind, points)) = &self.drag {
                if points.len() == 1 {
                    self.quick_center = self.cursor;
                    self.panel = Panel::Quick;
                    self.cancel();
                    return true;
                }
                if self.recognize && matches!(*kind, "ink" | "marker" | "pencil") {
                    if let Some((t, p)) = super::shapes::recognize(points, self.zoom) {
                        self.held_at = self.cursor;
                        self.drag = Some(Drag::Ink(t, p));
                        return true;
                    }
                }
            }
        }
        if !self.fingers.moved
            && self.fingers.max == self.fingers.points.len()
            && now >= self.fingers.next_repeat
        {
            if matches!(self.fingers.max, 2 | 3) {
                let mut fingers = std::mem::take(&mut self.fingers);
                self.undo(fingers.max == 3);
                fingers.repeated = true;
                fingers.next_repeat = now + 0.125;
                self.fingers = fingers;
                return true;
            }
            if self.fingers.max == 1 && !self.fingers.repeated {
                self.fingers.repeated = true;
                let p = self.fingers.anchor;
                if p.x >= 0.
                    && p.y >= 0.
                    && p.x < self.state.doc.width as f64
                    && p.y < self.state.doc.height as f64
                {
                    if let Ok(img) = raster::render(&self.state.doc, true) {
                        self.color
                            .copy_from_slice(&img.get_pixel(p.x as u32, p.y as u32).0[..3]);
                        self.status = "Color sampled".into();
                        return true;
                    }
                }
            }
        }
        false
    }
    fn touch(&mut self, c: Contact, p: Point) {
        let mut g = std::mem::take(&mut self.fingers);
        if c.phase == Phase::Down {
            if g.points.is_empty() {
                g.start = c.sample[5];
                g.origin = p;
                g.anchor = self.camera().inverse() * p;
            }
            g.points.insert(c.id, p);
            g.max = g.max.max(g.points.len());
            g.next_repeat = self.time + 0.48;
            if g.max >= 3 {
                g.origin = Point::ORIGIN
                    + g.points.values().map(|q| q.to_vec2()).sum::<Vec2>() / g.max as f64;
            }
            if g.points.len() == 2 {
                let mut it = g.points.values();
                let a = *it.next().unwrap();
                let b = *it.next().unwrap();
                g.span = b - a;
                g.origin = a.midpoint(b);
                g.anchor = self.camera().inverse() * g.origin;
                g.zoom = self.zoom;
                g.angle = self.angle;
            }
        } else if c.phase == Phase::Move {
            if let Some(q) = g.points.get_mut(&c.id) {
                *q = p
            }
            if g.points.len() == g.max && g.max > 0 {
                if g.max == 1 {
                    if g.origin.distance(p) > 5. {
                        g.moved = true;
                        self.anchor(p, g.anchor, self.zoom, self.angle)
                    }
                } else if g.max == 2 {
                    let mut it = g.points.values();
                    let a = *it.next().unwrap();
                    let b = *it.next().unwrap();
                    let span = b - a;
                    let center = a.midpoint(b);
                    if (span - g.span).hypot() + center.distance(g.origin) > 7. {
                        g.moved = true;
                        self.anchor(
                            center,
                            g.anchor,
                            g.zoom * span.hypot() / g.span.hypot().max(1.),
                            g.angle + span.atan2() - g.span.atan2(),
                        )
                    }
                } else {
                    g.displacement = g.points.values().map(|q| q.to_vec2()).sum::<Vec2>()
                        / g.max as f64
                        - g.origin.to_vec2();
                    if g.displacement.hypot() > 9. {
                        g.moved = true
                    }
                    let delta = g.displacement.x - g.peak;
                    if delta.abs() > 32. {
                        if g.turns == 0 || delta.signum() != g.span.x.signum() {
                            g.turns += 1
                        }
                        g.span.x = delta;
                        g.peak = g.displacement.x;
                    }
                }
            }
        } else if c.phase == Phase::Up {
            g.points.remove(&c.id);
            if g.points.is_empty() {
                if g.repeated {
                    return;
                }
                if g.max == 3 && g.moved {
                    if g.turns >= 3 && g.displacement.y.abs() < 40. && self.writable() {
                        self.change(|s| {
                            s.edit().items.retain(|m| m.mask());
                            s.selected = None
                        })
                    } else if g.displacement.y > 55.
                        && g.displacement.y > g.displacement.x.abs() * 1.3
                    {
                        self.panel = Panel::Layers
                    }
                    return;
                }
                if c.sample[5] - g.start < 340. {
                    if !g.moved {
                        match g.max {
                            2 => self.undo(false),
                            3 => self.undo(true),
                            4 => self.panels = !self.panels,
                            _ => (),
                        }
                    } else if g.max == 2 && self.zoom < g.zoom * 0.55 {
                        self.fit()
                    }
                }
                return;
            }
        }
        self.fingers = g;
    }
    pub fn interrupt(&mut self) {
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
    pub fn contact(&mut self, mut c: Contact) {
        let p = Point::new(c.sample[0], c.sample[1]);
        let pos = Pos2::new(p.x as f32, p.y as f32);
        if c.phase == Phase::Cancel {
            self.interrupt();
            return;
        }
        if c.phase == Phase::Leave {
            self.cursor = None;
            self.barrel = false;
            self.events.push(Event::PointerGone);
            return;
        }
        if c.phase == Phase::Hover {
            self.cursor = Some(p);
            self.events.push(Event::PointerMoved(pos));
            if c.barrel && !self.barrel && self.owner.is_none() {
                self.quick_center = Some(p);
                self.panel = Panel::Quick
            }
            self.barrel = c.barrel;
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
        if c.finger && !self.finger_ink {
            if self.owner.is_none() && self.cursor.is_none() {
                self.touch(c, p)
            }
            return;
        }
        if c.finger && self.cursor.is_some() {
            return;
        }
        if !c.finger {
            self.cursor = Some(p);
            self.fingers = Default::default()
        }
        c.sample[2] = c.sample[2].clamp(0., 1.).powf(self.pressure);
        let result = if c.phase == Phase::Down && self.owner.is_none() {
            self.owner = Some(c.id);
            self.down(c.sample, c.barrel)
        } else if self.owner == Some(c.id) {
            if c.phase == Phase::Up {
                self.deadline = None;
                self.owner = None
            }
            self.advance(c.sample, c.phase == Phase::Up)
        } else {
            Ok(())
        };
        if let Err(e) = result {
            self.status = e;
            self.cancel()
        }
    }
    pub(crate) fn frame(&self, screen: [f64; 2], renderer: &gpu::Renderer) -> gpu::Frame {
        let mut add = vec![];
        let mut layers = vec![];
        let mut seen = HashSet::new();
        let visible = self
            .camera()
            .inverse()
            .transform_rect_bbox(Rect::new(0., 0., screen[0], screen[1]));
        let mut moving = None;
        for (i, l) in self.state.doc.layers.iter().enumerate() {
            let mut layer = gpu::Layer {
                opacity: if l.off { 0. } else { l.opacity as f32 },
                blend: l.blend.clone(),
                ids: vec![],
                mask: vec![],
            };
            if !l.off {
                for (j, original) in l.items.iter().enumerate() {
                    let mut m = original.as_ref();
                    let is_selected = i == self.state.layer && self.state.selected == Some(j);
                    if is_selected {
                        if let Some(next) = self.preview.as_ref() {
                            if next.id == m.id {
                                moving = Some((m.id, next.x - m.x, next.y - m.y))
                            } else {
                                m = next
                            }
                        }
                    }
                    if (!is_selected && !m.rect().overlaps(visible)) || (m.mask() && l.mask_off) {
                        continue;
                    }
                    if m.mask() {
                        layer.mask.push(m.id)
                    } else {
                        layer.ids.push(m.id)
                    }
                    if seen.insert(m.id) && !renderer.resident(m.id) {
                        add.push((m.id, m.object()))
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
                    vec![points[0], points[points.len() - 1]],
                    &self.hex(),
                    self.width,
                    self.alpha,
                    0.,
                    self.grid,
                )
                .ok()
                .and_then(|m| m.d)
            } else {
                None
            };
            Some(gpu::Live {
                layer: self.state.layer,
                kind: kind.to_string(),
                width: self.width,
                alpha: if *kind == "marker" {
                    self.alpha as f32 * 0.4
                } else {
                    self.alpha as f32
                },
                color: self.hex(),
                smoothing: self.smoothing,
                offset: 0,
                seed: 721,
                points: points.clone(),
                prediction: None,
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
