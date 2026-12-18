// Exercise the Android bridge protocol without a JVM or a Vulkan adapter.
const assert = require("node:assert/strict");
const vm = require("node:vm");
const fs = require("node:fs");
const sent = [],
  enabled = [],
  classes = new Set();
const mark = { kind: "ink", d: "M0 0L1 1", alpha: 1, color: "#123456" };
const visible = new Set([mark]);
const ui = vm.createContext({
  window: {},
  ready: true,
  dark: false,
  isMask: (k) => k === "maskHide" || k === "maskRestore",
  penPrefs: { gpu: true },
  stage: { getBoundingClientRect: () => ({ top: 64 }) },
  document: {
    documentElement: {
      classList: {
        add: (x) => classes.add(x),
        remove: (x) => classes.delete(x),
      },
    },
  },
  doc: {
    width: 200,
    height: 200,
    paper: "#ffffff",
    layers: [{ items: [mark], opacity: 1 }],
  },
  innerWidth: 1280,
  innerHeight: 800,
  angle: 0,
  cx: 200,
  cy: 200,
  zoom: 1,
  gesture: null,
  selected: null,
  objectTransform: () => [1, 0, 0, 1, 0, 0],
  native: {
    render: (epoch, s) => sent.push([epoch, JSON.parse(s)]),
    enableGpu: (value) => enabled.push(value),
  },
  invalidate() {},
  toast() {},
  setTimeout,
  clearTimeout,
});
vm.runInContext(fs.readFileSync("web/viewport.js", "utf8"), ui);
const status = ui.window.gpuStatus;
const draw = () => ui.renderNative(visible);
ui.startViewport(true);
assert.equal(draw(), false);
status(1, "ready");
assert.equal(draw(), false);
assert.equal(draw(), false);
assert.equal(sent.length, 1);
assert.equal(sent[0][1].add.length, 1);
status(1, "presented");
assert.ok(classes.has("native-view"));
assert.equal(draw(), true);
assert.equal(sent[1][1].add.length, 0);
status(2, "paused");
status(1, "presented");
assert.equal(draw(), false);
assert.ok(!classes.has("native-view"));
status(3, "ready");
draw();
assert.equal(sent[2][1].add.length, 1);
status(3, "retry");
draw();
assert.equal(sent[3][1].add.length, 1);
status(3, "presented");
assert.equal(draw(), true);
status(3, "failed");
status(3, "ready");
assert.equal(draw(), false);
assert.ok(!classes.has("native-view"));
assert.deepEqual(enabled, [true, false]);
ui.startViewport(true);
status(4, "ready");
draw();
assert.equal(sent.at(-1)[1].add.length, 1);
status(4, "presented");
ui.shapes = ["line", "rect", "ellipse"];
ui.pending = false;
ui.dirtyIndex = false;
ui.active = 0;
ui.gesture = {
  type: "pen",
  mode: "draw",
  stroke: { kind: "ink", points: [[1, 1, 1, 0, 0, 0]] },
};
ui.inkChanged();
ui.flushInk();
assert.equal(sent.at(-1)[1].live.offset, 0);
const before = sent.length;
ui.gesture.stroke.points.push([2, 2, 1, 0, 0, 5]);
ui.inkChanged();
ui.flushInk();
ui.gesture.predicted = [3, 3, 1, 0, 0, 10];
ui.penPrefs.prediction = true;
assert.equal(sent.length, before);
status(4, "presented");
assert.equal(sent.length, before + 1);
assert.equal(sent.at(-1)[1].live.offset, 1);
assert.equal(sent.at(-1)[1].live.points.length, 1);
assert.equal(sent.at(-1)[1].live.prediction[0], 3);
status(4, "presented");
ui.startViewport(false);
assert.equal(draw(), false);
assert.ok(!classes.has("native-view"));
console.log(
  "PASS: frame coalescing, delta uploads, surface recreation, retry, stale responses, fallback and restart",
);
