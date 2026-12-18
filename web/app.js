"use strict";
const $ = (id) => document.getElementById(id),
  stage = $("stage"),
  ctx = stage.getContext("2d"),
  popup = $("popup");
const canvas = (w, h) =>
  Object.assign(document.createElement("canvas"), { width: w, height: h });
let doc,
  active = 0,
  selected = null,
  gesture = null,
  tool = "ink",
  lastBrush = "ink",
  alpha = 1,
  size = 8,
  color = "#183c42",
  smooth = 0.045;
let zoom = 1,
  angle = 0,
  cx = 0,
  cy = 0,
  W = 1,
  H = 1,
  dpr = 1,
  space = false,
  penOnly = !!native;
let undo = [],
  redo = [],
  dirtyIndex = true,
  indexed = [],
  pending = false,
  toastTimer,
  saveSeq = 0,
  ready = false;
let palette = [
  "#183c42",
  "#256376",
  "#349b94",
  "#8ec7b1",
  "#f7d597",
  "#f58a55",
  "#c55338",
  "#242628",
  "#667477",
  "#bcc6bf",
  "#fbf6e8",
  "#b296cc",
  "#e8a2a1",
  "#815644",
];
const names = {
  fill: "Bucket fill",
  smudge: "Smudge",
  maskHide: "Hide mask",
  maskRestore: "Restore mask",
  lasso: "Lasso",
  ink: "Ink pen",
  pencil: "Pencil",
  marker: "Marker",
  paint: "Round brush",
  soft: "Airbrush",
  erase: "Eraser",
  line: "Line",
  curve: "Bézier pen",
  rect: "Rectangle",
  ellipse: "Ellipse",
  select: "Select",
  hand: "Hand",
  picker: "Eyedropper",
};
const shapes = ["line", "rect", "ellipse"];
const tools = [
  "select",
  "lasso",
  "-",
  "ink",
  "pencil",
  "paint",
  "smudge",
  "fill",
  "erase",
  "-",
  "curve",
  "line",
  "rect",
  "ellipse",
  "-",
  "image",
  "hand",
];
const shortcuts = {
  f: "fill",
  s: "smudge",
  a: "lasso",
  v: "select",
  b: "ink",
  p: "pencil",
  e: "erase",
  l: "line",
  n: "curve",
  r: "rect",
  o: "ellipse",
  h: "hand",
  i: "picker",
};
const pathCache = new WeakMap(),
  bitmap = new WeakMap(),
  contacts = new Map();
const clamp = (x, a, b) => Math.max(a, Math.min(x, b));
function toast(s) {
  clearTimeout(toastTimer);
  $("toast").hidden = false;
  $("toast").textContent = s;
  toastTimer = setTimeout(() => ($("toast").hidden = true), 2700);
}
function guarded(f) {
  return (...args) => {
    try {
      Promise.resolve(f(...args)).catch((e) => toast(e.message));
    } catch (e) {
      toast(e.message);
    }
  };
}
function button(title, symbol, fn) {
  let b = document.createElement("button");
  b.title = title;
  b.setAttribute("aria-label", title);
  b.innerHTML = icon(symbol);
  b.onclick = guarded(fn);
  return b;
}
function pop(at, rows) {
  cancelCameraDrag();
  popup.replaceChildren();
  popup.hidden = false;
  for (let [symbol, title, fn] of rows) {
    const b = button(title, symbol, () => {
      popup.hidden = true;
      return fn();
    });
    b.append(title);
    popup.append(b);
  }
  popup.scrollTop = 0;
  placePopup(at);
}
function placePopup(at) {
  let r = at.getBoundingClientRect(),
    y = r.bottom - $("stage").getBoundingClientRect().top + 6;
  popup.style.left = clamp(r.left, 8, W - popup.offsetWidth - 10) + "px";
  popup.style.top = clamp(y, 6, H - popup.offsetHeight - 8) + "px";
}
document.addEventListener(
  "pointerdown",
  (e) => {
    // Canvas input is also delivered by the Android pen bridge. Swallow the
    // dismissing contact in pointer() so a menu tap cannot make a dot.
    if (e.target !== stage && !popup.contains(e.target)) popup.hidden = true;
  },
  true,
);
function modal(title, items, submit, action = "Done") {
  const f = $("fields");
  f.replaceChildren();
  $("modalTitle").textContent = title;
  $("confirm").textContent = action;
  for (let item of items) {
    if (typeof item === "string") {
      let p = document.createElement("p");
      p.textContent = item;
      f.append(p);
      continue;
    }
    let [label, value, min, max] = item,
      l = document.createElement("label"),
      input = document.createElement("input");
    l.textContent = label;
    input.value = value;
    input.maxLength = 70;
    input.required = true;
    if (min !== undefined) {
      input.type = "number";
      input.min = min;
      input.max = max;
    }
    l.append(input);
    f.append(l);
  }
  $("modal").returnValue = "cancel";
  $("modal").onclose = guarded(() => {
    if ($("modal").returnValue === "ok")
      return submit?.(
        ...Array.from(f.querySelectorAll("input"), (i) => i.value.trim()),
      );
  });
  $("modal").showModal();
  f.querySelector("input")?.focus();
}
function save(serialized) {
  let seq = ++saveSeq;
  $("status").textContent = "Saving…";
  try {
    const s = serialized ?? JSON.stringify(doc);
    if (s.length > 32000000) throw Error("Document too large");
    writeStore(s)
      .then(() => {
        if (seq === saveSeq) $("status").textContent = "Saved";
      })
      .catch(fail);
  } catch (e) {
    fail(e);
  }
  function fail(e) {
    if (seq === saveSeq) {
      $("status").textContent = "Unsaved";
      toast("Autosave failed. Export a copy. " + e.message);
    }
  }
}
function change(next, which = active, pick = null) {
  if (next.layers.reduce((n, l) => n + l.items.length, 0) > 100000)
    return toast("Object limit reached");
  if (gesture) return;
  if (next.layers.length > 128) return toast("Layer limit reached");
  // Reject edits that could not be re-opened by the v1 reader.
  const payload = serializeChange(next);
  if (payload === null) return;
  undo.push([doc, active, selected]);
  if (undo.length > 64) undo.shift();
  redo = [];
  apply(next, which, pick, payload);
}
function apply(next, which, pick = null, payload) {
  firstNode = null;
  doc = next;
  active = which;
  selected = pick;
  dirtyIndex = true;
  save(payload);
  refresh();
  invalidate();
}
function historyStep(back) {
  const oldDoc = doc;
  if (gesture) return;
  if (back && firstNode) {
    firstNode = null;
    syncNodes();
    invalidate();
    return;
  }
  let from = back ? undo : redo,
    to = back ? redo : undo;
  if (!from.length) return;
  to.push([doc, active, selected]);
  const [next, layer, mark] = from.pop();
  apply(next, layer, tool === "curve" && mark?.kind === "curve" ? mark : null);
  if (oldDoc.width !== doc.width || oldDoc.height !== doc.height) resetView();
}
function layerChange(props, i = active, pick = null) {
  let layers = doc.layers.slice();
  layers[i] = { ...layers[i], ...props };
  change({ ...doc, layers }, i, pick);
}
function updateItem(o, next) {
  const items = doc.layers[active].items.slice(),
    i = items.indexOf(o);
  if (i < 0 || !writable()) return;
  if (next) items[i] = next;
  else items.splice(i, 1);
  layerChange({ items }, active, next);
}
function writable() {
  let l = doc.layers[active];
  if (!l.locked && !l.off) return true;
  toast(l.locked ? "Unlock this layer first" : "Show this layer first");
  return false;
}
function append(o) {
  if (writable()) layerChange({ items: [...doc.layers[active].items, o] });
}
async function prepare(d) {
  validate(d);
  for (let l of d.layers)
    for (let o of l.items) if (o.tiles) await decodeTiles(o);
}
async function decodeTiles(o) {
  await Promise.all(
    o.tiles.map(async (t) => {
      if (bitmap.has(t)) return;
      let img = new Image();
      img.src = "data:image/png;base64," + t[2];
      await img.decode();
      bitmap.set(t, img);
    }),
  );
}
function resetView() {
  if (!doc) return;
  const hidden = document.body.matches(".hide,.zen") || innerWidth <= 850;
  let left = document.body.classList.contains("zen") ? 25 : 104,
    right = hidden ? 32 : document.querySelector("aside").offsetWidth + 53;
  if (document.body.classList.contains("lefty")) [left, right] = [right, left];
  zoom = Math.min((W - left - right) / doc.width, (H - 108) / doc.height);
  zoom = Math.max(0.001, zoom);
  cx = (W + left - right) / 2;
  cy = H / 2 - 17;
  angle = 0;
  invalidate();
}
// Keep independent panel choices for tablet and narrow split-screen layouts.
const inspectorHidden = { wide: false, narrow: true };
function resize() {
  const center = ready ? world(W / 2, H / 2) : null;
  const previous = W <= 850 ? "narrow" : "wide";
  W = stage.clientWidth;
  const current = W <= 850 ? "narrow" : "wide";
  if (ready && current !== previous) {
    inspectorHidden[previous] = document.body.classList.contains("hide");
    document.body.classList.toggle("hide", inspectorHidden[current]);
    $("inspector").classList.toggle("on", document.body.matches(".hide,.zen"));
  }
  H = stage.clientHeight;
  dpr = Math.min(devicePixelRatio, 2);
  stage.width = W * dpr;
  stage.height = H * dpr;
  if (center) {
    popup.hidden = true;
    anchor(W / 2, H / 2, center, zoom, angle);
  } else resetView();
}
function world(x, y) {
  let a = (x - cx) / zoom,
    b = (y - cy) / zoom;
  return [
    doc.width / 2 + a * Math.cos(angle) + b * Math.sin(angle),
    doc.height / 2 + b * Math.cos(angle) - a * Math.sin(angle),
  ];
}
function transform(c) {
  c.translate(cx, cy);
  c.rotate(angle);
  c.scale(zoom, zoom);
  c.translate(-doc.width / 2, -doc.height / 2);
}
function anchor(x, y, p, z, a) {
  angle = a;
  zoom = clamp(z, 0.001, 128);
  let u = (p[0] - doc.width / 2) * zoom,
    v = (p[1] - doc.height / 2) * zoom;
  cx = x - u * Math.cos(a) + v * Math.sin(a);
  cy = y - u * Math.sin(a) - v * Math.cos(a);
  invalidate();
}
function zoomBy(f, x = cx, y = cy) {
  anchor(x, y, world(x, y), zoom * f, angle);
}
function box(o) {
  const [x, y, u, v] = o.box,
    s = o.scale || 1,
    a = (o.x || 0) + (x + u) / 2,
    b = (o.y || 0) + (v + y) / 2,
    w = ((u - x) * s) / 2,
    h = ((v - y) * s) / 2;
  return [a - w, b - h, a + w, b + h];
}
function objectTransform(o) {
  const [x, y, u, v] = o.box,
    s = o.scale || 1;
  return [
    s,
    0,
    0,
    s,
    (o.x || 0) + ((x + u) / 2) * (1 - s),
    (o.y || 0) + ((y + v) / 2) * (1 - s),
  ];
}
function objectPath(o) {
  if (!pathCache.has(o)) pathCache.set(o, new Path2D(o.d));
  return pathCache.get(o);
}
// Store a repeatable pencil grain with each stroke's seed, never in screen coordinates.
const textures = new WeakMap();
function pigment(c, o) {
  if (o.kind !== "pencil") return o.color;
  if (!textures.has(o)) {
    let paper = canvas(96, 96),
      g = paper.getContext("2d"),
      data = g.createImageData(96, 96);
    let n = o.seed,
      rgb = o.color.match(/\w\w/g).map((v) => parseInt(v, 16));
    for (let i = 0; i < data.data.length; i += 4) {
      n = (Math.imul(n, 1664525) + 1013904223) >>> 0;
      data.data.set(rgb, i);
      data.data[i + 3] = n >>> 24 < 45 ? 0 : 80 + ((n >>> 16) & 167);
    }
    g.putImageData(data, 0, 0);
    textures.set(o, c.createPattern(paper, "repeat"));
  }
  return textures.get(o);
}
function drawItem(c, o) {
  c.save();
  if (o.kind === "path") {
    c.beginPath();
    c.rect(0, 0, doc.width, doc.height);
    c.clip();
  }
  c.transform(...objectTransform(o));
  c.globalAlpha *= o.alpha;
  if (o.kind === "erase" || o.kind === "maskRestore")
    c.globalCompositeOperation = "destination-out";
  if (o.tiles) {
    for (let t of o.tiles) {
      let img = bitmap.get(t);
      if (img) c.drawImage(img, t[0], t[1]);
    }
  } else if (vectorKinds.includes(o.kind)) {
    c.lineWidth = o.width;
    c.lineJoin = c.lineCap = "round";
    c.strokeStyle = o.color;
    c.stroke(objectPath(o));
  } else {
    c.fillStyle = pigment(c, o);
    c.fill(objectPath(o));
  }
  c.restore();
}
const grain = canvas(180, 180);
{
  let g = grain.getContext("2d"),
    im = g.createImageData(180, 180),
    n = 582;
  for (let i = 0; i < im.data.length; i += 4) {
    n = (Math.imul(n, 1664525) + 1013904223) >>> 0;
    im.data[i] = im.data[i + 1] = im.data[i + 2] = n >>> 24;
    im.data[i + 3] = 40;
  }
  g.putImageData(im, 0, 0);
}
let buffer = canvas(1, 1);
function scene(c, visible, preview = false) {
  if (buffer.width !== c.canvas.width || buffer.height !== c.canvas.height)
    buffer = canvas(c.canvas.width, c.canvas.height);
  const b = buffer.getContext("2d"),
    matrix = c.getTransform();
  c.save();
  c.resetTransform();
  for (let i = doc.layers.length - 1; i >= 0; i--) {
    const l = doc.layers[i];
    if (
      l.off ||
      (visible && !visible.has(l) && !(preview && i === active && gesture))
    )
      continue;
    b.resetTransform();
    b.clearRect(0, 0, buffer.width, buffer.height);
    b.setTransform(matrix);
    drawLayer(b, l, visible, preview && i === active);
    c.globalCompositeOperation =
      !l.blend || l.blend === "normal" ? "source-over" : l.blend;
    c.globalAlpha = l.opacity;
    c.drawImage(buffer, 0, 0);
  }
  c.restore();
  if (doc.grain) {
    c.save();
    c.globalCompositeOperation = "overlay";
    c.fillStyle = c.createPattern(grain, "repeat");
    c.fillRect(0, 0, doc.width, doc.height);
    c.restore();
  }
}
function invalidate() {
  if (!pending) {
    pending = true;
    requestAnimationFrame(draw);
  }
}
function draw() {
  pending = false;
  if (!doc) return;
  let corners = [
      [0, 0],
      [0, H],
      [W, H],
      [W, 0],
    ].map((p) => world(...p)),
    xs = corners.map((p) => p[0]),
    ys = corners.map((p) => p[1]);
  let bounds = [
    Math.min(...xs),
    Math.min(...ys),
    Math.max(...xs),
    Math.max(...ys),
  ];
  const visible = spatialQuery(bounds, true);
  let c = ctx;
  c.setTransform(dpr, 0, 0, dpr, 0, 0);
  if (gesture?.mode !== "smudge" && renderNative(visible)) {
    c.clearRect(0, 0, W, H);
    c.save();
    transform(c);
  } else {
    c.fillStyle = dark ? "#15191d" : "#f1f2ee";
    c.fillRect(0, 0, W, H);
    c.fillStyle = dark ? "#383f45" : "#cbd0ca";
    for (let x = cx % 22; x < W; x += 22)
      for (let y = cy % 22; y < H; y += 22) c.fillRect(x, y, 1.35, 1.35);
    c.save();
    transform(c);
    c.save();
    c.shadowColor = dark ? "#0008" : "#253d3530";
    c.shadowBlur = 18;
    c.shadowOffsetY = 4;
    c.fillStyle = doc.paper;
    c.fillRect(0, 0, doc.width, doc.height);
    c.restore();
    scene(c, visible, true);
  }
  if (snap.show) {
    c.lineWidth = 0.75 / zoom;
    c.strokeStyle = "#375a6c40";
    c.beginPath();
    let step = snap.step;
    while (step * zoom < 10) step *= 2;
    for (let i = 0; i < 2; i++)
      for (
        let n = Math.ceil(bounds[i] / step) * step;
        n < bounds[i + 2];
        n += step
      ) {
        if (i) {
          c.moveTo(bounds[0], n);
          c.lineTo(bounds[2], n);
        } else {
          c.moveTo(n, bounds[1]);
          c.lineTo(n, bounds[3]);
        }
      }
    c.stroke();
  }
  drawGuides(c);
  if (gesture?.mode === "smudge") {
    const [x, y] = gesture.points.at(-1);
    c.beginPath();
    c.arc(x, y, gesture.diameter / 2, 0, Math.PI * 2);
    c.lineWidth = 2 / zoom;
    c.strokeStyle = "#ffffffbd";
    c.stroke();
    c.lineWidth = 1 / zoom;
    c.strokeStyle = "#1a3839";
    c.stroke();
  }
  if (gesture?.mode === "lasso") {
    const outline = lassoPath(gesture.points);
    c.save();
    c.strokeStyle = "white";
    c.lineWidth = 2 / zoom;
    c.stroke(outline);
    c.setLineDash([5 / zoom, 5 / zoom]);
    c.strokeStyle = "#12695e";
    c.stroke(outline);
    c.restore();
  }
  drawNodes(c);
  if (selected && tool !== "curve") {
    let [x, y, u, v] = box(gesture?.next || selected);
    c.lineWidth = 1.5 / zoom;
    c.strokeStyle = "#1176e8";
    c.fillStyle = "white";
    c.strokeRect(x, y, u - x, v - y);
    for (let a of [x, u])
      for (let b of [y, v]) {
        c.beginPath();
        c.arc(a, b, 4 / zoom, 0, Math.PI * 2);
        c.fill();
        c.stroke();
      }
  }
  c.restore();
  $("zoom").textContent = +(zoom * 100).toFixed(1) + "%";
}
const pixelProbe = canvas(1, 1).getContext("2d", { willReadFrequently: true });
function occupied(t, x, y) {
  const img = bitmap.get(t),
    u = Math.floor(x - t[0]),
    v = Math.floor(y - t[1]);
  if (u < 0 || v < 0 || u >= img.width || v >= img.height) return false;
  pixelProbe.clearRect(0, 0, 1, 1);
  pixelProbe.drawImage(img, u, v, 1, 1, 0, 0, 1, 1);
  return pixelProbe.getImageData(0, 0, 1, 1).data[3] > 0;
}
function hit(x, y) {
  const radius = 5 / zoom,
    candidates = spatialQuery([x - radius, y - radius, x + radius, y + radius]);
  for (let i = 0; i < doc.layers.length; i++) {
    const l = doc.layers[i];
    const items = candidates.get(l);
    if (!items || l.locked || hiddenAt(l, x, y, items)) continue;
    for (let j = items.length - 1; j >= 0; j--) {
      const o = items[j],
        [a, b, u, v] = box(o);
      if (
        x < a - 4 / zoom ||
        x > u + 4 / zoom ||
        y < b - 4 / zoom ||
        y > v + 4 / zoom
      )
        continue;
      if (o.alpha === 0 || isMask(o.kind)) continue;
      let [s, , , , dx, dy] = objectTransform(o),
        p = (x - dx) / s,
        q = (y - dy) / s;
      ctx.save();
      ctx.resetTransform();
      ctx.lineCap = ctx.lineJoin = "round";
      ctx.lineWidth = (o.width || 0) + 7 / zoom / s;
      let ok = o.tiles
        ? o.tiles.some((t) => occupied(t, p, q))
        : vectorKinds.includes(o.kind)
          ? ctx.isPointInStroke(objectPath(o), p, q)
          : ctx.isPointInPath(objectPath(o), p, q);
      ctx.restore();
      if (ok && o.kind === "erase" && o.alpha === 1) break;
      if (ok && o.kind !== "erase") return [i, o];
    }
  }
  return [active, null];
}
function generate(o) {
  if (o.kind === "curve") return curveObject(o, o.nodes, o.closed);
  const { kind, width, points, smoothing, seed, color } = o;
  let p = points[0],
    q = points.at(-1);
  let cmd = shapes.includes(kind)
    ? { op: "shape", kind, rect: [p[0], p[1], q[0], q[1]], grid: o.grid || 0 }
    : {
        op: "stroke",
        kind: isMask(kind) ? "ink" : kind,
        tip: o.tip,
        width,
        points,
        smoothing,
        seed,
        rgb: color.match(/\w\w/g).map((v) => parseInt(v, 16)),
      };
  let data = engine(cmd);
  if (shapes.includes(kind))
    data.box = data.box.map((x, i) => x + ((i < 2 ? -1 : 1) * width) / 2);
  return { ...o, ...data };
}
function previewStroke(c, g) {
  let o = previewMark(g);
  if (
    isMask(o.kind) ||
    vectorKinds.includes(o.kind) ||
    (["pencil", "ink", "marker"].includes(o.kind) && o.points.length <= 512)
  )
    drawItem(c, generate(o));
  else {
    c.save();
    c.globalAlpha = o.alpha;
    c.lineWidth = o.width;
    c.strokeStyle = o.color;
    c.lineJoin = c.lineCap = "round";
    if (o.kind === "erase" || o.kind === "maskRestore")
      c.globalCompositeOperation = "destination-out";
    if (o.kind === "soft") c.globalAlpha *= 0.6;
    c.beginPath();
    const a = o.points;
    c.moveTo(a[0][0] - 0.001, a[0][1]);
    for (let p of a) c.lineTo(p[0], p[1]);
    c.stroke();
    c.restore();
  }
}
let committing = false;
async function finish(g) {
  committing = true;
  try {
    let o = generate(g.stroke);
    if (o.tiles) await decodeTiles(o);
    if (gesture === g) {
      gesture = null;
      append(o);
    }
  } finally {
    gesture = null;
    committing = false;
    invalidate();
    if (queuedPen.length) queueMicrotask(drainPen);
  }
}
function setTool(t) {
  if (gesture) return;
  cancelCameraDrag();
  firstNode = null;
  nodeIndex = 0;
  tool = t;
  selected = null;
  if (!["hand", "select", "picker", "lasso", "fill"].includes(t)) lastBrush = t;
  stage.style.cursor =
    t === "hand" ? "grab" : t === "select" ? "default" : "crosshair";
  refresh();
  invalidate();
}
function pickColor(hex) {
  color = hex.toLowerCase();
  rememberColor(color);
  if (selected && !selected.tiles) updateItem(selected, { ...selected, color });
  syncBrush();
}
function syncBrush() {
  const t =
    selected?.kind || (["fill", "lasso"].includes(tool) ? tool : lastBrush);
  $("brushTitle").textContent = selected
    ? "Selection"
    : shapes.includes(t)
      ? "Shape"
      : "Brush";
  $("brushName").textContent =
    (t === "paint"
      ? selected
        ? selected.brushName
        : paintBrush?.name
      : null) ||
    names[t] ||
    "Artwork";
  $("mask").classList.toggle("on", isMask(tool));
  $("size").disabled =
    ["fill", "lasso"].includes(tool) ||
    (!!selected &&
      selected.kind !== "curve" &&
      (!selected.points || !!selected.tiles));
  $("size").value = size;
  $("alpha").value = Math.round(alpha * 100);
  $("sizeLabel").textContent = size + " px";
  $("alphaLabel").textContent = Math.round(alpha * 100) + "%";
  for (let id of ["alpha", "size"])
    $(id).style.setProperty(
      "--at",
      (100 * ($(id).value - 1)) / ($(id).max - 1) + "%",
    );
  $("color").style.backgroundColor = color;
  $("dropper").classList.toggle("on", tool === "picker");
  $("hex").value = color.toUpperCase();
  $("swatch").style.background = previewPaper(color);
  let c = $("swatch").getContext("2d");
  c.clearRect(0, 0, 144, 56);
  c.fillStyle = color;
  c.fill(
    new Path2D(
      "M4 44C42 20 53 0 77 12S95 47 140 13C97 70 76 26 64 26S32 39 4 44Z",
    ),
  );
  $("palette").replaceChildren();
  for (let v of palette) {
    let b = document.createElement("button");
    b.style.background = v;
    b.title = v;
    b.setAttribute("aria-label", v);
    b.classList.toggle("active", v === color);
    b.onclick = () => pickColor(v);
    $("palette").append(b);
  }
}
function refresh() {
  $("title").textContent = doc.name;
  $("undo").disabled = !undo.length;
  $("redo").disabled = !redo.length;
  syncNodes();
  for (let e of $("tools").querySelectorAll("button"))
    e.classList.toggle(
      "on",
      e.id === "t-" + ({ marker: "ink", soft: "paint" }[tool] || tool),
    );
  syncBrush();
  const scroll = $("layers").scrollTop;
  $("layers").replaceChildren();
  doc.layers.forEach((l, i) => {
    let row = document.createElement("div");
    row.className = "layer" + (i === active ? " active" : "");
    const { thumb, masked } = layerThumbnail(l);
    if (masked) row.classList.add("masked");
    row.classList.toggle("disabledMask", !!l.maskOff);
    const eye = button(
      l.off ? "Show layer" : "Hide layer",
      l.off ? "hidden" : "eye",
      () => layerChange({ off: !l.off }, i),
    );

    let text = document.createElement("span");
    text.textContent = l.name;
    let more = button("Layer options", l.locked ? "lock" : "more", () =>
      layerMenu(i, more),
    );
    row.append(eye, thumb, text, more);
    row.onclick = (e) => {
      if (!e.target.closest("button") && !gesture) {
        active = i;
        firstNode = null;
        selected = null;
        refresh();
        invalidate();
      }
    };
    $("layers").append(row);
  });
  $("layers").scrollTop = scroll;
}
function layerMenu(i, at) {
  let l = doc.layers[i],
    layers = doc.layers.slice();
  const move = (n) => {
    if (i + n < 0 || i + n >= layers.length) return toast("Already at edge");
    layers.splice(i, 1);
    layers.splice(i + n, 0, l);
    change({ ...doc, layers }, i + n);
  };
  pop(at, [
    [
      "tune",
      "Layer properties",
      () =>
        modal(
          "Layer properties",
          [
            ["Name", l.name],
            ["Opacity (%)", Math.round(l.opacity * 100), 0, 100],
          ],
          (name, a) =>
            layerChange({ name: name || l.name, opacity: a / 100 }, i),
        ),
    ],
    [
      "layers",
      "Blend: " + (l.blend || "normal"),
      () =>
        pop(
          at,
          blendModes.map((mode) => [
            mode === (l.blend || "normal") ? "check" : "layers",
            mode[0].toUpperCase() + mode.slice(1),
            () => layerChange({ blend: mode }, i),
          ]),
        ),
    ],
    [
      "lock",
      l.locked ? "Unlock" : "Lock",
      () => layerChange({ locked: !l.locked }, i),
    ],
    ["mask", "Layer mask", () => maskMenu(i, at)],
    ["layers", "Move up", () => move(-1)],
    ["layers", "Move down", () => move(1)],
    [
      "copy",
      "Duplicate",
      () => {
        layers.splice(i, 0, {
          ...l,
          name: l.name.slice(0, 60) + " copy",
          items: l.items.map((o) => ({ ...o })),
        });
        change({ ...doc, layers }, i);
      },
    ],
    [
      "trash",
      "Delete layer",
      () => {
        if (l.locked || layers.length === 1)
          return toast("Keep at least one layer and unlock before deleting");
        layers.splice(i, 1);
        change({ ...doc, layers }, Math.min(i, layers.length - 1));
      },
    ],
  ]);
}
function addLayer() {
  const layers = doc.layers.slice();
  layers.unshift({
    name: "Layer " + (layers.length + 1),
    opacity: 1,
    items: [],
  });
  change({ ...doc, layers }, 0);
  $("layers").scrollTop = 0;
}
function stylusPoint(e) {
  let p = world(e.x, e.y);
  return [
    ...p,
    e.type === "pen" ? pressureCurve(e.pressure) : 1,
    e.tx || 0,
    e.ty || 0,
    e.time || 0,
  ];
}
function pair() {
  let [p, q] = [...contacts.values()].filter((t) => t.type === "touch");
  return {
    x: (p.x + q.x) / 2,
    y: (p.y + q.y) / 2,
    d: Math.max(1, Math.hypot(q.x - p.x, q.y - p.y)),
    a: Math.atan2(q.y - p.y, q.x - p.x),
  };
}
function pointer(e) {
  if (!ready || committing) return;
  let { phase, id, x, y, type } = e;
  if (wheelDrag && wheelDrag.id === id && type === "pen" && phase !== "down")
    return slideWheel(e);
  if (phase === "cancel") {
    if (gesture?.mode === "camera" && gesture.id === id)
      anchor(gesture.x, gesture.y, gesture.down, gesture.z, gesture.a);
    if (gesture?.id === id || gesture?.mode === "pinch") {
      stopSample();
      clearTimeout(gesture.hold);
      gesture = null;
    }
    contacts.delete(id);
    invalidate();
    return;
  }
  if (phase === "down") {
    if (type === "touch" && (contactPen !== null || gesture?.type === "pen"))
      return;
    if (!popup.hidden) {
      popup.hidden = true;
      return;
    }
    if (type === "touch" && penPrefs.guard && performance.now() < hoverUntil) {
      if (!penPrefs.hoverPan) return;
      // A single guarded contact cannot draw, pan, sample or invoke history.
      e.guarded = true;
      if (!touchPoints().length) {
        contacts.set(id, e);
        return;
      }
    }
    if (type === "pen") {
      if (gesture?.type === "touch") {
        stopSample();
        clearTimeout(gesture.hold);
        gesture = null;
        invalidate();
      }
      for (const [key, value] of contacts)
        if (value.type === "touch") contacts.delete(key);
    }
    contacts.set(id, e);
    if (
      type === "touch" &&
      [...contacts.values()].filter((p) => p.type === "touch").length >= 2
    ) {
      return startMultiTouch();
    }
    if (gesture) return;
    let down = world(x, y),
      mode = e.erase ? "erase" : e.pick ? "picker" : tool,
      base = { id, x, y, type, down };
    if (cameraArmed) {
      cancelCameraDrag();
      gesture = { ...base, mode: "camera", z: zoom, a: angle };
    } else if (e.actions) {
      contacts.delete(id);
      actions(actionAnchor(x, y));
    } else if (
      space ||
      e.pan ||
      mode === "hand" ||
      (penOnly && type === "touch") ||
      e.middle
    ) {
      gesture = { ...base, mode: "pan", cx, cy };
      holdToSample(gesture);
    } else if (mode === "curve") beginNode(base);
    else if (mode === "select") {
      [active, selected] = hit(...down);
      if (selected) {
        color = selected.color;
        size = selected.width || size;
        alpha = selected.alpha;
        gesture = { ...base, mode: "move" };
      }
      refresh();
      invalidate();
    } else if (mode === "picker") {
      gesture = { ...base, mode: "picker", temporary: e.pick };
      sampleAt(gesture, x, y);
    } else if (writable()) {
      if (isMask(mode) && doc.layers[active].maskOff)
        return toast("Enable this layer’s mask first");
      if (mode === "smudge") {
        gesture = {
          ...base,
          mode,
          points: [down],
          diameter: size,
          strength: alpha,
          work: 0,
        };
        invalidate();
        return;
      }
      if (mode === "lasso" || mode === "fill") {
        gesture = { ...base, mode, points: [down] };
        return;
      }
      gesture = {
        ...base,
        mode: "draw",
        stroke: {
          kind: mode,
          ...(mode === "paint" && paintBrush
            ? { tip: paintBrush.tip, brushName: paintBrush.name }
            : {}),
          width: e.erase ? 38 : size,
          alpha: e.erase ? 1 : alpha,
          color,
          points: [stylusPoint(e)],
          seed: Math.floor(Math.random() * 4294967295),
          smoothing: smooth,
          grid: 0,
          engine: 1,
        },
        side: e.side || e.erase,
      };
      gesture.startPoint = gesture.stroke.points[0];
      holdAction(gesture);
      inkChanged();
    }
  } else {
    const g = gesture;
    if (!contacts.has(id)) return;
    if (contacts.get(id).guarded) e.guarded = true;
    contacts.set(id, e);
    if (phase === "up") contacts.delete(id);
    if (!g) return;
    if (g.mode === "pinch") return moveMultiTouch(g, phase);
    if (id !== g.id) return;
    if (g.mode === "camera") return moveCamera(g, x, y, phase);
    if (g.mode === "node") {
      previewNode(g, world(x, y));
      if (phase === "up") endNode(g);
      return;
    }
    if (g.mode === "picker") {
      if (phase === "up") {
        gesture = null;
        const value = inspectColor(x, y);
        stopSample();
        if (value) pickColor(value);
        if (!g.temporary) setTool(lastBrush);
      } else sampleAt(g, x, y);
      return;
    }
    if (g.mode === "pan") {
      if (phase === "up" || Math.hypot(x - g.x, y - g.y) > 7)
        clearTimeout(g.hold);
      cx = g.cx + x - g.x;
      cy = g.cy + y - g.y;
    }
    if (g.mode === "move") {
      let p = world(x, y);
      if (Math.hypot(x - g.x, y - g.y) > 1)
        g.next = {
          ...selected,
          x: (selected.x || 0) + p[0] - g.down[0],
          y: (selected.y || 0) + p[1] - g.down[1],
        };
    }
    if (g.mode === "smudge") {
      pullPigment(g, world(x, y));
      if (phase === "up") {
        gesture = null;
        invalidate();
        finishSmudge(g);
      } else invalidate();
      return;
    }
    if (g.mode === "lasso" || g.mode === "fill") {
      if (g.mode === "lasso") g.points.push(world(x, y));
      if (phase === "up") {
        gesture = null;
        invalidate();
        if (g.mode === "lasso") lift(g.points);
        else bucket(g.down);
      } else if (g.mode === "lasso") invalidate();
      return;
    }
    if (g.mode === "draw") {
      if (g.original) {
        if (phase === "up") return finish(g);
        if (lengthBetween(g.rest, world(x, y)) * zoom <= 12) return;
        g.stroke = g.original;
        g.original = null;
        g.guides = [];
        g.rest = null;
        toast("Freehand");
      }
      const pts = g.stroke.points,
        p = stylusPoint(e),
        prev = pts.at(-1);
      if (shapes.includes(g.stroke.kind)) {
        if (lengthBetween(g.startPoint, p) * zoom >= 4) clearTimeout(g.hold);
        g.stroke = fitShape(g, g.stroke.kind, g.startPoint, p);
      } else if (lengthBetween(p, prev) * zoom > 0.4) {
        pts.push(p);
        if (phase !== "up") holdAction(g);
      }
      if (phase === "up") {
        clearTimeout(g.hold);
        return finish(g);
      }
      return inkChanged();
    }
    if (phase === "up") {
      gesture = null;
      if (g.next) updateItem(selected, g.next);
    }
    invalidate();
  }
}
for (let phase of ["down", "move", "up", "cancel"])
  stage.addEventListener(
    "pointer" + phase,
    guarded((e) => {
      if (native && e.pointerType === "pen") return;
      if (phase === "down") stage.setPointerCapture(e.pointerId);
      let y0 = stage.getBoundingClientRect().top;
      if (phase === "move") {
        const cur = $("cursor");
        cur.classList.remove("eraser");
        cur.style.display =
          !contacts.size &&
          e.pointerType !== "touch" &&
          !["select", "hand", "picker", "curve"].includes(tool)
            ? "block"
            : "none";
        cur.style.left = e.clientX + "px";
        cur.style.top = e.clientY - y0 + "px";
        cur.style.width = cur.style.height = clamp(size * zoom, 3, 600) + "px";
      } else $("cursor").style.display = "none";
      let evts = phase === "move" ? e.getCoalescedEvents?.() : null;
      for (let p of evts?.length ? evts : [e])
        guarded(pointer)({
          phase,
          id: e.pointerId,
          x: p.clientX,
          y: p.clientY - y0,
          type: e.pointerType,
          time: p.timeStamp,
          pressure: p.pressure,
          tx: p.tiltX,
          ty: p.tiltY,
          erase:
            !!(e.buttons & 34) &&
            (e.pointerType !== "pen" ||
              penPrefs.button === "erase" ||
              !!(e.buttons & 32)),
          pan:
            e.pointerType === "pen" &&
            !!(e.buttons & 2) &&
            penPrefs.button === "pan",
          actions:
            e.pointerType === "pen" &&
            !!(e.buttons & 2) &&
            penPrefs.button === "actions",
          pick:
            e.pointerType === "pen" &&
            !!(e.buttons & 2) &&
            penPrefs.button === "picker",
          middle: e.button === 1,
        });
    }),
  );
stage.onpointerleave = () => ($("cursor").style.display = "none");
stage.oncontextmenu = (e) => e.preventDefault();
stage.onwheel = (e) => {
  e.preventDefault();
  if (!gesture && doc)
    zoomBy(Math.exp(-e.deltaY * 0.0016), e.offsetX, e.offsetY);
};
window.onblur = () => {
  space = false;
  window.cancelPen();
  stopSample();
  closeTools();
  contacts.clear();
  if (!committing) gesture = null;
  invalidate();
};
function png() {
  let out = canvas(doc.width, doc.height),
    c = out.getContext("2d");
  c.fillStyle = doc.paper;
  c.fillRect(0, 0, doc.width, doc.height);
  scene(c);
  out.toBlob((b) =>
    b ? download(b, doc.name + ".png") : toast("PNG export failed"),
  );
}
function svg() {
  const { width: w, height: h } = doc;
  let s =
    '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 ' +
    w +
    " " +
    h +
    '" width="' +
    w +
    '" height="' +
    h +
    '"><rect width="100%" height="100%" fill="' +
    doc.paper +
    '"/>';
  for (let l of doc.layers.slice().reverse()) {
    if (l.off) continue;
    s +=
      '<g style="mix-blend-mode:' +
      (l.blend || "normal") +
      '" opacity="' +
      l.opacity +
      '">';
    if (
      l.items.some(
        (o) => isMask(o.kind) || o.kind === "erase" || o.kind === "pencil",
      )
    ) {
      let temp = canvas(w, h),
        c = temp.getContext("2d");
      drawLayer(c, l);
      s +=
        '<image width="' +
        w +
        '" height="' +
        h +
        '" href="' +
        temp.toDataURL() +
        '"/>';
    } else
      for (let o of l.items) {
        s +=
          '<g opacity="' +
          o.alpha +
          '" transform="matrix(' +
          objectTransform(o).join(" ") +
          ')">';
        if (o.tiles)
          for (let t of o.tiles)
            s +=
              '<image x="' +
              t[0] +
              '" y="' +
              t[1] +
              '" width="' +
              bitmap.get(t).width +
              '" height="' +
              bitmap.get(t).height +
              '" href="data:image/png;base64,' +
              t[2] +
              '"/>';
        else
          s +=
            '<path d="' +
            o.d +
            '" ' +
            (vectorKinds.includes(o.kind)
              ? 'fill="none" stroke="' +
                o.color +
                '" stroke-linecap="round" stroke-linejoin="round" stroke-width="' +
                o.width +
                '"'
              : 'fill="' + o.color + '"') +
            "/>";
        s += "</g>";
      }
    s += "</g>";
  }
  return download(
    new Blob([s + "</svg>"], { type: "image/svg+xml" }),
    doc.name + ".svg",
  );
}
function project() {
  return download(pack(doc), doc.name + ".sketchcraft");
}
function replaceDoc(d) {
  change(d, 0);
  setTool("ink");
  resetView();
}
function newDoc() {
  modal(
    "New drawing",
    [
      ["Name", "Untitled"],
      ["Width (px)", 1600, 16, 8192],
      ["Height (px)", 1200, 16, 8192],
      "Export the current project to keep a separate copy.",
    ],
    (name, w, h) =>
      replaceDoc({
        version: 1,
        name: name || "Untitled",
        width: +w,
        height: +h,
        paper: "#ffffff",
        layers: [{ name: "Layer 1", items: [], opacity: 1 }],
      }),
    "Create",
  );
}
function fileOpen(image = false) {
  $("file").value = "";
  $("file").accept = image
    ? "image/png,image/jpeg,image/webp"
    : ".sketchcraft,application/zip,application/octet-stream";
  $("file").onchange = guarded(async () => {
    let f = $("file").files[0];
    if (!f) return;
    if (f.size > 33000000) throw Error("File too large");
    if (image) {
      const img = await createImageBitmap(f),
        k = Math.min(
          1,
          doc.width / img.width,
          doc.height / img.height,
          3000 / Math.max(img.width, img.height),
        );
      let w = Math.max(1, Math.round(img.width * k)),
        h = Math.max(1, Math.round(img.height * k)),
        x = (doc.width - w) / 2,
        y = (doc.height - h) / 2;
      let temp = canvas(w, h);
      temp.getContext("2d").drawImage(img, 0, 0, w, h);
      img.close();
      let o = {
        kind: "image",
        color: "#000000",
        alpha: 1,
        box: [x, y, x + w, y + h],
        tiles: [[x, y, temp.toDataURL().split(",")[1]]],
      };
      await decodeTiles(o);
      append(o);
      setTool("select");
    } else {
      let d = unpack(await f.arrayBuffer());
      await prepare(d);
      replaceDoc(d);
    }
  });
  $("file").click();
}
function docMenu(e) {
  pop(e.currentTarget, [
    ["plus", "New drawing", newDoc],
    ["open", "Open project…", () => fileOpen()],
    ["save", "Save a copy…", project],
    ["more", "All actions", () => actions()],
    ["quick", "Quick tools", () => quickTools()],
    [
      "pencil",
      "Rename drawing",
      () =>
        modal("Rename drawing", [["Name", doc.name]], (name) =>
          change({ ...doc, name: name || doc.name }),
        ),
    ],
    ["image", "Import image…", () => fileOpen(true)],
    [
      "fit",
      "Artboard settings",
      () =>
        modal(
          "Artboard",
          [
            ["Width", doc.width, 16, 8192],
            ["Height", doc.height, 16, 8192],
            ["Paper color", doc.paper],
          ],
          (w, h, p) => {
            if (!/^#[a-f0-9]{6}$/i.test(p))
              return toast("Use a six-digit hex color");
            change({ ...doc, width: +w, height: +h, paper: p });
            resetView();
          },
        ),
    ],
    ["grid", "Grid and snapping", gridMenu],
    ["hand", "Switch handedness", switchHands],
    ["moon", "Appearance", () => appearanceMenu($("doc"))],
    ["image", "Load sample artwork", () => replaceDoc(alpine())],
    ["help", "Help & licenses", help],
  ]);
}
function help() {
  modal(
    "SketchCraft",
    [
      "Open the drawing menu or the quick wheel and choose All actions for pen controls and the gesture guide.",
      "Draw on or beyond the paper. Use the hand or hold Space to pan. Pinch to zoom and rotate. Tap with two or three fingers for undo or redo.",
      "Hold two or three fingers to repeat undo or redo. Swipe three down to cut, copy or paste. Scrub three back and forth to clear the active layer. Tap four to hide panels. Pinch in quickly to fit. In pen-only mode, hold one finger for color.",
      "N starts a Bézier curve. Tap for corners, drag for smooth points. Drag squares to move points and circles to bend segments. Select a line, rectangle, ellipse or curve and choose Edit vector points to reshape it.",
      "A lifts pixels with the lasso. F fills a connected area on the active layer. V selects objects. Drag to move, use + / − to scale, or choose a new color or width. B ink · P pencil · E erase · I eyedropper · 0 fit · Tab hide panels · Q quick tools · C color wheel. Hold the pen tip still to open quick tools, or hold at the end of a stroke to recognize a shape.",
      "Open Brush studio with the brush icon to make presets or edit a selected paint stroke. S smudges the active layer. Use the mask icon by Layers to hide or restore paint. The sun or moon icon changes the interface theme.",
      "The latest drawing saves locally. Export a .sketchcraft copy before switching projects. PNG and SVG use the paper bounds.",
      "Engine 0.5 · iro.js, PhotoCraft, Craft Geometry, Vello, wgpu and Rust dependencies.",
    ],
    () => {
      if (window.bundledLicenses) {
        let a = document.createElement("a");
        a.href = window.bundledLicenses;
        a.download = "licenses.txt";
        a.click();
      } else location.href = "licenses.txt";
    },
    "View licenses",
  );
}
function scalePick(f) {
  if (selected)
    updateItem(selected, {
      ...selected,
      scale: clamp((selected.scale || 1) * f, 0.01, 100),
    });
}
function chooseBrush(t) {
  if (t === "paint") paintBrush = null;
  size =
    {
      pencil: 5,
      ink: 8,
      marker: 28,
      paint: 32,
      soft: 62,
      erase: 38,
      smudge: 54,
    }[t] || size;
  alpha = { pencil: 0.72, marker: 0.45, smudge: 0.7 }[t] || 1;
  setTool(t);
}
function setup() {
  loadSnaps();
  setupStudio();
  document.body.classList.toggle("lefty", !!readSetting("lefty", false));
  $("cameraHint").onclick = cancelCameraDrag;
  setupPainting();
  setupVectors();
  for (let t of tools) {
    if (t === "-") {
      let hr = document.createElement("div");
      hr.className = "rule";
      $("tools").append(hr);
      continue;
    }
    let k = Object.keys(shortcuts).find((k) => shortcuts[k] === t),
      label =
        t === "image"
          ? "Import image"
          : names[t] + (k ? " (" + k.toUpperCase() + ")" : "");
    let b = button(label, t, () =>
      t === "image"
        ? fileOpen(true)
        : ["ink", "pencil", "paint", "erase", "smudge"].includes(t)
          ? chooseBrush(t)
          : setTool(t),
    );
    b.id = "t-" + t;
    $("tools").append(b);
  }
  $("preset").onclick = () =>
    pop($("preset"), [
      ["paint", "Brush studio…", editBrush],
      ...["ink", "pencil", "marker", "paint", "soft", "erase", "smudge"].map(
        (t) => [
          { soft: "paint", marker: "ink" }[t] || t,
          names[t],
          () => chooseBrush(t),
        ],
      ),
    ]);
  $("tune").onclick = () =>
    pop($("tune"), [
      ["ink", native ? "S Pen & renderer" : "Pen settings", penSettings],
      [
        "tune",
        "Smoothing: " + Math.round(smooth * 100) + "%",
        () =>
          modal(
            "Stroke smoothing",
            [["Amount (%)", Math.round(smooth * 100), 0, 100]],
            (v) => (smooth = v / 100),
          ),
      ],
      [
        "hand",
        penOnly ? "Enable finger drawing" : "Pen only drawing",
        () => {
          penOnly = !penOnly;
          penPrefs.penOnly = penOnly;
          savePen();
          toast(penOnly ? "Finger pans · Pen draws" : "Finger drawing enabled");
        },
      ],
      ["paint", "Brush studio", editBrush],
      ["grid", "Grid and snapping", gridMenu],
    ]);
  $("size").oninput = () => {
    size = +$("size").value;
    syncBrush();
  };
  $("alpha").oninput = () => {
    alpha = $("alpha").value / 100;
    syncBrush();
  };
  $("alpha").onchange = () => {
    if (selected) updateItem(selected, { ...selected, alpha });
  };
  $("size").onchange = guarded(() => {
    if ((selected?.points || selected?.kind === "curve") && !selected.tiles)
      updateItem(selected, generate({ ...selected, width: size }));
  });

  $("hex").onchange = () =>
    /^#?[\da-f]{6}$/i.test($("hex").value)
      ? pickColor("#" + $("hex").value.slice(-6))
      : syncBrush();
  $("paletteButton").onclick = () => addPalette(color);
  $("dropper").onclick = () => setTool("picker");
  $("add").onclick = addLayer;
  $("help").onclick = help;
  $("grid").onclick = gridMenu;
  $("menu").onclick = $("doc").onclick = docMenu;
  $("undo").onclick = () => historyStep(true);
  $("redo").onclick = () => historyStep(false);
  $("remove").onclick = () => updateItem(selected, null);
  $("smaller").onclick = () => scalePick(0.8);
  $("larger").onclick = () => scalePick(1.25);
  $("copy").onclick = () => {
    let o = {
      ...selected,
      x: (selected.x || 0) + 25,
      y: (selected.y || 0) + 25,
    };
    layerChange({ items: [...doc.layers[active].items, o] }, active, o);
  };
  $("in").onclick = () => zoomBy(1.25);
  $("out").onclick = () => zoomBy(0.8);
  $("fit").onclick = resetView;
  $("zoom").onclick = () => zoomBy(1 / zoom);
  $("export").onclick = () =>
    pop($("export"), [
      ["image", "PNG image", png],
      ["ink", "SVG artwork", svg],
      ["save", "SketchCraft project", project],
    ]);
  $("inspector").onclick = () => togglePanels("hide");
  $("focus").onclick = () => togglePanels("zen");
  window.onkeydown = guarded((e) => {
    if (
      !ready ||
      e.target.tagName === "INPUT" ||
      document.querySelector("dialog[open]")
    )
      return;
    const k = e.key.toLowerCase();
    if (e.metaKey || e.ctrlKey) {
      if (!["z", "y", "s", "o"].includes(k)) return;
      e.preventDefault();
      if (k === "s") return project();
      if (k === "o") return fileOpen();
      return historyStep(k === "z" && !e.shiftKey);
    }
    if (k === " ") {
      space = true;
      e.preventDefault();
    }
    if (k === "tab") {
      e.preventDefault();
      $("focus").click();
    }
    if (k === "q") quickTools();
    if (k === "c") {
      closeTools();
      showColors();
    }
    if (k === "enter" && tool === "curve") {
      finishCurve();
      return;
    }
    if ((k === "backspace" || k === "delete") && tool === "curve") {
      editNode("delete");
      return;
    }
    if (k === "escape") {
      if (dismissOverlay()) return;
      firstNode = null;
      closeTools();
      stopSample();
      popup.hidden = true;
      gesture = null;
      selected = null;
      refresh();
      invalidate();
    }
    if (k === "0") resetView();
    if (k === "s") chooseBrush("smudge");
    else if (shortcuts[k]) setTool(shortcuts[k]);
    if ((k === "delete" || k === "backspace") && selected) $("remove").click();
  });
  window.onkeyup = (e) => {
    if (e.key === " ") space = false;
  };
}
async function launch() {
  await startEngine();
  let last, warning;
  try {
    last = await openStore();
  } catch (e) {
    warning = "Local recovery storage unavailable";
  }
  if (last) {
    try {
      let d = JSON.parse(last);
      await prepare(d);
      doc = d;
    } catch (e) {
      warning = "Recovery copy damaged. Open a saved project.";
    }
  }
  doc ??= alpine();
  document.body.classList.toggle("hide", innerWidth <= 850);
  setup();
  refresh();
  resize();
  window.onresize = resize;
  $("status").textContent = last ? "Saved" : "";
  ready = true;
  loadPen();
  $("toast").hidden = true;
  if (warning) toast(warning);
}
launch().catch((e) => {
  console.error(e);
  $("toast").textContent = "Could not open studio: " + e.message;
});
