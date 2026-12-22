//! A prediction is a temporary renderer input. History, recognition and brush
//! stamping only ever see Drag::Ink's actual device samples.
use super::*;
impl Editor {
    pub fn can_predict(&self, id: i32) -> bool {
        self.pen.prediction
            && self.owner == Some(id)
            && self.finger_owner.is_none()
            && matches!(&self.drag,Some(Drag::Ink("ink"|"pencil"|"marker"|"paint"|"soft"|"erase"|"maskHide"|"maskRestore",pts)) if pts.len()<32768)
    }
    pub fn prediction(&self) -> Option<Sample> {
        self.predicted.filter(|_| self.pen.prediction)
    }
    // Android's estimate is in logical screen coordinates and uptime milliseconds.
    // Some devices don't provide MotionPredictor. Use the last two real samples
    // for a short, conservative tail on those devices.
    pub fn predict(&mut self, id: i32, estimate: Option<(Point, f64)>) {
        if !self.can_predict(id) {
            return;
        }
        self.predicted = None;
        let Some(Drag::Ink(_, pts)) = &self.drag else {
            return;
        };
        let mut point = *pts.last().unwrap();
        let last = Point::new(point[0], point[1]);
        let (next, at) = if let Some((p, at)) = estimate {
            (self.camera().inverse() * p, at)
        } else {
            let [.., prev, cur] = pts.as_slice() else {
                return;
            };
            let dt = cur[5] - prev[5];
            if !(1.0..=24.0).contains(&dt) {
                return;
            }
            let v = (last - Point::new(prev[0], prev[1])) / dt;
            if pts.len() >= 3 {
                let a = pts[pts.len() - 3];
                if v.dot(Point::new(prev[0], prev[1]) - Point::new(a[0], a[1])) <= 0. {
                    return;
                }
            }
            (last + v * 8., cur[5] + 8.)
        };
        let delta = at - point[5];
        if !delta.is_finite()
            || delta <= 0.
            || delta > 32.
            || !next.is_finite()
            || last.distance(next) * self.zoom > 60.
        {
            return;
        }
        point[0] = next.x;
        point[1] = next.y;
        point[5] = at;
        self.predicted = Some(point);
        self.predicted_at = self.time;
    }
}
