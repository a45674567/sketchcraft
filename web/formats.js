// Local interchange. Always decode to a candidate before changing the open drawing.
const codecLoads = new Map();
function codecs(pdf = false) {
  const file = pdf ? "pdfcodec" : "codecs";
  if (!codecLoads.has(file)) {
    codecLoads.set(
      file,
      new Promise((resolve, reject) => {
        const s = document.createElement("script");
        s.src = window[file + "URL"] || file + ".js";
        s.onerror = () => {
          codecLoads.delete(file);
          reject(Error("Could not load the offline file reader"));
        };
        s.onload = () => {
          const lib = pdf ? window.SketchPDF : window.SketchCodecs;
          if (!lib) s.onerror();
          else resolve(lib);
        };
        document.head.append(s);
      }),
    );
  }
  return codecLoads.get(file);
}
function checkSize(w, h, max = 16777216) {
  if (
    !Number.isInteger(w) ||
    !Number.isInteger(h) ||
    w < 1 ||
    h < 1 ||
    w > 8192 ||
    h > 8192 ||
    w * h > max
  )
    throw Error(
      "Use an image up to 8192 px per side and " +
        Math.floor(max / 1e6) +
        " megapixels",
    );
}
function encodedCanvas(c, type = "image/png", quality = 0.94) {
  return new Promise((resolve, reject) =>
    c.toBlob(
      (blob) => {
        if (blob?.type === type) resolve(blob);
        else reject(Error("This device could not write " + type));
      },
      type,
      quality,
    ),
  );
}
function artboard(paper = true) {
  const surface = canvas(doc.width, doc.height),
    c = surface.getContext("2d");
  if (paper) {
    c.fillStyle = doc.paper;
    c.fillRect(0, 0, doc.width, doc.height);
  }
  scene(c, undefined, false, paper);
  return surface;
}
const outputs = {
  transparent: ["Transparent PNG", "image/png", "png"],
  jpg: ["JPEG · high quality", "image/jpeg", "jpg"],
  webp: ["WebP image", "image/webp", "webp"],
  psd: ["Photoshop · pixel layers", "image/vnd.adobe.photoshop", "psd"],
  ora: ["OpenRaster · pixel layers", "image/openraster", "ora"],
  pdf: ["PDF · single page", "application/pdf", "pdf"],
  tiff: ["TIFF · RGB", "image/tiff", "tiff"],
  gif: ["GIF · still image", "image/gif", "gif"],
  tga: ["TGA · transparent", "image/x-tga", "tga"],
  bmp: ["BMP · 24 bit", "image/bmp", "bmp"],
  png: ["PNG image", "image/png", "png"],
};
function formatMenu() {
  pop(
    $("export"),
    Object.entries(outputs)
      .filter(([k]) => k !== "png")
      .map(([key, [label]]) => [
        ["psd", "ora"].includes(key) ? "layers" : "image",
        label,
        () => exportFormat(key),
      ])
      .concat([
        ["ink", "SVGZ · compressed SVG", () => svg(true)],
        [
          "line",
          "DXF · shape centerlines",
          () => download(writeDXF(doc), doc.name + ".dxf"),
        ],
      ]),
  );
}
let converting = false;
async function convertFile(fn) {
  if (converting || gesture || committing)
    return toast("Finish the current action first");
  converting = true;
  try {
    await fn();
  } finally {
    converting = false;
  }
}
function exportFormat(key) {
  return convertFile(async () => {
    const source = doc,
      [, mime, ext] = outputs[key];
    const simple = ["png", "transparent", "webp", "jpg"].includes(key);
    checkSize(doc.width, doc.height, simple ? 48000000 : 16777216);
    const lib =
      simple || key === "tga" || key === "bmp" || key === "tiff"
        ? null
        : await codecs();
    if (doc !== source) throw Error("Drawing changed. Export again.");
    let blob;
    const page = artboard(key !== "transparent" && key !== "tga");
    if (simple) blob = await encodedCanvas(page, mime);
    else if (key === "psd" || key === "ora") {
      blob = new Blob([await writeLayers(source, page, key, lib)], {
        type: mime,
      });
    } else {
      const { width: w, height: h } = page;
      const rgba = page.getContext("2d").getImageData(0, 0, w, h).data;
      if (key === "pdf") blob = pdfBlob(w, h, rgba, lib);
      else if (key === "tga")
        blob = new Blob([tgaFile(w, h, rgba)], { type: mime });
      else if (key === "gif") {
        const palette = lib.quantize(rgba, 256),
          gif = lib.GIFEncoder();
        gif.writeFrame(lib.applyPalette(rgba, palette), w, h, { palette });
        gif.finish();
        blob = new Blob([gif.bytesView()], { type: mime });
      } else
        blob = new Blob(
          [key === "bmp" ? bitmapFile(w, h, rgba) : tiffFile(w, h, rgba)],
          { type: mime },
        );
    }
    if (blob.size > 64000000)
      throw Error("Export exceeds 64 MB. Choose a compressed format.");
    return download(
      blob,
      source.name + (key === "transparent" ? "-transparent" : "") + "." + ext,
    );
  });
}
// TGA supports either origin on each axis. Packet runs can span scanlines.
function readTGA(bytes) {
  if (bytes.length < 18) throw Error("Truncated TGA");
  const v = new DataView(bytes.buffer, bytes.byteOffset, bytes.length);
  const w = v.getUint16(12, true),
    h = v.getUint16(14, true);
  checkSize(w, h);
  const type = bytes[2],
    size = bytes[16] / 8,
    flags = bytes[17],
    gray = (type & 7) === 3;
  if (
    bytes[1] ||
    flags & 192 ||
    ![2, 3, 10, 11].includes(type) ||
    !(gray ? [1, 2] : [3, 4]).includes(size)
  )
    throw Error("Use a true-color or grayscale TGA");
  const surface = canvas(w, h),
    c = surface.getContext("2d"),
    im = c.createImageData(w, h);
  let i = 18 + bytes[0],
    pixel = 0;
  while (pixel < w * h) {
    const packet = type & 8 ? bytes[i++] : 0,
      run = (packet & 127) + 1,
      repeat = packet & 128;
    const end = i + (repeat ? 1 : run) * size;
    if (end > bytes.length || pixel + run > w * h)
      throw Error("Invalid TGA packet");
    for (let j = 0; j < run; j++, pixel++) {
      const x = pixel % w,
        y = Math.floor(pixel / w),
        p = i + (repeat ? 0 : j * size);
      const q =
        4 * ((flags & 32 ? y : h - y - 1) * w + (flags & 16 ? w - x - 1 : x));
      im.data[q] = bytes[p + (gray ? 0 : 2)];
      im.data[q + 1] = bytes[p + (gray ? 0 : 1)];
      im.data[q + 2] = bytes[p];
      im.data[q + 3] =
        size === (gray ? 2 : 4) && flags & 15 ? bytes[p + size - 1] : 255;
    }
    i = end;
  }
  c.putImageData(im, 0, 0);
  return surface;
}
function tgaFile(w, h, rgba) {
  const header = new Uint8Array(18);
  header.set([0, 0, 2]);
  header.set([w, w >> 8, h, h >> 8, 32, 40], 12);
  for (let i = 0; i < rgba.length; i += 4) {
    const r = rgba[i];
    rgba[i] = rgba[i + 2];
    rgba[i + 2] = r;
  }
  return new Blob([header, rgba]);
}
function bitmapFile(w, h, rgba) {
  const stride = (w * 3 + 3) & ~3,
    bytes = new Uint8Array(54 + h * stride),
    v = new DataView(bytes.buffer);
  bytes.set([66, 77]);
  for (const [offset, value] of [
    [2, bytes.length],
    [10, 54],
    [14, 40],
    [18, w],
    [22, h],
    [34, h * stride],
  ])
    v.setUint32(offset, value, true);
  v.setUint16(26, 1, true);
  v.setUint16(28, 24, true);
  for (let y = 0; y < h; y++)
    for (let x = 0; x < w; x++) {
      const i = (y * w + x) * 4,
        j = 54 + (h - 1 - y) * stride + x * 3;
      bytes[j] = rgba[i + 2];
      bytes[j + 1] = rgba[i + 1];
      bytes[j + 2] = rgba[i];
    }
  return bytes;
}
function rgbBytes(rgba) {
  const rgb = new Uint8Array((rgba.length / 4) * 3);
  for (let i = 0, j = 0; i < rgba.length; i += 4) {
    rgb[j++] = rgba[i];
    rgb[j++] = rgba[i + 1];
    rgb[j++] = rgba[i + 2];
  }
  return rgb;
}
function tiffFile(w, h, rgba) {
  // Baseline little-endian TIFF, one uncompressed interleaved RGB strip.
  const header = new Uint8Array(192),
    v = new DataView(header.buffer);
  const entries = [
    [256, 4, w],
    [257, 4, h],
    [258, 3, 170, 3],
    [259, 3, 1],
    [262, 3, 2],
    [273, 4, 192],
    [277, 3, 3],
    [278, 4, h],
    [279, 4, w * h * 3],
    [282, 5, 176],
    [283, 5, 184],
    [284, 3, 1],
    [296, 3, 2],
  ];
  header.set([73, 73, 42, 0, 8, 0, 0, 0, entries.length]);
  entries.forEach(([tag, type, value, n = 1], i) => {
    const offset = 10 + i * 12;
    v.setUint16(offset, tag, true);
    v.setUint16(offset + 2, type, true);
    v.setUint32(offset + 4, n, true);
    v.setUint32(offset + 8, value, true);
  });
  header.set(
    [8, 0, 8, 0, 8, 0, 144, 0, 0, 0, 1, 0, 0, 0, 144, 0, 0, 0, 1, 0, 0, 0],
    170,
  );
  return new Blob([header, rgbBytes(rgba)]);
}
function readTiff(data, lib) {
  const opts = { pages: [0] },
    [info] = lib.decodeTIFF(data, { ...opts, ignoreImageData: true });
  const { width: w, height: h, components: n, bitsPerSample: bits } = info;
  checkSize(w, h);
  if (
    ![1, 8, 16, 32].includes(bits) ||
    ![0, 1, 2, 3].includes(info.type) ||
    n < 1 ||
    n > 4 ||
    w * h * n * bits > 536870912
  )
    throw Error("Use an RGB or grayscale TIFF");
  const [page] = lib.decodeTIFF(data, opts);
  const surface = canvas(w, h),
    c = surface.getContext("2d"),
    image = c.createImageData(w, h);
  const palette = page.type === 3 ? page.palette : null;
  if (page.type === 3 && !palette) throw Error("TIFF palette missing");
  const scale = bits === 1 || bits === 32 ? 255 : bits === 16 ? 1 / 257 : 1;
  for (let i = 0, j = 0; i < page.data.length; i += n, j += 4) {
    for (let k = 0; k < 3; k++)
      image.data[j + k] = palette
        ? palette[page.data[i]][k] / 257
        : page.data[i + (n < 3 ? 0 : k)] * scale;
    image.data[j + 3] = page.alpha ? page.data[i + n - 1] * scale : 255;
  }
  c.putImageData(image, 0, 0);
  return surface;
}
function imageObject(surface, x = 0, y = 0) {
  const mark = capture(surface.getContext("2d"), x, y);
  if (!mark.tiles[0][2]) throw Error("Could not encode image");
  return mark;
}
function flatDrawing(name, surface) {
  const { width, height } = surface;
  checkSize(width, height);
  return {
    version: 1,
    width,
    height,
    name,
    paper: "#ffffff",
    layers: [{ name, opacity: 1, items: [imageObject(surface)] }],
  };
}
async function readBitmap(file, scaleToFit = false) {
  const image = await createImageBitmap(file);
  try {
    const { width, height } = image;
    const k = scaleToFit
      ? Math.min(
          1,
          doc.width / width,
          doc.height / height,
          3000 / Math.max(width, height),
        )
      : 1;
    const w = Math.max(1, Math.round(width * k)),
      h = Math.max(1, Math.round(height * k));
    checkSize(w, h);
    const surface = canvas(w, h);
    surface.getContext("2d").drawImage(image, 0, 0, w, h);
    return surface;
  } finally {
    image.close();
  }
}
async function readArtwork(file, place) {
  const name = file.name.replace(/\.[^.]+$/, "").slice(0, 90) || "Imported";
  const ext = file.name.split(".").pop().toLowerCase();
  const bytes = new Uint8Array(await file.slice(0, 1024).arrayBuffer());
  const head = dec.decode(bytes);
  const data = async () => new Uint8Array(await file.arrayBuffer());
  let surface,
    notice = "";
  if (ext === "dxf") return readDXF(name, await file.text());
  if (head.startsWith("8BPS"))
    return readPhotoshop(name, await data(), place, await codecs());
  if (head.startsWith("PK")) {
    if (
      ext === "sketchcraft" ||
      dec.decode(bytes.subarray(30, 43)) === "manifest.json"
    ) {
      if (place)
        throw Error("Open SketchCraft projects using Open drawing or image");
      const drawing = unpack(await file.arrayBuffer());
      await prepare(drawing);
      return { drawing };
    }
    return readArchive(name, await data(), place, await codecs());
  }
  if (head.startsWith("%PDF-")) {
    surface = await readPDF(await data());
    if (!surface) return {};
    notice = "PDF page imported as pixels";
  } else if (ext === "ai")
    throw Error(
      "Save Illustrator files with PDF compatibility enabled or export as SVG",
    );
  else if (bytes[0] === 31 && bytes[1] === 139)
    return readSVG(name, await inflateSVG(file), place, await codecs());
  else if (ext === "tga" || ext === "targa") surface = readTGA(await data());
  else if (
    ext === "svg" ||
    (head.trimStart().startsWith("<") && /<svg[\s>]/i.test(head))
  )
    return readSVG(name, await file.text(), place, await codecs());
  else if (head.startsWith("II*") || head.startsWith("MM\0*")) {
    surface = readTiff(await data(), await codecs());
    notice = "TIFF · first image imported";
  } else {
    if (head.startsWith("GIF")) notice = "GIF · first frame imported";
    try {
      surface = await readBitmap(file, place);
    } catch (error) {
      if (!native?.decodePhoto || !["heif", "heic", "avif"].includes(ext))
        throw error.name === "InvalidStateError"
          ? Error("Unsupported or damaged image. Try a PNG or PSD copy.")
          : error;
      if (file.size > 16000000) throw Error("Use a HEIF photo under 16 MB");
      const payload = await blobBase64(file);
      const png = native.decodePhoto(payload);
      if (!png) throw Error("Photo format unavailable on this device");
      surface = await readBitmap(
        new Blob([Uint8Array.from(atob(png), (c) => c.charCodeAt(0))], {
          type: "image/png",
        }),
        place,
      );
    }
  }
  if (place) return { surface, notice };
  return { drawing: flatDrawing(name, surface), notice };
}
function fileOpen(place = false) {
  if (place && !writable()) return;
  const input = $("file");
  input.value = "";
  input.accept =
    (place ? "" : ".sketchcraft,") +
    ".dxf,.psd,.ora,.kra,.tiff,.tif,.svg,.svgz,.pdf,.ai,.heic,.heif,.avif,.tga,.targa,.bmp,.gif,.png,.jpg,.jpeg,.webp,image/*,application/pdf,application/zip,application/octet-stream";
  input.onchange = guarded(() => {
    const file = input.files[0];
    if (file) return importArtwork(file, place);
  });
  input.click();
}
function importArtwork(file, place = false) {
  return convertFile(async () => {
    if (!file.size || file.size > 64000000)
      throw Error("Choose a file up to 64 MB");
    const source = doc,
      index = active;
    const { drawing, notice, surface } = await readArtwork(file, place);
    if (!drawing && !surface) return;
    if (doc !== source || gesture || committing || active !== index)
      throw Error("Drawing changed. Import again.");
    if (drawing) validate(drawing);
    if (place) {
      if (!writable()) return;
      const { width: w, height: h } = surface || drawing;
      const k = Math.min(
        1,
        doc.width / w,
        doc.height / h,
        3000 / Math.max(w, h),
      );
      // Reuse a decoded bitmap when it already fits the layer.
      const target =
        surface && k === 1
          ? surface
          : canvas(
              Math.max(1, Math.round(w * k)),
              Math.max(1, Math.round(h * k)),
            );
      if (target !== surface) {
        const c = target.getContext("2d");
        c.scale(k, k);
        if (surface) c.drawImage(surface, 0, 0);
        else
          for (const l of drawing.layers.slice().reverse()) {
            if (l.off) continue;
            c.globalAlpha = l.opacity;
            c.globalCompositeOperation =
              l.blend === "normal" || !l.blend ? "source-over" : l.blend;
            drawLayer(c, l);
          }
      }
      const mark = imageObject(
        target,
        (doc.width - target.width) / 2,
        (doc.height - target.height) / 2,
      );
      append(mark);
      if (doc !== source) setTool("select");
    } else replaceDoc(drawing);
    if (doc !== source)
      toast(
        notice || (place ? "Placed as one image" : "Opened " + drawing.name),
      );
  });
}
function brushFiles(at) {
  pop(at, [
    [
      "open",
      "Import brush library…",
      () => {
        const input = $("file");
        input.value = "";
        input.accept =
          ".skbrushes,.json,application/json,application/octet-stream";
        input.onchange = guarded(async () => {
          const f = input.files[0];
          if (!f) return;
          if (f.size > 256000) throw Error("Brush library too large");
          importBrushes(JSON.parse(await f.text()));
        });
        input.click();
      },
    ],
    [
      "save",
      "Export saved brushes",
      () => {
        if (!savedBrushes.length)
          return toast("Save a brush in Brush studio first");
        return download(
          new Blob(
            [
              JSON.stringify({
                format: "SketchCraft brushes",
                version: 1,
                brushes: savedBrushes,
              }),
            ],
            { type: "application/json" },
          ),
          "SketchCraft.skbrushes",
        );
      },
    ],
  ]);
}
function importBrushes(pack) {
  if (
    pack?.format !== "SketchCraft brushes" ||
    pack.version !== 1 ||
    !Array.isArray(pack.brushes) ||
    !pack.brushes.length ||
    pack.brushes.length > 24 ||
    !pack.brushes.every((b) => validBrush(b) && b.name.trim())
  )
    throw Error("Invalid brush library");
  const names = new Set(
    [...factory, ...savedBrushes].map((b) => b.name.toLowerCase()),
  );
  const add = [];
  for (const b of pack.brushes) {
    const key = b.name.trim().toLowerCase();
    if (names.has(key)) continue;
    add.push({ ...b, name: b.name.trim() });
    names.add(key);
  }
  if (add.length + savedBrushes.length > 24)
    throw Error("Not enough room for these brushes. Limit is 24.");
  if (add.length) storeBrushes([...add, ...savedBrushes]);
  toast(
    "Added " +
      add.length +
      " brushes · " +
      (pack.brushes.length - add.length) +
      " duplicate names skipped",
  );
}
