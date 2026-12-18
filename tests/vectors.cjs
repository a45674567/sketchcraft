// Offline vector editing and multi-touch integration checks.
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
    await run(
      "replaceDoc({version:1,name:'Vector',width:1200,height:800,paper:'#ffffff',layers:[{name:'Ink',items:[],opacity:1}]})",
    );
    await click("#t-curve");
    await drag(300, 450, 360, 300);
    await drag(605, 360, 690, 492);
    await page.mouse.click(880, 480);
    assert.equal(await run("selected?.nodes.length"), 3);
    await page.mouse.click(605, 360);
    assert.equal(await run("nodeIndex"), 1);
    const before = await run("selected.d");
    await drag(690, 492, 745, 492);
    assert.notEqual(await run("selected.d"), before);
    assert.equal(
      await run(
        "const mid=selected.nodes[1];Math.abs((mid.a[0]-mid.p[0])*(mid.b[1]-mid.p[1])-(mid.b[0]-mid.p[0])*(mid.a[1]-mid.p[1]))<1e-6",
      ),
      true,
    );
    await page.screenshot({ path: "build/Curves.png" });
    await click("#nodeSmooth");
    assert.equal(await run("selected.nodes[1].smooth"), false);
    const incoming = await run("selected.nodes[1].a");
    await drag(745, 492, 754, 507);
    assert.deepEqual(await run("selected.nodes[1].a"), incoming);
    const shape = await run("selected.d");
    await click("#nodeSplit");
    assert.equal(await run("selected.nodes.length"), 4);
    await click("#undo");
    assert.equal(await run("selected.d"), shape);
    await click("#redo");
    await click("#nodeDelete");
    assert.equal(await run("selected.nodes.length"), 3);
    await click("#nodeClose");
    assert.equal(await run("selected.d.endsWith('Z')"), true);
    await click("#nodeDone");
    await click("#larger");
    await click("#nodes");
    const first = await run("objectTransform(selected)");
    await run(
      "window.wp=selected.nodes[0].p;window.screenAnchor=[cx+(wp[0]*selected.scale+objectTransform(selected)[4]-doc.width/2)*zoom,cy+(wp[1]*selected.scale+objectTransform(selected)[5]-doc.height/2)*zoom]",
    );
    const [fx, fy] = await run(
      "[screenAnchor[0],screenAnchor[1]+stage.getBoundingClientRect().top]",
    );
    await drag(fx, fy, fx + 50, fy - 60);
    assert.equal(await run("nodeIndex"), 0);
    assert.equal(await run("wp[0]!==selected.nodes[0].p[0]"), true);
    const after = await run("objectTransform(selected)");
    first.forEach((v, i) => assert.ok(Math.abs(v - after[i]) < 1e-6));
    const saved = await run("JSON.stringify(validate(doc))");
    assert.equal(
      await run(
        "(async()=>JSON.stringify(validate(unpack(await pack(doc).arrayBuffer()))))()",
      ),
      saved,
    );
    assert.equal(await run("validCurve({...selected,d:'M0 0'})"), false);
    const download = page.waitForEvent("download");
    await run("svg()");
    const svg = fs.readFileSync(await (await download).path(), "utf8");
    assert.ok(svg.includes(await run("selected.d")));
    await page.reload();
    await page.waitForFunction("ready");
    assert.equal(await run("JSON.stringify(doc)"), saved);
    await click("#t-select");
    await page.mouse.click(fx + 50, fy - 60);
    assert.equal(await run("selected?.kind"), "curve");
    await click("#nodes");
    await click("#nodeDone");
    for (const kind of ["line", "rect", "ellipse"]) {
      await click("#t-" + kind);
      await drag(320, 280, 580, 460);
      await page.waitForFunction("!committing");
      await click("#t-select");
      await page.mouse.click(
        ...(kind === "rect"
          ? [320, 360]
          : kind === "ellipse"
            ? [450, 280]
            : [450, 370]),
      );
      assert.equal(await run("selected?.kind"), kind);
      await click("#nodes");
      assert.equal(await run("validCurve(selected)"), true);
      await click("#nodeDone");
    }
    await run(`penOnly=true;setTool("ink");
 window.fingers=(count,phase,x=0,y=0)=>{
 for(let i=0;i<count;i++)pointer({type:"touch",phase,id:i+1,x:390+i*70+x,y:340+y})
 }
 window.tap=count=>{fingers(count,"down");fingers(count,"up")}
 window.swipe=()=>{fingers(3,"down");fingers(3,"move",0,95);fingers(3,"up",0,95)}
 window.scrub=()=>{fingers(3,"down");for(let x of [55,-55,55])fingers(3,"move",x);fingers(3,"up",55)}
 `);
    assert.equal(
      await run("tap(2);doc.layers[0].items.at(-1).kind"),
      "ellipse",
    );
    assert.equal(await run("tap(3);doc.layers[0].items.at(-1).kind"), "curve");
    assert.equal(
      await run('tap(4);document.body.classList.contains("zen")'),
      true,
    );
    await run("tap(4);swipe()");
    await click("#popup button:first-child");
    await run("swipe()");
    await click("#popup button:last-child");
    assert.equal(await run("doc.layers.length"), 2);
    assert.equal(await run("doc.layers[0].items.length"), 4);
    await run(
      'fingers(3,"down");for(let x of [190,-190,190])pointer({type:"touch",phase:"move",id:1,x:390+x,y:340});fingers(3,"up")',
    );
    assert.equal(await run("doc.layers[0].items.length"), 4);
    assert.equal(await run("scrub();doc.layers[0].items.length"), 0);
    assert.equal(await run("tap(2);doc.layers[0].items.length"), 4);
    assert.equal(
      await run(
        "layerChange({locked:true});scrub(); doc.layers[0].items.length",
      ),
      4,
    );
    await run(
      "layerChange({locked:false});penPrefs.gestures=false;scrub();tap(4)",
    );
    assert.equal(await run("doc.layers[0].items.length"), 4);
    assert.equal(await run('document.body.classList.contains("zen")'), false);
    await run('penPrefs.gestures=true;fingers(1,"down")');
    await page.waitForFunction('gesture?.mode==="picker"', null, {
      timeout: 2000,
    });
    await run('fingers(1,"up");fingers(2,"down")');
    await page.waitForFunction("redo.length>=2", null, { timeout: 2000 });
    const count = await run('fingers(2,"up");redo.length');
    await page.waitForTimeout(220);
    assert.equal(await run("redo.length"), count);
    await run('fingers(3,"down")');
    await page.waitForFunction("redo.length===0", null, { timeout: 2000 });
    await run(
      'fingers(3,"up");fingers(2,"down");fingers(2,"move",55,20);fingers(2,"up",55,20)',
    );
    assert.equal(await run("redo.length"), 0);
    await run(
      'zoom=2;angle=.25;fingers(2,"down");pointer({type:"touch",id:2,phase:"move",x:415,y:340});fingers(2,"up")',
    );
    assert.equal(await run("angle"), 0);
    await run(
      'fingers(2,"down");pointer({type:"touch",phase:"cancel",id:1});pointer({type:"touch",phase:"up",id:2,x:460,y:340})',
    );
    assert.equal(await run("redo.length"), 0);
    await run(
      'setTool("curve");penBatch([{type:"pen",phase:"down",x:450,y:480,id:7},{type:"pen",phase:"up",x:500,y:435,id:7}]);tap(2)',
    );
    assert.equal(await run("firstNode?.smooth"), true);
    assert.equal(await run("gesture"), null);
    assert.equal(await run("historyStep(true);firstNode"), null);
    assert.equal(
      await run(
        'layerChange({name:"墨 🎨"});serializeChange(doc)===JSON.stringify(doc)',
      ),
      true,
    );
    assert.deepEqual(errors, []);
    console.log(
      "PASS: Bézier pen, tangents, split, undo, scaled editing, exports, autosave, conversion and touch gestures",
    );
  } finally {
    await browser.close();
  }
})().catch((e) => {
  console.error(e);
  process.exitCode = 1;
});
