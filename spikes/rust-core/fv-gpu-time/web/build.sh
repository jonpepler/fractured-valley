#!/usr/bin/env bash
# Builds the valley's timing page into one file with everything in it,
# fv-gpu-time/web/dist/gpu-time.html (or the folder given). Needs the
# wasm32-unknown-unknown target and wasm-bindgen-cli 0.2.130.
#   bash fv-gpu-time/web/build.sh [FOLDER]
set -euo pipefail
WEB=$(cd "$(dirname "$0")" && pwd)
OUT=${1:-$WEB/dist}
mkdir -p "$OUT"; OUT=$(cd "$OUT" && pwd)
cd "$WEB/../.."                               # spikes/rust-core (the workspace)
# Its own target dir: its flags are its own.
TARGET=${CARGO_TARGET_DIR:-$PWD/target}/gpu-time
# (Its messages name source files: without the folders of whoever built it.)
export RUSTFLAGS="${RUSTFLAGS:-} --remap-path-prefix=${CARGO_HOME:-$HOME/.cargo}=cargo --remap-path-prefix=$(cd ../.. && pwd)=."
CARGO_TARGET_DIR=$TARGET cargo build --release -p fv-gpu-time --lib --target wasm32-unknown-unknown
TMP=$(mktemp -d); trap 'rm -rf "$TMP"' EXIT
wasm-bindgen --target no-modules --no-typescript --out-dir "$TMP" "$TARGET/wasm32-unknown-unknown/release/fv_gpu_time.wasm"
node -e '
  const fs = require("node:fs"), [page, tmp, out] = process.argv.slice(1)
  // (A closing script tag in the code would end the element early.)
  const js = fs.readFileSync(`${tmp}/fv_gpu_time.js`, "utf8").replaceAll("</script", "<\\/script")
  const wasm = fs.readFileSync(`${tmp}/fv_gpu_time_bg.wasm`).toString("base64")
  const html = fs.readFileSync(page, "utf8").replace("/*ENGINE*/", () => js).replace("/*WASM*/", () => wasm)
  fs.writeFileSync(out, html)
  console.log(`built ${out} (${(html.length / 1e6).toFixed(1)} MB)`)
' "$WEB/page.html" "$TMP" "$OUT/gpu-time.html"
