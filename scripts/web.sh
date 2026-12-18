#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
cargo build --lib --locked --target wasm32-unknown-unknown --release
cp target/wasm32-unknown-unknown/release/sketchcraft.wasm web/engine.wasm
node scripts/codecs.mjs
python3 scripts/licenses.py
python3 scripts/standalone.py
