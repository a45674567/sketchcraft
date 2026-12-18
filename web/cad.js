// ASCII DXF interchange for planar linework. One DXF unit is one drawing
// unit. Flip the vertical axis at the paper edge for a Y-up CAD workspace.
function writeDXF(d) {
  const out = [];
  let count = 0,
    skipped = 0;
  const emit = (...pairs) => {
    for (const value of pairs) out.push(String(value));
  };
  emit(
    0,
    "SECTION",
    2,
    "HEADER",
    9,
    "$ACADVER",
    1,
    "AC1009",
    9,
    "$EXTMIN",
    10,
    0,
    20,
    0,
    30,
    0,
    9,
    "$EXTMAX",
    10,
    d.width,
    20,
    d.height,
    30,
    0,
    0,
    "ENDSEC",
    0,
    "SECTION",
    2,
    "ENTITIES",
  );
  let vertices = 0;
  for (const [i, layer] of d.layers.entries()) {
    if (layer.off || !layer.opacity) continue;
    const name =
      "L" +
      (i + 1) +
      "_" +
      layer.name.replace(/[^a-z0-9 _-]/gi, "_").slice(0, 24);
    for (const o of layer.items) {
      if (!vectorKinds.includes(o.kind) || !o.alpha) {
        skipped++;
        continue;
      }
      const path = o.kind === "curve" ? o : shapeAsCurve(o);
      const [s, , , , tx, ty] = objectTransform(path);
      const points = [];
      function add(p) {
        if (++vertices > 150000) throw Error("Too many DXF vertices");
        points.push([s * p[0] + tx, d.height - (s * p[1] + ty)]);
      }
      // Subdivide until the inner controls deviate less than a quarter
      // pixel from a straight chord, including collinear folds.
      function flatten(p, a, b, q, depth = 0) {
        const error = Math.max(
          lengthBetween(a, between(p, q, 1 / 3)),
          lengthBetween(b, between(p, q, 2 / 3)),
        );
        if (
          depth >= 12 ||
          error * s < 0.25 ||
          (samePoint(p, a) && samePoint(q, b))
        ) {
          add(q);
          return;
        }
        const u = between(p, a),
          v = between(a, b),
          w = between(b, q);
        const f = between(u, v),
          g = between(v, w),
          mid = between(f, g);
        flatten(p, u, f, mid, depth + 1);
        flatten(mid, g, w, q, depth + 1);
      }
      const nodes = path.nodes;
      add(nodes[0].p);
      for (let j = 1; j < nodes.length + (path.closed ? 1 : 0); j++) {
        const prev = nodes[j - 1],
          next = nodes[j % nodes.length];
        flatten(prev.p, prev.b, next.a, next.p);
      }
      if (path.closed) points.pop();
      if (points.length > 4096)
        throw Error("Split very long curves before exporting DXF");
      emit(
        0,
        "POLYLINE",
        8,
        name,
        66,
        1,
        10,
        0,
        20,
        0,
        30,
        0,
        70,
        path.closed ? 1 : 0,
      );
      for (const [x, y] of points)
        emit(0, "VERTEX", 8, name, 10, +x.toFixed(6), 20, +y.toFixed(6), 30, 0);
      emit(0, "SEQEND", 8, name);
      count++;
    }
  }
  if (!count)
    throw Error("DXF needs a visible line, rectangle, ellipse or Bézier curve");
  emit(0, "ENDSEC", 0, "EOF");
  if (skipped) toast("DXF includes shape and curve centerlines only");
  return new Blob([out.join("\r\n") + "\r\n"], { type: "image/vnd.dxf" });
}
function readDXF(name, text) {
  if (text.length > 12000000 || text.includes("\0"))
    throw Error("Use a 2D ASCII DXF under 12 MB");
  const lines = text.trim().split(/\r?\n/);
  if (lines.length > 1600000 || lines.length % 2)
    throw Error("Invalid or oversized DXF");
  let inside = false,
    poly = null,
    skipped = 0,
    total = 0;
  const layers = new Map();
  let minX = Infinity,
    minY = Infinity,
    maxX = -Infinity,
    maxY = -Infinity;
  function add(layer, points, closed) {
    if (points.length < 2 || points.length > 4096)
      throw Error("DXF paths must contain 2–4096 vertices");
    total += points.length;
    if (total > 150000) throw Error("Too many DXF vertices");
    if (!layers.has(layer)) layers.set(layer, []);
    if (layers.size > 128) throw Error("Too many DXF layers");
    layers.get(layer).push({ points, closed });
    for (const [x, y] of points) {
      if (
        !Number.isFinite(x) ||
        !Number.isFinite(y) ||
        Math.max(Math.abs(x), Math.abs(y)) > 1e10
      )
        throw Error("Invalid DXF coordinate");
      minX = Math.min(minX, x);
      maxX = Math.max(maxX, x);
      minY = Math.min(minY, y);
      maxY = Math.max(maxY, y);
    }
  }
  for (let i = 0; i < lines.length; ) {
    if (lines[i].trim() !== "0") {
      i += 2;
      continue;
    }
    const kind = lines[i + 1].trim().toUpperCase();
    i += 2;
    const fields = new Map();
    while (i < lines.length && lines[i].trim() !== "0") {
      const k = +lines[i],
        v = lines[i + 1].trim();
      if (!fields.has(k)) fields.set(k, []);
      fields.get(k).push(v);
      i += 2;
    }
    const first = (k) => fields.get(k)?.[0],
      number = (k) => Number(first(k));
    if (kind === "SECTION") {
      inside = first(2) === "ENTITIES";
      continue;
    }
    if (kind === "ENDSEC") {
      inside = false;
      continue;
    }
    if (!inside) continue;
    const layer = first(8) || "0",
      closed = !!(number(70) & 1);
    if (fields.get(42)?.some((v) => +v !== 0))
      throw Error("Convert bulged polylines to lines or arcs before import");
    if (kind === "LINE")
      add(
        layer,
        [
          [number(10), number(20)],
          [number(11), number(21)],
        ],
        false,
      );
    else if (kind === "LWPOLYLINE")
      add(
        layer,
        (fields.get(10) || []).map((x, j) => [+x, +fields.get(20)?.[j]]),
        closed,
      );
    else if (kind === "POLYLINE") poly = { layer, closed, points: [] };
    else if (kind === "VERTEX" && poly)
      poly.points.push([number(10), number(20)]);
    else if (kind === "SEQEND" && poly) {
      add(poly.layer, poly.points, poly.closed);
      poly = null;
    } else if (kind === "CIRCLE" || kind === "ARC") {
      const circle = kind === "CIRCLE";
      const a = circle ? 0 : number(50),
        sweep = circle ? 360 : (((number(51) - a) % 360) + 360) % 360;
      const points = [],
        n = Math.max(2, Math.ceil(sweep / 5));
      for (let j = 0; j < n + (circle ? 0 : 1); j++) {
        const t = ((a + (j * sweep) / n) * Math.PI) / 180;
        points.push([
          number(10) + number(40) * Math.cos(t),
          number(20) + number(40) * Math.sin(t),
        ]);
      }
      add(layer, points, circle);
    } else skipped++;
  }
  if (!total) throw Error("DXF contains no supported 2D linework");
  const scale = Math.min(1, 4063 / Math.max(maxX - minX, maxY - minY));
  const width = 32 + Math.ceil((maxX - minX) * scale),
    height = 32 + Math.ceil((maxY - minY) * scale);
  const d = newStack(name, width, height);
  for (const [title, paths] of layers) {
    const items = paths.map(({ points, closed }) =>
      curveObject(
        { width: 1, color: "#152633", alpha: 1 },
        points.map(([x, y]) =>
          knot([16 + (x - minX) * scale, 16 + (maxY - y) * scale]),
        ),
        closed && points.length >= 3,
      ),
    );
    d.layers.push({ name: title.slice(0, 100), opacity: 1, items });
  }
  return {
    drawing: d,
    notice:
      "DXF · " +
      total +
      " vertices" +
      (scale < 1 ? " · scaled to fit" : "") +
      (skipped ? " · skipped " + skipped + " unsupported entities" : ""),
  };
}
