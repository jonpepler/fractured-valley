# fractured-valley

An isometric pixel-art world simulation that runs in the browser: voxel materials, natural processes, living things, and peers playing together without a server.

Early days: this repo currently holds spikes, small experiments that inform the design.

**Play-test the engine:** the browser sandbox (the Rust engine in WebAssembly, drawn by fv-render) is published at https://jonpepler.github.io/fractured-valley/ from `spikes/rust-core/web` (build: `cd spikes/rust-core/web && npm ci && bash scripts/build.sh && npm run serve`). Pick a world size, run the benchmark to see what this machine holds in real time, then place, erase, ignite, pour water and drop pieces.

**Joining a stranger's game, or loading a save from a stranger, isn't safe yet.** Saves and messages from other players are checked, but a crafted one can still use up the page's memory or freeze it. Known ways it can:

- level settings far outside what the game uses, or many blocks marked as changed, so far too much of the valley gets worked out in full;
- queued edits spread across the map, each opening up a new area;
- a resting piece whose blocks are scattered far apart, or resting pieces that lean on pieces missing from the save, so they all wake at once in one heap;
- many loose block pairs that all fall at the same moment;
- many overlapping view areas, or one area stretched across the whole valley;
- a save that stays inside each separate size limit but goes over the memory a page has in total;
- rot settings far beyond what the game uses, so skipping a season never finishes;
- a bad cell in a peer's share of a tick that the spot checks miss, which then crashes the next step.

| Spike | What it explores |
|---|---|
| `spikes/rust-core` | The Rust engine (fv-core), its WebAssembly build and browser sandbox (fv-wasm, fv-sandbox, `web/`), the GPU path (fv-gpu) and the renderer (fv-render) |
| `spikes/brains-appetite` | One person whose appetite habit lags their activity after an injury: body model, utility brain, nightly retrospection; headless and exact (`cargo test --release`) |

Two early TypeScript spikes, `spikes/voxel-sandbox` (the first sandbox, with its cross-browser check) and `spikes/cell-step-bench` (the same cell rules in TypeScript and Rust, timed), were retired on 23 December 2026: the Rust engine replaced them. They live in this repo's history: `git show 33c97cd:spikes/voxel-sandbox/package.json`, or `git checkout 33c97cd -- spikes/voxel-sandbox` to bring one back.
