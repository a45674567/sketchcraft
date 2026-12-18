// UI work on a sparse drawing. No filesystem or display latency is included.
const { chromium } = require("playwright");
(async () => {
  const browser = await chromium.launch({
    executablePath: process.env.CHROMIUM || "/usr/bin/chromium",
  });
  try {
    const page = await browser.newPage({
      viewport: { width: 1280, height: 800 },
    });
    const html = process.argv[2] || "build/SketchCraft.html";
    await page.route("**/*", (r) =>
      r.request().url() === "http://localhost/"
        ? r.fulfill({ path: html, contentType: "text/html" })
        : r.abort(),
    );
    await page.goto("http://localhost/");
    await page.waitForFunction("ready");
    const result = await page.evaluate(() => {
      writeStore = async () => {};
      const line = (x, y) => ({
        kind: "line",
        color: "#264733",
        width: 4,
        alpha: 1,
        box: [x - 2, y - 2, x + 82, y + 62],
        points: [
          [x, y, 1, 0, 0, 0],
          [x + 80, y + 60, 1, 0, 0, 10],
        ],
        d: "M" + x + " " + y + "l80 60",
      });
      const layers = Array.from({ length: 10 }, (_, i) => ({
        name: "Layer " + i,
        opacity: 1,
        items: Array.from({ length: 2000 }, (_, j) =>
          line((j % 50) * 180, Math.floor(j / 50) * 180 + i * 12),
        ),
      }));
      change(
        {
          version: 1,
          name: "Stress",
          width: 1200,
          height: 800,
          paper: "#ffffff",
          layers,
        },
        0,
      );
      zoom = 1;
      cx = 500;
      cy = 300;
      angle = 0;
      draw();
      const measure = (count, f) => {
        const times = [];
        for (let i = 0; i < count + 3; i++) {
          const t = performance.now();
          f(i);
          if (i >= 3) times.push(performance.now() - t);
        }
        times.sort((a, b) => a - b);
        return {
          medianMs: +times[Math.floor(count * 0.5)].toFixed(2),
          p95Ms: +times[Math.ceil(count * 0.95) - 1].toFixed(2),
        };
      };
      const pan = measure(30, (i) => {
        cx = 500 - i * 9;
        draw();
      });
      const hitMiss = measure(30, () => {
        if (hit(-50, -50)[1]) throw Error("Unexpected hit");
      });
      const appendRedraw = measure(16, (i) => {
        append(line(200 + i, 250 + i));
        draw();
      });
      if (doc.layers[0].items.length !== 2019) throw Error("Append failed");
      return { objects: 20000, layers: 10, pan, hitMiss, appendRedraw };
    });
    console.log(JSON.stringify(result));
  } finally {
    await browser.close();
  }
})().catch((e) => {
  console.error(e);
  process.exitCode = 1;
});
