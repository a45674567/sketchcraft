// Compile local browser-only bundles. The editor loads them only for interchange.
import { build } from "esbuild";
import { readFileSync, writeFileSync, mkdirSync } from "node:fs";

for (const [name, source] of Object.entries({
  codecs: `
    export { readPsd, writePsdUint8Array, getLayerCanvas, getCompositeCanvas } from "ag-psd";
    export { zipSync, unzipSync, zlibSync } from "fflate";
    export { GIFEncoder, quantize, applyPalette } from "gifenc";
    export { decode as decodeTIFF } from "tiff";
    export { default as svgpath } from "svgpath";
  `,
  pdfcodec: `
    import "pdfjs-dist/build/pdf.worker.mjs";
    export {getDocument} from "pdfjs-dist/build/pdf.mjs";
  `,
})) {
  await build({
    stdin: { contents: source, resolveDir: process.cwd() },
    outfile: "web/" + name + ".js",
    globalName: name === "codecs" ? "SketchCodecs" : "SketchPDF",
    define: { "import.meta.url": "document.baseURI" },
    bundle: true,
    format: "iife",
    platform: "browser",
    minify: true,
    legalComments: "inline",
  });
}
const licenses = [
  "ag-psd",
  "base64-js",
  "pako",
  "fflate",
  "tiff",
  "iobuffer",
  "gifenc",
  "svgpath",
  "pdfjs-dist",
].map((name) => {
  const dir = "node_modules/" + name + "/";
  const { version, license } = JSON.parse(
    readFileSync(dir + "package.json", "utf8"),
  );
  const file = name === "gifenc" ? "LICENSE.md" : "LICENSE";
  return (
    name +
    " " +
    version +
    " · " +
    license +
    "\n" +
    readFileSync(dir + file, "utf8")
  );
});
mkdirSync("build", { recursive: true });
writeFileSync("build/codecs.txt", licenses.join("\n\n"));
