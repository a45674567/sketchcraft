// Exercise the bundled, offline readers and writers through real file pickers.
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
    await page.waitForFunction("ready");
    page.setDefaultTimeout(6500);
    await run(`replaceDoc({name:"Study",width:127,height:83,paper:"#fcf7dc",version:1,layers:[
 {name:"Hidden",opacity:.6,off:true,blend:"multiply",items:[]},
 {name:"Ink & 水",opacity:1,items:[{kind:"path",d:"M8 10H60V70H8Z",box:[8,10,60,70],color:"#fb2520",alpha:1}]},
 {name:"Ground",opacity:1,items:[{kind:"path",d:"M70 5H121V45H70Z",box:[70,5,121,45],color:"#164bc6",alpha:1}]}]})
 window.sample=(x,y,paper=true)=>Array.from(artboard(paper).getContext("2d").getImageData(x,y,1,1).data)`);
    const original = await run("JSON.stringify(doc)");
    const files = [];
    for (const [key, label, ext] of await run(
      "Object.entries(outputs).map(([k,v])=>[k,...[v[0],v[2]]])",
    )) {
      console.log("Writing", key);
      await tap("#export");
      if (key !== "png") await choice("More formats…");
      const event = page.waitForEvent("download");
      await choice(label);
      const file = await event.catch(async (e) => {
        throw Error(key + " " + (await run('$("toast").textContent')));
      });
      const filename = "build/roundtrip-" + key + "." + ext;
      await file.saveAs(filename);
      files.push([key, filename]);
    }
    async function open(path) {
      await tap("#doc");
      const chooser = page.waitForEvent("filechooser");
      await choice("Open drawing or image…");
      await (await chooser).setFiles(path);
      await page
        .waitForFunction("doc.name!=='Study'", null, { timeout: 4500 })
        .catch(async () => {
          throw Error(path + " " + (await run('$("toast").textContent')));
        });
    }
    for (const [key, path] of files) {
      console.log("Opening", key);
      await open(path);
      assert.deepEqual(await run("[doc.width,doc.height]"), [127, 83]);
      const [r, g, b] = await run("sample(25,25)");
      assert.ok(r > 222 && g < 70 && b < 70, key + " " + [r, g, b]);
      assert.ok((await run("sample(93,22)"))[2] > 160);
      if (key === "transparent" || key === "tga")
        assert.equal((await run("sample(1,1,false)"))[3], 0);
      if (key === "ora" || key === "psd") {
        assert.deepEqual(await run("doc.layers.map(l=>l.name)"), [
          "Hidden",
          "Ink & 水",
          "Ground",
        ]);
        assert.deepEqual(
          await run("[doc.paper,doc.layers[0].off,doc.layers[0].blend]"),
          ["#fcf7dc", true, "multiply"],
        );
        assert.ok(await run("Math.abs(doc.layers[0].opacity-.6)<.01"));
      }
      await tap("#undo");
      assert.equal(await run("JSON.stringify(doc)"), original);
    }
    const svg =
      '<svg width="127" height="83" xmlns="http://www.w3.org/2000/svg"><g transform="translate(5 7)"><path fill="none" stroke="red" stroke-width="4" d="M10 12C12 45 25 40 110 60"/></g></svg>';
    await open({
      name: "curve.svg",
      mimeType: "image/svg+xml",
      buffer: Buffer.from(svg),
    });
    assert.equal(await run("doc.layers[0].items[0].kind"), "curve");
    assert.deepEqual(await run("doc.layers[0].items[0].nodes[0].p"), [15, 19]);
    const path = await run("doc.layers[0].items[0].d");
    const exported = page.waitForEvent("download");
    await run("svg()");
    await (await exported).saveAs("build/roundtrip.svg");
    const compressed = page.waitForEvent("download");
    await tap("#export");
    await choice("More formats…");
    await choice("SVGZ · compressed SVG");
    await (await compressed).saveAs("build/roundtrip.svgz");
    const cad = page.waitForEvent("download");
    await tap("#export");
    await choice("More formats…");
    await choice("DXF · shape centerlines");
    await (await cad).saveAs("build/roundtrip.dxf");
    await tap("#undo");
    for (const suffix of ["svg", "svgz"]) {
      await open("build/roundtrip." + suffix);
      assert.equal(await run("doc.layers[0].items.length"), 1);
      assert.equal(await run("doc.layers[0].items.at(-1).kind"), "curve");
      assert.equal(await run("doc.layers[0].items.at(-1).d"), path);
      await tap("#undo");
    }
    await open("build/roundtrip.dxf");
    assert.ok(await run("doc.layers[0].items[0].nodes.length>3"));
    await tap("#undo");
    await open({
      name: "complex.svg",
      mimeType: "image/svg+xml",
      buffer: Buffer.from(
        svg.replace("<path", '<path style="stroke-linecap:round"'),
      ),
    });
    assert.equal(await run("doc.layers[0].items[0].kind"), "image");
    await tap("#undo");
    assert.equal(await run("JSON.stringify(doc)"), original);
    await run(
      'importBrushes({format:"SketchCraft brushes",version:1,brushes:[{...factory[0],name:"Imported"}]})',
    );
    await tap("#doc");
    await choice("Brush libraries");
    const brush = page.waitForEvent("download");
    await choice("Export saved brushes");
    const library = await brush;
    await library.saveAs("build/test.skbrushes");
    await run("storeBrushes([])");
    await tap("#doc");
    await choice("Brush libraries");
    const choose = page.waitForEvent("filechooser");
    await choice("Import brush library…");
    await (await choose).setFiles("build/test.skbrushes");
    await page.waitForFunction("savedBrushes.length===1");
    assert.equal(await run("savedBrushes[0].name"), "Imported");

    for (const [name, text] of [
      ["broken.ora", "PKnotazip"],
      ["broken.tga", "truncated"],
      ["unsafe.svg", svg.replace("<path", "<script>alert(1)</script><path")],
      [
        "linked.svg",
        svg.replace(
          "<path",
          '<image href="https://example.invalid/x.png"/><path',
        ),
      ],
      ["huge.svg", svg.replace('width="127"', 'width="999999"')],
    ]) {
      const failed = await page.evaluate(
        async ([name, text]) => {
          try {
            await importArtwork(new File([text], name));
            return false;
          } catch {
            return true;
          }
        },
        [name, text],
      );
      assert.ok(failed, name);
      assert.equal(await run("JSON.stringify(doc)"), original);
    }
    await run("active=1");
    assert.equal(
      await run(`(async()=>{
      const file=new File([pack(doc)],"Study.sketchcraft.zip")
      return JSON.stringify((await readArtwork(file,false)).drawing)
    })()`),
      original,
    );
    for (const refName of ["png", "psd", "ora"]) {
      console.log("Placing", refName);
      const ref = page.waitForEvent("filechooser");
      await tap("#t-image");
      await (await ref).setFiles("build/roundtrip-" + refName + "." + refName);
      await page.waitForFunction("doc.layers[1].items.length===2");
      assert.deepEqual(
        await run(
          "[doc.name,doc.layers[1].items.at(-1).kind,doc.layers[1].items.at(-1).box]",
        ),
        ["Study", "image", [0, 0, 127, 83]],
      );
      await tap("#undo");
      assert.equal(await run("JSON.stringify(doc)"), original);
    }
    if (process.env.EXTERNAL) {
      for (const file of [
        ...(process.env.PSD_FIXTURE ? ["external.psd"] : []),
        "external.kra",
        "external.tif",
        "indexed.tif",
        "external.tga",
        "external.ora",
        "external.dxf",
        "external.pdf",
      ]) {
        console.log("Opening", file);
        const job = open("build/" + file);
        if (file.endsWith("pdf")) {
          await page.locator("#fields input").fill("2");
          await tap("#confirm");
        }
        await job;
        if (file.endsWith("pdf")) {
          assert.deepEqual(
            await run("[doc.width,doc.height,...sample(35,30)]"),
            [192, 128, 0, 0, 255, 255],
          );
        } else if (file.endsWith("dxf")) {
          assert.equal(await run("doc.layers[0].items.length"), 3);
        } else if (file.endsWith("ora")) {
          assert.deepEqual(
            await run("[doc.layers[0].name,doc.layers[0].items[0].box]"),
            ["Ocean", [15, 10, 135, 90]],
          );
          assert.ok(Math.abs((await run("sample(30,30,false)[3]")) - 95) <= 1);
        } else {
          assert.deepEqual(await run("[doc.width,doc.height]"), [120, 80]);
          const [r, g, b, a] = await run("sample(30,30,false)");
          assert.ok(
            Math.abs(b - 195) <= 2 &&
              Math.abs(r - 35) <= 2 &&
              Math.abs(g - 89) <= 2,
            file + " " + [r, g, b, a],
          );
          if (file !== "indexed.tif" && file !== "external.psd")
            assert.equal(a, 190);
        }
        await tap("#undo");
        assert.equal(await run("JSON.stringify(doc)"), original);
      }
    }
    const transfer = await run(`(async()=>{
    const bytes=Uint8Array.from({length:1000001},(_,i)=>i%251)
    const blob=new Blob([bytes],{type:"image/tiff"})
    let sent=0,calls=0,cancelled=false
    const bridge={
       cancelExport(){cancelled=true},
       exportChunk(name,type,size,offset,data){
          if(offset!==sent||name!=="large.tiff"||size!==bytes.length||type!==blob.type||data.length>524288)throw Error("Bad export metadata")
          const chunk=atob(data)
          for(let i=0;i<chunk.length;i++)if(chunk.charCodeAt(i)!==bytes[sent++])throw Error("Corrupt export")
          calls++
          return true
       }
    }
    await sendExport(bridge,blob,"large.tiff")
    bridge.exportChunk=()=>false
    try{await sendExport(bridge,blob,"fail.tiff")}catch{}
    return [sent,calls,cancelled,transferring]
 })()`);
    assert.deepEqual(transfer, [1000001, 3, true, false]);
    assert.deepEqual(errors, []);
    console.log(
      "PASS: image and document formats, layer metadata, SVG vectors, undo and brush libraries",
    );
  } finally {
    await browser.close();
  }
})().catch((e) => {
  console.error(e);
  process.exitCode = 1;
});
