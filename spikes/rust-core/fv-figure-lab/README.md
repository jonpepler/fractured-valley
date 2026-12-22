# fv-figure-lab (WO30, figure looks)

A lab for how people and animals are drawn. The looks it tried (rounds 1–4)
landed in fv-render as `FigureLook` (WO28, a6b5990), set with
`Renderer::set_figure_look`, with per-figure bone radii from
`set_figure_radii`. The lab draws through fv-render itself now.

- `render-fork/`: the old copy of fv-render, with the voxel, silhouette and
  soft-outline trials of rounds 1–3. Nothing here uses it. It stays only until
  WO32's showcase has moved off it, then goes.
- `src/species.rs` (library): real measurements per creature, and
  `repose` / `radii` to draw WO26's animals with them.
- `src/pose.rs`: a copy of `fv-draw::standin` where a four-legged body can
  be given its real measurements (`QuadBuild`). It also has a person eating
  from the hand and climbing.
- `src/main.rs`: the reels. `src/measure.rs`: side-on proportions against the reference.

Its own workspace, so build it from this folder (sharing rust-core's target):

    CARGO_TARGET_DIR=../target cargo build --release
    VK_ICD_FILENAMES=/usr/share/vulkan/icd.d/lvp_icd.json ../target/release/fv-figure-lab reel roe --out DIR
    ../target/release/fv-figure-lab measure roe --out DIR

Proportions: `fractured-valley-store/research/figure-looks-2026-12-22/proportions.md`.
