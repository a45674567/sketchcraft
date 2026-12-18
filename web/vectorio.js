// A single losslessly compressed sRGB image at 144 pixels per inch.
function pdfBlob(w, h, rgba, lib) {
  const pixels = lib.zlibSync(rgbBytes(rgba), { level: 4 });
  const body = [],
    offsets = [0];
  let size = 0;
  function put(chunk) {
    const bytes = typeof chunk === "string" ? enc.encode(chunk) : chunk;
    size += bytes.length;
    body.push(bytes);
  }
  function object(...chunks) {
    offsets.push(size);
    put(offsets.length - 1 + " 0 obj\n");
    for (const chunk of chunks) put(chunk);
    put("\nendobj\n");
  }
  put("%PDF-1.4\n%âãÏÓ\n");
  object("<< /Type /Catalog /Pages 2 0 R >>");
  object("<< /Type /Pages /Count 1 /Kids [3 0 R] >>");
  object(
    "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 " +
      w / 2 +
      " " +
      h / 2 +
      "] /Resources << /XObject << /PageImage 4 0 R >> >> /Contents 5 0 R >>",
  );
  object(
    "<< /Type /XObject /Subtype /Image /Width " +
      w +
      " /Height " +
      h +
      " /ColorSpace /DeviceRGB /BitsPerComponent 8 /Filter /FlateDecode /Length " +
      pixels.length +
      " >>\nstream\n",
    pixels,
    "\nendstream",
  );
  const commands = "q " + w / 2 + " 0 0 " + h / 2 + " 0 0 cm /PageImage Do Q\n";
  object(
    "<< /Length " + commands.length + " >>\nstream\n" + commands + "endstream",
  );
  const start = size;
  put("xref\n0 " + offsets.length + "\n0000000000 65535 f \n");
  for (const offset of offsets.slice(1))
    put(String(offset).padStart(10, "0") + " 00000 n \n");
  put(
    "trailer\n<< /Root 1 0 R /Size " +
      offsets.length +
      " >>\nstartxref\n" +
      start +
      "\n%%EOF\n",
  );
  return new Blob(body, { type: "application/pdf" });
}
async function readPDF(data) {
  const lib = await codecs(true);
  const task = lib.getDocument({
    data,
    enableXfa: false,
    isEvalSupported: false,
    useWasm: false,
    useWorkerFetch: false,
    maxImageSize: 32000000,
    stopAtErrors: true,
  });
  try {
    const pdf = await task.promise;
    let n = 1;
    if (pdf.numPages > 1)
      n = await new Promise((resolve) => {
        modal(
          "Import PDF",
          [
            ["Page (1–" + pdf.numPages + ")", 1, 1, pdf.numPages],
            "The chosen page will be imported as pixels.",
          ],
          (value) => resolve(+value),
          "Import",
        );
        $("modal").addEventListener(
          "close",
          () => {
            if ($("modal").returnValue !== "ok") resolve(null);
          },
          { once: true },
        );
      });
    if (!n) return null;
    const page = await pdf.getPage(n);
    const { width, height } = page.getViewport({ scale: 1 });
    const scale = Math.min(
      2,
      8192 / width,
      8192 / height,
      Math.sqrt(16000000 / (width * height)),
    );
    const viewport = page.getViewport({ scale });
    const w = Math.ceil(viewport.width),
      h = Math.ceil(viewport.height);
    checkSize(w, h);
    const surface = canvas(w, h);
    await page.render({
      canvas: surface,
      canvasContext: surface.getContext("2d"),
      viewport,
    }).promise;
    return surface;
  } finally {
    await task.destroy();
  }
}
// Only simple vector paints are mapped into SketchCraft marks. Unknown graphics
// use the browser's isolated SVG image decoder, never a live element in the UI.
async function inflateSVG(file) {
  const stream = file.stream().pipeThrough(new DecompressionStream("gzip"));
  const chunks = [];
  let total = 0;
  for await (const chunk of stream) {
    total += chunk.byteLength;
    if (total > 32000000) throw Error("Expanded SVG exceeds 32 MB");
    chunks.push(chunk);
  }
  return new Blob(chunks).text();
}
function plainSVG(root, w, h, lib) {
  let paper = "#ffffff";
  const layer = { name: "Artwork", items: [], opacity: 1 };
  const view = root.getAttribute("viewBox")?.trim().split(/[ ,]+/).map(Number);
  let base = new DOMMatrix();
  if (view) {
    if (
      view.length !== 4 ||
      !view.every(Number.isFinite) ||
      view[2] <= 0 ||
      view[3] <= 0
    )
      return null;
    const k = Math.min(w / view[2], h / view[3]);
    base = base
      .translate((w - view[2] * k) / 2, (h - view[3] * k) / 2)
      .scale(k)
      .translate(-view[0], -view[1]);
  }
  function walk(el, style, depth) {
    if (depth > 60 || layer.items.length >= 50000) return false;
    const tag = el.localName;
    if (["title", "desc", "metadata"].includes(tag)) return true;
    if (
      ![
        "svg",
        "g",
        "path",
        "rect",
        "line",
        "circle",
        "ellipse",
        "polyline",
        "polygon",
      ].includes(tag)
    )
      return false;
    for (const a of el.attributes) {
      if (
        ![
          "id",
          "xmlns",
          "version",
          "viewBox",
          "width",
          "height",
          "d",
          "points",
          "x",
          "y",
          "cx",
          "cy",
          "r",
          "rx",
          "ry",
          "x1",
          "y1",
          "x2",
          "y2",
          "fill",
          "stroke",
          "stroke-width",
          "opacity",
          "stroke-linecap",
          "stroke-linejoin",
          "style",
          "transform",
        ].includes(a.name)
      )
        return false;
    }
    const get = (k) => el.getAttribute(k);
    if (get("style") && !/^mix-blend-mode:\s*normal;?$/.test(get("style")))
      return false;
    let matrix = style.matrix;
    if (get("transform")) {
      const local = el.transform?.baseVal?.consolidate()?.matrix;
      if (!local) return false;
      matrix = matrix.multiply(local);
    }
    const fill = get("fill") ?? style.fill,
      stroke = get("stroke") ?? style.stroke;
    const alpha = style.alpha * Number(get("opacity") ?? 1),
      localWidth = Number(get("stroke-width") ?? style.width);
    const { a, b, c, d: my, e, f } = matrix;
    const k = Math.hypot(a, b),
      width = localWidth * k;
    if (!(alpha >= 0 && alpha <= 1)) return false;
    if (tag === "svg" || tag === "g") {
      if ((alpha !== 1 && el.children.length !== 1) || (tag === "svg" && depth))
        return false;
      return Array.from(el.children).every((child) =>
        walk(
          child,
          { fill, stroke, width: localWidth, matrix, alpha },
          depth + 1,
        ),
      );
    }
    if (el.children.length) return false;
    if (!Number.isFinite(width)) return false;
    const stroked = stroke !== "none" && width > 0;
    if (
      stroked &&
      (Math.abs(Math.hypot(c, my) - k) > 1e-6 ||
        Math.abs(a * c + b * my) > 1e-6)
    )
      return false;
    if (
      stroked &&
      (width < 0.1 || width > 256 || (fill !== "none" && tag !== "line"))
    )
      return false;
    let color = stroked ? stroke : fill;
    if (color === "none") return true;
    if (
      !CSS.supports("color", color) ||
      /currentcolor|var\(|inherit/i.test(color)
    )
      return false;
    pixelProbe.fillStyle = color;
    color = pixelProbe.fillStyle;
    if (!/^#[0-9a-f]{6}$/i.test(color)) return false;
    const number = (k) =>
      get(k) === "100%" && k === "width"
        ? (view?.[2] ?? w)
        : get(k) === "100%" && k === "height"
          ? (view?.[3] ?? h)
          : Number(get(k) || 0);
    let d = get("d");
    if (tag === "rect") {
      if (number("rx") || number("ry")) return false;
      const x = number("x"),
        y = number("y"),
        u = number("width"),
        v = number("height");
      if (
        el === root.firstElementChild &&
        el.id === "sketchcraft-paper" &&
        !stroked &&
        alpha === 1 &&
        matrix.isIdentity &&
        x === 0 &&
        y === 0 &&
        u === w &&
        v === h
      ) {
        paper = color;
        return true;
      }
      d = "M" + x + " " + y + "h" + u + "v" + v + "h" + -u + "Z";
    } else if (tag === "line")
      d =
        "M" +
        number("x1") +
        " " +
        number("y1") +
        "L" +
        number("x2") +
        " " +
        number("y2");
    else if (tag === "polyline" || tag === "polygon")
      d = "M" + get("points") + (tag === "polygon" ? "Z" : "");
    else if (tag === "ellipse" || tag === "circle") {
      const x = number("cx"),
        y = number("cy"),
        a = number(tag === "circle" ? "r" : "rx"),
        b = number(tag === "circle" ? "r" : "ry");
      if (a <= 0 || b <= 0) return false;
      d =
        "M" +
        (x - a) +
        " " +
        y +
        "a" +
        a +
        " " +
        b +
        " 0 1 0 " +
        2 * a +
        " 0a" +
        a +
        " " +
        b +
        " 0 1 0 " +
        -2 * a +
        " 0Z";
    }
    if (!d || d.length > 300000) return false;
    const path = lib
      .svgpath(d)
      .abs()
      .unshort()
      .unarc()
      .matrix([a, b, c, my, e, f])
      .abs();
    path.iterate(() => {}); // Materialize the lazy transformation before inspecting segments.
    if (path.err || path.segments.length > 4096) return false;
    const nodes = [];
    let closed = false;
    for (const [op, ...v] of path.segments) {
      if (closed || v.some((n) => !Number.isFinite(n) || Math.abs(n) > 1e9))
        return false;
      const last = nodes.at(-1);
      if (!last && op !== "M") return false;
      if ((op === "M" && !last) || op === "L") nodes.push(knot(v));
      else if (op === "H") nodes.push(knot([v[0], last.p[1]]));
      else if (op === "V") nodes.push(knot([last.p[0], v[0]]));
      else if (op === "Q") {
        const p = v.slice(2);
        last.b = between(last.p, v, 2 / 3);
        nodes.push(knot(p, between(p, v, 2 / 3)));
      } else if (op === "C") {
        last.b = v.slice(0, 2);
        nodes.push(knot(v.slice(4), v.slice(2, 4)));
      } else if (op === "Z") {
        closed = true;
        if (nodes.length > 3 && lengthBetween(last.p, nodes[0].p) < 1e-6)
          nodes[0].a = nodes.pop().a;
      } else return false;
    }
    if (nodes.length < (closed ? 3 : 2)) return false;
    if (stroked)
      layer.items.push(curveObject({ width, color, alpha }, nodes, closed));
    else {
      const { d, bounds } = curveGeometry(nodes, true);
      layer.items.push({ kind: "path", color, alpha, d, box: bounds });
    }
    return true;
  }
  return walk(
    root,
    { fill: "#000000", stroke: "none", width: 1, matrix: base, alpha: 1 },
    0,
  ) && layer.items.length
    ? { layers: [layer], paper }
    : null;
}
async function readSVG(name, text, place, lib) {
  if (text.length > 32000000) throw Error("SVG too large");
  // A conventional SVG 1.1 doctype is harmless after removal, entities are not.
  text = text.replace(/<!DOCTYPE\s+svg\s+[^>[\]]*>/i, "");
  const root = parseArtworkXML(text, "svg");
  if (
    root.namespaceURI !== "http://www.w3.org/2000/svg" ||
    root.querySelector("script,foreignObject,animate,animateTransform,set")
  )
    throw Error("Choose a static SVG without scripts or embedded HTML");
  for (const el of root.querySelectorAll("*")) {
    for (const a of el.attributes)
      if (
        a.localName === "href" &&
        !/^(#|data:image\/(png|jpeg|webp);base64,)/i.test(a.value)
      )
        throw Error("Embed the images before importing SVG");
  }
  const view = root.getAttribute("viewBox")?.trim().split(/[ ,]+/).map(Number);
  function dim(attr, fallback) {
    const value = root.getAttribute(attr);
    const parts = value?.match(/^([\d.]+)(px|cm|mm|in|pt|pc)?$/i);
    return parts
      ? Math.round(
          +parts[1] *
            {
              px: 1,
              mm: 96 / 25.4,
              cm: 96 / 2.54,
              in: 96,
              pt: 96 / 72,
              pc: 16,
            }[parts[2]?.toLowerCase() || "px"],
        )
      : Math.round(fallback);
  }
  const w = dim("width", view?.[2] ?? 300),
    h = dim("height", view?.[3] ?? 150);
  checkSize(w, h);
  const vectors = !place && plainSVG(root, w, h, lib);
  if (vectors)
    return {
      drawing: { ...newStack(name, w, h), ...vectors },
      notice: "SVG · " + vectors.layers[0].items.length + " vector objects",
    };
  root.setAttribute("width", w);
  root.setAttribute("height", h);
  const image = new Image(),
    url = URL.createObjectURL(
      new Blob([new XMLSerializer().serializeToString(root)], {
        type: "image/svg+xml",
      }),
    );
  try {
    image.src = url;
    await image.decode();
    const surface = canvas(w, h);
    surface.getContext("2d").drawImage(image, 0, 0);
    return {
      drawing: flatDrawing(name, surface),
      notice: "SVG imported as a single image",
    };
  } finally {
    URL.revokeObjectURL(url);
  }
}
