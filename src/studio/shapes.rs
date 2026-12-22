use crate::Sample;
use std::f64::consts::TAU;
/// Recognize a chord or a single closed loop. Sample by arc length, so dwell
/// time and event frequency do not bias the fit toward a particular corner.
pub fn recognize(points: &[Sample], scale: f64) -> Option<(&'static str, Vec<Sample>)> {
    let mut a = *points.first()?;
    let mut b = *points.last()?;
    let dist = |p: &Sample, q: &Sample| (p[0] - q[0]).hypot(p[1] - q[1]);
    let chord = dist(&a, &b);
    let len = points.windows(2).map(|p| dist(&p[0], &p[1])).sum::<f64>();
    if chord * scale > 26.
        && len < chord * 1.12
        && points.iter().all(|p| {
            ((p[0] - a[0]) * (b[1] - a[1]) - (p[1] - a[1]) * (b[0] - a[0])).abs()
                < chord * (3. / scale).max(chord * 0.055)
        })
    {
        return Some(("line", vec![a, b]));
    }
    for p in points {
        for i in 0..2 {
            a[i] = a[i].min(p[i]);
            b[i] = b[i].max(p[i])
        }
    }
    let (w, h) = (b[0] - a[0], b[1] - a[1]);
    if w.min(h) * scale < 18. || chord > (9. / scale).max(0.18 * w.hypot(h)) || len > 2.6 * (w + h)
    {
        return None;
    }
    let (mut round, mut rect, mut turn, mut travelled) = (0., 0., 0., 0.);
    let mut angles = vec![];
    for p in points.windows(2) {
        let d = dist(&p[0], &p[1]);
        while d > 0. && angles.len() < 64 && angles.len() as f64 * len / 64. <= travelled + d {
            let t = (angles.len() as f64 * len / 64. - travelled) / d;
            let axis =
                |j: usize| 2. * (p[0][j] + t * (p[1][j] - p[0][j]) - a[j]) / (b[j] - a[j]) - 1.;
            let (x, y) = (axis(0), axis(1));
            angles.push(y.atan2(x));
            round += (x.hypot(y) - 1.).abs();
            rect += 1. - x.abs().max(y.abs());
        }
        travelled += d;
    }
    angles.push(*angles.first()?);
    for pair in angles.windows(2) {
        let diff = pair[1] - pair[0];
        turn += diff.sin().atan2(diff.cos())
    }
    if (turn.abs() - TAU).abs() > 0.1 || rect.min(round) > 64. * 0.11 {
        return None;
    }
    Some((if rect < round { "rect" } else { "ellipse" }, vec![a, b]))
}
