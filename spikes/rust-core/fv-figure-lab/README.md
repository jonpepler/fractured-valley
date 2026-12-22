# fv-figure-lab (WO30, figure looks)

A lab for how people and animals are drawn. It doesn't change fv-render,
fv-draw, fv-body or fv-core: it carries its own copies of what it changes,
so a chosen look can go into fv-render later as one reviewed diff (WO28).

- `render-fork/`: a copy of `fv-render` with a `Look` switch on the figure
  pass (A current; B pixel sprite; C voxels; D flat cel), a voxel size, and
  per-figure bone radii in cells. Diff it against `../fv-render` to see the change.
- `src/pose.rs`: a copy of `fv-draw::standin` where a four-legged body can
  be given its real measurements (`QuadBuild`). It also has a person eating
  from the hand and climbing.
- `src/main.rs`: the reels. `src/measure.rs`: side-on proportions against the reference.

Its own workspace, so build it from this folder (sharing rust-core's target):

    CARGO_TARGET_DIR=../target cargo build --release
    VK_ICD_FILENAMES=/usr/share/vulkan/icd.d/lvp_icd.json ../target/release/fv-figure-lab reel roe --out DIR
    ../target/release/fv-figure-lab measure roe --out DIR

Proportions: `fractured-valley-store/research/figure-looks-2026-12-22/proportions.md`.
