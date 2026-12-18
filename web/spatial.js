// Item arrays are immutable history snapshots. Slots stay stable when a layer grows,
// so putting a stroke at the top of the document doesn't renumber every other layer.
let spatialLayers = [],
  positions = [],
  lastView = null;
function rebuildSpatial() {
  indexed = [];
  positions = [];
  spatialLayers = doc.layers.map((layer, i) => ({
    items: layer.items,
    slots: layer.items.map((o, j) => {
      positions.push({ i, j });
      return indexed.push(o) - 1;
    }),
  }));
  engine({ op: "index", boxes: indexed.map(box) });
}
function patchSpatial() {
  if (spatialLayers.length !== doc.layers.length) return false;
  const edits = [];
  let next = indexed.length;
  for (let i = 0; i < doc.layers.length; i++) {
    const old = spatialLayers[i],
      items = doc.layers[i].items;
    if (old.items === items) continue;
    if (items.length < old.items.length) return false;
    for (let j = 0; j < items.length; j++) {
      if (items[j] === old.items[j]) continue;
      if (edits.length >= 256) return false;
      edits.push({ i, j, slot: old.slots[j] ?? next++, mark: items[j] });
    }
  }
  if (edits.length)
    engine({ op: "patch", updates: edits.map((e) => [e.slot, box(e.mark)]) });
  for (const { i, j, slot, mark } of edits) {
    indexed[slot] = mark;
    positions[slot] = { i, j };
    spatialLayers[i].slots[j] = slot;
  }
  spatialLayers.forEach((s, i) => (s.items = doc.layers[i].items));
  return true;
}
function spatialQuery(rect, view = false) {
  if (dirtyIndex) {
    if (!patchSpatial()) rebuildSpatial();
    dirtyIndex = false;
    lastView = null;
  }
  if (
    view &&
    lastView &&
    lastView.pick === selected &&
    rect.every((v, i) => v === lastView.rect[i])
  )
    return lastView.groups;
  const groups = new Map();
  const slots = engine({ op: "query", rect });
  if (view && selected) {
    const j = doc.layers[active].items.indexOf(selected);
    if (j >= 0) {
      const slot = spatialLayers[active].slots[j];
      if (!slots.includes(slot)) slots.push(slot);
    }
  }
  // R-tree results are unordered. Restore paint order only within the visible set.
  slots.sort((a, b) => positions[a].j - positions[b].j);
  for (const slot of slots) {
    const layer = doc.layers[positions[slot].i];
    if (layer.off) continue;
    if (!groups.has(layer)) groups.set(layer, []);
    groups.get(layer).push(indexed[slot]);
  }
  if (view) lastView = { pick: selected, rect, groups };
  return groups;
}
const thumbs = new WeakMap();
// Only immutable appends qualify. A mask must be composited after the new mark.
function prepareThumbnail(old, items) {
  const cached = thumbs.get(old),
    last = items.at(-1);
  if (
    !cached ||
    cached.masked ||
    isMask(last.kind) ||
    cached.w !== doc.width ||
    cached.h !== doc.height
  )
    return;
  const thumb = canvas(84, 66),
    c = thumb.getContext("2d");
  c.drawImage(cached.thumb, 0, 0);
  c.scale(84 / doc.width, 66 / doc.height);
  drawItem(c, last);
  thumbs.set(items, { ...cached, thumb });
}
function layerThumbnail(l) {
  let cached = thumbs.get(l.items);
  if (
    !cached ||
    cached.w !== doc.width ||
    cached.h !== doc.height ||
    cached.off !== !!l.maskOff
  ) {
    const thumb = canvas(84, 66),
      c = thumb.getContext("2d");
    c.scale(84 / doc.width, 66 / doc.height);
    drawLayer(c, l);
    cached = {
      thumb,
      w: doc.width,
      h: doc.height,
      off: !!l.maskOff,
      masked: l.items.some((o) => isMask(o.kind)),
    };
    thumbs.set(l.items, cached);
  }
  return cached;
}

// Retain just the most recent serialized layers, never all undo snapshots.
// Compose the same JSON key order and measure exact UTF-8 lengths for import limits.
let recentLayers = new Map();
function serializeChange(next) {
  const retained = new Map();
  let pixels = 0,
    bytes = 0;
  const parts = next.layers.map((l, i) => {
    let part = recentLayers.get(l);
    if (!part) {
      const prev = doc?.layers[i]?.items,
        old = recentLayers.get(doc?.layers[i]);
      const append =
        old &&
        l.items.length === prev.length + 1 &&
        prev.every((o, j) => o === l.items[j]);
      // Keep the array content separate so appending need only encode the new mark.
      const items = append ? [l.items.at(-1)] : l.items;
      const suffix = JSON.stringify(items).slice(1, -1);
      const join = append && prev.length ? "," : "";
      const content = append ? old.content + join + suffix : suffix;
      const contentBytes =
        (append ? old.contentBytes : 0) +
        join.length +
        enc.encode(suffix).length;
      let count = append ? old.pixels : 0;
      for (const o of items)
        if (o.tiles)
          for (const tile of o.tiles) {
            const image = bitmap.get(tile);
            count += image.width * image.height;
          }
      const fields = objectFields(l, "items", content);
      part = {
        text: fields.text,
        bytes: fields.bytes + contentBytes,
        pixels: count,
        content,
        contentBytes,
      };
      if (append) prepareThumbnail(prev, l.items);
    }
    retained.set(l, part);
    pixels += part.pixels;
    bytes += part.bytes;
    return part.text;
  });
  const result = objectFields(next, "layers", parts.join(","));
  bytes += result.bytes + Math.max(0, parts.length - 1);
  if (bytes > 32000000) {
    toast("32 MB project limit reached. Edit skipped.");
    return null;
  }
  if (pixels > 48000000) {
    toast("Pixel storage limit reached. Edit skipped.");
    return null;
  }
  recentLayers = retained;
  return result.text;
}
// Preserve field order and measure just the envelope, excluding array elements.
function objectFields(obj, key, content) {
  const fields = [],
    keys = Object.keys(obj);
  let index;
  for (const k of keys) {
    if (k === key) index = fields.length;
    const value = k === key ? "[]" : JSON.stringify(obj[k]);
    if (value !== undefined) fields.push(JSON.stringify(k) + ":" + value);
  }
  const bytes = enc.encode("{" + fields.join(",") + "}").length;
  fields[index] = JSON.stringify(key) + ":[" + content + "]";
  return { text: "{" + fields.join(",") + "}", bytes };
}
