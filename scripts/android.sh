#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
export PATH="$JAVA_HOME/bin:$BUILD_TOOLS:$PATH"
export CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER="$ANDROID_NDK_HOME/toolchains/llvm/prebuilt/linux-x86_64/bin/aarch64-linux-android26-clang"
export CARGO_TARGET_AARCH64_LINUX_ANDROID_RUSTFLAGS="-C link-arg=-Wl,-z,max-page-size=16384"
export CC_aarch64_linux_android="$CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER"
export AR_aarch64_linux_android="$ANDROID_NDK_HOME/toolchains/llvm/prebuilt/linux-x86_64/bin/llvm-ar"
cargo build --features studio --lib --release --locked --target aarch64-linux-android
mkdir -p build
python3 scripts/licenses.py --studio
dir="$(mktemp -d "$PWD/build/apk.XXXXXX")"
mkdir -p "$dir"/{assets,classes,lib/arm64-v8a}
javac --release 8 -classpath "$ANDROID_JAR" -d "$dir/classes" android/native/FileActivity.java
d8 --lib "$ANDROID_JAR" --min-api 26 --output "$dir" "$dir/classes/org/sketchcraft/rust/FileActivity.class"
cp build/studio-licenses.txt "$dir/assets/licenses.txt"
cp target/aarch64-linux-android/release/libsketchcraft.so "$dir/lib/arm64-v8a/"
aapt package -M android/native/AndroidManifest.xml -I "$ANDROID_JAR" -S android/res -A "$dir/assets" -F "$dir/unsigned.apk"
(cd "$dir"; zip -q unsigned.apk classes.dex lib/arm64-v8a/libsketchcraft.so)
zipalign -f 4 "$dir/unsigned.apk" "$dir/aligned.apk"
key=build/debug.keystore
if [[ ! -e "$key" ]]; then
 keytool -genkeypair -keystore "$key" -storepass android -keypass android -alias androiddebugkey -keyalg RSA -keysize 3072 -validity 10000 -dname "CN=SketchCraft Local Debug"
fi
apksigner sign --ks "$key" --ks-pass pass:android --out build/SketchCraft-Rust.apk "$dir/aligned.apk"
apksigner verify --verbose build/SketchCraft-Rust.apk
zipalign -c 4 build/SketchCraft-Rust.apk
python3 - <<'CHECK'
from zipfile import ZipFile
with ZipFile('build/SketchCraft-Rust.apk') as z:
    assert z.testzip() is None
    assert [n for n in z.namelist() if n.endswith('.dex')] == ['classes.dex']
    dex = z.read('classes.dex')
    assert b'editOutcome' in dex and b'Landroid/widget/EditText;' in dex
    assert b'FileActivity;' in dex and b'onActivityResult' in dex and b'WebView' not in dex
    assert not any(n.endswith(('.js','.html','.wasm','.class')) for n in z.namelist())
    lib = z.read('lib/arm64-v8a/libsketchcraft.so')
    assert b'ANativeActivity_onCreate' in lib and b'android_main' in lib
    assert b'Java_org_sketchcraft' not in lib
CHECK
