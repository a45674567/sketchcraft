# SketchCraft Rust · 0.7.0-alpha.3

This preview installs as **SketchCraft Rust** on ARM64 Android 8 or newer with a compatible Vulkan 1.1 driver. It has a separate app ID and storage from SketchCraft 0.6.0. Keep the original installed and keep independent copies of your projects while testing.

## Moving a drawing on a Galaxy Tab

1. In SketchCraft 0.6.0, export a **SketchCraft project** to Downloads.
2. Launch **SketchCraft Rust**, tap the drawing name and choose **Open from Android Files…**. Pick the project in Downloads. Leave **Place as one image** off to keep layers and vectors editable.
3. To add a reference photo instead, choose a visible unlocked layer, turn on **Place as one image** and tap **Place from Android Files…**. For a PDF, set the page number before choosing the file. If you edit while a provider is loading a file, SketchCraft keeps your edits and asks you to open it again.
4. Use **Save a copy** for a named project or **Export** for other formats. Choose the destination in Android Files. The app only needs access to the selected document.

The Drawings panel also lists the local folder, usually **Internal storage → Android → media → org.sketchcraft.rust**. To save there, turn off **Choose destination in Android Files** under **Export**. This switch also applies to project copies and brush exports for the current session. Keep important files outside the app folder before uninstalling or clearing app data.

The editor keeps one automatic recovery file. Changes trigger a save after a brief pause and when the app loses focus. Recovery replaces the previous session, including after you open another drawing. Undo history stays in memory for up to 64 edits. If a recovery file cannot be opened, the editor attempts to preserve its original bytes as a separate backup before writing a new one.

## Drawing and navigation

Alpha 3 updates Rust Alphas 1 and 2 in place. Keep a separate backup of important drawings. The previous grid setting carries over to the new snapping controls.

### S Pen

- Hold the tip still for half a second with an ink, pencil, marker or paint brush. Slide toward a wheel icon and lift to select it. Lift in place to keep the wheel open. You can also click the side button while hovering if the tablet delivers the event, or tap the circular toolbar icon.
- Tap the center for color. Drag it horizontally for size or vertically for opacity, then lift to apply. Tap **All actions** below or above the wheel to reach other tools. The drawing menu also has **All actions**.
- Open **All actions → Pen and gestures**. Choose what happens when you hold the button before contact. You can erase, sample color, pan, open All actions or ignore the button. The hover click and stationary tip shortcuts have their own switches.
- With **S Pen motion prediction** enabled, the editor requests an 8 ms preview from Android MotionPredictor on supported Android 14+ devices. A Rust estimate is used when unavailable. The panel shows the source after a stroke. The renderer drops predictions beyond 32 ms or 60 logical pixels, and removes the preview when real samples arrive or the pen stops. Estimates never enter saved strokes or undo history.
- With **Two-finger navigation during hover** and palm rejection enabled, one finger is ignored during hover. Two fingers can pan, rotate and zoom if the device sends those events. Guarded touches cannot trigger undo, redo or clear.
- Choose **All actions → Pen zoom and rotate**. Touch a point to keep it fixed, drag vertically to zoom and horizontally to rotate. Lift to resume the previous tool.

### Touch gestures

| Gesture | Result |
| --- | --- |
| Drag one finger with finger drawing off | Pan |
| Hold one finger with finger drawing off, drag, then lift | Sample the color under the release point |
| Slide, pinch or turn two fingers | Pan, zoom or rotate. A fast inward pinch fits the paper |
| Tap two or three fingers | Undo or redo. Hold to repeat |
| Swipe down with three fingers | Cut or copy the selection or layer contents. Paste as a new layer |
| Scrub three fingers horizontally back, forth and back | Clear artwork and keep the layer mask. Two-finger tap undoes the clear |
| Tap four fingers | Hide or restore both side panels |

Turn off **Extra touch gestures** to keep basic navigation and single undo/redo taps. The clipboard is local to the running editor.

### Shapes and snapping

Tap the grid icon in the top bar or on the wheel. **Show grid** and **Snap to grid** are independent. Set spacing from 2 to 1024 drawing pixels. Nearby shape centers, corners, midpoints, line endpoints and Bézier anchors can attract points within a radius of 2 to 40 logical screen pixels. Shape targets take priority over the grid. A line angle lock of 15°, 30°, 45° or 90° takes precedence when a snapped point lies off the chosen angle.

Enable **Straighten near-squares and circles** to equalize nearly matching sides. Draw a line, rectangle or ellipse with ink, pencil or marker, then pause to recognize it. Lift to accept or move more than 12 logical pixels to resume freehand. Adjust the hold delay or disable recognition from the same panel.

### Editing

- With Bézier selected, tap corners or drag out handles. Use **Finish** or **Close path**. With Select, drag squares to move anchors and circles to bend segments. Use **Edit vector points** to convert a line, rectangle or ellipse. Selection commands appear in the inspector, also accessible through **All actions → Brush**.
- **Layers** has visibility, order, lock, blend, opacity, masking and layer copy/paste. The lasso lifts selected pixels into a movable object. Use the moon or sun button for dark or light mode.

## File exchange

| File | Behavior |
| --- | --- |
| .sketchcraft | Version 1 editable ZIP project, including content outside the paper. Use this as the master. |
| .skbrushes | Open a library from Drawings. Save and export custom presets from Brush studio. |
| PSD, ORA | Import and export supported pixel layers. Complex stacks can fall back to the merged image. Masks are baked into exported pixels. |
| PNG, JPEG, WebP, BMP, GIF, TIFF, TGA | Open and export still images. Choose Transparent PNG to omit paper. |
| HEIC, HEIF, AVIF | Import a still photo using Android 11+ platform codecs where available. Use PNG, JPEG or WebP for export. Linux requires libheif.so.1 with HEVC and AV1 decoders. |
| SVG, SVGZ | Simple paths can stay editable. More complex artwork may rasterize. External image paths are disabled. Convert text to paths before import. |
| PDF | Select a page in Drawings to rasterize. Export one flattened page. |
| DXF | Import planar ASCII linework and export visible shape and curve centerlines as R12 polylines. Check dimensions before fabrication. |
| KRA | Import the embedded merged PNG preview only. |

Imports and exports are limited to 64 MB. Projects allow 32 MB of document JSON, 128 layers and 100,000 objects. Pixel operations and individual formats have additional limits. Animation, advanced Photoshop effects, color management and live text do not round-trip.

HEIC and AVIF are converted to sRGB PNG pixels on Android. Device support varies, especially for AVIF on older releases. Imported photos are limited to 4096 pixels on the longest side and 12 megapixels. If the embedded PNG would exceed 23.9 MB, SketchCraft scales it down to at most 5.6 megapixels. Keep the original for full resolution, metadata and HDR.

File conversion, provider transfers and routine recovery writes run in the background. An export captures the drawing when you tap the format. The app waits for pending recovery writes when it loses focus. Layers with at least 512 objects use a spatial index for visible objects and hit testing. Drawing a new stroke extends the index. Undo and other layer replacements rebuild it as needed. Large visible scenes still depend on device memory and GPU performance.

## Build

Use a Linux x86-64 host with Git, Python 3.10+, a current stable Rust toolchain, a C linker, zip, JDK 21 and the Android SDK. Install platform 35, build tools 35.0.0 and NDK r27c. Set JAVA_HOME and ANDROID_HOME. The native path does not require Node, npm or a browser build.

```sh
rustup target add aarch64-linux-android
python3 scripts/upstream.py
cargo fetch --locked
export ANDROID_JAR="$ANDROID_HOME/platforms/android-35/android.jar"
export BUILD_TOOLS="$ANDROID_HOME/build-tools/35.0.0"
export ANDROID_NDK_HOME="$ANDROID_HOME/ndk/27.2.12479018"
scripts/android.sh
```

The default Android build produces `build/SketchCraft-Rust.apk`. The script generates or reuses a local debug key, includes dependency and font notices, verifies the signature and alignment, and checks the APK contents and native entry points. Keep the debug key for local updates. Use a production signing key for distribution.

For Linux development, use X11 or XWayland and a Vulkan driver. The optional directory argument sets the drawing folder. A dropped file opens as a drawing.

```sh
cargo run --locked --features studio --bin sketchcraft-studio -- ./Drawings
```

The mouse wheel zooms at the pointer. Z and Y undo and redo. B, E, N and V switch to ink, eraser, Bézier and Select. Q opens Quick tools, 0 fits the paper and Escape cancels.

## Implementation and verification

The `studio` Cargo feature selects the native editor. `src/studio/activity.rs` handles Android lifecycle, historical motion samples, pressure, tilt and pen buttons through android-activity. Rust calls Android's storage and MotionPredictor APIs via JNI. Android's NDK lacks an activity-result callback. The APK includes one Java class, `android/native/FileActivity.java`, which extends NativeActivity to launch the system intent on the UI thread and return the selected URI or cancellation. Rust handles document streams and codecs. No WebView, JavaScript, HTML or WebAssembly ships in the APK. The Linux host uses winit. Both hosts share the same document, input, UI and file code.

Vello draws the artwork and egui-wgpu composites the controls into the same Vulkan frame. The renderer receives typed Rust frames and reuses cached geometry and textures by object ID. The JSON files under assets hold the original sample, icons and preset data. Use `scripts/android-legacy.sh` for the 0.6.0 Android bridge and `scripts/web.sh` for the browser client after the compatibility setup in the README.

```sh
cargo fmt -p sketchcraft -- --check
cargo clippy --locked --features studio --lib --bin sketchcraft-studio --no-deps -- -D warnings
cargo test --locked --features studio --lib --test studio
cargo test --locked --test kernel
# Compare 100 viewport lookups with a full scan of 100,000 objects
cargo test --locked --features studio --lib large_viewport -- --ignored --nocapture
# With libheif, HEVC and AV1 support
cargo test --locked --features studio --test studio heif_avif -- --ignored
# With a Vulkan driver
cargo test --locked --features studio --test studio -- --ignored --skip heif_avif
cargo test --locked --test gpu -- --ignored
```

The Vulkan editor test writes screenshots under build and exercises a stroke, the Export control, the pen wheel and snapping settings. For independent file fixtures, prepare the 0.6.0 editor and format tests in the [README](../README.md#verification) first, then set `EXTERNAL=1` and `SKETCHCRAFT_PROJECT=build/test.sketchcraft` for the native tests.

Before making this the primary tablet build, verify actual S Pen hover and pressure, quick taps, two-finger navigation, rotation and split screen, switching apps during a stroke, background recovery and opening and placing both photo fixtures from Downloads, cancelling the picker and reopening a project saved to another provider. Compare sustained drawing latency and memory use against 0.6.0 on the Galaxy Tab S11. Desktop Vulkan tests cannot establish these device results.
