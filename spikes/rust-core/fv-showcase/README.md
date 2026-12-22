# fv-showcase (WO32, living-valley showcase)

One engine world with every system on, filmed headless. Design note:
`fractured-valley-store/research/showcase-2026-12-22/design.md`.

Its own workspace (like `fv-figure-lab`), so the rust-core workspace and CI
don't change. It only reads fv-core, fv-plants, fv-rot, fv-draw, WO30's
renderer fork (`fv-render-lab`, for looks B/B1/B2/B3), WO26's wildlife lab
and mind-lab's weather constants.

    CARGO_TARGET_DIR=../target cargo build --release
    VK_ICD_FILENAMES=/usr/share/vulkan/icd.d/lvp_icd.json ../target/release/fv-showcase year \
        --size 256 --frames 100 --days-per-frame 3.65 --light-ticks 2 --out DIR

What is real and what is composited is listed at the top of `src/main.rs`
and burnt into each frame's caption. Every frame checks the engine's books
(`energy_gap`, `mass_gap`, `first_impossible`) and the wildlife lab's.

Switches: `--plants 0`, `--rot 0`, `--wildlife 0`, `--villagers 0`,
`--weather 0`, `--look A|B|B1|B2|B3`, `--centre X,Y --view W,H` for a close view.
