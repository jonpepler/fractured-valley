# fractured-valley

An isometric pixel-art world simulation that runs in the browser: voxel materials, natural processes, living things, and peers playing together without a server.

Early days: this repo currently holds spikes, small experiments that inform the design.

```bash
pnpm install
pnpm dev
```

**Play-test the engine:** the browser sandbox (the Rust engine in WebAssembly, drawn by fv-render) is published at https://jonpepler.github.io/fractured-valley/ from `spikes/rust-core/web` (build: `cd spikes/rust-core/web && npm ci && bash scripts/build.sh && npm run serve`). Pick a world size, run the benchmark to see what this machine holds in real time, then place, erase, ignite, pour water and drop pieces.

| Spike | What it explores |
|---|---|
| `spikes/rust-core` | The Rust engine (fv-core), its WebAssembly build and browser sandbox (fv-wasm, fv-sandbox, `web/`), the GPU path (fv-gpu) and the renderer (fv-render) |
| `spikes/voxel-sandbox` | 10 cm sparse voxel world, iso pixel-art renderer, deterministic fire, regrowth and falling blocks, lockstep play between peers |
| `spikes/cell-step-bench` | The same cell rules in TypeScript and Rust/WebAssembly, timed and checked for identical results |
| `spikes/brains-appetite` | One person whose appetite habit lags their activity after an injury: body model, utility brain, nightly retrospection; headless and exact (`cargo test --release`) |

Open the sandbox in two tabs to play together (`?net=broadcast`, the default), or on two machines with `?net=trystero&room=<name>`. `?net=solo` plays alone.
