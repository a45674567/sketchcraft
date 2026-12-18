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
    fs.writeFileSync(
      "build/viewport.json",
      await run("JSON.stringify(viewportPacket(new Set(indexed)))"),
    );
    assert.equal(
      await run(
        "gpu.resident=gpu.sent;viewportPacket(new Set(indexed)).add.length",
      ),
      0,
    );
    await run("gpu.resident.clear()");
    const original = await run("JSON.stringify(doc)");
    const beforeTheme = await run("inspectColor(525,420)");
    await run("stopSample()");
    await page.emulateMedia({ colorScheme: "dark" });
    await page.waitForFunction("dark");
    await click("#theme");
    await click("#popup button:nth-child(2)");
    assert.equal(await run("dark"), false);
    await page.emulateMedia({ colorScheme: "light" });
    await click("#theme");
    await click("#popup button:nth-child(3)");
    await page.waitForTimeout(180);
    assert.equal(await run("viewportPacket(new Set(indexed)).dark"), true);
    assert.equal(await run("JSON.stringify(doc)"), original);
    assert.equal(await run("inspectColor(525,420)"), beforeTheme);
    await run("stopSample()");
    await page.screenshot({ path: "build/Dark.png" });
    await click("#editBrush");
    await page.waitForTimeout(450);
    await page.screenshot({ path: "build/BrushStudio.png" });
    await click('#brushList button[title="Dry canvas"]');
    await page.fill("#presetName", "Test canvas");
    await click("#saveBrush");
    await click("#useBrush");
    assert.equal(await run("paintBrush.tip.texture"), "canvas");
    await drag(335, 340, 625, 360);
    await page.waitForFunction("!committing");
    assert.equal(
      await run("validate(doc).layers[active].items.at(-1).tip.texture"),
      "canvas",
    );
    await click("#t-select");
    await page.mouse.click(474, 350);
    assert.equal(await run("selected?.kind"), "paint");
    await click("#editBrush");
    await click('#brushList button[title="Gouache"]');
    await click("#useBrush");
    await page.waitForFunction("selected?.tip?.texture==='paper'", null, {
      timeout: 4000,
    });
    await click("#undo");
    await click("#undo");
    assert.equal(await run("JSON.stringify(doc)"), original);
    await click("#t-ink");
    const camera = await run("[cx,cy,zoom,angle]");
    await click("#leftTab");
    await click("#rightTab");
    assert.equal(await page.locator("nav").isVisible(), false);
    assert.equal(await page.locator("aside").isVisible(), false);
    await click("#leftTab");
    await click("#rightTab");
    await click("#focus");
    await click("#focus");
    assert.deepEqual(await run("[cx,cy,zoom,angle]"), camera);
    await run(
      'penBatch([{phase:"hover",type:"pen",x:491,y:380,side:true},{phase:"button",type:"pen",x:491,y:380}])',
    );
    assert.equal(await page.locator("#radial .ring button").count(), 9);
    await page.screenshot({ path: "build/tools.png" });
    await click("#radial .hub");
    await page.waitForSelector("#wheel svg");
    await page.screenshot({ path: "build/colors.png" });
    const wheelRect = await page.locator("#wheel").boundingBox();
    const initial = await page.inputValue("#mixHex");
    await page.mouse.click(wheelRect.x + 166, wheelRect.y + 82);
    await page.waitForFunction((v) => $("mixHex").value !== v, initial, {
      timeout: 1500,
    });
    await page.fill("#mixHex", "#123456");
    await page.keyboard.press("Tab");
    assert.equal(await page.inputValue("#mixG"), "52");
    await page.fill("#mixR", "255");
    await page.keyboard.press("Tab");
    await click("#applyColor");
    assert.equal(await run("color"), "#ff3456");
    await click("#dropper");
    await page.mouse.move(383, 390);
    await page.mouse.down();
    await page.mouse.move(490, 455);
    await page.waitForFunction('!$("loupe").hidden && gesture.x===490');
    await page.waitForTimeout(80);
    const sampled = await page.textContent("#loupe output");
    await page.mouse.up();
    assert.equal(await run("color.toUpperCase()"), sampled);
    assert.equal(await run("tool"), "ink");
    await click("#grid");
    await page.check("#snapSettings [name=grid]");
    await page.fill("#snapSettings [name=step]", "40");
    await page.selectOption("#snapSettings [name=angle]", "45");
    await page.screenshot({ path: "build/snapping.png" });
    await click("#snapSettings button[value=apply]");
    await page.waitForFunction("snap.grid && snap.step===40");
    await click("#doc");
    await click("#popup button:first-child");
    await click("#confirm");
    await page.waitForFunction('doc.name==="Untitled"');
    await run(
      `window.penBatch([{id:-4,phase:'down',type:'pen',x:390,y:345,pressure:.3,tx:10},{id:-4,phase:'cancel',type:'pen',x:390,y:345}])`,
    );
    assert.equal(await run("doc.layers[0].items.length"), 0);
    await run(
      'penBatch([{phase:"down",type:"pen",id:-6,x:360,y:420,pressure:.4}])',
    );
    await page.waitForSelector("#radial:not([hidden])");
    await run('penBatch([{phase:"up",type:"pen",id:-6,x:360,y:420}])');
    await click("#radial [data-tool=ink]");
    assert.equal(await run("doc.layers[0].items.length"), 0);
    await page.mouse.move(320, 300);
    await page.mouse.down();
    await page.mouse.move(520, 325, { steps: 12 });
    await page.waitForFunction('gesture?.stroke.kind==="line"', null, {
      timeout: 2200,
    });
    await page.mouse.up();
    assert.ok(
      await run(
        "doc.layers[0].items[0].kind==='line'&&doc.layers[0].items[0].points.every(p=>p[0]%40===0&&p[1]%40===0)",
      ),
    );
    assert.ok(
      await run(
        "shapeTargets(doc.layers[0].items[0].points[0],8).length===3 && shapeTargets([-9999,-9999],8).length===0",
      ),
    );
    await click("#undo");
    await click("#grid");
    await page.uncheck("#snapSettings [name=grid]");
    await page.selectOption("#snapSettings [name=angle]", "0");
    await click("#snapSettings button[value=apply]");
    await page.waitForFunction("!snap.grid");
    await page.mouse.move(330, 360);
    await page.mouse.down();
    for (const [x, y] of [
      [530, 360],
      [530, 490],
      [330, 490],
      [330, 361],
    ])
      await page.mouse.move(x, y, { steps: 8 });
    await page.waitForFunction('gesture?.stroke.kind==="rect"', null, {
      timeout: 2000,
    });
    await page.mouse.up();
    assert.equal(await run("validate(doc).layers[0].items[0].kind"), "rect");
    await click("#undo");
    await click("#tune");
    await click("#popup button:first-child");
    await page.selectOption("[name=pressure]", "light");
    await click("#penSettings button[value=apply]");
    await page.waitForFunction("penPrefs.pressure==='light'");
    await run(`penBatch([{phase:"hover",type:"pen",x:420,y:360,side:true}])`);
    assert.equal(await run('$("cursor").style.display'), "block");
    assert.equal(await run('$("cursor").classList.contains("eraser")'), true);
    await run(`pointer({phase:"down",type:"touch",id:7,x:400,y:300})`);
    assert.equal(await run("gesture"), null);
    await run(`penBatch([{phase:"leave",type:"pen",x:400,y:360}])`);
    await click("#t-pencil");
    await run(
      `window.penBatch([{id:-4,phase:'down',type:'pen',x:390,y:345,pressure:.3,tx:10},{id:-4,phase:'move',type:'pen',x:470,y:390,pressure:.8,ty:35,time:15},{id:-4,phase:'prediction',type:'pen',x:487,y:394,time:23,pressure:.8}])`,
    );
    assert.equal(await run("previewMark(gesture).points.length"), 3);
    await run(`penBatch([{id:-4,phase:'up',type:'pen',x:470,y:390,time:22}])`);
    assert.equal(await run("doc.layers[0].items[0].points.length"), 2);
    assert.ok(await run("doc.layers[0].items[0].points[0][2]>.3"));
    assert.equal(
      await run("validate(doc).layers[0].items[0].points[1][4]"),
      35,
    );
    await click("#undo");
    await run(`penBatch([{id:-8,phase:"down",type:"pen",x:400,y:300,pressure:1,side:true},{id:-8,phase:"move",type:"pen",x:445,y:330,pressure:1},{id:-8,phase:"up",type:"pen",x:445,y:330}]);
      penBatch([{id:-9,phase:"down",type:"pen",x:415,y:375,pressure:.4},{id:-9,phase:"up",type:"pen",x:430,y:380,pressure:.3}])`);
    await page.waitForFunction("!committing");
    assert.deepEqual(await run("doc.layers[0].items.map(o=>o.kind)"), [
      "erase",
      "pencil",
    ]);
    await click("#undo");
    assert.equal(await run("tool"), "pencil");
    await click("#undo");
    await click("#t-ink");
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
    await click("#t-fill");
    await page.mouse.click(480, 409);
    assert.equal(await run("doc.layers[0].items.at(-1).kind"), "image");
    assert.ok(await run("doc.layers[0].items.at(-1).box[2]<doc.width"));
    await click("#t-lasso");
    await page.mouse.move(428, 371);
    await page.mouse.down();
    await page.mouse.move(520, 371, { steps: 6 });
    await page.mouse.move(520, 433, { steps: 6 });
    await page.mouse.move(428, 433, { steps: 6 });
    await page.mouse.up();
    assert.equal(await run("selected?.kind"), "image");
    assert.equal(await run("doc.layers[0].items.at(-2).kind"), "erase");
    await drag(475, 396, 632, 422);
    assert.ok(await run("selected.x>0"));
    await click("#add");
    await click("#layers .layer:first-child button:last-child");
    await click("#popup button:nth-child(2)");
    await click("#popup button:nth-child(2)");
    assert.equal(await run("doc.layers[0].blend"), "multiply");
    await click("#t-paint");
    await drag(350, 352, 580, 387);
    await page.waitForFunction("!committing", {}, { timeout: 4000 });
    assert.ok(
      await run("doc.layers[0].items[0]?.tiles?.length>0"),
      await run('$("toast").textContent'),
    );
    const px = () =>
      run(
        '(()=>{const p=world(433,365-stage.getBoundingClientRect().top),c=canvas(1,1).getContext("2d");c.translate(.5-p[0],.5-p[1]);drawLayer(c,doc.layers[0]);return c.getImageData(0,0,1,1).data[3]})()',
      );
    assert.ok((await px()) > 200);
    await click("#mask");
    await click("#popup button:first-child");
    await drag(433, 314, 433, 412);
    assert.equal(await px(), 0);
    assert.equal(
      await run(
        "viewportPacket(new Set(doc.layers[0].items)).layers[0].mask.length",
      ),
      1,
    );
    await click("#mask");
    await click("#popup button:nth-child(3)");
    assert.ok((await px()) > 200);
    await click("#undo");
    assert.equal(await px(), 0);
    await click("#mask");
    await click("#popup button:nth-child(2)");
    await drag(420, 365, 446, 365);
    assert.ok((await px()) > 200);
    assert.equal(await run("doc.layers[0].items[0].kind"), "paint");
    await click("#t-smudge");
    await drag(476, 371, 476, 431);
    assert.equal(await run("doc.layers[0].items.at(-1).kind"), "image");
    await click("#undo");
    assert.equal(await run("doc.layers[0].items.at(-1).kind"), "maskRestore");
    await click("#redo");
    await click("#t-erase");
    await drag(470, 325, 467, 420);
    await page.waitForFunction("!committing");
    await page.waitForFunction(
      'document.getElementById("status").textContent==="Saved"',
    );
    const model = await run("JSON.stringify(doc)");
    await run(`(()=>{const img={width:1024,height:1024},t=[0,0,""]
      bitmap.set(t,img)
      change({...doc,layers:[{...doc.layers[0],items:[{tiles:Array(48).fill(t)}]}]})
    })()`);
    assert.equal(await run("JSON.stringify(doc)"), model);

    await page.reload();
    await page.waitForFunction("ready");
    assert.equal(await run("penPrefs.pressure"), "light");
    assert.equal(await run("dark"), true);
    assert.equal(await run("savedBrushes[0].name"), "Test canvas");
    assert.equal(await run("snap.step"), 40);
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
      "PASS: pen menu, panels, color wheel, loupe, recognition, snaps, drawing, select, move, recolor, layers, shapes, fill, lasso, raster, erase, undo, redo, recovery, PNG, SVG, project round-trip",
    );
  } finally {
    await browser.close();
  }
})().catch((e) => {
  console.error(e);
  process.exitCode = 1;
});
