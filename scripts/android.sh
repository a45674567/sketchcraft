#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
export PATH="$JAVA_HOME/bin:$BUILD_TOOLS:$PATH"
export CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER="$ANDROID_NDK_HOME/toolchains/llvm/prebuilt/linux-x86_64/bin/aarch64-linux-android26-clang"
export CARGO_TARGET_AARCH64_LINUX_ANDROID_RUSTFLAGS="-C link-arg=-Wl,-z,max-page-size=16384"
cargo build --lib --release --locked --target aarch64-linux-android
node scripts/codecs.mjs
python3 scripts/licenses.py
mkdir -p build
dir="$(mktemp -d "$PWD/build/apk.XXXXXX")"
mkdir -p "$dir"/{classes,assets,lib/arm64-v8a}
cp web/*.{js,html,svg,css,txt} "$dir/assets/"
cp target/aarch64-linux-android/release/libsketchcraft.so "$dir/lib/arm64-v8a/"
javac --release 8 -classpath "$ANDROID_JAR" -d "$dir/classes" android/*.java
d8 --lib "$ANDROID_JAR" --min-api 26 --output "$dir" "$dir"/classes/org/sketchcraft/*.class
aapt package -M android/AndroidManifest.xml -I "$ANDROID_JAR" -S android/res -A "$dir/assets" -F "$dir/unsigned.apk"
(cd "$dir"; zip -q unsigned.apk classes.dex lib/arm64-v8a/libsketchcraft.so)
zipalign -f 4 "$dir/unsigned.apk" "$dir/aligned.apk"
key=build/debug.keystore
if [[ ! -e "$key" ]]; then
 keytool -genkeypair -keystore "$key" -storepass android -keypass android -alias androiddebugkey -keyalg RSA -keysize 3072 -validity 10000 -dname "CN=SketchCraft Local Debug"
fi
apksigner sign --ks "$key" --ks-pass pass:android --out build/SketchCraft.apk "$dir/aligned.apk"
apksigner verify --verbose build/SketchCraft.apk
