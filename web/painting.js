// Raster marks retain a complete tip snapshot. Editing a preset never alters earlier marks.
const brushRanges = [
  ["width", "Size", 1, 128, "px"],
  ["hardness", "Hardness", 0, 100, "%"],
  ["flow", "Flow", 1, 100, "%"],
  ["spacing", "Spacing", 5, 150, "%"],
  ["roundness", "Roundness", 10, 100, "%"],
  ["angle", "Angle", -90, 90, "°"],
  ["depth", "Depth", 0, 100, "%"],
  ["scale", "Scale", 25, 300, "%"],
];
function preset(name, width, texture, settings = {}) {
  return {
    name,
    width,
    tip: {
      hardness: 95,
      flow: 90,
      spacing: 10,
      roundness: 100,
      angle: 0,
      depth: 90,
      scale: 100,
      pressure: true,
      transfer: false,
      texture,
      ...settings,
    },
  };
}
const factory = [
  preset("Round", 32, null, { hardness: 100, flow: 100 }),
  preset("Gouache", 54, "paper", {
    hardness: 76,
    flow: 83,
    roundness: 74,
    angle: 22,
  }),
  preset("Dry canvas", 62, "canvas", {
    hardness: 85,
    flow: 72,
    roundness: 54,
    angle: -32,
    scale: 135,
    depth: 100,
  }),
  preset("Charcoal", 44, "noise", {
    hardness: 48,
    flow: 67,
    roundness: 68,
    angle: 40,
    depth: 100,
    transfer: true,
  }),
  preset("Water wash", 84, "wash", {
    hardness: 16,
    flow: 38,
    scale: 175,
    transfer: true,
  }),
  preset("Halftone", 70, "dots", { scale: 160, depth: 100 }),
  preset("Chisel", 38, null, { roundness: 19, angle: 37, pressure: false }),
  preset("Stipple", 22, "paper", {
    spacing: 135,
    hardness: 80,
    pressure: false,
  }),
];
function validBrush(v) {
  return (
    typeof v?.name === "string" &&
    v.name.length <= 30 &&
    v.tip &&
    ["paper", "noise", "wash", "canvas", "dots", null].includes(
      v.tip.texture,
    ) &&
    typeof v.tip.pressure === "boolean" &&
    typeof v.tip.transfer === "boolean" &&
    brushRanges.every(([k, , lo, hi]) => {
      const n = k === "width" ? v.width : v.tip[k];
      return Number.isInteger(n) && n >= lo && n <= hi;
    })
  );
}
let savedBrushes = [],
  paintBrush = null,
  editingBrush,
  previewJob,
  previewVersion = 0;
function readBrushForm() {
  const tip = {
    texture: $("texture").value === "none" ? null : $("texture").value,
    pressure: $("sizePressure").checked,
    transfer: $("flowPressure").checked,
  };
  for (const [k] of brushRanges)
    if (k !== "width") tip[k] = +$("tip-" + k).value;
  return { name: editingBrush.name, width: +$("tip-width").value, tip };
}
function previewPaper(hex) {
  const [r, g, b] = hex
    .slice(1)
    .match(/../g)
    .map((v) => parseInt(v, 16));
  return r * 0.2126 + g * 0.7152 + b * 0.0722 > 140 ? "#242e34" : "#f7f7f3";
}
const smallPreviews = new WeakMap();
async function paintPreview(preview, v, small) {
  const revision = small ? 0 : ++previewVersion;
  const width = small ? 32 : v.width;
  const points = Array.from({ length: 61 }, (_, i) => {
    const t = i / 60;
    return [
      46 + t * 408,
      75 +
        Math.sin(t * Math.PI * 2.15 + 0.8) * Math.min(25, (150 - width) * 0.43),
      0.14 + 0.86 * Math.sin(Math.PI * t),
      0,
      0,
      i * 6,
    ];
  });
  const o = generate({
    kind: "paint",
    points,
    width,
    tip: v.tip,
    alpha: 1,
    color: small ? (dark ? "#b3e7dd" : "#245753") : color,
    smoothing: 0,
    seed: 70,
  });
  await decodeTiles(o);
  if (!small && revision !== previewVersion) return;
  const c = preview.getContext("2d");
  c.resetTransform();
  c.clearRect(0, 0, preview.width, preview.height);
  if (!small) {
    c.fillStyle = previewPaper(color);
    c.fillRect(0, 0, preview.width, preview.height);
  }
  c.scale(preview.width / 500, preview.height / 150);
  drawItem(c, o);
}
function previewTip() {
  for (const [k, , , , unit] of brushRanges) {
    const field = $("tip-" + k);
    field.nextElementSibling.textContent = field.value + unit;
    field.style.setProperty(
      "--at",
      (100 * (field.value - field.min)) / (field.max - field.min) + "%",
    );
    field.disabled =
      (k === "depth" || k === "scale") && $("texture").value === "none";
  }
  clearTimeout(previewJob);
  previewJob = setTimeout(
    guarded(() => paintPreview($("dabPreview"), readBrushForm(), false)),
    50,
  );
}
function selectTip(v) {
  editingBrush = v;
  for (const [k] of brushRanges)
    $("tip-" + k).value = k === "width" ? v.width : v.tip[k];
  $("texture").value = v.tip.texture || "none";
  $("sizePressure").checked = v.tip.pressure;
  $("flowPressure").checked = v.tip.transfer;
  $("forgetBrush").disabled = !savedBrushes.includes(v);
  $("presetName").setCustomValidity("");
  $("presetName").value = "";
  for (const b of $("brushList").children)
    b.classList.toggle("on", b.brush === v);
  previewTip();
}
function brushLibrary() {
  $("brushList").replaceChildren();
  for (const v of [...savedBrushes, ...factory]) {
    const b = document.createElement("button"),
      label = document.createElement("span");
    const cached = smallPreviews.get(v);
    const sample = cached?.dark === dark ? cached.sample : canvas(144, 60);
    b.brush = v;
    b.title = label.textContent = v.name;
    b.onclick = () => selectTip(v);
    b.append(sample, label);
    $("brushList").append(b);
    if (cached?.sample !== sample) {
      smallPreviews.set(v, { dark, sample });
      guarded(paintPreview)(sample, v, true);
    }
  }
}
function editBrush() {
  if (gesture) return;
  const editable =
    selected?.points && ["paint", "soft"].includes(selected.kind);
  const chosen = editable
    ? {
        name: selected.brushName || "Stroke",
        width: selected.width,
        tip: selected.tip || {
          ...factory[0].tip,
          hardness: selected.kind === "soft" ? 5 : 100,
        },
      }
    : paintBrush
      ? { ...paintBrush, width: size }
      : factory[1];
  $("useBrush").textContent = editable ? "Update stroke" : "Use brush";
  $("brushStudio").showModal();
  brushLibrary();
  selectTip(
    [...savedBrushes, ...factory].find(
      (v) =>
        v.name === chosen.name &&
        v.width === chosen.width &&
        JSON.stringify(v.tip) === JSON.stringify(chosen.tip),
    ) || chosen,
  );
}
function storeBrushes(next) {
  try {
    localStorage.setItem("sketchcraft.brushes", JSON.stringify(next));
  } catch {
    throw Error("Could not save presets on this device");
  }
  savedBrushes = next;
  brushLibrary();
}
function setupPainting() {
  const saved = readSetting("brushes", []);
  if (Array.isArray(saved))
    savedBrushes = saved.filter(validBrush).slice(0, 24);
  $("editBrush").onclick = editBrush;
  $("closeBrush").onclick = () => $("brushStudio").close();
  for (const [k, label, min, max] of brushRanges) {
    const row = document.createElement("label");
    row.innerHTML =
      "<span>" +
      label +
      '</span><input type="range" id="tip-' +
      k +
      '" min="' +
      min +
      '" max="' +
      max +
      '"><output></output>';
    $("brushControls").append(row);
  }
  $("brushStudio").oninput = (e) => {
    if (e.target.id !== "presetName") previewTip();
    else e.target.setCustomValidity("");
  };
  $("saveBrush").onclick = guarded(() => {
    const v = readBrushForm();
    v.name = $("presetName").value.trim();
    const invalid = !v.name
      ? "Enter a name"
      : savedBrushes.length >= 24
        ? "24 presets saved"
        : [...factory, ...savedBrushes].some(
              (b) => b.name.toLowerCase() === v.name.toLowerCase(),
            )
          ? "Choose a unique name"
          : "";
    $("presetName").setCustomValidity(invalid);
    if (invalid) return $("presetName").reportValidity();
    storeBrushes([v, ...savedBrushes]);
    selectTip(v);
  });
  $("forgetBrush").onclick = guarded(() => {
    if (!savedBrushes.includes(editingBrush)) return;
    storeBrushes(savedBrushes.filter((b) => b !== editingBrush));
    selectTip(factory[0]);
  });
  $("useBrush").onclick = guarded(async () => {
    const v = readBrushForm();
    if (selected?.points && ["paint", "soft"].includes(selected.kind)) {
      const old = selected;
      const updated = generate({
        ...old,
        kind: "paint",
        color,
        width: v.width,
        tip: v.tip,
        brushName: v.name,
      });
      await decodeTiles(updated);
      if (selected !== old || !$("brushStudio").open) return;
      size = v.width;
      updateItem(old, updated);
    } else {
      paintBrush = v;
      size = v.width;
      alpha = 1;
      setTool("paint");
    }
    $("brushStudio").close();
  });
  $("mask").onclick = () => maskMenu(active, $("mask"));
}

function isMask(kind) {
  return kind === "maskHide" || kind === "maskRestore";
}
function maskMenu(i, at) {
  const layer = doc.layers[i],
    present = layer.items.some((o) => isMask(o.kind));
  const paint = (kind) => {
    if (layer.locked || layer.off)
      return toast("Show and unlock this layer first");
    active = i;
    if (layer.maskOff) layerChange({ maskOff: false }, i);
    size = 48;
    alpha = 1;
    setTool(kind);
    toast(
      kind === "maskHide"
        ? "Paint to hide · choose another tool to finish"
        : "Paint to restore",
    );
  };
  const options = [["mask", "Paint to hide", () => paint("maskHide")]];
  if (present)
    options.push(
      ["paint", "Paint to restore", () => paint("maskRestore")],
      [
        layer.maskOff ? "eye" : "hidden",
        layer.maskOff ? "Enable mask" : "Disable mask",
        () => {
          if (layer.locked) return toast("Unlock this layer first");
          if (isMask(tool)) chooseBrush("ink");
          layerChange({ maskOff: !layer.maskOff }, i);
        },
      ],
      [
        "trash",
        "Remove mask",
        () => {
          if (layer.locked) return toast("Unlock this layer first");
          if (isMask(tool)) chooseBrush("ink");
          layerChange(
            {
              maskOff: false,
              items: layer.items.filter((o) => !isMask(o.kind)),
            },
            i,
          );
        },
      ],
    );
  pop(at, options);
}
let maskBuffer;
function drawLayer(c, l, visible = null, preview = false) {
  const masks = [];
  for (const o of visible ? visible.get(l) || [] : l.items) {
    if (isMask(o.kind)) {
      if (!l.maskOff) masks.push(o);
      continue;
    }
    drawItem(
      c,
      preview && ["move", "node"].includes(gesture?.mode) && o === selected
        ? gesture.next || o
        : o,
    );
  }
  if (preview && gesture?.mode === "node" && gesture.next && !selected)
    drawItem(c, gesture.next);
  if (preview && gesture?.mode === "smudge" && gesture.patch) {
    const p = gesture.patch;
    c.drawImage(p.ink.canvas, p.x, p.y);
  }
  const live = preview && gesture?.mode === "draw";
  const masking = live && isMask(gesture.stroke.kind);
  if (live && !masking) previewStroke(c, gesture);
  if (!masks.length && !masking) return;
  const { width: w, height: h } = c.canvas;
  if (!maskBuffer || maskBuffer.width !== w || maskBuffer.height !== h)
    maskBuffer = canvas(w, h);
  const m = maskBuffer.getContext("2d");
  m.resetTransform();
  m.clearRect(0, 0, w, h);
  m.setTransform(c.getTransform());
  for (const o of masks) drawItem(m, o);
  if (masking) previewStroke(m, gesture);
  c.save();
  c.resetTransform();
  c.globalCompositeOperation = "destination-out";
  c.drawImage(maskBuffer, 0, 0);
  c.restore();
}
function hiddenAt(layer, x, y, items) {
  if (layer.maskOff) return false;
  let hidden = 0;
  ctx.save();
  ctx.resetTransform();
  for (const o of items) {
    if (!isMask(o.kind) || !ctx.isPointInPath(objectPath(o), x, y)) continue;
    hidden = hidden * (1 - o.alpha) + (o.kind === "maskHide" ? o.alpha : 0);
  }
  ctx.restore();
  return hidden > 0.99;
}

// Smudge pulls color from the active layer into an undoable transparent patch.
// Grow in chunks so the source is re-composited only at a patch boundary.
function pullPigment(g, point) {
  if (g.failed) return;
  const [px, py] = g.points.at(-1);
  const [x, y] = point,
    d = lengthBetween([px, py], point);
  const diameter = Math.max(2, g.diameter),
    r = diameter / 2;
  if (d < Math.max(0.5, diameter * 0.04)) return;
  const steps = Math.ceil(d / Math.max(1, diameter * 0.12));
  g.work += steps * diameter * diameter;
  try {
    if (g.work > 24000000 || g.points.length > 32768)
      throw Error("Use a shorter smudge");
    const left = Math.floor(Math.min(px, x) - r - 2),
      right = Math.ceil(Math.max(px, x) + r + 2);
    const top = Math.floor(Math.min(py, y) - r - 2),
      bottom = Math.ceil(Math.max(py, y) + r + 2);
    let p = g.patch;
    if (!p || left < p.x || top < p.y || right > p.u || bottom > p.v) {
      const a = Math.min(p?.x ?? Infinity, Math.floor(left / 128) * 128);
      const b = Math.min(p?.y ?? Infinity, Math.floor(top / 128) * 128);
      const u = Math.max(p?.u ?? -Infinity, Math.ceil(right / 128) * 128);
      const v = Math.max(p?.v ?? -Infinity, Math.ceil(bottom / 128) * 128);
      if ((u - a) * (v - b) > 2097152)
        throw Error("Keep the smudge within two megapixels");
      const source = layerRegion(a, b, u - a, v - b),
        ink = canvas(u - a, v - b).getContext("2d");
      if (p) {
        ink.drawImage(p.ink.canvas, p.x - a, p.y - b);
        source.drawImage(p.ink.canvas, p.x - a, p.y - b);
      }
      p = g.patch = { x: a, y: b, u, v, source, ink };
    }
    if (!g.dab) {
      g.dab = canvas(diameter, diameter).getContext("2d");
      const grad = g.dab.createRadialGradient(r, r, 0, r, r, r);
      grad.addColorStop(0, "#000");
      grad.addColorStop(0.45, "#000b");
      grad.addColorStop(1, "#0000");
      g.fade = grad;
    }
    const c = g.dab;
    let a = px - p.x - r,
      b = py - p.y - r;
    for (let i = 1; i <= steps; i++) {
      c.clearRect(0, 0, diameter, diameter);
      c.drawImage(
        p.source.canvas,
        a,
        b,
        diameter,
        diameter,
        0,
        0,
        diameter,
        diameter,
      );
      c.globalCompositeOperation = "destination-in";
      c.fillStyle = g.fade;
      c.fillRect(0, 0, diameter, diameter);
      c.globalCompositeOperation = "source-over";
      a = px + ((x - px) * i) / steps - p.x - r;
      b = py + ((y - py) * i) / steps - p.y - r;
      p.source.globalAlpha = p.ink.globalAlpha = g.strength;
      p.source.drawImage(c.canvas, a, b);
      p.ink.drawImage(c.canvas, a, b);
    }
    g.points.push(point);
  } catch (e) {
    g.failed = true;
    g.patch = null;
    toast(e.message);
  }
}
function finishSmudge(g) {
  const p = g.patch;
  if (!p) return;
  const data = p.ink.getImageData(0, 0, p.u - p.x, p.v - p.y).data;
  let l = p.u - p.x,
    t = p.v - p.y,
    r = 0,
    b = 0;
  for (let i = 3; i < data.length; i += 4) {
    if (!data[i]) continue;
    const x = (i >> 2) % (p.u - p.x),
      y = Math.floor((i >> 2) / (p.u - p.x));
    l = Math.min(l, x);
    t = Math.min(t, y);
    r = Math.max(r, x + 1);
    b = Math.max(b, y + 1);
  }
  if (r <= l || b <= t) return toast("No pigment on this layer");
  const crop = canvas(r - l, b - t).getContext("2d");
  crop.drawImage(p.ink.canvas, -l, -t);
  append(capture(crop, p.x + l, p.y + t));
}
