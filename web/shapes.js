// Geometry is in document units. Thresholds for recognition and magnets are in CSS pixels.
const snap = {
  show: false,
  grid: false,
  step: 25,
  objects: true,
  equal: true,
  radius: 8,
  angle: 0,
  recognize: true,
  delay: 450,
};
function loadSnaps() {
  const saved = readSetting("snaps", {}) || {};
  for (const [k, v] of Object.entries(snap))
    if (typeof v === "boolean" && typeof saved[k] === "boolean")
      snap[k] = saved[k];
  for (const [k, min, max] of [
    ["step", 2, 1024],
    ["radius", 2, 40],
  ])
    if (Number.isInteger(saved[k])) snap[k] = clamp(saved[k], min, max);
  if ([0, 15, 30, 45, 90].includes(saved.angle)) snap.angle = saved.angle;
  if ([250, 450, 700].includes(saved.delay)) snap.delay = saved.delay;
  $("grid").classList.toggle("on", snap.show);
}
function gridMenu() {
  const dialog = $("snapSettings");
  const fields = dialog.querySelectorAll("[name]");
  for (const f of fields) {
    if (f.type === "checkbox") f.checked = snap[f.name];
    else f.value = snap[f.name];
  }
  dialog.returnValue = "cancel";
  dialog.onclose = () => {
    if (dialog.returnValue !== "apply") return;
    for (const f of fields)
      snap[f.name] = f.type === "checkbox" ? f.checked : +f.value;
    writeSetting("snaps", snap);
    $("grid").classList.toggle("on", snap.show);
    invalidate();
  };
  dialog.showModal();
}
function lengthBetween(a, b) {
  return Math.hypot(b[0] - a[0], b[1] - a[1]);
}
function recognizeShape(points, scale) {
  if (points.length < 2) return null;
  let left = Infinity,
    top = Infinity,
    right = -Infinity,
    bottom = -Infinity,
    len = 0;
  const start = points[0],
    end = points.at(-1),
    dist = lengthBetween(start, end);
  let deviation = 0;
  for (let i = 0; i < points.length; i++) {
    const p = points[i],
      [x, y] = p;
    if (i) len += lengthBetween(points[i - 1], p);
    left = Math.min(left, x);
    right = Math.max(right, x);
    top = Math.min(top, y);
    bottom = Math.max(bottom, y);
    if (dist)
      deviation = Math.max(
        deviation,
        Math.abs(
          (x - start[0]) * (end[1] - start[1]) -
            (y - start[1]) * (end[0] - start[0]),
        ) / dist,
      );
  }
  if (
    dist * scale > 26 &&
    len < dist * 1.12 &&
    deviation < Math.max(3 / scale, dist * 0.055)
  )
    return { kind: "line", a: start, b: end };
  const w = right - left,
    h = bottom - top;
  if (
    Math.min(w, h) * scale < 18 ||
    dist > Math.max(9 / scale, 0.18 * Math.hypot(w, h)) ||
    len > 2.6 * (w + h)
  )
    return null;
  // Sample at regular arc lengths to avoid overweighting corners where a hand slows down.
  let circle = 0,
    rect = 0,
    turn = 0,
    previous,
    first,
    travel = 0,
    slot = 0;
  for (let i = 1; i < points.length; i++) {
    const p = points[i - 1],
      q = points[i],
      d = lengthBetween(p, q);
    while (d && slot < 64 && (slot * len) / 64 <= travel + d) {
      const t = ((slot++ * len) / 64 - travel) / d;
      const x = (2 * (p[0] + (q[0] - p[0]) * t - left)) / w - 1,
        y = (2 * (p[1] + (q[1] - p[1]) * t - top)) / h - 1;
      const polar = Math.atan2(y, x);
      first ??= polar;
      if (previous !== undefined) turn += wrapAngle(polar - previous);
      previous = polar;
      circle += Math.abs(Math.hypot(x, y) - 1);
      rect += 1 - Math.max(Math.abs(x), Math.abs(y));
    }
    travel += d;
  }
  turn += wrapAngle(first - previous);
  if (
    Math.abs(Math.abs(turn) - Math.PI * 2) > 0.1 ||
    Math.min(rect, circle) / 64 > 0.11
  )
    return null;
  return {
    kind: rect < circle ? "rect" : "ellipse",
    a: [left, top],
    b: [right, bottom],
  };
}
function wrapAngle(a) {
  return Math.atan2(Math.sin(a), Math.cos(a));
}
function shapeTargets([x0, y0], r, ignore) {
  const targets = [];
  if (!snap.objects) return targets;
  const nearby = spatialQuery([x0 - r, y0 - r, x0 + r, y0 + r]);
  for (const l of doc.layers) {
    for (const o of nearby.get(l) || []) {
      if (o === ignore) continue;
      if (o.kind === "curve") {
        const [s, , , , tx, ty] = objectTransform(o);
        for (const { p } of o.nodes)
          targets.push([s * p[0] + tx, s * p[1] + ty]);
        continue;
      }
      if (!shapes.includes(o.kind) || !o.points?.length) continue;
      const [s, , , , tx, ty] = objectTransform(o);
      const coord = (p) => s * (o.grid ? Math.round(p / o.grid) * o.grid : p);
      const [x, y] = o.points[0],
        [u, v] = o.points.at(-1);
      const x0 = coord(x) + tx,
        y0 = coord(y) + ty,
        x1 = coord(u) + tx,
        y1 = coord(v) + ty;
      const mx = (x0 + x1) / 2,
        my = (y0 + y1) / 2;
      targets.push([mx, my]);
      if (o.kind !== "ellipse") targets.push([x0, y0], [x1, y1]);
      if (o.kind === "rect") targets.push([x0, y1], [x1, y0]);
      if (o.kind !== "line")
        targets.push([mx, y0], [mx, y1], [x0, my], [x1, my]);
    }
  }
  return targets;
}
function magnet(p, targets, ignore) {
  const radius = snap.radius / zoom;
  let best = null,
    d = radius;
  for (const q of targets ?? shapeTargets(p, radius, ignore)) {
    if (Math.abs(q[0] - p[0]) > d) continue;
    const n = lengthBetween(p, q);
    if (n <= d) {
      best = q;
      d = n;
    }
  }
  return (
    best?.slice() ||
    (snap.grid
      ? p.slice(0, 2).map((v) => Math.round(v / snap.step) * snap.step)
      : p.slice(0, 2))
  );
}
function fitShape(g, kind, a, b) {
  const radius = snap.radius / zoom;
  const from = (g.snappedStart ??= magnet(a, g.targets)),
    to = magnet(b, g.targets);
  const dx = to[0] - from[0],
    dy = to[1] - from[1];
  if (kind === "line" && snap.angle) {
    const inc = (snap.angle * Math.PI) / 180;
    const theta = Math.round(Math.atan2(dy, dx) / inc) * inc;
    // Preserve the grid at cardinal angles and diagonals. Other angles
    // constrain the direction while retaining the dominant snapped axis.
    const cos = Math.cos(theta),
      sin = Math.sin(theta);
    const len =
      Math.max(Math.abs(dx), Math.abs(dy)) /
      Math.max(Math.abs(cos), Math.abs(sin));
    const aligned = (v) =>
      Math.abs(v - Math.round(v)) < 1e-8 ? Math.round(v) : v;
    to[0] = aligned(from[0] + cos * len);
    to[1] = aligned(from[1] + sin * len);
  } else if (
    kind !== "line" &&
    snap.equal &&
    dx &&
    dy &&
    Math.abs(Math.abs(dx) - Math.abs(dy)) <= radius
  ) {
    const side = Math.max(Math.abs(dx), Math.abs(dy));
    to[0] = from[0] + Math.sign(dx) * side;
    to[1] = from[1] + Math.sign(dy) * side;
  }
  g.guides = [];
  if (lengthBetween(a, from) > 1e-6) g.guides.push(from);
  if (lengthBetween(b, to) > 1e-6) g.guides.push(to);
  const pts = g.stroke.points;
  return {
    ...g.stroke,
    kind,
    grid: 0,
    points: [
      [...from, ...pts[0].slice(2)],
      [...to, ...pts.at(-1).slice(2)],
    ],
  };
}
function holdAction(g) {
  if (g.mode !== "draw") return;
  const p = g.stroke.points.at(-1);
  if (lengthBetween(g.down, p) * zoom > 4) g.hasMoved = true;
  if (g.rest && lengthBetween(p, g.rest) * zoom < 4) return;
  clearTimeout(g.hold);
  g.rest = p;
  const tap = g.type === "pen" && penPrefs.hold && !g.side && !g.hasMoved;
  if (
    !tap &&
    (!snap.recognize || !["ink", "pencil", "marker"].includes(g.stroke.kind))
  )
    return;
  g.hold = setTimeout(
    () => {
      if (gesture !== g || committing || !contacts.has(g.id)) return;
      if (tap) {
        gesture = null;
        contacts.delete(g.id);
        quickTools(g.x, g.y);
        if (!$("radial").hidden) wheelDrag = { id: g.id, x: g.x, y: g.y };
        invalidate();
        return;
      }
      const match = recognizeShape(g.stroke.points, zoom);
      if (!match) return;
      g.original = g.stroke;
      g.stroke = fitShape(g, match.kind, match.a, match.b);
      g.predicted = null;
      toast(names[match.kind] + " · lift to accept");
      invalidate();
    },
    tap ? 520 : snap.delay,
  );
}
function drawGuides(c) {
  for (const [x, y] of gesture?.guides || []) {
    c.beginPath();
    c.arc(x, y, 6 / zoom, 0, Math.PI * 2);
    c.fillStyle = "#ffffffcc";
    c.fill();
    c.strokeStyle = "#008d80";
    c.lineWidth = 2 / zoom;
    c.stroke();
  }
}
