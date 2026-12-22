use super::*;

pub(crate) const SECTORS: [(&str, &str); 8] = [
    ("ink", "Ink"),
    ("pencil", "Pencil"),
    ("paint", "Paint"),
    ("erase", "Eraser"),
    ("picker", "Eyedropper"),
    ("select", "Select"),
    ("undo", "Undo"),
    ("grid", "Shapes & snapping"),
];
enum Press {
    Slide,
    Hub,
    Tool(usize),
    More,
    Outside,
}
pub(super) struct Wheel {
    id: i32,
    start: Point,
    press: Press,
    adjust: Option<(bool, f64)>,
}
pub(crate) struct Layout {
    pub center: Point,
    pub radius: f64,
    pub more: Point,
}
impl Layout {
    pub fn icon(&self, i: usize) -> Point {
        self.center
            + Vec2::from_angle((i as f64 - 2.) * std::f64::consts::FRAC_PI_4) * (self.radius * 0.72)
    }
    fn hit(&self, p: Point) -> Press {
        if p.distance(self.center) < self.radius * 0.26 {
            return Press::Hub;
        }
        if (p.x - self.more.x).abs() < 86. && (p.y - self.more.y).abs() < 21. {
            return Press::More;
        }
        for i in 0..8 {
            if p.distance(self.icon(i)) < self.radius * 0.265 {
                return Press::Tool(i);
            }
        }
        Press::Outside
    }
}
impl Editor {
    pub(crate) fn wheel_layout(&self) -> Layout {
        let p = self.quick_center.unwrap_or(self.stage.center());
        let r = 116f64
            .min((self.stage.height() - 55.) * 0.5)
            .min(self.stage.width() * 0.5 - 6.)
            .max(48.);
        let x = p.x.clamp(
            self.stage.x0 + r + 3.,
            (self.stage.x1 - r - 3.).max(self.stage.x0 + r + 3.),
        );
        let below = p.y <= self.stage.center().y;
        let top = self.stage.y0 + r + if below { 4. } else { 50. };
        let bottom = self.stage.y1 - r - if below { 50. } else { 4. };
        let y = p.y.clamp(top, bottom.max(top));
        Layout {
            center: Point::new(x, y),
            radius: r,
            more: Point::new(x, y + if below { r + 26. } else { -r - 26. }),
        }
    }
    pub(super) fn start_wheel(&mut self, id: i32, p: Point) {
        self.cancel();
        self.quick_center = Some(p);
        self.panel = Panel::Quick;
        self.wheel = Some(Wheel {
            id,
            start: p,
            press: Press::Slide,
            adjust: None,
        });
    }
    pub(crate) fn wheel_label(&self) -> String {
        if let Some((width, v)) = self.wheel.as_ref().and_then(|w| w.adjust) {
            if width {
                format!("{v:.0} px")
            } else {
                format!("{:.0}%", v * 100.)
            }
        } else {
            self.aim.map_or("All actions", |i| SECTORS[i].1).into()
        }
    }
    fn choice(&mut self, i: usize) {
        self.panel = Panel::None;
        match SECTORS[i].0 {
            "undo" => self.undo(false),
            "grid" => self.panel = Panel::Snap,
            t => self.tool(t),
        }
    }
    pub(super) fn on_wheel(&mut self, c: Contact, p: Point) {
        let hit = self.wheel_layout().hit(p);
        if c.phase == Phase::Down && self.wheel.is_none() {
            self.aim = if let Press::Tool(i) = hit {
                Some(i)
            } else {
                None
            };
            self.wheel = Some(Wheel {
                id: c.id,
                start: p,
                press: hit,
                adjust: None,
            });
            return;
        }
        let Some(w) = self.wheel.as_mut().filter(|w| w.id == c.id) else {
            return;
        };
        let d = p - w.start;
        match w.press {
            Press::Slide => {
                self.aim = (d.hypot() >= 29.).then(|| {
                    ((d.x.atan2(-d.y) * 4. / std::f64::consts::PI).round() as i32).rem_euclid(8)
                        as usize
                });
            }
            Press::Hub if w.adjust.is_some() || d.hypot() >= 9. => {
                let size = w.adjust.map_or(d.x.abs() > d.y.abs(), |v| v.0);
                w.adjust = Some((
                    size,
                    if size {
                        (self.width + d.x / 2.).round().clamp(1., 256.)
                    } else {
                        (self.alpha - d.y / 150.).clamp(0.01, 1.)
                    },
                ));
            }
            _ => (),
        }
        if c.phase != Phase::Up {
            return;
        }
        let w = self.wheel.take().unwrap();
        let aim = self.aim.take();
        match w.press {
            Press::Slide => {
                if let Some(i) = aim {
                    self.choice(i)
                }
            }
            Press::Hub => match w.adjust {
                None => self.panel = Panel::Color,
                Some((size, v)) => {
                    if size {
                        self.width = v
                    } else {
                        self.alpha = v
                    };
                    self.panel = Panel::None
                }
            },
            Press::Tool(i) if matches!(hit,Press::Tool(j) if j==i) => self.choice(i),
            Press::More if matches!(hit, Press::More) => self.panel = Panel::Actions,
            _ => self.panel = Panel::None,
        }
    }
}
