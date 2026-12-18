# Engineering notes · 0.1

## Working implementation

Android hosts a bundled HTML interface in a hardware-accelerated WebView. An Android Java adapter reads historical MotionEvent samples, pressure, angle, side button and cancellation. Samples enter a common input controller. The desktop version uses pointer events and coalesced samples. Predicted points are not used. Android calls Rust directly over JNI. Browsers use the same Rust kernel compiled to WebAssembly.

The Rust command enum accepts shape, stroke, index and query operations. Shapes use Craft Geometry and Kurbo. Ink, pencil and marker use pressure-scaled outlines. Pencil adds tilt and repeatable grain. Raster stamps are rendered by PhotoCraft on an aligned, locally rebased surface and stored as sparse 256 × 256 PNG tiles per mark. Eraser masks use destination-out composition. R-tree queries cull offscreen objects. The UI owns document ordering, history and Canvas 2D composition. A live stroke only enters history when finished. History is limited to 64 steps.

Version 1 projects are ZIP archives with stored manifest.json and document.json entries, CRC checks, bounded dimensions, and embedded PNG data. Stroke points contain x, y, pressure, tilt X, tilt Y and milliseconds. Documents retain both source samples and derived outlines or raster tiles. No external paths are loaded. Unknown versions are refused. SVG export rasterizes layers containing pencil grain or erasures. The sample's decorative paper texture is specific to the canvas and PNG. The current maximum archive payload is 32 MB, with at most 128 layers and 100,000 objects. Reference images are scaled to fit on import.

The Android app replaces a chunked SQLite snapshot in one transaction with WAL and full synchronous mode. Desktop browser recovery uses one IndexedDB transaction. These are full snapshots. Large artworks can stall the UI. Save a separate project before switching drawings.

## Reuse and remaining risks

| Upstream | Decision |
|---|---|
| [PhotoCraft](https://github.com/storytold/photocraft/tree/2f52ef31641dea54bc5f570e4d40e70db5f8d977/crates) | Built paint, raster, color and geom. Use the CPU rasterizer and smoothing response. |
| [Craft Libraries](https://github.com/storytold/craft-libs/tree/639396c95ef94f4be56189eb83262a4ae8f3b884/crates) | Built geom, cms, tracked and ui-macros at the revision referenced by PhotoCraft. |
| [Graphite](https://github.com/GraphiteEditor/Graphite/tree/903863467975d2d4f2aeb7271815e8e982d5bd92/libraries/snapping) | Candidate for object snapping. Brush nodes require the Graphene execution context. No code imported. |
| [Capy Canvas](https://github.com/capyatelier/capycanvas/tree/b1f1570badb9900587738e6715d9e9c53c13a993/crates/contact-gestures) | Reference for gesture lifecycle. No code imported. |

The upstream bootstrap adjusts dependency manifests to select the library subset without the desktop apps' workspace patches. It copies the original source and notices into .upstream. Cargo.lock fixes registry versions. Recheck all upstream licenses and asset terms before release.

## Galaxy Tab S11 acceptance checklist

1. Record Android build, WebView version, display refresh rate and battery mode. Install a debug build and switch to airplane mode.
2. Draw slow pressure ramps, tilted pencil shading, dots and fast curves. Check hover, button erasing, palm cancellation, pinch, two-finger undo and three-finger redo. Verify that touch controls still work with a pen.
3. Pan beyond the paper. Paint across negative tile boundaries. Rotate and zoom. Verify that project reopen keeps off-paper marks while PNG and SVG crop to the artboard.
4. Export a project, wait for Saved, force-stop the app and relaunch. Compare against the exported copy. Repeat under storage pressure. Test image import and project opening with the Android file picker.
5. Capture 30-minute Perfetto traces for a representative 10,000-stroke document. Report p95 frame time, process and GPU memory, thermal throttling and dropped frames. Measure pen-to-display latency separately with high-speed video. Targets are 16.67 ms per frame and under 20 ms latency. A 100,000-box index query is only a spatial test.

## Next engineering milestones

- Compare the CPU/WebView baseline against Vello and wgpu on device. Add an asynchronous operation journal, cache eviction and tiled mipmaps before pursuing production document sizes.
- Implement lasso, bounded fill, editable Bézier handles, more brushes, layer masks, color management and interoperable imports. Replace the v1 JSON payload with a versioned migration path if introducing compressed binary objects.
- Port native input to iPadOS, then tackle technical drawing, animation, optional collaboration and plugins. These features have no implementation in 0.1.
