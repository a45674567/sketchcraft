use super::*;

#[derive(Clone, Copy, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum SideButton {
    #[default]
    Erase,
    Picker,
    Pan,
    Actions,
    Ignore,
}
#[derive(Clone, Copy, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct PenSettings {
    pub button: SideButton,
    pub hover: bool,
    pub radial: bool,
    pub hold: bool,
    pub guard: bool,
    pub hover_pan: bool,
    pub gestures: bool,
    pub prediction: bool,
}
impl Default for PenSettings {
    fn default() -> Self {
        Self {
            button: SideButton::Erase,
            hover: true,
            radial: true,
            hold: true,
            guard: true,
            hover_pan: false,
            gestures: true,
            prediction: true,
        }
    }
}

#[derive(Default)]
struct Sweep {
    peak: f64,
    dir: f64,
    turns: u8,
}
impl Sweep {
    fn move_to(&mut self, x: f64) {
        let dx = x - self.peak;
        if dx * self.dir > 0. {
            self.peak = x
        } else if dx.abs() >= 36. {
            if self.dir != 0. {
                self.turns = self.turns.saturating_add(1)
            }
            self.dir = dx.signum();
            self.peak = x;
        }
    }
}
#[derive(Default)]
pub(super) struct Fingers {
    pub(super) points: BTreeMap<i32, Point>,
    sweeps: BTreeMap<i32, Sweep>,
    max: usize,
    max_y: f64,
    displacement: Vec2,
    next_repeat: f64,
    repeated: bool,
    moved: bool,
    released: bool,
    blocked: bool,
    pub(super) guarded: bool,
    start: f64,
    origin: Point,
    anchor: Point,
    span: Vec2,
    zoom: f64,
    angle: f64,
}
impl Fingers {
    fn center(&self) -> Point {
        Point::ORIGIN
            + self.points.values().map(|q| q.to_vec2()).sum::<Vec2>() / self.points.len() as f64
    }
    fn distance(&self) -> Vec2 {
        let mut it = self.points.values();
        let a = *it.next().unwrap();
        *it.next().unwrap() - a
    }
    fn waiting(&self) -> bool {
        !self.moved
            && !self.guarded
            && !self.blocked
            && !self.released
            && (1..=3).contains(&self.max)
            && !(self.max == 1 && self.repeated)
    }
}

pub(super) struct Picker {
    image: image::RgbaImage,
    origin: Point,
    point: Point,
    color: Option<[u8; 3]>,
}
impl Editor {
    pub(super) fn begin_sample(&mut self, p: Point) -> Result<()> {
        self.picker = Some(Picker {
            image: image::RgbaImage::new(0, 0),
            origin: Point::ZERO,
            point: p,
            color: None,
        });
        self.sample_at(p, false);
        Ok(())
    }
    pub(crate) fn sample_preview(&self) -> Option<(Point, [u8; 3], &image::RgbaImage, Point)> {
        let picker = self.picker.as_ref()?;
        Some((
            picker.point,
            picker.color?,
            &picker.image,
            self.camera().inverse() * picker.point - picker.origin.to_vec2(),
        ))
    }
    pub(super) fn sample_at(&mut self, p: Point, finish: bool) {
        let q = self.camera().inverse() * p;
        let Some(picker) = self.picker.as_mut() else {
            return;
        };
        picker.point = p;
        picker.color = None;
        let doc = &self.state.doc;
        if q.x >= 0. && q.y >= 0. && q.x < doc.width as f64 && q.y < doc.height as f64 {
            // Cache a small moving window so a swatch can be sampled even
            // on a full 8192 x 8192 artboard with a limited memory budget.
            if picker.image.width() == 0
                || !(Rect::from_origin_size(picker.origin, (128., 128.)).inset(-6.)).contains(q)
            {
                let origin = Point::new(q.x.floor() - 64., q.y.floor() - 64.);
                match raster::composite(
                    doc,
                    true,
                    Affine::translate(-origin.to_vec2()),
                    [128, 128],
                    None,
                ) {
                    Ok(img) => {
                        picker.origin = origin;
                        picker.image = raster::rgba(img)
                    }
                    Err(e) => {
                        self.status = e;
                        self.picker = None;
                        return;
                    }
                }
            }
            let px = q - picker.origin;
            let [r, g, b, _] = picker.image.get_pixel(px.x as u32, px.y as u32).0;
            picker.color = Some([r, g, b]);
        }
        if finish {
            if let Some(color) = picker.color {
                self.apply_color(color);
                self.status = "Color sampled".into()
            }
            self.picker = None
        }
    }
    pub fn timed(&self) -> bool {
        self.transferring()
            || self.saving.is_some()
            || self.predicted.is_some()
            || self.deadline.is_some()
            || (self.pen.gestures && self.fingers.waiting())
    }
    pub fn tick(&mut self, now: f64) -> bool {
        self.time = now;
        let completed = self.poll_transfer();
        let expired = self.predicted.is_some() && now - self.predicted_at >= 0.032;
        if expired {
            self.predicted = None;
        }
        if self.deadline.is_some_and(|at| now >= at) {
            self.deadline = None;
            if let Some(Drag::Ink(kind, points)) = &self.drag {
                self.predicted = None;
                if self.pen.hold && !self.ink_moved && self.finger_owner.is_none() {
                    if let (Some(id), Some(p)) = (self.owner, self.cursor) {
                        self.start_wheel(id, p);
                        return true;
                    }
                }
                if self.recognize && matches!(*kind, "ink" | "marker" | "pencil") {
                    if let Some((t, p)) = super::super::shapes::recognize(points, self.zoom) {
                        self.held_at = self.cursor.or(self.rest);
                        self.original = self.drag.replace(Drag::Ink(t, p));
                        return true;
                    }
                }
            }
        }
        if self.pen.gestures && self.fingers.waiting() && now >= self.fingers.next_repeat {
            let mut g = std::mem::take(&mut self.fingers);
            if g.max == 1 {
                if let Err(e) = self.begin_sample(g.center()) {
                    self.status = e
                }
            } else {
                self.undo(g.max == 3);
                g.next_repeat = now + 0.125;
            }
            g.repeated = true;
            self.fingers = g;
            return true;
        }
        expired || completed
    }
    pub(super) fn touch(&mut self, c: Contact, p: Point, guarded: bool) {
        let mut g = std::mem::take(&mut self.fingers);
        if c.phase == Phase::Down {
            if g.max >= 2 && (g.moved || g.repeated || g.released) {
                g.blocked = true
            }
            if g.released {
                g.blocked = true
            }
            self.picker = None;
            g.guarded |= guarded;
            g.points.insert(c.id, p);
            g.max = g.points.len();
            g.start = c.sample[5];
            g.origin = g.center();
            g.anchor = self.camera().inverse() * g.origin;
            g.next_repeat = self.time + 0.48;
            g.moved = false;
            g.repeated = false;
            if g.max == 2 {
                g.span = g.distance();
                g.zoom = self.zoom;
                g.angle = self.angle;
            }
            if g.max == 3 {
                g.sweeps = g
                    .points
                    .iter()
                    .map(|(&id, p)| {
                        (
                            id,
                            Sweep {
                                peak: p.x,
                                ..Default::default()
                            },
                        )
                    })
                    .collect();
            }
        } else if !g.points.contains_key(&c.id) {
            self.fingers = g;
            return;
        } else if c.phase == Phase::Move && !g.blocked && !g.released {
            g.points.insert(c.id, p);
            if g.max == 1 && !g.guarded {
                if g.repeated {
                    self.sample_at(p, false)
                } else if g.moved || g.origin.distance(p) > 5. {
                    g.moved = true;
                    self.anchor(p, g.anchor, self.zoom, self.angle)
                }
            } else if g.max == 2 && !g.repeated {
                let span = g.distance();
                let center = g.center();
                if g.moved || (span - g.span).hypot() + center.distance(g.origin) > 7. {
                    g.moved = true;
                    self.anchor(
                        center,
                        g.anchor,
                        g.zoom * span.hypot() / g.span.hypot().max(1.),
                        g.angle + span.atan2() - g.span.atan2(),
                    );
                }
            } else if g.max >= 3 && !g.guarded {
                g.displacement = g.center() - g.origin;
                g.max_y = g.max_y.max(g.displacement.y.abs());
                g.moved |= g.displacement.hypot() > 9.;
                if let Some(s) = g.sweeps.get_mut(&c.id) {
                    s.move_to(p.x)
                }
            }
        } else if c.phase == Phase::Up {
            g.released = true;
            g.points.remove(&c.id);
            if g.points.is_empty() {
                if g.blocked || g.guarded {
                    return;
                }
                if g.repeated {
                    if g.max == 1 {
                        self.sample_at(p, true)
                    }
                    return;
                }
                let elapsed = c.sample[5] - g.start;
                if !g.moved && elapsed < 330. {
                    match g.max {
                        2 => self.undo(false),
                        3 => self.undo(true),
                        4 if self.pen.gestures => self.toggle_panels(),
                        _ => (),
                    }
                } else if g.moved && self.pen.gestures {
                    if g.max == 2 && elapsed < 300. && self.zoom < g.zoom * 0.55 {
                        self.fit()
                    }
                    if g.max == 3 {
                        if g.max_y < 40.
                            && g.sweeps.len() == 3
                            && g.sweeps.values().all(|s| s.turns >= 2)
                        {
                            self.clear_layer(false);
                        } else if g.displacement.y > 55.
                            && g.displacement.y > g.displacement.x.abs() * 1.3
                        {
                            self.panel = Panel::Clipboard
                        }
                    }
                }
                return;
            }
        }
        self.fingers = g
    }
    pub fn copy_content(&mut self, cut: bool, selection: bool) {
        if cut && !self.writable() {
            return;
        }
        let mut layer = Layer::new("Pasted");
        let item = self.state.selected.filter(|_| selection);
        let src = self.state.current();
        if let Some(i) = item {
            layer.items.push(src.items[i].clone())
        } else {
            layer.items = src.items.clone();
            layer.opacity = src.opacity;
            layer.blend = src.blend.clone();
            layer.mask_off = src.mask_off;
        }
        if layer.items.is_empty() {
            self.status = "Empty layer".into();
            return;
        }
        self.clipboard = Some(layer);
        if cut {
            self.change(|s| {
                if let Some(i) = item {
                    s.edit().items.remove(i);
                } else {
                    s.edit().items.clear()
                }
                s.selected = None
            })
        }
        self.status = if cut { "Cut" } else { "Copied" }.into();
        self.panel = Panel::None;
    }
    pub fn paste_layer(&mut self) {
        if let Some(mut layer) = self.clipboard.clone() {
            for m in &mut layer.items {
                Arc::make_mut(m).renew()
            }
            self.change(|s| {
                s.doc.layers.insert(s.layer, Arc::new(layer));
                s.selected = None
            });
            self.panel = Panel::None;
        } else {
            self.status = "Copy or cut first".into()
        }
    }
}
