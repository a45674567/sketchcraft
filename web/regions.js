// Active-layer pixels in a finite document-space rectangle, independent of zoom.
function layerRegion(x, y, w, h) {
  if (w < 1 || h < 1 || w * h > 8388608 || w > 8192 || h > 8192)
    throw Error("Choose a region of up to 8 megapixels");
  const c = canvas(w, h).getContext("2d", { willReadFrequently: true });
  c.translate(-x, -y);
  for (let o of doc.layers[active].items) {
    if (isMask(o.kind)) continue;
    let [l, t, r, b] = box(o);
    if (r >= x && l <= x + w && b >= y && t <= y + h) drawItem(c, o);
  }
  c.resetTransform();
  return c;
}
function capture(c, x, y, kind = "image", opacity = 1) {
  const img = c.canvas,
    t = [x, y, img.toDataURL().split(",")[1]];
  bitmap.set(t, img);
  return {
    kind,
    alpha: opacity,
    color,
    box: [x, y, x + img.width, y + img.height],
    tiles: [t],
  };
}
// A four-connected flood. State is marked at enqueue time so each pixel enters once.
function bucket([u, v]) {
  const x = Math.floor(u),
    y = Math.floor(v),
    w = doc.width,
    h = doc.height;
  if (x < 0 || x >= w || y < 0 || y >= h)
    return toast("Fill inside the artboard");
  const c = layerRegion(0, 0, w, h),
    image = c.getImageData(0, 0, w, h),
    pixels = image.data;
  const start = y * w + x,
    target = pixels.slice(start * 4, start * 4 + 4);
  const queue = new Uint32Array(w * h),
    marked = new Uint8Array(w * h);
  let head = 0,
    tail = 0,
    left = x,
    top = y,
    right = x,
    bottom = y;
  function visit(i) {
    if (marked[i]) return;
    marked[i] = 1;
    let j = i * 4;
    for (let k = 0; k < 4; k++)
      if (Math.abs(pixels[j + k] - target[k]) > 12) return;
    queue[tail++] = i;
  }
  visit(start);
  while (head < tail) {
    const i = queue[head++],
      a = i % w,
      b = Math.floor(i / w);
    left = Math.min(left, a);
    right = Math.max(right, a);
    top = Math.min(top, b);
    bottom = Math.max(bottom, b);
    if (a > 0) visit(i - 1);
    if (a + 1 < w) visit(i + 1);
    if (b > 0) visit(i - w);
    if (b + 1 < h) visit(i + w);
  }
  const width = right - left + 1,
    height = bottom - top + 1;
  const out = canvas(width, height).getContext("2d"),
    patch = out.createImageData(width, height);
  const rgb = color.match(/\w\w/g).map((v) => parseInt(v, 16));
  for (let z = 0; z < tail; z++) {
    let i = queue[z],
      offset = ((Math.floor(i / w) - top) * width + ((i % w) - left)) * 4;
    patch.data[offset] = rgb[0];
    patch.data[offset + 1] = rgb[1];
    patch.data[offset + 2] = rgb[2];
    patch.data[offset + 3] = 255;
  }
  out.putImageData(patch, 0, 0);
  append(capture(out, left, top, "image", alpha));
}
function lassoPath(points) {
  const path = new Path2D();
  for (const [x, y] of points) path.lineTo(x, y);
  path.closePath();
  return path;
}
// Preserve original layer objects below a mask and movable selection.
function lift(points) {
  if (points.length < 3) return;
  let x = Infinity,
    y = Infinity,
    r = -Infinity,
    b = -Infinity;
  for (let [u, v] of points) {
    x = Math.min(x, Math.floor(u));
    y = Math.min(y, Math.floor(v));
    r = Math.max(r, Math.ceil(u));
    b = Math.max(b, Math.ceil(v));
  }
  const w = r - x,
    h = b - y,
    cut = layerRegion(x, y, w, h);
  const mask = canvas(w, h).getContext("2d");
  mask.translate(-x, -y);
  mask.fill(lassoPath(points));
  cut.globalCompositeOperation = "destination-in";
  cut.drawImage(mask.canvas, 0, 0);
  if (
    !new Uint32Array(cut.getImageData(0, 0, w, h).data.buffer).some(
      (n) => n !== 0,
    )
  )
    return toast("Nothing selected on this layer");
  const item = capture(cut, x, y);
  setTool("select");
  layerChange(
    {
      items: [...doc.layers[active].items, capture(mask, x, y, "erase"), item],
    },
    active,
    item,
  );
}
