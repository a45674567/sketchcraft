// Each node owns an anchor and two absolute control points in the object's local
// coordinates. A collapsed control is rendered as a virtual handle for editing.
let firstNode = null,
  nodeIndex = 0;
const vectorKinds = ["curve", "line", "rect", "ellipse"];
const samePoint = (a, b) => a[0] === b[0] && a[1] === b[1];
const between = (a, b, t = 0.5) => [
  a[0] + (b[0] - a[0]) * t,
  a[1] + (b[1] - a[1]) * t,
];
function knot(p, a = p, b = p, smooth = false) {
  return { p, a, b, smooth };
}
function curveGeometry(nodes, closed) {
  let d = "M" + nodes[0].p.join(" ");
  const min = [...nodes[0].p],
    max = [...min];
  for (let i = 1; i < nodes.length + (closed ? 1 : 0); i++) {
    const prev = nodes[i - 1],
      next = nodes[i % nodes.length];
    d += "C" + [...prev.b, ...next.a, ...next.p].join(" ");
    // Cubic extrema are at endpoints or roots of the quadratic derivative.
    for (let axis = 0; axis < 2; axis++) {
      const [p, q, r, s] = [
        prev.p[axis],
        prev.b[axis],
        next.a[axis],
        next.p[axis],
      ];
      min[axis] = Math.min(min[axis], s);
      max[axis] = Math.max(max[axis], s);
      const a = s - p + 3 * (q - r),
        b = 2 * (p - 2 * q + r),
        c = q - p;
      const h = Math.sqrt(b * b - 4 * a * c);
      for (const t of Math.abs(a) < 1e-10
        ? [-c / b]
        : [(-b + h) / (2 * a), (-b - h) / (2 * a)]) {
        if (!(t > 0 && t < 1)) continue;
        const u = 1 - t,
          v = p * u ** 3 + 3 * q * t * u * u + 3 * r * t * t * u + s * t ** 3;
        min[axis] = Math.min(min[axis], v);
        max[axis] = Math.max(max[axis], v);
      }
    }
  }
  return { d: d + (closed ? "Z" : ""), bounds: [...min, ...max] };
}
function curveObject(base, nodes, closed = false) {
  const { d, bounds } = curveGeometry(nodes, closed);
  const box = bounds.map((v, i) => v + ((i < 2 ? -1 : 1) * base.width) / 2);
  const curve = {
    kind: "curve",
    nodes,
    closed,
    d,
    box,
    width: base.width,
    color: base.color,
    alpha: base.alpha,
  };
  // Preserve the world transform even when an edit moves the center of the bounds.
  if (base.box) {
    const [s, , , , tx, ty] = objectTransform(base);
    curve.scale = s;
    curve.x = tx - (box[0] + box[2]) * 0.5 * (1 - s);
    curve.y = ty - (box[1] + box[3]) * 0.5 * (1 - s);
  }
  return curve;
}
function validCurve(o) {
  if (
    !Array.isArray(o.nodes) ||
    o.nodes.length < (o.closed ? 3 : 2) ||
    o.nodes.length > 4096 ||
    typeof o.closed !== "boolean" ||
    o.tiles ||
    o.points ||
    !Number.isFinite(o.width)
  )
    return false;
  const pair = (p) =>
    Array.isArray(p) &&
    p.length === 2 &&
    p.every((n) => Number.isFinite(n) && Math.abs(n) <= 1e12);
  if (
    !o.nodes.every(
      (n) =>
        n &&
        pair(n.p) &&
        pair(n.a) &&
        pair(n.b) &&
        typeof n.smooth === "boolean",
    )
  )
    return false;
  const expected = curveObject(o, o.nodes, o.closed);
  return (
    o.d === expected.d &&
    o.box.every((x, i) => Math.abs(x - expected.box[i]) < 0.001)
  );
}
function shapeAsCurve(o) {
  const [x, y, u, v] = o.box.map(
    (z, i) => z + ((i < 2 ? 1 : -1) * o.width) / 2,
  );
  if (o.kind === "line") {
    const [a, b] = o.points;
    const nodes = [
      knot([a[0] <= b[0] ? x : u, a[1] <= b[1] ? y : v]),
      knot([a[0] <= b[0] ? u : x, a[1] <= b[1] ? v : y]),
    ];
    return curveObject(o, nodes);
  }
  if (o.kind === "rect")
    return curveObject(
      o,
      [
        [x, y],
        [u, y],
        [u, v],
        [x, v],
      ].map((p) => knot(p)),
      true,
    );
  const cx = (x + u) / 2,
    cy = (y + v) / 2,
    dx = (u - x) * 0.2761423749153968,
    dy = (v - y) * 0.2761423749153968;
  return curveObject(
    o,
    [
      knot([cx, y], [cx - dx, y], [cx + dx, y], true),
      knot([u, cy], [u, cy - dy], [u, cy + dy], true),
      knot([cx, v], [cx + dx, v], [cx - dx, v], true),
      knot([x, cy], [x, cy + dy], [x, cy - dy], true),
    ],
    true,
  );
}
function curveLocal(p, o = selected) {
  if (!o) return p;
  const [s, , , , x, y] = objectTransform(o);
  return [(p[0] - x) / s, (p[1] - y) / s];
}
function curveHandles(nodes, i, closed) {
  const n = nodes[i],
    prev = nodes[(i + nodes.length - 1) % nodes.length],
    next = nodes[(i + 1) % nodes.length];
  const handles = {};
  if (i > 0 || closed)
    handles.a = samePoint(n.p, n.a) ? between(n.p, prev.p, 1 / 3) : n.a;
  if (i < nodes.length - 1 || closed || !samePoint(n.p, n.b))
    handles.b = samePoint(n.p, n.b) ? between(n.p, next.p, 1 / 3) : n.b;
  return handles;
}
function drawNodes(c) {
  if (tool !== "curve") return;
  const g = gesture?.mode === "node" ? gesture : null;
  const o = g?.next || selected;
  const nodes =
    o?.nodes || (g?.seed || firstNode ? [g?.seed || firstNode] : []);
  if (!nodes.length) return;
  const focus = Math.min(g?.index ?? nodeIndex, nodes.length - 1);
  const k = 1 / (zoom * (o?.scale || 1));
  c.save();
  if (o) c.transform(...objectTransform(o));
  const dot = (p, r, fill, border, square) => {
    c.beginPath();
    if (square) c.rect(p[0] - r * k, p[1] - r * k, 2 * r * k, 2 * r * k);
    else c.arc(...p, r * k, 0, 2 * Math.PI);
    c.fillStyle = fill;
    c.fill();
    c.strokeStyle = border;
    c.lineWidth = 1.8 * k;
    c.stroke();
  };
  const n = nodes[focus];
  const handles =
    nodes.length === 1
      ? { a: n.a, b: n.b }
      : curveHandles(nodes, focus, o.closed);
  for (const p of Object.values(handles)) {
    c.beginPath();
    c.moveTo(...n.p);
    c.lineTo(...p);
    c.lineWidth = 3 * k;
    c.strokeStyle = "#ffffffba";
    c.stroke();
    c.lineWidth = 1.4 * k;
    c.strokeStyle = "#066bc3";
    c.stroke();
    dot(p, 5, "white", "#0674ce", false);
  }
  nodes.forEach((m, i) =>
    dot(
      m.p,
      i === focus ? 6 : 4.5,
      i === focus ? "#0674ce" : "white",
      i === focus ? "white" : "#0674ce",
      true,
    ),
  );
  c.restore();
}
function beginNode(base) {
  if (!writable()) return;
  const o = selected?.kind === "curve" ? selected : null;
  const p = curveLocal(base.down, o);
  const tolerance =
    (base.type === "touch" ? 22 : 12) / (zoom * (o?.scale || 1));
  const nodes = o?.nodes || [];
  if (nodes.length) {
    const handles = curveHandles(nodes, nodeIndex, o.closed);
    for (const [part, q] of Object.entries(handles)) {
      if (
        lengthBetween(p, q) < tolerance &&
        lengthBetween(p, nodes[nodeIndex].p) > tolerance * 0.6
      ) {
        gesture = { ...base, mode: "node", index: nodeIndex, part, origin: q };
        return;
      }
    }
    let i = -1,
      best = tolerance;
    nodes.forEach((n, j) => {
      const d = lengthBetween(p, n.p);
      if (d < best) {
        best = d;
        i = j;
      }
    });
    if (i >= 0) {
      gesture = {
        ...base,
        mode: "node",
        index: i,
        part: "p",
        origin: nodes[i].p,
      };
      nodeIndex = i;
      syncNodes();
      invalidate();
      return;
    }
    if (o.closed) {
      toast("Choose Done to start another curve");
      return;
    }
  }
  if (nodes.length >= 4096) return toast("Curve limit reached");
  const origin = curveLocal(magnet(base.down, undefined, o), o);
  gesture = {
    ...base,
    mode: "node",
    part: "new",
    origin,
    index: nodes.length + (firstNode ? 1 : 0),
  };
  previewNode(gesture, base.down);
}
function previewNode(g, worldPoint) {
  const p = curveLocal(worldPoint),
    start = curveLocal(g.down);
  const nodes = selected?.nodes?.slice() || (firstNode ? [firstNode] : []);
  const dx = p[0] - start[0],
    dy = p[1] - start[1];
  const shift = (q) => [q[0] + dx, q[1] + dy];
  const moved = lengthBetween(g.down, worldPoint) * zoom > 2;
  if (g.part === "new") {
    const a = g.origin;
    const n = moved ? knot(a, [a[0] - dx, a[1] - dy], shift(a), true) : knot(a);
    if (!nodes.length) {
      g.seed = n;
      invalidate();
      return;
    }
    nodes.push(n);
  } else {
    if (!moved) {
      g.next = null;
      invalidate();
      return;
    }
    const n = nodes[g.index];
    if (g.part === "p") {
      const q = shift(n.p);
      nodes[g.index] = knot(q, shift(n.a), shift(n.b), n.smooth);
    } else {
      const q = shift(g.origin);
      const updated = { ...n, [g.part]: q };
      if (n.smooth) {
        const other = g.part === "a" ? "b" : "a";
        const dist = lengthBetween(n.p, q),
          l = lengthBetween(n.p, n[other]) || dist;
        updated[other] = dist ? between(n.p, q, -l / dist) : n.p;
      }
      nodes[g.index] = updated;
    }
  }
  g.next = curveObject(
    selected || { width: size, color, alpha },
    nodes,
    selected?.closed || false,
  );
  invalidate();
}
function endNode(g) {
  gesture = null;
  if (g.seed) {
    firstNode = g.seed;
    nodeIndex = 0;
  } else if (g.next) {
    const next = g.next;
    if (!validCurve(next)) {
      toast("Curve outside drawing limits");
      invalidate();
      return;
    }
    if (selected) updateItem(selected, next);
    else
      layerChange({ items: [...doc.layers[active].items, next] }, active, next);
    if (selected === next) {
      nodeIndex = g.index;
      firstNode = null;
    }
  }
  syncNodes();
  invalidate();
}
function splitSegment(nodes, i) {
  const j = (i + 1) % nodes.length,
    n = nodes[i],
    m = nodes[j];
  const a = between(n.p, n.b),
    b = between(n.b, m.a),
    c = between(m.a, m.p);
  const d = between(a, b),
    e = between(b, c);
  const result = nodes.slice();
  result[i] = { ...n, b: a };
  result[j] = { ...m, a: c };
  result.splice(i + 1, 0, knot(between(d, e), d, e, true));
  return result;
}
function editNode(action) {
  if (gesture || !selected?.nodes || !writable()) return;
  const nodes = selected.nodes.slice(),
    i = nodeIndex,
    n = nodes[i];
  let closed = selected.closed;
  if (action === "close" && nodes.length < 3) return;
  if (action === "split") {
    if (nodes.length >= 4096) return toast("Curve limit reached");
    const k = !closed && i === nodes.length - 1 ? i - 1 : i;
    updateItem(selected, curveObject(selected, splitSegment(nodes, k), closed));
    if (selected.nodes.length === nodes.length + 1) nodeIndex = k + 1;
    syncNodes();
    return;
  }
  if (action === "delete") {
    if (nodes.length <= 2) return toast("Use Select to delete the whole curve");
    nodes.splice(i, 1);
    if (nodes.length < 3) closed = false;
  } else if (action === "smooth") {
    if (n.smooth) nodes[i] = { ...n, smooth: false };
    else {
      const prev = nodes[i - 1] || (closed ? nodes.at(-1) : n),
        next = nodes[i + 1] || (closed ? nodes[0] : n);
      const delta = next.p.map(
        (v, j) => (v - prev.p[j]) / (prev === n || next === n ? 3 : 6),
      );
      nodes[i] = knot(
        n.p,
        n.p.map((x, j) => x - delta[j]),
        n.p.map((x, j) => x + delta[j]),
        true,
      );
    }
  } else if (action === "close") closed = !closed;
  updateItem(selected, curveObject(selected, nodes, closed));
}
function syncNodes() {
  const editing = tool === "curve",
    o = selected?.kind === "curve" ? selected : null;
  $("undo").disabled = !undo.length && !firstNode;
  $("curveBar").hidden = !editing;
  $("selection").hidden = !selected || editing;
  $("nodes").hidden =
    !selected ||
    !vectorKinds.includes(selected.kind) ||
    (selected.kind === "line" && selected.points?.length !== 2);
  if (!editing) return;
  nodeIndex = Math.min(nodeIndex, Math.max(0, (o?.nodes.length || 1) - 1));
  $("nodeCount").textContent = o
    ? "Point " + (nodeIndex + 1) + " / " + o.nodes.length
    : firstNode
      ? "Add next point"
      : "Tap or drag";
  $("nodeSmooth").disabled = $("nodeSplit").disabled = !o;
  $("nodeDelete").disabled = $("nodeClose").disabled = !o || o.nodes.length < 3;
  $("nodeSmooth").classList.toggle("on", !!o?.nodes[nodeIndex]?.smooth);
  $("nodeClose").classList.toggle("on", !!o?.closed);
  $("nodeClose").title = o?.closed ? "Open path" : "Close path";
}
function finishCurve() {
  if (gesture) return;
  const o = selected;
  setTool("select");
  selected = o;
  refresh();
  invalidate();
}
function setupVectors() {
  $("nodes").onclick = () => {
    if (!selected || gesture || !writable()) return;
    const old = selected;
    const curve = old.kind === "curve" ? old : shapeAsCurve(old);
    if (old !== curve) updateItem(old, curve);
    if (selected !== curve) return;
    tool = "curve";
    stage.style.cursor = "crosshair";
    firstNode = null;
    nodeIndex = 0;
    refresh();
    invalidate();
  };
  $("nodeDone").onclick = finishCurve;
  for (const name of ["Smooth", "Split", "Delete", "Close"])
    $("node" + name).onclick = () => editNode(name.toLowerCase());
}
