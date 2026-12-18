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
};
function startViewport(on) {
  if (!native?.enableGpu) return;
  clearTimeout(gpu.timer);
  gpu.state = on ? "starting" : "off";
  gpu.retries = 0;
  gpu.busy = gpu.active = gpu.dirty = false;
  gpu.resident.clear();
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
    if (!gpu.active || gpu.dirty) invalidate();
    gpu.active = true;
    gpu.dirty = false;
    document.documentElement.classList.add("native-view");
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
    grain: !!doc.grain,
    layers: [],
    add: [],
  };
  const m = packet.camera;
  m[4] = cx - (m[0] * doc.width + m[2] * doc.height) / 2;
  m[5] = cy - (m[1] * doc.width + m[3] * doc.height) / 2;
  const sent = new Set();
  for (const l of doc.layers) {
    const ids = [];
    packet.layers.push({ ids, opacity: l.opacity, blend: l.blend || "normal" });
    if (l.off) continue;
    for (const o of l.items) {
      if (!visible.has(o) && o !== selected) continue;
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
      if (o === selected && gesture?.next) {
        packet.moving = [
          id,
          gesture.next.x - (o.x || 0),
          gesture.next.y - (o.y || 0),
        ];
      }
      ids.push(id);
      sent.add(id);
    }
  }
  if (gesture?.mode === "draw") {
    const mark = previewMark(gesture);
    packet.live = { ...mark, layer: active };
    if (shapes.includes(mark.kind)) packet.live.d = generate(mark).d;
  }
  gpu.sent = sent;
  return packet;
}
function renderNative(visible) {
  if (gpu.state !== "ready") return false;
  if (gpu.busy) {
    gpu.dirty = true;
    return gpu.active;
  }
  try {
    const epoch = gpu.epoch;
    const json = JSON.stringify(viewportPacket(visible));
    gpu.busy = true;
    gpu.timer = setTimeout(() => window.gpuStatus(epoch, "failed"), 5000);
    native.render(epoch, json);
  } catch (error) {
    window.gpuStatus(gpu.epoch, "failed");
  }
  return gpu.active;
}
