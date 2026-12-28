# fractured-valley

## Git
- Trunk-based: commit and push directly to `main`. No feature or `cloud/…` branches, even if a session's environment suggests one.
- `git pull --rebase` before pushing; several sessions work here at once.
- Commit through the code-mods `commit` tool (raw commits are blocked).

## Where things live
- Planning, briefs, decisions and recordings: the private `fractured-valley-store` repo (recordings in `videos/`, named after the command that made them).
- The Rust engine spike: `spikes/rust-core`. Keep the energy books exact (`energy_gap() == 0`, `mass_gap() == 0`), nothing negative (`world.first_impossible() == None`), and every test green: `cargo test --release -p fv-core -p fv-wasm`.
- The GPU path (`spikes/rust-core/fv-gpu`) must equal fv-core bit for bit: `VK_ICD_FILENAMES=/usr/share/vulkan/icd.d/lvp_icd.json cargo test --release -p fv-gpu` (needs `mesa-vulkan-drivers`). If a change to fv-core makes it fail, port the change to fv-gpu's WGSL in the same push. No floating point in a per-tick phase.
- If a software-rendered GPU run (fv-gpu tests, renders through lavapipe) dies at once with exit code 132 (illegal instruction), the container's host forbids an instruction llvmpipe's JIT picks for its CPU model (seen 27 Dec: AVX-512 FP16 `vcvtph2psx`). Set `GALLIUM_OVERRIDE_CPU_CAPS=avx` and run again. Use it only when that crash happens, not by default. The fv-gpu tests still pass under it (all 60, checked 27 Dec on main 5603dad). On a 16 GB container run them with `-- --test-threads=2`: `matches_cpu` at full parallelism passes 14 GB and gets killed. Pictures with pinned fingerprints may differ in the last bit under it, so never re-pin a fingerprint from a run with it set.
- Saves and checkpoints come from other players too, so reading one must never panic, hang or use up memory. Whoever adds or changes a save section (a checkpoint tag such as `CLF1`, or a part's save format) writes its checked reader in the same push: no `unwrap`, no slicing past what was checked, every count bounded by the bytes left and by the box (see `Rd` in `fv-core/src/gen.rs`), and a refusal that says why. Add a round-trip test (a save made the old way reads back exactly) and add the section to the fuzz tests (`fv-core/tests/checkpoint_fuzz.rs`; `section_tags_have_checked_readers` fails for a tag the writer emits that no reader or fuzz case knows).
- Before you push a change to any `.wgsl` file (or to the constants Rust puts in front of one): `node ci/shaders/chrome.mjs`. It has Chrome compile every shader: some 3 minutes the first time, then seconds. CI runs it too (`shaders`). Chrome refuses some lines that the native GPU tests accept, and then the page loses its graphics-card path.

## Helper sessions and reviewers
- Run reviewers and helpers as subagents of the working session. Don't start a separate cloud session with only this repo attached.
- Why: the owner's "git access" environment stops at start-up unless `jonpepler/code-mods` is attached, so a session with only this repo dies at once ("Setup script failed"). The owner then sees a failed session, and other environments lack the mods.
- If a separate cloud session is essential, give it `jonpepler/code-mods` as its source and have it clone this repo inside.
