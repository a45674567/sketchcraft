// Offline pen and keyboard-free action integration checks.
const assert = require("node:assert/strict");
const { chromium } = require("playwright");
(async () => {
  const browser = await chromium.launch({
    executablePath: process.env.CHROMIUM || "/usr/bin/chromium",
  });
  try {
    const page = await browser.newPage({
      viewport: { width: 1280, height: 800 },
      hasTouch: true,
      isMobile: true,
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

    await page.route("**/*", (route) =>
      route.request().url() === url
        ? route.fulfill({
            path: "build/SketchCraft.html",
            contentType: "text/html",
          })
        : route.abort(),
    );
    await page.goto(url);
    const run = (s) => page.evaluate(s);
    page.setDefaultTimeout(3000);
    const tap = (selector) => page.locator(selector).tap();
    const choice = (name) =>
      page.locator("#popup").getByRole("button", { name, exact: true }).tap();
    const open = async (name) => {
      await tap("#doc");
      await choice("All actions");
      if (name) await choice(name);
    };
    await page.waitForFunction("ready");
    await run(
      `window.pen=(phase,x,y,side=false)=>penBatch([{phase,id:-8,x,y,side,time:performance.now(),pressure:.6,type:'pen'}]);penOnly=true`,
    );
    const original = await run("JSON.stringify(doc)");
    await run('pen("down",500,357)');
    await page.waitForSelector("#wheelActions");
    await run('pen("move",587,357)');
    assert.equal(await page.textContent("#wheelActions"), "Round brush");
    await run('pen("up",587,357)');
    assert.equal(await run("tool"), "paint");
    assert.equal(await run("JSON.stringify(doc)"), original);
    await run('pen("down",517,400)');
    await page.waitForSelector("#wheelActions");
    await run('pen("cancel",517,400)');
    assert.equal(await run('$("radial").hidden'), true);
    await run('pen("button",515,400)');
    await page.screenshot({ path: "build/PenWheel.png" });
    const dragHub = async (dx, dy) => {
      const { x, y, width, height } = await page.locator(".hub").boundingBox();
      await page.mouse.move(x + width / 2, y + height / 2);
      await page.mouse.down();
      await page.mouse.move(x + width / 2 + dx, y + height / 2 + dy, {
        steps: 8,
      });
      await page.mouse.up();
    };
    await dragHub(60, 2);
    assert.equal(await run("size"), 62);
    await tap("#quick");
    await dragHub(1, 60);
    assert.equal(await run("alpha"), 0.6);
    assert.equal(await run('$("colors").open'), false);
    await open("Pen and gestures");
    await page.selectOption("#penSettings select[name=button]", "actions");
    await tap("#penSettings [value=apply]");
    await page.waitForFunction("penPrefs.button==='actions'");
    await run('pen("down",615,370,true);pen("up",615,370)');
    await page.screenshot({ path: "build/PenActions.png" });
    await choice("View and panels");
    await choice("Zoom and rotate with the pen");
    const z = await run("zoom");
    await run('pen("down",550,355);pen("move",600,255);pen("up",600,255)');
    assert.ok(await run('angle>0&&tool==="paint"&&zoom>' + z));
    assert.equal(await run("JSON.stringify(doc)"), original);
    const camera = await run("[...world(W/2,H/2),zoom,angle]");
    await page.setViewportSize({ width: 390, height: 844 });
    await page.waitForFunction("W===390");
    const after = await run("[...world(W/2,H/2),zoom,angle]");
    camera.forEach((n, i) => assert.ok(Math.abs(n - after[i]) < 1e-6));
    await open("View and panels");
    await choice("Fit drawing");
    assert.equal(await run("angle"), 0);
    await open("Brush and color");
    await choice("Size and opacity");
    await page.locator("#popup input").first().tap();
    await choice("Done");
    await open("View and panels");
    await choice("Hide panels");
    await open("Drawing tools");
    await choice("Bézier pen");
    await run(
      'pen("down",105,371);pen("up",105,371);pen("down",268,390);pen("up",282,438)',
    );
    assert.equal(await run("selected?.nodes.length"), 2);
    await open("Edit and clipboard");
    await choice("Insert midpoint");
    assert.equal(await run("selected.nodes.length"), 3);
    await open("Edit and clipboard");
    await choice("Cut, copy or paste");
    await choice("Copy selection");
    await open("Edit and clipboard");
    await choice("Cut, copy or paste");
    await choice("Paste as new layer");
    assert.equal(await run("doc.layers.length"), 5);
    await open("Undo");
    assert.equal(await run("doc.layers.length"), 4);
    await open("Redo");
    assert.equal(await run("doc.layers.length"), 5);
    await open("Layers and masks");
    await choice("Clear active layer…");
    await tap("#confirm");
    await page.waitForFunction("doc.layers[active].items.length===0");
    await open("Undo");
    await open("View and panels");
    await choice("Restore panels");
    await open("Drawing and files");
    await choice("Quick tools");
    await tap("#wheelActions");
    await choice("Gesture guide");
    assert.equal(await run("dismissOverlay()"), true);
    await open("Export");
    assert.equal(await page.locator("#popup button").count(), 4);
    assert.equal(await run("dismissOverlay()"), true);
    await run(
      'penPrefs.button="pan";pen("down",125,484,true);pen("up",165,510)',
    );
    assert.equal(await run("doc.layers[0].items.length"), 1);
    await run(
      'penPrefs.hoverPan=true;pen("hover",160,440);window.finger=(phase,id,x)=>pointer({phase,type:"touch",id,x,y:310});finger("down",1,100);finger("move",1,110)',
    );
    assert.equal(await run("gesture"), null);
    const start = await run("zoom");
    await run(
      'finger("down",2,190);finger("move",2,245);finger("up",2,245);finger("up",1,110)',
    );
    assert.ok((await run("zoom")) > start);
    const history = await run("undo.length");
    await run(
      'pen("hover",140,430);finger("down",1,100);finger("down",2,180);finger("up",1,100);finger("up",2,180)',
    );
    assert.equal(await run("undo.length"), history);
    await open("Drawing tools");
    await run('pen("down",280,284);pen("up",280,284)');
    assert.equal(await run("popup.hidden"), true);
    assert.equal(await run("undo.length"), history);
    assert.deepEqual(errors, []);
    console.log(
      "PASS: pen wheel, brush adjustments, barrel shortcuts, camera, narrow-screen actions, curves, layers, clipboard, undo/redo and export menu",
    );
  } finally {
    await browser.close();
  }
})().catch((e) => {
  console.error(e);
  process.exitCode = 1;
});
