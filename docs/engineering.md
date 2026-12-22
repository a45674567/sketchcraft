# Engineering notes · 0.6

For the new fully native Android and Linux implementation, see [the Rust preview](native.md). This page documents the earlier Android and browser clients.

## Working implementation

Android places a transparent WebView over a TextureView. A dedicated render thread owns the NDK window reference, wgpu surface and Vello renderer. The editor sends the camera, visible IDs in layer order, selection movement and any live stroke. New IDs include paths or sparse PNG tiles. The renderer retains parsed paths and premultiplied textures for visible objects. It evicts offscreen entries and checks budgets of 128 MiB for cached pixel data and 96 MiB for path elements. These limits exclude temporary buffers and driver allocations.

Only one frame can be outstanding. Changes during that interval trigger a fresh frame on acknowledgement. Surface generations discard stale callbacks and reset residency. Canvas 2D draws until the first presentation and takes over on failure. It also handles exports, thumbnails, color sampling, fill and lasso capture. The WebView draws the grid and selection overlays. Live raster brush previews approximate the final PhotoCraft stamps. The browser version uses Canvas 2D and WebAssembly.

The Android input adapter requests unbuffered dispatch, tracks stylus IDs and sends historical MotionEvent samples, device-normalized pressure, tilt, orientation and button state. The editor ignores new touch contacts near the pen when the guard is active. Android cancellation and focus loss clear unfinished gestures. On supported Android 14+ devices, MotionPredictor targets an 8 ms lookahead. The editor limits estimated tails to 32 ms and 60 CSS pixels and excludes them from committed marks. A bounded input queue preserves rapid strokes while raster images decode.

On an unchanged native viewport, pen batches can submit directly without waiting for a browser animation frame or repeating the spatial query. Each batch sends only points since the most recent acknowledged stroke offset. Rust retains the raw prefix separately from predicted points. A busy renderer coalesces pending updates. When the camera or document changes, the editor redraws through the normal frame path. The bridge still serializes layer IDs and the renderer rebuilds the live geometry. The timing improvement needs hardware measurement.

Shape recognition tests straightness against the chord, then compares approximately closed strokes with normalized box and ellipse boundaries using 64 evenly spaced samples and a winding check. The recognized mark uses the existing two-point shape format. No project migration is required.

The Rust command enum accepts shape, stroke, index, patch and query operations. Shapes use Craft Geometry and Kurbo. Ink, pencil and marker use pressure-scaled outlines. Pencil adds tilt and repeatable grain. Raster stamps are rendered by PhotoCraft on an aligned, locally rebased surface and stored as sparse 256 × 256 PNG tiles per mark. Eraser masks use destination-out composition. R-tree queries cull offscreen objects. The UI owns document ordering and history. A live stroke only enters history when finished. History is limited to 64 steps.

Version 1 projects are ZIP archives with stored manifest.json and document.json entries, CRC checks, bounded dimensions, and embedded PNG data. Stroke points contain x, y, pressure, tilt X, tilt Y and milliseconds. Documents retain both source samples and derived outlines or raster tiles. No external paths are loaded. Unknown versions are refused. SVG export rasterizes layers containing pencil grain or erasures. The sample's decorative paper texture is included in the canvas and opaque raster composites. The current maximum archive payload is 32 MB, with at most 128 layers and 100,000 objects. Reference images are scaled to fit on import.

The Android app replaces a chunked SQLite snapshot in one transaction with WAL and full synchronous mode. Desktop browser recovery uses one IndexedDB transaction. These are full snapshots. Large artworks can stall the UI. Save a separate project before switching drawings.

## File exchange

The build bundles local codecs with esbuild and includes their license texts. Both the offline HTML and the APK load the codecs on demand. The file picker checks the input signature, decodes into a candidate document and validates it against the existing storage limits. A completed import uses the normal undo and autosave path. If the drawing changes during conversion, the editor discards the import. Android export transfers at most 384 KiB of raw bytes per bridge call and holds one assembled file for the system picker.

- [ag-psd](https://github.com/Agamnentzar/ag-psd) handles PSD channels. [fflate](https://github.com/101arrowz/fflate) reads OpenRaster archives and Krita previews and compresses PDF output. Layer exports trim each surface to its visible paper bounds, apply masks before layer opacity and include hidden layers. Only a verified solid bottom layer named by SketchCraft is restored as paper.
- [svgpath](https://github.com/fontello/svgpath) normalizes path commands and transforms. Unsupported paints or structures go through an isolated SVG image decoder. Stroke caps and joins on editable lines follow SketchCraft's rounded style. DXF uses a Y-up coordinate system with one drawing pixel per unit on export. Cubics are adaptively subdivided and arcs are sampled on import.
- [PDF.js](https://github.com/mozilla/pdf.js) renders a chosen page on a bounded surface. Rendering uses bundled JavaScript without remote fonts, external CMaps or WASM codecs. Some specialized fonts and compressed images may render differently. [tiff](https://github.com/image-js/tiff) reads selected TIFF data and [gifenc](https://github.com/mattdesl/gifenc) quantizes GIF output.
- The encoders operate in the browser canvas color space. They do not preserve embedded ICC metadata. Decoding large files and rasterizing layers can still block input. Profile peak memory and move heavy work off the UI thread before increasing the limits.

## Vector editing and large drawings

A curve stores 2–4096 local anchors with absolute incoming and outgoing control points, linked-handle flags and a closed flag. The editor derives cubic SVG commands and bounds from the extrema, then verifies both on import. Splits use de Casteljau subdivision. Adjusting the translation when the bounds change keeps untouched points stationary on scaled curves. Canvas and Vulkan render the same path and the WebView draws screen-sized editing handles.

The Rust `patch` command accepts `updates` containing pairs of slot number and bounding box. It validates a batch before replacing or appending dense slots. The editor rebuilds for deletions, layer count changes or more than 256 edits. Viewport queries restore paint order by layer. Hit tests, snapping, the loupe and pixel capture query nearby objects. Unchanged layer thumbnails and serialized layers are reused. Appending one mark can extend an unmasked thumbnail and the layer JSON incrementally.

In one 1280 × 800 Chromium run of `tests/benchmark.cjs`, median append and redraw time fell from 98.0 ms in 0.4 to 16.4 ms in 0.5. The 95th percentile fell from 125.4 ms to 17.9 ms. This measures synchronous work on a sparse 20,000-line drawing with the storage writer stubbed. Android SQLite writes, actual frame presentation and stylus latency require separate measurements.

## Painting and display

- The optional stroke command field `tip` passes pressure size and opacity, flow, spacing, hardness, roundness, angle and texture parameters into PhotoCraft. The editor and saved tiles use the same renderer. Moving pen previews still approximate the final raster stroke. Presets are local to the installation, while the project holds stroke settings and committed PNGs.
- Mask strokes are ordered vector objects with kinds `maskHide` and `maskRestore`. They share the spatial index with content. Canvas 2D and Vello render them into separate coverage layers and subtract the result before applying layer opacity and blending. Hidden content stays editable. PNG includes the mask and SVG flattens masked layers. Older readers reject these additional object kinds.
- Smudge picks up and deposits active-layer pigment before masking. It uses a growing CPU buffer capped at two megapixels plus a work limit. During a drag the compatibility canvas previews the composite, then native rendering resumes with a cropped RGBA image mark. A future native implementation should measure and reduce the cost of long drags.
- Theme preference is local. Android reports the actual night configuration and updates system bar contrast. Vulkan and the browser receive the same workspace shade independently from the artboard paper color.

## Reuse and remaining risks

| Upstream | Decision |
|---|---|
| [iro.js](https://github.com/jaames/iro.js) | Bundled the unmodified dist/iro.min.js from @jaames/iro 5.5.2 as web/iro.js, with MPL-2.0 and Preact notices. |
| [wgpu](https://github.com/gfx-rs/wgpu) and [Vello](https://github.com/linebender/vello) | wgpu 30.0.2 and vello_gpu 0.5.0 render paths, layers, images and live strokes on Vulkan. |
| [PhotoCraft](https://github.com/storytold/photocraft/tree/2f52ef31641dea54bc5f570e4d40e70db5f8d977/crates) | Built paint, raster, color and geom. Use the CPU rasterizer and smoothing response. |
| [Craft Libraries](https://github.com/storytold/craft-libs/tree/639396c95ef94f4be56189eb83262a4ae8f3b884/crates) | Built geom, cms, tracked and ui-macros at the revision referenced by PhotoCraft. |
| [Graphite](https://github.com/GraphiteEditor/Graphite/tree/903863467975d2d4f2aeb7271815e8e982d5bd92/libraries/snapping) | Candidate for object snapping. Brush nodes require the Graphene execution context. No code imported. |
| [Capy Canvas](https://github.com/capyatelier/capycanvas/tree/b1f1570badb9900587738e6715d9e9c53c13a993/crates/contact-gestures) | Reference for gesture lifecycle. No code imported. |

The upstream bootstrap adjusts dependency manifests to select the library subset without the desktop apps' workspace patches. It copies the original source and notices into .upstream. Cargo.lock fixes registry versions. Recheck all upstream licenses and asset terms before release.

## Galaxy Tab S11 acceptance checklist

The offscreen pixel test and synthetic input tests run on a development machine. The following checks still require a physical tablet.

1. Record Android build, WebView version, display refresh rate and battery mode. Upgrade from 0.1 with the same signing key. Verify recovery in airplane mode. Confirm **Vulkan · wgpu** in Brush settings. Compare the same drawing with native rendering off and on. Rotate, enter split screen and background the app during drawing.
2. Draw slow pressure ramps, tilted pencil shading, dots and fast curves. Check hover alignment, button erasing and picking, palm cancellation, pinch, two-finger undo and three-finger redo. Alternate motion prediction and each pressure curve. Test rapid taps immediately after a raster stroke. Check side-button release in hover, tip-hold fallback and cancellation, then draw and hold each supported shape. Check edge tabs in split screen, and compare the sampling loupe with exported colors. Verify that touch controls still work with a pen.
3. Switch between device, dark and light themes. Check a custom preset and a masked layer after restart. Compare a smudge over the mask with the exported PNG. Pan beyond the paper. Paint across negative tile boundaries. Rotate and zoom. Verify that project reopen keeps off-paper marks while PNG and SVG crop to the artboard.
4. Export a project, wait for Saved, force-stop the app and relaunch. Compare against the exported copy. Repeat under storage pressure. Test image placement, HEIC decoding, PSD and ORA exchange, multi-page PDF selection and project opening with the Android file picker. Cancel an export, then retry and verify a large TIFF on another device.
5. Capture 30-minute Perfetto traces for a representative 10,000-stroke document. Report p95 frame time, process and GPU memory, thermal throttling and dropped frames. Measure pen-to-display latency separately with high-speed video. Targets are 16.67 ms per frame and under 20 ms latency. A 100,000-box index query is only a spatial test.

## Next engineering milestones

- Measure the compatibility canvas and native renderer on device. Add an asynchronous operation journal, a memory-aware tile cache and tiled mipmaps before pursuing production document sizes.
- Add native smudge previews, ICC color management, nested layer groups and editable mask exchange. Replace the v1 JSON payload with a versioned migration path if introducing compressed binary objects.
- Port native input to iPadOS, then tackle technical drawing, animation, optional collaboration and plugins. The 0.6 DXF reader and writer cover basic planar linework only.
