const assert = require("node:assert/strict");
const vm = require("node:vm");
const fs = require("node:fs");
const env = vm.createContext({ zoom: 1, doc: { layers: [] } });
vm.runInContext(
  fs.readFileSync("web/shapes.js", "utf8") + ";globalThis.options=snap",
  env,
);
const kind = (pts) => env.recognizeShape(pts, 1)?.kind;
const square = [
  [0, 0],
  [100, 0],
  [100, 100],
  [0, 100],
  [0, 0],
];
const circle = Array.from({ length: 51 }, (_, i) => [
  80 * Math.sin((i * Math.PI) / 25),
  40 * Math.cos((i * Math.PI) / 25),
]);
assert.equal(kind(square), "rect");
assert.equal(kind(circle), "ellipse");
assert.equal(kind(circle.slice().reverse()), "ellipse");
assert.equal(
  kind([
    [0, 0],
    [50, 2],
    [100, -1],
  ]),
  "line",
);
for (const pts of [
  circle.slice(0, 28),
  [
    [0, 0],
    [50, 100],
    [100, 0],
    [0, 0],
  ],
  square.concat(square),
  [
    [0, 0],
    [2, 1],
    [0, 2],
  ],
])
  assert.equal(kind(pts), undefined);
const fit = (type, a, b, targets = []) =>
  Array.from(
    env
      .fitShape(
        {
          targets,
          stroke: {
            points: [
              [0, 0, 1, 0, 0, 0],
              [0, 0, 1, 0, 0, 30],
            ],
          },
        },
        type,
        a,
        b,
      )
      .points.at(-1)
      .slice(0, 2),
  );
assert.deepEqual(fit("ellipse", [0, 0], [100, 105]), [105, 105]);
assert.deepEqual(fit("line", [0, 0], [91, 94], [[92, 98]]), [92, 98]);
env.zoom = 5;
assert.deepEqual(fit("line", [0, 0], [91, 94], [[92, 98]]), [91, 94]);
Object.assign(env.options, { angle: 45, grid: true, step: 20 });
assert.deepEqual(fit("line", [0, 0], [-98, 75]), [-100, 100]);
assert.deepEqual(fit("line", [0, 0], [105, 18]), [100, 0]);
console.log(
  "PASS: recognition, open paths, scribbles, snapping, angle constraints, zoom and negative coordinates",
);
