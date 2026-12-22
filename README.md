# SketchCraft

A local-first infinite sketchbook for ARM64 Android tablets. The **0.7 Rust preview** runs the editor, pen and touch input, UI, file handling and renderer in Rust. It launches through Android’s built-in NativeActivity. A Linux desktop host runs the same editor.

[Download Rust Alpha 4 for Android](https://github.com/a45674567/sketchcraft/releases/download/v0.7.0-alpha.4/SketchCraft-Rust-0.7.0-alpha.4.apk) · [Build, install and use the Rust preview](docs/native.md) · [Stable 0.6.0 release](https://github.com/a45674567/sketchcraft/releases/tag/v0.6.0)

The preview installs separately from 0.6.0 as **SketchCraft Rust** and updates Rust Alphas 1 through 3 in place. Tap the drawing name → **Open from Android Files** to load a project or photo from Downloads. **Place as one image** adds a reference to your current drawing. HEIC, HEIF and AVIF import uses device codecs on Android 11+. **Save a copy** and **Export** open the system destination picker. Keep an independent copy of important projects.

**Alpha 4** restores artboard editing, named brush presets, the color wheel and saved swatches, editable stroke widths, cross-layer selection and more of the 0.6.0 controls. Tap the drawing name → **View and panels** to swap sides for left-handed use, hide either panel, or follow the device theme. Open the quick wheel → **All actions** for Brush studio, the gesture guide, pen settings and snapping.

Android prefers Vulkan and can fall back to software rendering. A small Java NativeActivity subclass handles Android Files and system text input. The APK contains no WebView, JavaScript or WebAssembly.

## Stable Android and browser clients · 0.6.0

The rest of this README describes the compatibility clients. The Android client uses Vello and wgpu over Vulkan with controls in a bundled WebView. It shares the drawing kernel with the browser version through JNI and WebAssembly respectively.

![SketchCraft editing the layered Alpine Lake illustration](docs/studio.png)

## Drawing

The editor opens with an original layered sample. Choose **Alpine Lake → New drawing** to start fresh. Draw inside or beyond the paper. PNG and SVG exports are cropped to the paper. A SketchCraft project retains the surrounding workspace.

- Use the S Pen or a mouse for ink, pencil, marker, round or soft paint and erasing. The brush menu switches presets. Tap the settings icon to change smoothing or finger drawing.
- Use F to fill connected pixels inside the artboard. A draws a lasso and lifts a movable raster cutout from the active layer. Both tools limit working regions to eight megapixels.
- Pan with a finger on Android or hold Space on desktop. Pinch with two fingers to rotate and zoom. Tap with two or three fingers to undo or redo. Press 0 to fit the paper.
- Select with V, drag to move, use the selection toolbar to scale, duplicate or delete. Change width and color on editable strokes. Pixel paint can be moved and scaled as a mark. Erasing affects the current layer.
- Add a layer with +. The layer menu controls order, blend mode, opacity, visibility, locking, duplication and deletion. Import a local reference image from the left toolbar.
- B ink, P pencil, E eraser, R rectangle, O ellipse, L line, I eyedropper, Tab hide panels. Ctrl/Cmd + Z undoes, Shift + Ctrl/Cmd + Z redoes.

**Only the latest working drawing autosaves.** Export a SketchCraft copy before starting another project, changing browsers or uninstalling. Browser storage availability varies for local files. Undo history stays in memory. There is no account, telemetry or network service.

## File exchange in 0.6.0

Tap the drawing name and choose **Open drawing or image…** to work on a file. Opening replaces the current drawing and can be undone. **Place image…** adds a single movable image to the active layer, even for a layered source. The image tool on the left does the same thing. Choose **Export → More formats…** for additional file types. Processing stays on the device.

| Format | Open | Export |
| --- | --- | --- |
| SketchCraft | Native project | Keeps strokes, editable curves, masks, layers and work outside the paper |
| Photoshop PSD, OpenRaster ORA | Pixel layers with names, offsets, opacity, visibility and supported blends. Complex stacks use the merged preview when available | Separate pixel layers and a paper layer. Mask and eraser results are baked into each layer |
| PNG, JPEG, WebP, BMP | One image | Paper included. **Transparent PNG** leaves out paper and paper grain |
| TIFF | First image of supported RGB, indexed or grayscale TIFFs | Uncompressed 8-bit RGB |
| TGA | True-color or grayscale, raw or RLE | 32-bit with transparency |
| GIF | First frame | Still image with up to 256 colors |
| SVG, SVGZ | Simple solid strokes become editable Béziers. Solid fills become paths. More complex artwork opens as one image | Visible paths and embedded images. Pencil, mask and erasure layers become pixels |
| PDF | Pick one page to rasterize at up to 144 ppi. PDF-compatible Illustrator files use the same reader | One flattened page at 144 ppi |
| DXF | 2D ASCII lines, unbulged polylines, arcs and circles as editable curves | Visible shape and curve centerlines as R12 polylines. No paint, fills or dimensions |
| Krita KRA | Merged PNG preview only | Use ORA to exchange layers with Krita |
| HEIC, HEIF, AVIF | Depends on the browser and Android image decoders | Use PNG, JPEG or WebP |

Keep a **.sketchcraft** master. Color profiles, high bit depth, live text, layer effects and animation do not round-trip through interchange files. Use PSD to exchange pixel layers with Procreate. Native .procreate, .clip and .xcf projects are unsupported. DXF imports fit the geometry with a margin and can scale down large coordinates. Check scale before using the result for fabrication.

File imports are limited to 64 MB. Most artwork imports allow up to 8192 pixels on either side and 16,777,216 pixels in total. Placed images fit the paper and are capped at 3000 pixels on the longest side. The converted drawing must also fit the 32 MB project payload, 48 million embedded pixels and 128 layers. A compressed photo or layered file may exceed these limits after decoding.

**Drawing name → Brush libraries** imports and exports saved Brush studio presets as a .skbrushes file. Duplicate names are skipped and up to 24 custom presets fit on the device.

## Pen shortcuts in 0.5.1

The original toolbars and shortcuts are still available. Tap the drawing name or open the quick wheel and choose **All actions**. It includes a gesture guide and commands for tools, brush settings, selections, the clipboard, layers, masks, panels, pen settings, files and exports. These work with the S Pen or a finger even when the side panels are hidden. Use the Android keyboard or handwriting input for text fields.

- Hold the tip still with an ink or paint brush, then slide toward a wheel icon and lift. Lifting in place leaves the wheel open. Drag from the wheel center horizontally for size or vertically for opacity. Tap the center to choose a color.
- Choose **View and panels → Zoom and rotate with the pen**. Touch the point to keep anchored, drag up or down to zoom and sideways to rotate. Lift to resume the previous tool. Rotation and zoom also survive window resizing.
- In **Pen and gestures**, set the side button to **Hold to pan** or **Open all actions** for pen-only operation. These apply when the button is held before contact. The hover shortcut is separate.
- Optionally enable **Allow two-finger navigation while hovering** with palm rejection. One contact stays ignored. Two fingers can pan, zoom and rotate if the tablet delivers touch events during hover. History and clear gestures stay disabled for those contacts.
- Android Back dismisses an open dialog or menu before leaving the editor. Tapping the canvas outside a menu dismisses it without adding a mark.

## Curves and touch gestures in 0.5

Choose the **Bézier pen** above Line or press N. Tap for corners and drag for smooth points. The second point commits the first segment. Drag a square to move an anchor or a circle to bend the curve. The top bar links or separates handles, inserts a midpoint, removes a point, and opens or closes a path. Choose **Done** or press Enter to finish.

Use **Select → Edit vector points** to revisit a curve or convert a line, rectangle or ellipse. Conversion is undoable. Ellipses use four cubic segments. Use **SketchCraft 0.5 or later** to reopen projects containing curves. For an editable backup, export a .sketchcraft file.

| On the drawing | Action |
| --- | --- |
| Hold one finger with finger drawing disabled | Drag the eyedropper and lift to sample |
| Pinch, turn or slide two fingers | Zoom, rotate or pan |
| Pinch in quickly and release | Fit the paper upright |
| Tap two or three fingers | Undo or redo. Hold to repeat |
| Swipe down with three fingers | Cut or copy a selection or layer contents. Paste as a new layer |
| Scrub three fingers horizontally back, forth and back | Clear the active layer and keep its mask. Two-finger tap undoes it |
| Tap four fingers | Hide or restore both side panels |

The clipboard stays inside SketchCraft until the app closes or you copy again. Turn off **Extra touch gestures** in Pen settings to keep navigation and single undo/redo taps. Lift the S Pen away from the screen before using gestures with palm rejection on.

## Painting and appearance in 0.4

- Tap the sun or moon in the toolbar to choose **Light**, **Dark** or **Use device theme**. This choice stays on the device. The paper, artwork and exports keep their original colors.
- Tap the paintbrush next to **Brush** to open **Brush studio**. Start with one of eight presets, tune the tip, texture and pen pressure settings, then tap **Use brush**. **Save copy** stores up to 24 named presets locally.
- To repaint a stroke, select a round, soft or textured paint mark and reopen Brush studio. Change the settings and tap **Update stroke**. The saved stroke retains its samples and brush settings even if the preset is deleted.
- Tap the mask icon by **Layers** and choose **Paint to hide**. Return to the same menu to restore areas, temporarily disable the mask or remove it. Masks affect all content on their layer, including future marks. Pick any drawing tool to stop masking.
- Drag the **Smudge** tool (S) through pigment on the active layer. Size sets the pickup diameter and opacity sets strength. Smudges are separate, undoable raster patches. Long drags are bounded to protect tablet memory.

0.4 reads earlier projects. Use 0.4 or later for drawings containing layer masks. Export a backup before upgrading.

## Quick tools, color and shapes

- Tap the S Pen side button while hovering to open a tool wheel at the tip. You can also hold the tip still for half a second, tap the circular toolbar button, or press Q. The center opens the color wheel. Tap outside to dismiss.
- Tap the active color or press C to adjust hue, saturation and brightness or enter RGB and hex values. Compare the new color with the original, save swatches, or use the eyedropper. Drag on the drawing and lift to sample the pixel in the magnifier. Recent colors and saved swatches stay on this installation.
- Use the small arrows on either edge to tuck away tools or layers individually. The expand button or Tab hides both. These controls preserve the current canvas position, rotation and zoom.
- Draw a roughly straight line, axis-aligned rectangle or ellipse with ink, pencil or marker. Pause at the end until it straightens. Lift to commit or move the tip more than 12 screen pixels to resume freehand. A short tap still makes a dot.
- Open the grid button for **Shapes & snapping**. Adjust the hold delay or disable recognition, set the grid and spacing, snap to nearby shape points, straighten near-squares and circles, or lock lines to angle increments. The angle constraint takes priority if the endpoint cannot land on a grid intersection.

## Galaxy Tab S11 and S Pen

Open **Brush settings → S Pen & renderer** to check the active renderer. **Vulkan · wgpu** means the native renderer has presented a frame. If initialization or drawing fails, the compatibility canvas takes over. Turn off native rendering here to compare the two paths.

- Hover to see the brush footprint. Hold the side button before touching down to erase for one stroke. You can reassign it in settings. Android or Samsung shortcuts can intercept button events.
- Choose light, linear or firm pressure response. Tilt the pencil for broader shading. Finger navigation and the palm guard are on by default on Android.
- Motion prediction is optional on supported Android 14+ devices. Only real pen samples are saved. Settings persist on this installation.

## Build from source

Use a Linux x86-64 host, Git, Python 3.10+, Node.js 24 with npm, a current stable Rust toolchain (tested with 1.100.1), a C linker, zip and unzip. The bootstrap script checks out exact upstream revisions and prepares ignored library-only workspaces. Source trees are verified against the pinned Git revisions before extraction.

```sh
rustup target add wasm32-unknown-unknown aarch64-linux-android
python3 scripts/upstream.py
npm ci --ignore-scripts --no-audit --no-fund
cargo fetch --locked
cargo test --locked
scripts/web.sh
```

Open `build/SketchCraft.html` directly in a modern browser or serve the web folder with `python3 -m http.server 3180 --bind 127.0.0.1 --directory web`. The single HTML file includes the engine, resources and license notices.

### ARM64 Android

Install JDK 21, Android platform 35, build tools 35.0.0 and NDK r27c. Set JAVA_HOME and ANDROID_HOME. After the bootstrap and dependency fetch above, run

```sh
export ANDROID_JAR="$ANDROID_HOME/platforms/android-35/android.jar"
export BUILD_TOOLS="$ANDROID_HOME/build-tools/35.0.0"
export ANDROID_NDK_HOME="$ANDROID_HOME/ndk/27.2.12479018"
scripts/android-legacy.sh
```

The debug-signed APK is `build/SketchCraft.apk`. A local test keystore is generated on first build. Keep it for updates to the same installation. Do not use it for production. The native library uses 16 KiB segment alignment. The APK needs a modern Android System WebView and declares no network permission.

### Verification

With Playwright installed and Chromium available, run `node tests/editor.cjs` against the server. Use `CHROMIUM` to override the executable. `SINGLE_FILE=1 node tests/editor.cjs` exercises the bundled HTML through an intercepted localhost response with other requests blocked. The tests write screenshots and exports to the ignored build directory.

Run `node tests/actions.cjs` for the pen wheel, view, hover and narrow-screen actions. Run `node tests/vectors.cjs` for curve, project and multi-touch checks. Run `node tests/benchmark.cjs` to time the offline Chromium editor on 20,000 objects in ten layers. Pass another standalone HTML file as its first argument to compare builds. The benchmark excludes storage writes, GPU presentation and device input latency.

Run `node tests/formats.cjs` after the web build to exercise offline file selection, round-trips, corrupt input handling, undo, brush libraries and the Android export protocol. For independent checks, install Pillow, ReportLab, ezdxf and PyMuPDF in a Python environment and run the following from the project root.

```sh
python3 tests/interop.py
EXTERNAL=1 node tests/formats.cjs
python3 tests/interop.py --verify
```

To include an independent PSD import, use ImageMagick to run `convert build/external.tif -alpha off -type TrueColor -depth 8 build/external.psd` after generating fixtures. Set `PSD_FIXTURE=1` alongside `EXTERNAL=1` for the browser test.

Run the Android bridge state tests with Node. On a Vulkan host, run the pixel tests separately. After the editor test, you can also replay its Alpine Lake frame at 2560 × 1600 into `build/gpu.png`.

```sh
node tests/shapes.cjs
node tests/viewport.cjs
cargo test --locked --test gpu -- --ignored --nocapture
SKETCHCRAFT_FRAME=build/viewport.json cargo test --locked --test gpu -- --ignored --nocapture
```

See [engineering notes and device checklist](docs/engineering.md) for the current scope, sources and remaining validation.

## Licensing

The Rust engine is available under [MIT](LICENSE-MIT) or [Apache-2.0](Apache-2.0). The application, test and build sources are under [MPL-2.0](MPL-2.0). Upstream libraries retain their licenses. Build scripts collect dependency notices into the app. The offline color wheel uses the unmodified [iro.js 5.5.2](https://github.com/jaames/iro.js) distribution under MPL-2.0 with [dependency notices](docs/iro-notices.txt). SketchCraft is independent of ArtCraft.

### Command harness

The optional desktop CLI reads one JSON kernel command per line. Each line produces one JSON response. Keep the process open to query a previously supplied index. For example, these commands generate a snapped ellipse and a pressure-sensitive path.

```sh
cargo run --locked --bin sketchcraft-cli <<'END'
{"op":"shape","kind":"ellipse","rect":[23,21,291,204],"grid":25}
{"op":"stroke","kind":"ink","width":8,"smoothing":0.05,"rgb":[20,40,70],"seed":7,"points":[[0,0,0.3,0,0,0],[150,125,0.9,30,0,32]]}
END
```

The CLI only runs kernel operations. Full document commands and export are in the interactive application.
