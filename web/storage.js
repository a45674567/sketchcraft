const enc = new TextEncoder(),
  dec = new TextDecoder(),
  native = window.Studio;
const blendModes = [
  "normal",
  "multiply",
  "screen",
  "overlay",
  "darken",
  "lighten",
  "soft-light",
  "difference",
];
let bridge;
async function startEngine() {
  if (native) bridge = (text) => native.command(text);
  else {
    const {
      instance: { exports: e },
    } = await WebAssembly.instantiate(
      await (await fetch(window.bundledEngine || "engine.wasm")).arrayBuffer(),
    );
    bridge = (text) => {
      const bytes = enc.encode(text),
        ptr = e.reserve(bytes.length);
      new Uint8Array(e.memory.buffer, ptr, bytes.length).set(bytes);
      const n = e.invoke();
      return dec.decode(new Uint8Array(e.memory.buffer, e.result(), n));
    };
  }
}
function engine(cmd) {
  const v = JSON.parse(bridge(JSON.stringify(cmd)));
  if (!v || v.error) throw Error(v?.error || "Engine failed");
  return v;
}
let db;
async function openStore() {
  if (native) return native.last();
  return new Promise((ok, fail) => {
    let req = indexedDB.open("SketchCraft", 1);
    req.onupgradeneeded = () => req.result.createObjectStore("studio");
    req.onerror = () => fail(req.error);
    req.onsuccess = () => {
      db = req.result;
      let get = db.transaction("studio").objectStore("studio").get("last");
      get.onsuccess = () => ok(get.result);
      get.onerror = () => fail(get.error);
    };
  });
}
function writeStore(s) {
  if (native)
    return native.save(s)
      ? Promise.resolve()
      : Promise.reject(Error("Storage full"));
  return new Promise((ok, fail) => {
    const t = db.transaction("studio", "readwrite");
    t.objectStore("studio").put(s, "last");
    t.oncomplete = ok;
    t.onabort = () => fail(t.error);
  });
}
function blobBase64(blob) {
  return new Promise((resolve, reject) => {
    const reader = new FileReader();
    reader.onload = () => resolve(reader.result.split(",")[1]);
    reader.onerror = () => reject(Error("Could not read file data"));
    reader.readAsDataURL(blob);
  });
}
let transferring = false;
async function sendExport(bridge, blob, name) {
  if (transferring) throw Error("Finish saving the current file first");
  if (!blob.size || blob.size > 64000000)
    throw Error("Choose a file up to 64 MB");
  transferring = true;
  const step = 384 * 1024;
  try {
    for (let offset = 0; offset < blob.size; offset += step) {
      const data = await blobBase64(blob.slice(offset, offset + step));
      if (!bridge.exportChunk(name, blob.type, blob.size, offset, data))
        throw Error("Unable to prepare export");
    }
  } catch (error) {
    bridge.cancelExport();
    throw error;
  } finally {
    transferring = false;
  }
}
async function download(blob, name) {
  if (native) return sendExport(native, blob, name);
  let a = document.createElement("a");
  a.href = URL.createObjectURL(blob);
  a.download = name;
  a.click();
  setTimeout(() => URL.revokeObjectURL(a.href), 30000);
}
// v1 uses two uncompressed ZIP entries, no paths, descriptors, encryption or ZIP64.
const crcTable = Array.from({ length: 256 }, (_, v) => {
  for (let i = 0; i < 8; i++) v = (v >>> 1) ^ (v & 1 ? 0xedb88320 : 0);
  return v;
});
function crc(bytes) {
  let n = -1;
  for (let b of bytes) n = (n >>> 8) ^ crcTable[(n ^ b) & 255];
  return (n ^ -1) >>> 0;
}
function pack(doc) {
  const files = [
    ["manifest.json", { format: "SketchCraft", version: 1 }],
    ["document.json", doc],
  ];
  const body = [],
    dir = [];
  let offset = 0,
    dsize = 0;
  for (let [key, value] of files) {
    const data = enc.encode(JSON.stringify(value)),
      name = enc.encode(key);
    if (data.length > 32000000) throw Error("32 MB project limit exceeded");
    const h = new DataView(new ArrayBuffer(30)),
      c = new DataView(new ArrayBuffer(46));
    h.setUint32(0, 0x04034b50, true);
    h.setUint16(4, 20, true);
    h.setUint16(12, 33, true);
    h.setUint32(14, crc(data), true);
    h.setUint32(18, data.length, true);
    h.setUint32(22, data.length, true);
    h.setUint16(26, name.length, true);
    c.setUint32(0, 0x02014b50, true);
    c.setUint16(4, 20, true);
    new Uint8Array(c.buffer, 6, 26).set(new Uint8Array(h.buffer, 4));
    c.setUint32(42, offset, true);
    body.push(h, name, data);
    dir.push(c, name);
    offset += 30 + name.length + data.length;
    dsize += 46 + name.length;
  }
  const end = new DataView(new ArrayBuffer(22));
  end.setUint32(0, 0x06054b50, true);
  end.setUint16(8, 2, true);
  end.setUint16(10, 2, true);
  end.setUint32(12, dsize, true);
  end.setUint32(16, offset, true);
  return new Blob([...body, ...dir, end], { type: "application/zip" });
}
function unpack(buf) {
  let offset = 0,
    v = new DataView(buf),
    out;
  const check = (valid) => {
    if (!valid) throw Error("Damaged or unsupported SketchCraft archive");
  };
  for (let key of ["manifest.json", "document.json"]) {
    const n = v.getUint32(offset + 18, true),
      k = v.getUint16(offset + 26, true);
    check(
      v.getUint32(offset, true) === 0x04034b50 &&
        v.getUint32(offset + 6, true) === 0 &&
        v.getUint16(offset + 28, true) === 0 &&
        n <= 32000000 &&
        n === v.getUint32(offset + 22, true),
    );
    check(dec.decode(new Uint8Array(buf, offset + 30, k)) === key);
    let data = new Uint8Array(buf, offset + 30 + k, n);
    check(crc(data) === v.getUint32(offset + 14, true));
    out = JSON.parse(dec.decode(data));
    if (offset === 0) check(out.format === "SketchCraft" && out.version === 1);
    offset += 30 + k + n;
  }
  check(
    v.getUint32(offset, true) === 0x02014b50 &&
      v.getUint32(buf.byteLength - 22, true) === 0x06054b50 &&
      v.getUint32(buf.byteLength - 6, true) === offset,
  );
  return out;
}
function validate(d) {
  function check(ok) {
    if (!ok) throw Error("Invalid or unsupported document");
  }
  const colour = (c) => /^#[\da-f]{6}$/i.test(c),
    range = (n, lo, hi) => Number.isFinite(n) && n >= lo && n <= hi;
  check(
    d.version === 1 &&
      typeof d.name === "string" &&
      d.name.length <= 100 &&
      range(d.width, 1, 8192) &&
      range(d.height, 1, 8192) &&
      colour(d.paper),
  );
  check(Array.isArray(d.layers) && d.layers.length && d.layers.length <= 128);
  let count = 0,
    pixels = 0;
  for (const l of d.layers) {
    check(
      Array.isArray(l.items) &&
        typeof l.name === "string" &&
        l.name.length <= 100 &&
        range(l.opacity, 0, 1) &&
        blendModes.includes(l.blend ?? "normal"),
    );
    for (const o of l.items) {
      check(
        ++count <= 100000 &&
          [
            "ink",
            "pencil",
            "marker",
            "paint",
            "soft",
            "erase",
            "maskHide",
            "maskRestore",
            "line",
            "curve",
            "ellipse",
            "rect",
            "path",
            "image",
          ].includes(o.kind),
      );
      check(
        Array.isArray(o.box) &&
          o.box.length === 4 &&
          o.box.every((n) => range(n, -1.01e12, 1.01e12)) &&
          range(o.alpha, 0, 1) &&
          colour(o.color),
      );
      check(
        range(o.x ?? 0, -1e12, 1e12) &&
          range(o.y ?? 0, -1e12, 1e12) &&
          range(o.scale ?? 1, 0.01, 100),
      );
      if (o.d !== undefined)
        check(
          typeof o.d === "string" &&
            /^[ MmLlAaCcQqSsTtHhVvZzEe0-9+.,-]+$/.test(o.d),
        );
      if (o.kind === "curve") check(validCurve(o));
      if (isMask(o.kind))
        check(
          !o.tiles &&
            typeof o.d === "string" &&
            !o.x &&
            !o.y &&
            (o.scale ?? 1) === 1,
        );
      if (o.tip !== undefined)
        check(
          o.kind === "paint" &&
            validBrush({ tip: o.tip, name: o.brushName, width: o.width }),
        );
      if (o.width !== undefined) check(range(o.width, 0.1, 256));
      if (o.kind === "pencil") check(Number.isInteger(o.seed));
      if (o.points)
        check(
          Array.isArray(o.points) &&
            o.points.length <= 32768 &&
            o.points.every(
              (p) =>
                Array.isArray(p) && p.length === 6 && p.every(Number.isFinite),
            ),
        );
      if (o.tiles) {
        check(Array.isArray(o.tiles) && o.tiles.length <= 128);
        for (const t of o.tiles) {
          check(
            Array.isArray(t) &&
              t.length === 3 &&
              range(t[0], -1.01e12, 1.01e12) &&
              range(t[1], -1.01e12, 1.01e12) &&
              typeof t[2] === "string" &&
              /^[A-Za-z0-9+/]+=*$/.test(t[2]),
          );
          const s = atob(t[2].slice(0, 32)),
            a = new DataView(Uint8Array.from(s, (x) => x.charCodeAt(0)).buffer);
          check(
            a.getUint32(0) === 0x89504e47 && a.getUint32(12) === 0x49484452,
          );
          const w = a.getUint32(16),
            h = a.getUint32(20);
          pixels += w * h;
          check(w && h && w <= 8192 && h <= 8192 && pixels <= 48000000);
        }
      } else check(typeof o.d === "string");
    }
  }
  return d;
}
