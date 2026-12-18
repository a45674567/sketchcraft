const penPrefs = {
  pressure: "linear",
  button: "erase",
  hover: true,
  radial: true,
  hold: true,
  guard: true,
  hoverPan: false,
  gestures: true,
  prediction: true,
  gpu: true,
  penOnly: !!native,
};
let contactPen = null,
  hoverUntil = 0;
const penStore = "sketchcraft.pen.2";
function loadPen() {
  try {
    const saved = JSON.parse(localStorage.getItem(penStore) || "{}");
    for (const k in penPrefs)
      if (typeof saved[k] === typeof penPrefs[k]) penPrefs[k] = saved[k];
  } catch {}
  penOnly = penPrefs.penOnly;
  native?.prediction?.(penPrefs.prediction);
  startViewport(penPrefs.gpu);
}
function savePen() {
  try {
    localStorage.setItem(penStore, JSON.stringify(penPrefs));
  } catch {}
}
function pressureCurve(p) {
  const value = clamp(p || 0, 0, 1);
  return Math.pow(
    value,
    penPrefs.pressure === "light"
      ? 0.65
      : penPrefs.pressure === "firm"
        ? 1.55
        : 1,
  );
}
function penSettings() {
  const dialog = $("penSettings");
  const labels = {
    ready: gpu.active ? "Vulkan · wgpu" : "Vulkan · preparing",
    starting: "Starting Vulkan",
    failed: "Compatibility · Vulkan unavailable",
    paused: "Paused",
    off: "Compatibility canvas",
  };
  $("backend").textContent = native ? labels[gpu.state] : "Browser canvas";
  for (const input of dialog.querySelectorAll("[name]")) {
    if (input.type === "checkbox") input.checked = penPrefs[input.name];
    else input.value = penPrefs[input.name];
  }
  $("nativeSwitch").hidden = !native;
  $("estimate").hidden = !native;
  dialog.returnValue = "cancel";
  dialog.onclose = () => {
    if (dialog.returnValue !== "apply") return;
    const before = penPrefs.gpu;
    for (const input of dialog.querySelectorAll("[name]")) {
      penPrefs[input.name] =
        input.type === "checkbox" ? input.checked : input.value;
    }
    penOnly = penPrefs.penOnly;
    savePen();
    native?.prediction?.(penPrefs.prediction);
    if (before !== penPrefs.gpu || gpu.state === "failed")
      startViewport(penPrefs.gpu);
  };
  dialog.showModal();
}
let hoverSide = false,
  menuTime = -Infinity;
function penHover(e, over) {
  const cursor = $("cursor");
  cursor.style.display = "none";
  if (!over || e.phase === "leave") {
    hoverUntil = 0;
    hoverSide = false;
    return;
  }
  const now = performance.now(),
    y = e.y - stage.getBoundingClientRect().top;
  lastHover = { x: e.x, y, at: now };
  hoverUntil = now + 180;
  const released = e.phase === "button" || (hoverSide && e.side === false);
  hoverSide = e.phase !== "button" && !!e.side;
  if (released && penPrefs.radial && now - menuTime > 350) {
    menuTime = now;
    quickTools(e.x, y);
    return;
  }
  if (
    !penPrefs.hover ||
    gesture ||
    ["hand", "select", "picker", "fill", "lasso", "curve"].includes(tool)
  )
    return;
  const erase = e.erase || (e.side && penPrefs.button === "erase");
  const diameter = clamp((erase ? 38 : size) * zoom, 4, 600);
  cursor.style.display = "block";
  cursor.style.left = e.x + "px";
  cursor.style.top = e.y - stage.getBoundingClientRect().top + "px";
  cursor.style.width = cursor.style.height = diameter + "px";
  cursor.classList.toggle("eraser", erase);
}
// Keep fast strokes in order while a previous PhotoCraft mark decodes.
const queuedPen = [];
function drainPen() {
  if (!committing && queuedPen.length) window.penBatch(queuedPen.splice(0));
}
window.cancelPen = () => {
  queuedPen.length = 0;
  hoverSide = false;
  if (contactPen !== null)
    pointer({ phase: "cancel", id: contactPen, type: "pen" });
  contactPen = null;
  hoverUntil = 0;
  $("cursor").style.display = "none";
};
window.penBatch = (events) => {
  for (const e of events) {
    if (committing) {
      if (queuedPen.length >= 4096) {
        window.cancelPen();
        toast("Pen buffer full. Try shorter strokes.");
      } else queuedPen.push(e);
      continue;
    }
    e.x /= devicePixelRatio;
    e.y /= devicePixelRatio;
    if (e.phase === "hover" || e.phase === "leave" || e.phase === "button") {
      penHover(e, document.elementFromPoint(e.x, e.y) === stage);
      continue;
    }
    if (e.phase === "down") {
      window.cancelPen();
      if (document.elementFromPoint(e.x, e.y) !== stage || !ready) continue;
      contactPen = e.id;
    }
    if (contactPen !== e.id) continue;
    e.y -= stage.getBoundingClientRect().top;
    if (e.phase === "prediction") {
      if (
        gesture?.mode === "draw" &&
        gesture.id === e.id &&
        penPrefs.prediction &&
        !shapes.includes(gesture.stroke.kind)
      ) {
        const last = gesture.stroke.points.at(-1),
          p = stylusPoint(e);
        if (
          p[5] > last[5] &&
          p[5] - last[5] <= 32 &&
          Math.hypot(p[0] - last[0], p[1] - last[1]) * zoom <= 60
        ) {
          gesture.predicted = p;
          inkChanged();
        }
      }
      continue;
    }
    if (gesture) gesture.predicted = null;
    if (e.phase === "down" && e.side && !e.erase) {
      e.erase = penPrefs.button === "erase";
      e.pick = penPrefs.button === "picker";
      e.pan = penPrefs.button === "pan";
      e.actions = penPrefs.button === "actions";
    }
    guarded(pointer)(e);
    if (e.phase === "cancel" || e.phase === "up") {
      contactPen = null;
      hoverUntil = performance.now() + 100;
    }
  }
  flushInk();
};
