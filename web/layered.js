// Export one raster per layer, before layer opacity and blending. Restrict
// buffers to the on-paper part of each layer, including hidden content.
function layerSurface(l, w, h) {
  let x = w,
    y = h,
    r = 0,
    b = 0;
  for (const o of l.items) {
    if (isMask(o.kind) || o.kind === "erase") continue;
    const [left, top, right, bottom] = box(o);
    x = Math.min(x, Math.floor(left));
    y = Math.min(y, Math.floor(top));
    r = Math.max(r, Math.ceil(right));
    b = Math.max(b, Math.ceil(bottom));
  }
  x = Math.max(0, x);
  y = Math.max(0, y);
  r = Math.min(w, r);
  b = Math.min(h, b);
  if (x >= r || y >= b) return { surface: canvas(1, 1), x: 0, y: 0 };
  const surface = canvas(r - x, b - y),
    c = surface.getContext("2d");
  c.translate(-x, -y);
  drawLayer(c, l);
  return { surface, x, y };
}
async function pngBytes(surface) {
  return new Uint8Array(await (await encodedCanvas(surface)).arrayBuffer());
}
function paperLayer(d) {
  const surface = canvas(d.width, d.height),
    c = surface.getContext("2d");
  c.fillStyle = d.paper;
  c.fillRect(0, 0, d.width, d.height);
  return { surface, x: 0, y: 0 };
}
async function writeLayers(d, page, key, lib) {
  const { width: w, height: h } = d;
  const stack = [
    ...d.layers,
    { name: "SketchCraft Paper " + d.paper, opacity: 1 },
  ];
  const psd = { width: w, height: h, canvas: page, children: [] };
  const xml = document.implementation.createDocument(null, "image");
  const root = xml.documentElement,
    group = xml.createElement("stack");
  root.setAttribute("version", "0.0.3");
  root.setAttribute("w", w);
  root.setAttribute("h", h);
  root.setAttribute("name", d.name);
  root.append(group);
  const files = { mimetype: enc.encode("image/openraster") };
  let pixels = w * h,
    bytes = 0;
  for (const [i, l] of stack.entries()) {
    const { surface, x, y } = l.items ? layerSurface(l, w, h) : paperLayer(d);
    if (key === "psd") {
      pixels += surface.width * surface.height;
      if (pixels > 36000000)
        throw Error("Too many layer pixels for PSD. Try OpenRaster.");
      psd.children.unshift({
        canvas: surface,
        left: x,
        top: y,
        name: l.name,
        opacity: l.opacity,
        hidden: !!l.off,
        blendMode: (l.blend || "normal").replace("-", " "),
        protected: l.locked ? { all: true } : undefined,
      });
    } else {
      const src = "data/layer" + i + ".png";
      files[src] = await pngBytes(surface);
      bytes += files[src].length;
      if (bytes > 64000000) throw Error("Layer archive exceeds 64 MB");
      surface.width = 0;
      const node = xml.createElement("layer");
      for (const [k, v] of Object.entries({
        src,
        name: l.name,
        x,
        y,
        opacity: l.opacity,
        visibility: l.off ? "hidden" : "visible",
        "edit-locked": l.locked ? "true" : "false",
        "composite-op":
          "svg:" + (l.blend && l.blend !== "normal" ? l.blend : "src-over"),
      }))
        node.setAttribute(k, v);
      group.append(node);
    }
  }
  if (key === "psd")
    return lib.writePsdUint8Array(psd, { compress: true, noBackground: true });
  files["stack.xml"] = enc.encode(new XMLSerializer().serializeToString(xml));
  files["mergedimage.png"] = await pngBytes(page);
  const scale = Math.min(1, 256 / Math.max(w, h));
  const thumb = canvas(
    Math.max(1, Math.round(w * scale)),
    Math.max(1, Math.round(h * scale)),
  );
  thumb.getContext("2d").drawImage(page, 0, 0, thumb.width, thumb.height);
  files["Thumbnails/thumbnail.png"] = await pngBytes(thumb);
  return lib.zipSync(files, { level: 0 });
}
function newStack(name, width, height) {
  checkSize(width, height);
  return { version: 1, name, width, height, paper: "#ffffff", layers: [] };
}
function addPixelLayer(d, l, surface, x, y, last) {
  const title = (l.name || "Layer").slice(0, 100);
  // Remove only a verified solid paper layer made by SketchCraft.
  if (
    last &&
    d.layers.length &&
    /^SketchCraft Paper #[a-f0-9]{6}$/i.test(title) &&
    !l.off &&
    l.opacity === 1 &&
    l.blend === "normal" &&
    x === 0 &&
    y === 0 &&
    surface?.width === d.width &&
    surface.height === d.height
  ) {
    const hex = title.slice(-7),
      rgb = hex
        .slice(1)
        .match(/../g)
        .map((p) => parseInt(p, 16));
    const rgba = surface
      .getContext("2d")
      .getImageData(0, 0, d.width, d.height).data;
    if (rgba.every((v, i) => v === (i % 4 === 3 ? 255 : rgb[i % 4]))) {
      d.paper = hex;
      return;
    }
  }
  if (
    !Number.isFinite(x) ||
    !Number.isFinite(y) ||
    Math.abs(x) > 1e9 ||
    Math.abs(y) > 1e9
  )
    throw Error("Invalid layer position");
  d.layers.push({
    ...l,
    name: title,
    items: surface ? [imageObject(surface, x, y)] : [],
  });
}
function readPhotoshop(name, data, place, lib) {
  if (data.length < 26) throw Error("Truncated PSD header");
  const header = new DataView(data.buffer, data.byteOffset, data.length);
  if (header.getUint16(4) !== 1)
    throw Error("Choose a standard Photoshop PSD file");
  checkSize(header.getUint32(18), header.getUint32(14));
  const psd = lib.readPsd(data, {
    useRawData: true,
    skipThumbnail: true,
    skipLinkedFilesData: true,
    imageResourcesWhitelist: [],
    totalMemoryLimit: 96000000,
  });
  const d = newStack(name, psd.width, psd.height);
  const layers = psd.children?.slice().reverse() || [];
  if (psd.bitsPerChannel > 16) throw Error("Use an 8-bit or 16-bit PSD");
  const blend = (l) => (l.blendMode || "normal").replace(" ", "-");
  let area = 0;
  const unsupported = layers.some((l) => {
    const w = l.right - l.left,
      h = l.bottom - l.top;
    area += w * h;
    return (
      l.children ||
      l.mask ||
      l.realMask ||
      l.vectorMask ||
      l.effects ||
      l.adjustment ||
      l.clipping ||
      l.fillOpacity < 1 ||
      !blendModes.includes(blend(l)) ||
      w < 0 ||
      h < 0 ||
      w > 8192 ||
      h > 8192 ||
      w * h > 16777216 ||
      area > 36000000
    );
  });
  if (place || unsupported || !layers.length || layers.length > 129) {
    const picture = lib.getCompositeCanvas(psd);
    if (!picture) throw Error("PSD requires a saved compatibility composite");
    return {
      drawing: flatDrawing(name, picture),
      notice: "PSD opened as a merged image",
    };
  }
  for (const [i, l] of layers.entries()) {
    const surface =
      l.right > l.left && l.bottom > l.top ? lib.getLayerCanvas(l) : null;
    addPixelLayer(
      d,
      {
        name: l.name,
        opacity: l.opacity ?? 1,
        off: !!l.hidden,
        locked: !!l.protected?.all,
        blend: blend(l),
      },
      surface,
      l.left,
      l.top,
      i === layers.length - 1,
    );
  }
  return { drawing: d, notice: "PSD · " + d.layers.length + " pixel layers" };
}
function parseArtworkXML(text, rootName) {
  if (/<!DOCTYPE|<!ENTITY/i.test(text))
    throw Error("Export without XML document types or entities");
  const root = new DOMParser().parseFromString(
    text,
    "application/xml",
  ).documentElement;
  if (root.localName !== rootName || root.querySelector("parsererror"))
    throw Error("Invalid " + rootName + " document");
  return root;
}
async function readArchive(name, data, place, lib) {
  let total = 0,
    count = 0;
  const files = lib.unzipSync(data, {
    filter: (f) => {
      if (++count > 4096) throw Error("Too many archive entries");
      if (
        !/^(mimetype|stack\.xml|mergedimage\.png|data\/[\w. /-]+\.png)$/i.test(
          f.name,
        )
      )
        return false;
      total += Math.max(f.originalSize, f.size);
      if (
        total > 96000000 ||
        (f.name === "stack.xml" && f.originalSize > 1000000)
      )
        throw Error("Layer archive is too large");
      return true;
    },
  });
  const type = dec.decode(files.mimetype || new Uint8Array()).trim();
  let pixels = 0;
  async function readPNG(src) {
    const png = files[src];
    if (
      !png ||
      png.length < 24 ||
      png[0] !== 137 ||
      dec.decode(png.subarray(1, 4)) !== "PNG"
    )
      throw Error("Missing or invalid layer PNG");
    const v = new DataView(png.buffer, png.byteOffset, png.length),
      w = v.getUint32(16),
      h = v.getUint32(20);
    checkSize(w, h);
    pixels += w * h;
    if (pixels > 48000000) throw Error("Too many layer pixels");
    return readBitmap(new Blob([png], { type: "image/png" }));
  }
  const merged = async () => ({
    drawing: flatDrawing(name, await readPNG("mergedimage.png")),
    notice: "Opened the merged image only",
  });
  if (type === "application/x-krita" || (place && files["mergedimage.png"]))
    return merged();
  if (!files["stack.xml"] || (type && type !== "image/openraster"))
    throw Error("Expected a SketchCraft, OpenRaster or Krita file");
  const root = parseArtworkXML(dec.decode(files["stack.xml"]), "image");
  const d = newStack(
    name,
    Number(root.getAttribute("w")),
    Number(root.getAttribute("h")),
  );
  const stack = root.firstElementChild;
  if (stack?.localName !== "stack" || !stack.children.length)
    throw Error("Missing OpenRaster stack");
  const layers = Array.from(stack.children);
  const blend = (node) =>
    (node.getAttribute("composite-op") || "svg:src-over")
      .replace(/^svg:/, "")
      .replace(/^src-over$/, "normal");
  if (
    layers.length > 129 ||
    layers.some(
      (n) =>
        n.localName !== "layer" ||
        !blendModes.includes(blend(n)) ||
        n.querySelector("mask"),
    )
  ) {
    if (files["mergedimage.png"]) return merged();
    throw Error(
      "Unsupported groups or blend modes. Save with a merged preview.",
    );
  }
  for (const [i, n] of layers.entries()) {
    const get = (k) => n.getAttribute(k);
    const surface = await readPNG(get("src"));
    addPixelLayer(
      d,
      {
        name: get("name"),
        opacity: Number(get("opacity") ?? 1),
        off: get("visibility") === "hidden",
        locked: get("edit-locked") === "true",
        blend: blend(n),
      },
      surface,
      Number(get("x")),
      Number(get("y")),
      i === layers.length - 1,
    );
  }
  return {
    drawing: d,
    notice: "OpenRaster · " + d.layers.length + " pixel layers",
  };
}
