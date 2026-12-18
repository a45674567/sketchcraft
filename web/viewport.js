// Single frame in flight. Only the last camera and preview matter while presenting.
// IDs are acknowledged together with the frame that uploaded their content.
const gpu = {
  epoch: 0,
  retries: 0,
  state: "off",
  active: false,
  busy: false,
  dirty: false,
  timer: null,
  resident: new Set(),
  sent: null,
  ids: new WeakMap(),
  next: 1,
  base: null,
  inkWaiting: false,
  ack: null,
  sending: null,
};
function startViewport(on) {
  if (!native?.enableGpu) return;
  clearTimeout(gpu.timer);
  gpu.state = on ? "starting" : "off";
  gpu.retries = 0;
  gpu.busy = gpu.active = gpu.dirty = false;
  gpu.resident.clear();
  gpu.base = gpu.ack = gpu.sending = null;
  gpu.inkWaiting = false;
  document.documentElement.classList.remove("native-view");
  if (on)
    gpu.timer = setTimeout(() => window.gpuStatus(gpu.epoch, "failed"), 10000);
  native.enableGpu(on);
  invalidate();
}
window.gpuStatus = (epoch, state) => {
  if (
    !ready ||
    epoch < gpu.epoch ||
    !penPrefs.gpu ||
    gpu.state === "failed" ||
    gpu.state === "off"
  )
    return;
  if (epoch !== gpu.epoch || state === "ready" || state === "paused") {
    gpu.epoch = epoch;
    gpu.retries = 0;
    gpu.resident.clear();
    gpu.base = gpu.ack = gpu.sending = null;
    gpu.inkWaiting = false;
    gpu.busy = gpu.active = gpu.dirty = false;
    document.documentElement.classList.remove("native-view");
    clearTimeout(gpu.timer);
  }
  if (state === "resize") {
    invalidate();
    return;
  }
  if (state === "presented") {
    if (!gpu.busy) return;
    clearTimeout(gpu.timer);
    gpu.retries = 0;
    gpu.busy = false;
    gpu.resident = gpu.sent;
    gpu.ack = gpu.sending;
    const redraw = !gpu.active || gpu.dirty;
    if (redraw) invalidate();
    gpu.active = true;
    gpu.dirty = false;
    document.documentElement.classList.add("native-view");
    if (!redraw && gpu.inkWaiting) flushInk();
    return;
  }
  if (state === "retry" && ++gpu.retries <= 4) {
    clearTimeout(gpu.timer);
    gpu.busy = false;
    setTimeout(invalidate, 40);
    return;
  }
  if (state === "failed" || state === "retry") {
    startViewport(false);
    gpu.state = "failed";
    toast("Vulkan unavailable. Using the compatibility canvas.");
    return;
  }
  gpu.state = state;
  invalidate();
};
function previewMark(g) {
  if (!g.predicted || !penPrefs.prediction) return g.stroke;
  return { ...g.stroke, points: [...g.stroke.points, g.predicted] };
}
function viewportPacket(visible) {
  const packet = {
    screen: [innerWidth, innerHeight],
    top: stage.getBoundingClientRect().top,
    camera: [
      zoom * Math.cos(angle),
      zoom * Math.sin(angle),
      -zoom * Math.sin(angle),
      zoom * Math.cos(angle),
      0,
      0,
    ],
    board: [doc.width, doc.height],
    paper: doc.paper,
    dark,
    grain: !!doc.grain,
    layers: [],
    add: [],
  };
  const m = packet.camera;
  m[4] = cx - (m[0] * doc.width + m[2] * doc.height) / 2;
  m[5] = cy - (m[1] * doc.width + m[3] * doc.height) / 2;
  const sent = new Set();
  for (const l of doc.layers) {
    const ids = [],
      mask = [];
    packet.layers.push({
      ids,
      mask,
      opacity: l.opacity,
      blend: l.blend || "normal",
    });
    if (l.off) continue;
    const marks = visible.get
      ? visible.get(l) || []
      : l.items.filter((o) => visible.has(o) || o === selected);
    const editing =
      gesture?.mode === "node" && gesture.next && l === doc.layers[active];
    const objects = editing && !selected ? [...marks, gesture.next] : marks;
    for (const original of objects) {
      const o = editing && original === selected ? gesture.next : original;
      if (l.maskOff && isMask(o.kind)) continue;
      if (!gpu.ids.has(o)) gpu.ids.set(o, gpu.next++);
      const id = gpu.ids.get(o);
      if (!gpu.resident.has(id)) {
        const { kind, color, alpha, width, d, tiles, seed } = o;
        packet.add.push([
          id,
          {
            kind,
            color,
            alpha,
            width,
            d,
            tiles,
            seed,
            transform: objectTransform(o),
          },
        ]);
      }
      if (o === selected && gesture?.mode === "move" && gesture.next) {
        packet.moving = [
          id,
          gesture.next.x - (o.x || 0),
          gesture.next.y - (o.y || 0),
        ];
      }
      (isMask(o.kind) ? mask : ids).push(id);
      sent.add(id);
    }
  }
  gpu.sent = sent;
  gpu.base = packet.moving ? null : { ...packet, add: [] };
  return attachInk(packet);
}
function attachInk(packet) {
  gpu.sending = null;
  if (gesture?.mode !== "draw") return packet;
  const mark = gesture.stroke;
  if (shapes.includes(mark.kind)) {
    packet.live = { ...mark, layer: active, d: generate(mark).d };
  } else {
    const offset = gpu.ack?.mark === mark ? gpu.ack.count : 0;
    packet.live = {
      ...mark,
      layer: active,
      offset,
      points: mark.points.slice(offset),
      prediction: penPrefs.prediction ? gesture.predicted : null,
    };
    gpu.sending = { mark, count: mark.points.length };
  }
  return packet;
}
// Pen batches can bypass requestAnimationFrame while the viewport is unchanged.
// If a frame is busy, submit only the newest preview after presentation.
function inkChanged() {
  if (
    gesture?.type === "pen" &&
    gpu.active &&
    gpu.base &&
    !pending &&
    !dirtyIndex &&
    !gpu.dirty &&
    !shapes.includes(gesture.stroke.kind)
  )
    gpu.inkWaiting = true;
  else invalidate();
}
function flushInk() {
  if (!gpu.inkWaiting || gpu.busy) return;
  gpu.inkWaiting = false;
  if (
    gesture?.mode !== "draw" ||
    pending ||
    dirtyIndex ||
    !gpu.base ||
    gpu.dirty ||
    !gpu.active
  ) {
    invalidate();
    return;
  }
  renderNative(null);
}
function renderNative(visible) {
  if (gpu.state !== "ready") return false;
  if (gpu.busy) {
    gpu.dirty = true;
    return gpu.active;
  }
  try {
    const epoch = gpu.epoch;
    gpu.inkWaiting = false;
    const json = JSON.stringify(
      visible ? viewportPacket(visible) : attachInk({ ...gpu.base }),
    );
    gpu.busy = true;
    gpu.timer = setTimeout(() => window.gpuStatus(epoch, "failed"), 5000);
    native.render(epoch, json);
  } catch (error) {
    window.gpuStatus(gpu.epoch, "failed");
  }
  return gpu.active;
}
