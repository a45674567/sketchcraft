//! Screen-space tolerances, document-space targets. Reuse the index until an edit.
use super::*;
use rstar::{primitives::GeomWithData, RTree};
use std::cell::OnceCell;

#[derive(Clone, Copy, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Snapping {
    pub show: bool,
    pub grid: bool,
    pub step: u16,
    pub objects: bool,
    pub equal: bool,
    pub radius: u8,
    pub angle: u8,
}
impl Default for Snapping {
    fn default() -> Self {
        Self {
            show: false,
            grid: false,
            step: 25,
            objects: true,
            equal: true,
            radius: 8,
            angle: 0,
        }
    }
}
impl Snapping {
    pub(super) fn checked(mut self) -> Self {
        self.step = self.step.clamp(2, 1024);
        self.radius = self.radius.clamp(2, 40);
        if !matches!(self.angle, 0 | 15 | 30 | 45 | 90) {
            self.angle = 0
        }
        self
    }
}
type Target = GeomWithData<[f64; 2], u32>;
pub(super) type Targets = OnceCell<RTree<Target>>;
fn targets(doc: &Document) -> RTree<Target> {
    let mut points = Vec::new();
    for m in doc
        .layers
        .iter()
        .filter(|l| !l.off && l.opacity > 0.)
        .flat_map(|l| &l.items)
        .filter(|m| m.vector() && m.alpha > 0.)
    {
        let tr = m.transform();
        let mut add = |p: Point| {
            let q = tr * p;
            points.push(Target::new([q.x, q.y], m.id))
        };
        if m.kind == "curve" {
            for n in &m.nodes {
                add(Point::new(n.p[0], n.p[1]))
            }
            continue;
        }
        let [x, y, u, v] = m.bounds;
        let r = m.width.unwrap_or(1.) * 0.5;
        let (x, y, u, v) = (x + r, y + r, u - r, v - r);
        let (cx, cy) = ((x + u) * 0.5, (y + v) * 0.5);
        add(Point::new(cx, cy));
        if m.kind == "line" {
            // Geometry from the path accounts for snapped coordinates in older projects.
            if let Some(path) =
                m.d.as_deref()
                    .and_then(|s| vello_gpu::kurbo::BezPath::from_svg(s).ok())
            {
                use vello_gpu::kurbo::PathEl;
                for el in path {
                    if let PathEl::MoveTo(p) | PathEl::LineTo(p) = el {
                        add(p)
                    }
                }
            }
        } else {
            for p in [(cx, y), (cx, v), (x, cy), (u, cy)] {
                add(p.into())
            }
            if m.kind == "rect" {
                for p in [(x, y), (u, v), (x, v), (u, y)] {
                    add(p.into())
                }
            }
        }
    }
    RTree::bulk_load(points)
}
impl Editor {
    pub(super) fn magnet(&self, p: Point, ignore: Option<u32>) -> Point {
        if self.snap.objects {
            let r = self.snap.radius as f64 / self.zoom;
            let index = self.targets.get_or_init(|| targets(&self.state.doc));
            let q = [p.x, p.y];
            if let Some(target) = index
                .nearest_neighbor_iter_with_distance_2(&q)
                .take_while(|(_, d)| *d <= r * r)
                .find(|(t, _)| Some(t.data) != ignore)
            {
                let [x, y] = *target.0.geom();
                return Point::new(x, y);
            }
        }
        if self.snap.grid {
            let step = self.snap.step.max(2) as f64;
            let snap = |v: f64| (v / step + 0.5).floor() * step;
            return Point::new(snap(p.x), snap(p.y));
        }
        p
    }
    pub(super) fn fit_shape(&self, kind: &str, raw: &[Sample]) -> [Sample; 2] {
        let mut a = raw[0];
        let mut b = raw[raw.len() - 1];
        let from = self.magnet(Point::new(a[0], a[1]), None);
        let mut to = self.magnet(Point::new(b[0], b[1]), None);
        let d = to - from;
        let extent = d.x.abs().max(d.y.abs());
        if kind == "line" && self.snap.angle > 0 {
            let inc = (self.snap.angle as f64).to_radians();
            let dir = Vec2::from_angle((d.atan2() / inc + 0.5).floor() * inc);
            to = from + dir * (extent / dir.x.abs().max(dir.y.abs()));
            let align = |v: f64| {
                if (v - v.round()).abs() < 1e-8 {
                    v.round()
                } else {
                    v
                }
            };
            to = Point::new(align(to.x), align(to.y))
        } else if kind != "line"
            && self.snap.equal
            && d.x != 0.
            && d.y != 0.
            && (d.x.abs() - d.y.abs()).abs() * self.zoom <= self.snap.radius as f64
        {
            to = from + Vec2::new(d.x.signum(), d.y.signum()) * extent
        }
        a[..2].copy_from_slice(&[from.x, from.y]);
        b[..2].copy_from_slice(&[to.x, to.y]);
        [a, b]
    }
    pub fn guides(&self) -> Vec<Point> {
        match &self.drag {
            Some(Drag::Ink(t @ ("rect" | "ellipse" | "line"), raw)) => {
                let fitted = self.fit_shape(t, raw);
                fitted
                    .iter()
                    .zip([&raw[0], raw.last().unwrap()])
                    .filter(|(a, b)| a[..2] != b[..2])
                    .map(|(a, _)| Point::new(a[0], a[1]))
                    .collect()
            }
            Some(Drag::Curve(n, _)) => vec![Point::new(n.p[0], n.p[1])],
            _ => vec![],
        }
    }
}
