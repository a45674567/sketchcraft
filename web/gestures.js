// Track all fingers as a single gesture until the last one lifts. Lifting
// three fingers in sequence must never trigger a two-finger undo.
function touchPoints() {
  return [...contacts.values()].filter((e) => e.type === "touch");
}
function centerOf(points) {
  return points.reduce(
    ([x, y], p) => [x + p.x / points.length, y + p.y / points.length],
    [0, 0],
  );
}
function startMultiTouch() {
  const points = touchPoints(),
    p = pair();
  const old = gesture;
  clearTimeout(old?.hold);
  stopSample();
  const g = (gesture = {
    mode: "pinch",
    type: "touch",
    p,
    point: world(p.x, p.y),
    z: zoom,
    a: angle,
    start: performance.now(),
    fingers: points.length,
    center: centerOf(points),
    sweeps: points.map((p) => ({ start: p.x, turns: 0, peak: 0, dir: 0 })),
    blocked:
      old?.mode === "pinch" &&
      (old.moved || old.repeated || old.released || old.blocked),
  });
  invalidate();
  if (!penPrefs.gestures || g.blocked || g.fingers > 3) return;
  function repeat() {
    if (gesture !== g || g.moved || g.released) return;
    g.repeated = true;
    gesture = null;
    historyStep(g.fingers === 2);
    gesture = g;
    g.hold = setTimeout(repeat, 125);
  }
  g.hold = setTimeout(repeat, 480);
}
function moveMultiTouch(g, phase) {
  const points = touchPoints();
  if (phase === "up") {
    clearTimeout(g.hold);
    g.released = true;
    if (points.length) return;
    gesture = null;
    if (g.blocked || g.repeated) return;
    const elapsed = performance.now() - g.start;
    if (!g.moved && elapsed < 330) {
      if (g.fingers === 2 || g.fingers === 3) historyStep(g.fingers === 2);
      else if (g.fingers === 4 && penPrefs.gestures) togglePanels("zen");
    } else if (penPrefs.gestures && g.moved) {
      if (g.fingers === 2 && elapsed < 300 && g.ratio < 0.55) resetView();
      if (g.fingers === 3) {
        if (g.sweeps.every((s) => s.turns >= 2) && g.maxY < 40) clearInk();
        else if (g.dy > 55 && g.dy > Math.abs(g.dx) * 1.3)
          showClipboard(...g.last);
      }
    }
    return;
  }
  if (g.released || g.blocked || g.repeated || points.length !== g.fingers)
    return;
  if (g.fingers === 2) {
    const p = pair();
    const rotation = p.a - g.p.a;
    if (
      Math.abs(p.d - g.p.d) +
        Math.hypot(p.x - g.p.x, p.y - g.p.y) +
        Math.abs(Math.sin(rotation / 2) * p.d) >
      7
    )
      g.moved = true;
    g.ratio = p.d / g.p.d;
    if (g.moved) anchor(p.x, p.y, g.point, g.z * g.ratio, g.a + rotation);
    return;
  }
  g.last = centerOf(points);
  g.dx = g.last[0] - g.center[0];
  g.dy = g.last[1] - g.center[1];
  g.maxY = Math.max(g.maxY || 0, Math.abs(g.dy));
  if (Math.hypot(g.dx, g.dy) > 9) g.moved = true;
  // Count full horizontal sweeps, ignoring small reversals from jitter.
  points.forEach((p, i) => {
    const s = g.sweeps[i],
      dx = p.x - s.start;
    if (s.dir && (dx - s.peak) * s.dir > 0) s.peak = dx;
    if (Math.abs(dx - s.peak) >= 36) {
      if (s.dir) s.turns++;
      s.dir = Math.sign(dx - s.peak);
      s.peak = dx;
    }
  });
}
function holdToSample(g) {
  if (!penPrefs.gestures || !penOnly || g.type !== "touch") return;
  g.hold = setTimeout(() => {
    if (gesture !== g || contacts.size !== 1) return;
    g.mode = "picker";
    g.temporary = true;
    sampleAt(g, g.x, g.y);
  }, 480);
}
function clearInk() {
  if (!writable()) return;
  const layer = doc.layers[active],
    items = layer.items.filter((o) => isMask(o.kind));
  if (items.length === layer.items.length) return;
  layerChange({ items });
  if (doc.layers[active] !== layer)
    toast("Layer cleared · Tap with two fingers to undo");
}
// Keep clipboard objects editable. Shared raster tiles are immutable and
// remain decoded while the clipboard holds a reference.
let copiedLayer = null;
function showClipboard(x, y) {
  const copy = (cut) => {
    const l = doc.layers[active];
    if (cut && !writable()) return;
    if (!l.items.length) return toast("Empty layer");
    copiedLayer = selected
      ? { items: [selected], opacity: 1 }
      : {
          items: l.items,
          opacity: l.opacity,
          blend: l.blend,
          maskOff: l.maskOff,
        };
    if (cut) {
      if (selected) updateItem(selected, null);
      else layerChange({ items: [] });
    }
    toast(cut ? "Cut" : "Copied");
  };
  const paste = () => {
    if (!copiedLayer) return toast("Copy or cut in SketchCraft first");
    const layers = doc.layers.slice();
    layers.splice(active, 0, {
      ...copiedLayer,
      name: "Pasted",
      items: copiedLayer.items.map((o) => ({ ...o })),
    });
    change({ ...doc, layers }, active);
  };
  const target = selected ? "selection" : "layer contents";
  pop(
    {
      getBoundingClientRect: () => ({
        left: x,
        bottom: y + stage.getBoundingClientRect().top,
      }),
    },
    [
      ["copy", "Copy " + target, () => copy(false)],
      ["trash", "Cut " + target, () => copy(true)],
      ["plus", "Paste as new layer", paste],
    ],
  );
}
