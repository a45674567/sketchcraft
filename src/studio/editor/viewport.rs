//! Index immutable layer snapshots. Weak identity doesn't keep a discarded
//! drawing alive and detects copy-on-write edits, replacements and undo.
use super::*;
use crate::Entry;
use rstar::{RTree, AABB};

const MIN_INDEX: usize = 512;
fn bounds(r: Rect) -> AABB<[f64; 2]> {
    AABB::from_corners([r.x0, r.y0], [r.x1, r.y1])
}
#[derive(Default)]
struct IndexedLayer {
    source: std::sync::Weak<Layer>,
    index: Option<RTree<Entry>>,
    last: Option<(Rect, Option<usize>)>,
    ordered: Vec<usize>,
}
impl IndexedLayer {
    fn sync(&mut self, layer: &Arc<Layer>) {
        if self.source.ptr_eq(&Arc::downgrade(layer)) {
            return;
        }
        self.last = None;
        self.source = Arc::downgrade(layer);
        self.index = (layer.items.len() >= MIN_INDEX).then(|| {
            RTree::bulk_load(
                layer
                    .items
                    .iter()
                    .enumerate()
                    .map(|(i, m)| Entry(i, bounds(m.rect())))
                    .collect(),
            )
        });
    }
    fn visible(&mut self, layer: &Arc<Layer>, r: Rect, selected: Option<usize>) -> &[usize] {
        self.sync(layer);
        if self.last != Some((r, selected)) {
            self.ordered.clear();
            if let Some(index) = &self.index {
                let region = bounds(r);
                self.ordered
                    .extend(index.locate_in_envelope_intersecting(&region).map(|e| e.0));
                self.ordered.sort_unstable();
                // An offscreen selection may be dragged into the viewport.
                if let Some(j) = selected.filter(|&j| j < layer.items.len()) {
                    if let Err(at) = self.ordered.binary_search(&j) {
                        self.ordered.insert(at, j)
                    }
                }
            } else {
                self.ordered.extend(
                    layer
                        .items
                        .iter()
                        .enumerate()
                        .filter(|(i, m)| Some(*i) == selected || m.rect().overlaps(r))
                        .map(|(i, _)| i),
                )
            }
            self.last = Some((r, selected));
        }
        &self.ordered
    }
}
#[derive(Default)]
pub(super) struct Viewport(Vec<IndexedLayer>);
impl Viewport {
    pub(super) fn truncate(&mut self, layers: usize) {
        self.0.truncate(layers)
    }
    fn get(&mut self, i: usize) -> &mut IndexedLayer {
        if i >= self.0.len() {
            self.0.resize_with(i + 1, Default::default)
        }
        &mut self.0[i]
    }
    pub(super) fn visible(
        &mut self,
        i: usize,
        l: &Arc<Layer>,
        r: Rect,
        selected: Option<usize>,
    ) -> &[usize] {
        self.get(i).visible(l, r, selected)
    }
    // Freehand commits only append one mark. Retain the layer tree rather than
    // bulk-loading tens of thousands of unchanged rectangles after every lift.
    pub(super) fn appended(&mut self, i: usize, old: &Arc<Layer>, layer: &Arc<Layer>) {
        let cache = self.get(i);
        let n = old.items.len();
        if layer.items.len() != n + 1 || !cache.source.ptr_eq(&Arc::downgrade(old)) {
            return;
        }
        if let Some(tree) = &mut cache.index {
            tree.insert(Entry(n, bounds(layer.items[n].rect())));
            cache.source = Arc::downgrade(layer);
            cache.last = None;
        }
    }
    pub(super) fn hit(&mut self, i: usize, l: &Arc<Layer>, p: Point, r: f64) -> Option<usize> {
        let candidates = self.visible(i, l, Rect::from_points(p, p).inflate(r, r), None);
        if !l.mask_off {
            let mut hidden = 0.;
            for &j in candidates {
                let m = &l.items[j];
                if m.mask() && m.covers(p) {
                    hidden *= 1. - m.alpha;
                    if m.kind == "maskHide" {
                        hidden += m.alpha
                    }
                }
            }
            if hidden > 0.99 {
                return None;
            }
        }
        for &j in candidates.iter().rev() {
            let m = &l.items[j];
            if m.alpha == 0. || m.mask() {
                continue;
            }
            if m.kind == "erase" {
                if m.alpha == 1. && m.covers(p) {
                    break;
                }
            } else if m.hit(p, r) {
                return Some(j);
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn drawing(n: usize) -> Arc<Layer> {
        let mut l = Layer::new("Test");
        let m = Mark::stroke(
            "rect",
            vec![[0.; 6], [8., 8., 1., 0., 0., 1.]],
            "#234567",
            2.,
            1.,
            0.,
            0.,
        )
        .unwrap();
        for i in 0..n {
            let mut a = m.clone();
            a.renew();
            a.x = 16. * (i % 250) as f64;
            a.y = 16. * (i / 250) as f64;
            l.items.push(Arc::new(a))
        }
        Arc::new(l)
    }
    fn linear(l: &Layer, r: Rect) -> Vec<usize> {
        l.items
            .iter()
            .enumerate()
            .filter(|(_, m)| m.rect().overlaps(r))
            .map(|(i, _)| i)
            .collect()
    }
    #[test]
    fn order_selection_append_and_undo() {
        let old = drawing(3000);
        let r = Rect::new(0., 0., 530., 40.);
        let mut view = Viewport::default();
        let mut expected = linear(&old, r);
        expected.push(2700);
        assert_eq!(view.visible(0, &old, r, Some(2700)), expected);
        assert_eq!(view.hit(0, &old, Point::new(0., 4.), 1.), Some(0));
        let mut next = old.clone();
        Arc::make_mut(&mut next).items.push(old.items[0].clone());
        view.appended(0, &old, &next);
        assert_eq!(view.visible(0, &next, r, None), linear(&next, r));
        assert_eq!(view.hit(0, &next, Point::new(0., 4.), 1.), Some(3000));
        assert_eq!(view.visible(0, &old, r, None), linear(&old, r));
        assert_eq!(view.hit(0, &old, Point::new(0., 4.), 1.), Some(0));
    }
    #[test]
    #[ignore = "large drawing viewport benchmark"]
    fn large_viewport() {
        use std::{hint::black_box, time::Instant};
        let layer = drawing(100_000);
        let mut v = Viewport::default();
        let rect =
            |i: usize| Rect::new(0., 0., 518., 393.) + Vec2::new(i as f64 * 5., i as f64 * 3.);
        let start = Instant::now();
        v.visible(0, &layer, rect(0), None);
        let build = start.elapsed();
        let start = Instant::now();
        let reference: Vec<_> = (0..100).map(|i| linear(&layer, rect(i))).collect();
        let baseline = start.elapsed();
        let start = Instant::now();
        for (i, expected) in reference.iter().enumerate() {
            assert_eq!(v.visible(0, &layer, rect(i), None), expected)
        }
        let pan = start.elapsed();
        let start = Instant::now();
        for _ in 0..100 {
            black_box(v.visible(0, &layer, rect(99), None));
        }
        println!("100k objects, 100 viewport queries, index setup {build:?}, linear {baseline:?}, panning {pan:?}, stationary {:?}",start.elapsed())
    }
}
