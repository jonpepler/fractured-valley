# single-model: one copy of the physics, CPU and GPU

A spike for brief 16 (store: `briefs/16-single-model.md`, `research/single-model-2026-12-06/`). One real phase of fv-core, `transport::diffuse_face` (flame contact, conduction, mixing, pressure across a face), is written **once** in Rust and runs:
- natively on the CPU (tests, reference);
- on any WebGPU, compiled by **rust-gpu** to SPIR-V and translated by **naga** to WGSL;

with the same bits as fv-core on every face, and as fv-gpu's hand-written WGSL.

## Layout

`fvm` and `phys` are in the rust-core workspace (stable Rust; fv-core uses them). The crates here use them by path.

| crate | what |
|---|---|
| `../rust-core/fvm/` | one integer API (`I` = i64, `W` = i128): native on the CPU, pairs of u32 words on the GPU (`--features soft` forces the words on the CPU too). `tests/soft_is_native.rs` checks the words against native on 2 M random operands. |
| `../rust-core/phys/` | `diffuse_face`, written once against `fvm`; the buffer layout (fv-gpu's). `no_std`. fv-core's `transport::diffuse_face` calls it. |
| `kernels/` | the GPU entry point (`faces_main`), built by cargo-gpu with its own nightly. Outside the workspace. |
| `host/` | the harness: real faces from fv-core scenes, fv-core's own fluxes as the expected output, the kernels run on wgpu, timings; `tests/equal.rs`. |
| `web/` | the browser check (headless Chromium, WebGPU). |
| `ops/` | the per-operation fuzz entry point (`ops_main`): every `fvm` word routine on its own (`fvm::soft::probe`), built like `kernels/`. |
| `kernels.spv`, `ops.spv` | the built SPIR-V, kept so the tests run without the nightly. |

## Commands (from this folder)

```
# rebuild the SPIR-V (installs nightly-2026-08-15 and rust-gpu's backend the first time: ~20 min)
cargo install cargo-gpu --version 0.11.0 --locked
cargo gpu build --auto-install-rust-toolchain --shader-crate kernels --output-dir out-spv && cp out-spv/kernels.spv .

# the per-operation fuzz kernel (same toolchain)
cargo gpu build --auto-install-rust-toolchain --shader-crate ops --output-dir out-ops && cp out-ops/ops.spv .

# tell the check on every push what each was built from
node ../../ci/shaders/prebuilt.mjs --built spikes/single-model/kernels.spv
node ../../ci/shaders/prebuilt.mjs --built spikes/single-model/ops.spv

# tests: CPU, GPU (lavapipe), and the word arithmetic against native
VK_ICD_FILENAMES=/usr/share/vulkan/icd.d/lvp_icd.json cargo test --release -p host
cargo test --release -p host --features soft --test equal
(cd ../rust-core && cargo test --release -p fvm --features soft)

# timings, and the buffers + both WGSL files for the browser
VK_ICD_FILENAMES=/usr/share/vulkan/icd.d/lvp_icd.json cargo run --release -p host -- web/data
node web/test.cjs

# which word routine a GPU gets wrong: N operand sets (default 2^20, fixed seed),
# mismatches per operation (GPU vs CPU words, CPU words vs native), first 3 of each
cargo run --release -p host -- ops [N]
```

Env: `FV_DUMP_WGSL=<path>` writes the generated WGSL (faces_main, or ops_main with `ops`); `FV_DIFF=1` prints which output words differ; `FV_CHECKS=none|bounds|loops|div` turns off wgpu's runtime checks.

## rust-gpu rules learned here

- **Choose values, not references.** `if up { lo } else { hi }` on two `&[I; 7]` becomes a pointer phi, which SPIR-V for WebGPU can't express: copy the array (`*lo`).
- **No panic paths in helpers.** rust-gpu force-inlines any function that can panic, even a u32 `/` (division-by-zero check). With every helper inlined, the WGSL was 2.4 MB and Chromium took 26 s to compile it; `checked_div` makes it 181 KB.
- **No u64/i64/i128 in GPU code.** WebGPU has no 64-bit integers; `fvm`'s word types are the only place this shows.
- **No floating point.** fv-core's `buoyant_churn` takes an f64 square root; here it is an exact integer one (same results at these sizes).

## Experiments (off by default)

- `--features fast-conducted` (kernels, host): `conducted`'s three divides as a shift plus a 64-bit divide instead of the 128-bit path. Same bits. On lavapipe it is within noise of the default.
- `--features unchecked` (kernels): no bounds checks on buffer reads on the GPU. No measurable change.

Build either with `cargo gpu build --auto-install-rust-toolchain --shader-crate kernels --features <name> --output-dir out-<name>`, then run it with `FV_SPV=out-<name>/kernels.spv`.
