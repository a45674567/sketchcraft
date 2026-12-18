// The same commands are reachable from the document menu, the pen wheel
// and the optional barrel-button shortcut, including in canvas-only view.
function actionAnchor(x, y) {
  return {
    getBoundingClientRect: () => ({
      left: x,
      bottom: y + stage.getBoundingClientRect().top,
    }),
  };
}
function actions(at = $("doc")) {
  if (gesture || committing) return;
  closeTools();
  function submenu(rows) {
    pop(at, [["undo", "Back to actions", () => actions(at)], ...rows]);
  }
  const run = (id) => () => $(id).click();
  function edit() {
    const rows = [["copy", "Cut, copy or paste", () => showClipboard(at)]];
    if (tool === "curve") {
      if (selected) {
        rows.push(
          ["smooth", "Link or unlink handles", run("nodeSmooth")],
          ["plus", "Insert midpoint", run("nodeSplit")],
        );
        if (selected.nodes.length > 2)
          rows.push(
            ["minus", "Delete point", run("nodeDelete")],
            [
              "loop",
              selected.closed ? "Open path" : "Close path",
              run("nodeClose"),
            ],
          );
      }
      rows.push(["check", "Finish curve", finishCurve]);
    } else if (selected && !$("nodes").hidden)
      rows.push(["curve", "Edit vector points", run("nodes")]);
    if (selected) {
      rows.push(
        ["copy", "Duplicate selection", run("copy")],
        ["plus", "Enlarge", run("larger")],
        ["minus", "Shrink", run("smaller")],
        ["close", "Deselect", () => setTool("select")],
        ["trash", "Delete selection", run("remove")],
      );
    }
    submenu(rows);
  }
  function layers() {
    submenu([
      ["plus", "Add layer", addLayer],
      ["layers", "Layer options", () => layerMenu(active, at)],
      ["mask", "Layer mask", () => maskMenu(active, at)],
      [
        "trash",
        "Clear active layer…",
        () => {
          if (writable())
            modal(
              "Clear active layer?",
              ["The layer mask will stay in place. You can undo this change."],
              clearInk,
              "Clear",
            );
        },
      ],
      ...doc.layers.map((l, i) => [
        i === active
          ? "check"
          : l.off
            ? "hidden"
            : l.locked
              ? "lock"
              : "layers",
        l.name,
        () => {
          $("layers").children[i].click();
          layerMenu(i, at);
        },
      ]),
    ]);
  }
  function view() {
    const body = document.body.classList;
    submenu([
      ["hand", "Pan with the pen", run("t-hand")],
      ["fit", "Zoom and rotate with the pen", startCameraDrag],
      ["plus", "Zoom in", () => zoomBy(1.25, W / 2, H / 2)],
      ["minus", "Zoom out", () => zoomBy(0.8, W / 2, H / 2)],
      ["fit", "Actual size", () => zoomBy(1 / zoom, W / 2, H / 2)],
      ["fit", "Fit drawing", resetView],
      [
        "undo",
        "Straighten view",
        () => anchor(W / 2, H / 2, world(W / 2, H / 2), zoom, 0),
      ],
      [
        "expand",
        body.contains("zen") ? "Restore panels" : "Hide panels",
        run("focus"),
      ],
      [
        "panels",
        document.body.matches(".zen,.hideTools") ? "Show tools" : "Hide tools",
        run("leftTab"),
      ],
      [
        "layers",
        document.body.matches(".zen,.hide")
          ? "Show brush and layers"
          : "Hide brush and layers",
        run("rightTab"),
      ],
      ["hand", "Switch handedness", switchHands],
      ["moon", "Appearance", () => appearanceMenu(at)],
    ]);
  }
  pop(at, [
    ["undo", "Undo", run("undo")],
    ["redo", "Redo", run("redo")],
    [
      "ink",
      "Drawing tools",
      () =>
        submenu([
          ...tools
            .filter((t) => t !== "-")
            .map((t) => [
              t,
              t === "image" ? "Import image" : names[t],
              run("t-" + t),
            ]),
          ["ink", "Marker", () => chooseBrush("marker")],
          ["paint", "Airbrush", () => chooseBrush("soft")],
        ]),
    ],
    [
      "tune",
      "Brush and color",
      () =>
        submenu([
          ["tune", "Size and opacity", () => openBrushRanges(at)],
          ["paint", "Brush studio", editBrush],
          ["quick", "Color wheel", showColors],
          ["picker", "Eyedropper", run("dropper")],
          ["tune", "Brush settings", run("tune")],
          ["grid", "Shapes and snapping", gridMenu],
        ]),
    ],
    ["select", "Edit and clipboard", edit],
    ["layers", "Layers and masks", layers],
    ["fit", "View and panels", view],
    ["save", "Drawing and files", run("doc")],
    ["share", "Export", run("export")],
    ["tune", "Pen and gestures", penSettings],
    ["help", "Gesture guide", gestureGuide],
  ]);
}
function switchHands() {
  document.body.classList.toggle("lefty");
  writeSetting("lefty", document.body.classList.contains("lefty"));
}
function openBrushRanges(at) {
  pop(at, [["undo", "Back to actions", () => actions(at)]]);
  for (const id of ["size", "alpha"]) {
    const control = $(id),
      label = document.createElement("label");
    const local = control.cloneNode();
    local.removeAttribute("id");
    local.value = control.value;
    const out = document.createElement("output");
    out.textContent = $(id + "Label").textContent;
    label.append(id === "size" ? "Size" : "Opacity", out, local);
    local.oninput = () => {
      control.value = local.value;
      control.oninput();
      local.style.cssText = control.style.cssText;
      out.textContent = $(id + "Label").textContent;
    };
    local.onchange = () => control.onchange();
    popup.append(label);
  }
  popup.append(
    Object.assign(document.createElement("button"), {
      textContent: "Done",
      onclick: () => (popup.hidden = true),
    }),
  );
  placePopup(at);
}
function gestureGuide() {
  modal("Pen and gestures", [
    "Tap the quick wheel or click the S Pen button while hovering. Hold the pen tip with a drawing brush, slide toward a tool and lift to select it. Lift without sliding to leave the wheel open.",
    "Tap the center for color. Drag from the center sideways for size or vertically for opacity. Tap All actions for tools, layers, clipboard, files and view controls.",
    "Use View and panels → Zoom and rotate with the pen. Drag up or down to zoom and sideways to rotate. Lift to return to the previous tool.",
    "Pan, pinch or turn with two fingers. Tap two to undo or three to redo. Hold to repeat. Pinch in quickly to fit. Swipe three down for clipboard actions, scrub three horizontally to clear, or tap four to hide panels.",
    "With finger drawing off, drag one finger to pan or hold it to sample color. With palm rejection on, lift the pen away for touch gestures. Pen settings can allow two-finger navigation during hover.",
  ]);
}
let cameraArmed = false;
function startCameraDrag() {
  cameraArmed = true;
  $("cameraHint").hidden = false;
}
function cancelCameraDrag() {
  cameraArmed = false;
  $("cameraHint").hidden = true;
}
function moveCamera(g, x, y, phase) {
  const dx = x - g.x,
    dy = y - g.y;
  const turn =
    Math.abs(dx) < 9 ? 0 : (Math.sign(dx) * (Math.abs(dx) - 9) * Math.PI) / 280;
  const mag = Math.abs(dy) < 9 ? 0 : Math.sign(dy) * (Math.abs(dy) - 9);
  anchor(g.x, g.y, g.down, g.z * Math.exp(-mag / 145), g.a + turn);
  if (phase === "up") gesture = null;
}

// A tip hold starts on the canvas. Keep its original pointer so that sliding
// into a sector also works when the ring has to shift away from an edge.
let wheelDrag = null;
function slideWheel(e) {
  const g = wheelDrag;
  if (e.phase === "cancel") {
    closeTools();
    return;
  }
  const dx = e.x - g.x,
    dy = e.y - g.y;
  const buttons = $("radial").querySelectorAll("[data-tool]");
  const index =
    Math.hypot(dx, dy) < 29
      ? -1
      : (Math.round((Math.atan2(dx, -dy) * 4) / Math.PI) + 8) % 8;
  buttons.forEach((b, i) => b.classList.toggle("aim", i === index));
  const more = $("wheelActions");
  if (more) more.textContent = buttons[index]?.title || "All actions";
  if (e.phase === "up") {
    wheelDrag = null;
    buttons[index]?.click();
  }
}
// A tap still opens the color wheel. Only commit an adjustment once on lift.
function bindHub(center) {
  let drag = null,
    skipClick = false;
  center.addEventListener("pointerdown", (e) => {
    if (drag) return;
    center.setPointerCapture(e.pointerId);
    skipClick = false;
    drag = { id: e.pointerId, x: e.clientX, y: e.clientY, size, alpha };
  });
  center.addEventListener("pointermove", (e) => {
    if (!drag || drag.id !== e.pointerId) return;
    const dx = e.clientX - drag.x,
      dy = drag.y - e.clientY;
    if (!drag.key && Math.hypot(dx, dy) < 9) return;
    drag.key ??= Math.abs(dx) > Math.abs(dy) ? "size" : "alpha";
    const input = $(drag.key);
    skipClick = true;
    if (input.disabled) return;
    drag.value =
      drag.key === "size"
        ? clamp(Math.round(drag.size + dx / 2), +input.min, +input.max)
        : clamp(Math.round(drag.alpha * 100 + dy / 1.5), 1, 100);
    $("wheelActions").textContent =
      drag.key === "size" ? drag.value + " px" : drag.value + "%";
  });
  center.addEventListener("pointerup", (e) => {
    if (drag?.id !== e.pointerId) return;
    const { key, value } = drag;
    drag = null;
    if (!key) return;
    if (value === undefined) {
      toast("Size unavailable for this tool");
      return;
    }
    const input = $(key);
    input.value = value;
    input.oninput();
    input.onchange();
    closeTools();
  });
  center.addEventListener("lostpointercapture", (e) => {
    if (drag?.id !== e.pointerId) return;
    drag = null;
    syncBrush();
    if ($("wheelActions")) $("wheelActions").textContent = "All actions";
  });
  center.addEventListener(
    "click",
    (e) => {
      if (skipClick) {
        e.stopImmediatePropagation();
        skipClick = false;
      }
    },
    true,
  );
}
function dismissOverlay() {
  const dialog = document.querySelector("dialog[open]");
  if (dialog) {
    dialog.close("cancel");
    return true;
  }
  if (!popup.hidden) {
    popup.hidden = true;
    return true;
  }
  if (!$("radial").hidden) {
    closeTools();
    return true;
  }
  if (cameraArmed) {
    cancelCameraDrag();
    return true;
  }
  if (!gesture && (firstNode || selected)) {
    firstNode = selected = null;
    refresh();
    invalidate();
    return true;
  }
  return false;
}
