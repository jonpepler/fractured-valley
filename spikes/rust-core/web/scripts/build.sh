#!/usr/bin/env bash
# Builds everything the web harness serves, into web/dist:
#   pkg-st/      the single-threaded WebAssembly build (stable Rust)
#   pkg-mt/      the threaded build (nightly: shared memory, rayon on Web Workers)
#   native.json  the native build's hash list for the determinism scenario
#   native-tree.json  the same for the dead-tree scene (the speed test)
#   pkg-screen/  the sandbox's screen (fv-sandbox: fv-render on a canvas)
#   gpu-time.html  times the valley's tick on the CPU and the graphics card (fv-gpu-time)
#   version.json the game's version: the SHA-256 of each pkg-*/fv_wasm_bg.wasm
#                built here, and one id for them all (see fv.ts `buildId`)
#   js/, *.html  the pages (index.html is the sandbox)
#
#   bash scripts/build.sh          everything
#   bash scripts/build.sh js       only the pages (after editing TypeScript)
#   SKIP_THREADS=1 bash scripts/build.sh   no nightly build
#   FV_NIGHTLY=nightly-2026-11-25 bash scripts/build.sh   a specific nightly
#
# Needs wasm-bindgen-cli at the same version as the crate (0.2.130):
#   cargo install wasm-bindgen-cli --version 0.2.130 --locked
set -euo pipefail
cd "$(dirname "$0")/.."
WEB=$PWD
CORE=$WEB/..                                  # spikes/rust-core (the workspace)
TARGET=${CARGO_TARGET_DIR:-$CORE/target}
mkdir -p dist

if [ "${1:-all}" != js ]; then
  echo "== native hash list"
  (cd "$CORE" && CARGO_TARGET_DIR=$TARGET cargo run --quiet --release -p fv-wasm --example native_hashes) > dist/native.json
  (cd "$CORE" && CARGO_TARGET_DIR=$TARGET cargo run --quiet --release -p fv-wasm --example native_hashes -- tree) > dist/native-tree.json

  echo "== single-threaded wasm (stable)"
  (cd "$CORE" && CARGO_TARGET_DIR=$TARGET cargo build --release -p fv-wasm --features phase-timing,bodies,rot,plants,sound,lives --target wasm32-unknown-unknown)
  wasm-bindgen --target web --out-dir dist/pkg-st "$TARGET/wasm32-unknown-unknown/release/fv_wasm.wasm"

  echo "== the sandbox's screen (fv-render on a canvas; stable)"
  # Its own target dir: wgpu's web build shares nothing with the others.
  (cd "$CORE" && CARGO_TARGET_DIR=$TARGET/web cargo build --release -p fv-sandbox --target wasm32-unknown-unknown)
  wasm-bindgen --target web --out-dir dist/pkg-screen "$TARGET/web/wasm32-unknown-unknown/release/fv_sandbox.wasm"

  echo "== the valley's timing page (fv-gpu-time; stable)"
  CARGO_TARGET_DIR=$TARGET bash "$CORE/fv-gpu-time/web/build.sh" "$WEB/dist"

  if [ -z "${SKIP_THREADS:-}" ]; then
    echo "== threaded wasm (nightly)"
    # Atomics + shared memory, and std rebuilt with them (the shipped std is
    # built without). The --export flags let wasm-bindgen set up each
    # worker's thread-local storage. Kept in a separate target dir so these
    # flags never mix with the stable build's. Shared memory has a fixed
    # maximum: 4 GiB, WebAssembly's most (a big valley's fire passed 1 GiB:
    # the memory never shrinks, and the threads each keep their own).
    # Browsers reserve address space for it, not memory.
    (cd "$CORE" && CARGO_TARGET_DIR=$TARGET/threads \
      RUSTFLAGS='-C target-feature=+atomics,+bulk-memory,+mutable-globals -C link-arg=--shared-memory -C link-arg=--max-memory=4294967296 -C link-arg=--import-memory -C link-arg=--export=__wasm_init_tls -C link-arg=--export=__tls_size -C link-arg=--export=__tls_align -C link-arg=--export=__tls_base' \
      cargo +"${FV_NIGHTLY:-nightly}" build --release -p fv-wasm --features threads,phase-timing,bodies,rot,plants,sound,lives --target wasm32-unknown-unknown -Z build-std=panic_abort,std)
    wasm-bindgen --target web --out-dir dist/pkg-mt "$TARGET/threads/wasm32-unknown-unknown/release/fv_wasm.wasm"
  fi

  echo "== version.json"
  # The game's version: one id for the builds made here, which give the same
  # results (so a page on either may join a page on the other). It lists the
  # SHA-256 of each build's WebAssembly, made from the files just written,
  # and `version` is the SHA-256 of those hashes, sorted and joined with ','.
  # fv.ts `buildId` uses `version` only if what it loaded is listed. A build
  # not made in this run (pkg-mt left over with SKIP_THREADS=1) is not listed.
  builds=(st); [ -z "${SKIP_THREADS:-}" ] && builds+=(mt)
  node -e '
    const { createHash } = require("node:crypto"), fs = require("node:fs")
    const sha = b => createHash("sha256").update(b).digest("hex")
    const wasm = Object.fromEntries(process.argv.slice(1).map(b => [`pkg-${b}/fv_wasm_bg.wasm`, sha(fs.readFileSync(`dist/pkg-${b}/fv_wasm_bg.wasm`))]))
    const version = sha(Object.values(wasm).sort().join(","))
    fs.writeFileSync("dist/version.json", JSON.stringify({ version, wasm }, null, 2) + "\n")
    console.log(`version ${version}`)
  ' "${builds[@]}"
fi

echo "== pages"
cp public/* dist/
npx esbuild src/determinism.ts src/threads.ts src/threads-worker.ts src/memory.ts src/memory-worker.ts src/peers.ts src/speed.ts src/speed-worker.ts src/sandbox.ts src/sandbox-worker.ts \
  --bundle --format=esm --splitting --target=es2022 --outdir=dist/js --log-level=warning
echo "built $WEB/dist"
