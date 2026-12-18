// Local UI preferences stay outside the drawing and undo history.
function readSetting(name, fallback) {
  try {
    return JSON.parse(localStorage.getItem("sketchcraft." + name)) ?? fallback;
  } catch {
    return fallback;
  }
}
function writeSetting(name, value) {
  try {
    localStorage.setItem("sketchcraft." + name, JSON.stringify(value));
  } catch {}
}
function savedColors(name, fallback) {
  const saved = readSetting(name, null);
  return Array.isArray(saved) &&
    saved.length &&
    saved.every((v) => /^#[0-9a-f]{6}$/i.test(v))
    ? saved.slice(0, 14)
    : fallback;
}
function rememberColor(value) {
  const colors = savedColors("recent", []);
  writeSetting(
    "recent",
    [value, ...colors.filter((v) => v !== value)].slice(0, 8),
  );
}
function addPalette(value) {
  palette = [value, ...palette.filter((v) => v !== value)].slice(0, 14);
  writeSetting("palette", palette);
  syncBrush();
  toast("Palette updated");
}
let mixer;
function mixFields() {
  const current = mixer.color;
  $("newColor").style.background = current.hexString;
  $("mixHex").value = current.hexString.toUpperCase();
  for (const k of "RGB") $("mix" + k).value = current.rgb[k.toLowerCase()];
}
function showColors() {
  if (gesture) return;
  $("colors").showModal();
  if (!mixer) {
    mixer = new iro.ColorPicker("#wheel", {
      width: 218,
      wheelLightness: false,
      sliderSize: 20,
      sliderMargin: 14,
      handleRadius: 9,
      color,
      borderWidth: 1,
      borderColor: "#dbe3e1",
    });
    mixer.on("color:change", mixFields);
    $("mixHex").onchange = (e) => {
      const v = e.target.value.trim();
      if (/^#?[0-9a-f]{6}$/i.test(v)) mixer.color.hexString = "#" + v.slice(-6);
      mixFields();
    };
    for (const k of "RGB")
      $("mix" + k).onchange = (e) => {
        if (e.target.value !== "")
          mixer.color.rgb = {
            ...mixer.color.rgb,
            [k.toLowerCase()]: clamp(Math.round(+e.target.value), 0, 255),
          };
        mixFields();
      };
    $("oldColor").onclick = () => (mixer.color.hexString = color);
    $("applyColor").onclick = () => {
      pickColor(mixer.color.hexString);
      $("colors").close();
    };
    $("saveColor").onclick = () => addPalette(mixer.color.hexString);
    $("cancelColor").onclick = () => $("colors").close();
    $("sampleColor").onclick = () => {
      $("colors").close();
      setTool("picker");
    };
  }
  mixer.color.hexString = color;
  $("oldColor").style.background = color;
  mixFields();
  $("recent").replaceChildren();
  for (const v of [
    ...new Set([color, ...savedColors("recent", []), ...palette]),
  ].slice(0, 8)) {
    const b = document.createElement("button");
    b.title = v;
    b.setAttribute("aria-label", v);
    b.style.background = v;
    b.onclick = () => (mixer.color.hexString = v);
    $("recent").append(b);
  }
}
// Sample a small composited area even when Vulkan owns the pixels under the overlay.
function inspectColor(x, y) {
  const c = canvas(11, 11).getContext("2d", { willReadFrequently: true });
  c.translate(5.5 - x, 5.5 - y);
  transform(c);
  c.fillStyle = doc.paper;
  c.fillRect(0, 0, doc.width, doc.height);
  const [u, v] = world(x, y),
    r = 9 / zoom;
  scene(c, spatialQuery([u - r, v - r, u + r, v + r]));
  const rgba = c.getImageData(5, 5, 1, 1).data;
  const value = rgba[3]
    ? "#" +
      Array.from(rgba.slice(0, 3), (n) => n.toString(16).padStart(2, "0")).join(
        "",
      )
    : null;
  const node = $("loupe"),
    lens = node.querySelector("canvas").getContext("2d");
  node.hidden = false;
  node.style.left = clamp(x - 51, 4, W - 110) + "px";
  node.style.top = clamp(y > 150 ? y - 146 : y + 24, 4, H - 136) + "px";
  lens.imageSmoothingEnabled = false;
  lens.clearRect(0, 0, 99, 99);
  lens.drawImage(c.canvas, 0, 0, 99, 99);
  lens.strokeStyle = "black";
  lens.lineWidth = 3;
  lens.strokeRect(45.5, 45.5, 8, 8);
  lens.strokeStyle = "white";
  lens.lineWidth = 1;
  lens.strokeRect(45.5, 45.5, 8, 8);
  node.querySelector("output").textContent = value?.toUpperCase() || "Empty";
  return value;
}
function sampleAt(g, x, y) {
  g.x = x;
  g.y = y;
  if (!g.raf)
    g.raf = requestAnimationFrame(() => {
      g.raf = 0;
      if (gesture === g) inspectColor(g.x, g.y);
    });
}
function stopSample() {
  $("loupe").hidden = true;
}
let lastHover = null;
function closeTools() {
  wheelDrag = null;
  $("radial").hidden = true;
}
function quickTools(x, y) {
  if (!ready || gesture || document.querySelector("dialog[open]")) return;
  const menu = $("radial");
  if (!menu.hidden) {
    closeTools();
    return;
  }
  if (x === undefined) {
    const p =
      lastHover && performance.now() - lastHover.at < 4000
        ? lastHover
        : { x: W / 2, y: H / 2 };
    x = p.x;
    y = p.y;
  }
  cancelCameraDrag();
  popup.hidden = true;
  $("cursor").style.display = "none";
  menu.hidden = false;
  menu.replaceChildren();
  const ring = document.createElement("div");
  ring.className = "ring";
  menu.append(ring);
  const r = ring.offsetWidth / 2;
  ring.style.left = clamp(x, r + 6, W - r - 6) + "px";
  const below = y <= H / 2;
  const middle = clamp(y, r + (below ? 6 : 56), H - r - (below ? 56 : 6));
  ring.style.top = middle + "px";
  const more = button("All actions", "more", () => actions(actionAnchor(x, y)));
  more.id = "wheelActions";
  more.append("All actions");
  more.style.top = middle + (below ? r + 6 : -r - 50) + "px";
  more.style.left = ring.style.left;
  menu.append(more);
  const choices = [
    "ink",
    "pencil",
    "paint",
    "erase",
    "picker",
    "select",
    "undo",
    "grid",
  ];
  choices.forEach((t, i) => {
    const label = names[t] || { undo: "Undo", grid: "Shapes & snapping" }[t];
    const b = button(label, t, () => {
      closeTools();
      if (t === "undo") historyStep(true);
      else if (t === "grid") gridMenu();
      else if (["picker", "select"].includes(t)) setTool(t);
      else chooseBrush(t);
    });
    const a = (i * Math.PI) / 4;
    b.style.left = 50 + 36 * Math.sin(a) + "%";
    b.style.top = 50 - 36 * Math.cos(a) + "%";
    b.dataset.tool = t;
    b.classList.toggle("active", tool === t);
    b.disabled = t === "undo" && !undo.length;
    ring.append(b);
  });
  const center = button("Color wheel", "quick", () => {
    closeTools();
    showColors();
  });
  center.className = "hub";
  center.style.backgroundColor = color;
  bindHub(center);
  ring.append(center);
  menu.onclick = (e) => {
    if (e.target === menu || e.target === ring) closeTools();
  };
}
function togglePanels(which) {
  const c = document.body.classList;
  if (which === "zen") {
    c.toggle("zen");
  } else {
    if (c.contains("zen")) {
      c.remove("zen");
      c.add("hide", "hideTools");
    }
    c.toggle(which);
  }
  $("focus").classList.toggle("on", c.contains("zen"));
  $("inspector").classList.toggle(
    "on",
    c.contains("hide") || c.contains("zen"),
  );
  closeTools();
}
function setupStudio() {
  $("theme").onclick = () => appearanceMenu();
  systemNight.addEventListener("change", window.syncTheme);
  window.syncTheme();
  palette = savedColors("palette", palette);
  $("leftTab").onclick = () => togglePanels("hideTools");
  $("rightTab").onclick = () => togglePanels("hide");
  $("quick").onclick = () => quickTools();
  $("color").onclick = showColors;
  window.addEventListener("resize", closeTools);
}

// Follow Android's actual configuration, even on WebViews hosted by a light Activity.
const systemNight = matchMedia("(prefers-color-scheme: dark)");
let appearance = readSetting("theme", "system"),
  dark = false;
window.syncTheme = () => {
  dark =
    appearance === "dark" ||
    (appearance === "system" && (native?.night?.() ?? systemNight.matches));
  document.documentElement.classList.toggle("dark", dark);
  $("theme").innerHTML = icon(dark ? "sun" : "moon");
  $("theme").title = "Appearance · " + appearance;
  native?.darkBars?.(dark);
  if (ready) invalidate();
};
function appearanceMenu(at = $("theme")) {
  pop(
    at,
    [
      ["system", "Use device theme", "panels"],
      ["light", "Light", "sun"],
      ["dark", "Dark", "moon"],
    ].map(([key, label, symbol]) => [
      key === appearance ? "check" : symbol,
      label,
      () => {
        appearance = key;
        writeSetting("theme", key);
        window.syncTheme();
      },
    ]),
  );
}
