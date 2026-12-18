// Run with Playwright and Chromium against scripts/web.sh's output.
const assert = require("node:assert/strict");
const { chromium } = require("playwright");
const fs = require("node:fs");
(async () => {
  const browser = await chromium.launch({
    executablePath: process.env.CHROMIUM || "/usr/bin/chromium",
  });
  try {
    const page = await browser.newPage({
      viewport: { width: 1360, height: 840 },
      acceptDownloads: true,
    });
    const errors = [];
    page.on("pageerror", (e) => {
      errors.push(String(e));
      console.error(e);
    });
    page.on("console", (m) => {
      if (m.type() === "error") console.error(m.text());
    });
    const url = process.env.SKETCH_URL || "http://127.0.0.1:3180/";
    if (process.env.SINGLE_FILE)
      await page.route("**/*", (route) =>
        route.request().url() === url
          ? route.fulfill({
              path: "build/SketchCraft.html",
              contentType: "text/html",
            })
          : route.abort(),
      );
    await page.goto(url);
    const run = (s) => page.evaluate(s),
      click = (s) => page.locator(s).click({ timeout: 2500 });
    const drag = async (x, y, u, v) => {
      await page.mouse.move(x, y);
      await page.mouse.down();
      await page.mouse.move(u, v, { steps: 12 });
      await page.mouse.up();
    };
    await page.waitForFunction("ready", {}, { timeout: 5000 });
    await page.waitForTimeout(250);
    fs.mkdirSync("build", { recursive: true });
    await page.screenshot({ path: "build/Studio.png" });
    assert.equal(await run("doc.layers.length"), 4);
    assert.equal(await run("validate(doc).version"), 1);
    await click("#doc");
    await click("#popup button:first-child");
    await click("#confirm");
    await page.waitForFunction('doc.name==="Untitled"');
    await run(
      `window.penBatch([{id:-4,phase:'down',type:'pen',x:390,y:345,pressure:.3,tx:10},{id:-4,phase:'cancel',type:'pen',x:390,y:345}])`,
    );
    assert.equal(await run("doc.layers[0].items.length"), 0);
    await drag(300, 330, 540, 400);
    assert.equal(await run("doc.layers[0].items.length"), 1);
    await click("#undo");
    assert.equal(await run("doc.layers[0].items.length"), 0);
    await click("#redo");
    await click("#t-select");
    await drag(420, 365, 450, 230);
    assert.ok(await run("selected && selected.y<0"));
    await click("#palette button:nth-child(3)");
    assert.equal(await run("selected.color"), "#349b94");
    await click("#t-ellipse");
    await drag(300, 270, 600, 518);
    assert.equal(await run("doc.layers[0].items.at(-1).kind"), "ellipse");
    await click("#add");
    await click("#t-paint");
    await drag(350, 352, 580, 387);
    await page.waitForFunction("!committing", {}, { timeout: 4000 });
    assert.ok(
      await run("doc.layers[0].items[0]?.tiles?.length>0"),
      await run('$("toast").textContent'),
    );
    await click("#t-erase");
    await drag(470, 325, 467, 420);
    await page.waitForFunction("!committing");
    await page.waitForFunction(
      'document.getElementById("status").textContent==="Saved"',
    );
    const model = await run("JSON.stringify(doc)");
    await page.reload();
    await page.waitForFunction("ready");
    assert.equal(await run("JSON.stringify(doc)"), model);
    for (let [i, ext] of ["png", "svg", "sketchcraft"].entries()) {
      await click("#export");
      const d = page.waitForEvent("download", { timeout: 4000 });
      await click("#popup button:nth-child(" + (i + 1) + ")");
      let file = await d;
      assert.ok(file.suggestedFilename().endsWith(ext));
      await file.saveAs("build/test." + ext);
      assert.ok(fs.statSync("build/test." + ext).size > 500);
    }
    await click("#add");
    await click("#doc");
    const choice = page.waitForEvent("filechooser");
    await click("#popup button:nth-child(2)");
    await (await choice).setFiles("build/test.sketchcraft");
    await page.waitForFunction("doc.layers.length===2", {}, { timeout: 3000 });
    assert.equal(await run("JSON.stringify(doc)"), model);
    assert.equal(
      await run(
        "(()=>{let b=new ArrayBuffer(32);try{unpack(b);return false}catch{return true}})()",
      ),
      true,
    );
    await page.setViewportSize({ width: 744, height: 1133 });
    await page.waitForTimeout(160);
    await page.screenshot({ path: "build/portrait.png" });
    assert.deepEqual(errors, []);
    console.log(
      "PASS: drawing, select, move, recolor, layers, shapes, raster, erase, undo, redo, recovery, PNG, SVG, project round-trip",
    );
  } finally {
    await browser.close();
  }
})().catch((e) => {
  console.error(e);
  process.exitCode = 1;
});
