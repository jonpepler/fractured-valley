# spikes/drainage: drainage-first terrain (decision 19, WO16)

A standalone spike of decision 19: drainage planned coarse to fine, from continents and seas down to 102.4 m, then the ground shaped from the plan, and water at rest from the plan plus a local Priority-Flood. It reads fv-core only to render today's generator for comparison; `gen.rs` is untouched. Integers only in the terrain (`plan.rs`, `ground.rs`, `fill.rs`; a test checks it); the renders shade with floats.

## How it works

**Levels** (cells of 10 cm, powers of two, ratio 4): partition 104.9 km, 26.2 km, 6.55 km, 1.64 km, 409.6 m, 102.4 m (the finest planned).

**The top (19.2: seas, continental potential and partitions together)** (`plan.rs`, `build_continent`):
- Sea level is z = 0.
- Partitions are grouped in continent squares of 12 × 12, whose outer ring is always sea. Inside, the footprint varies per square, so squares don't tile visibly: open ocean (1 in 8), two separate masses (2 in 8), or one mass with an offset lobe so the coast bends. Sizes run 60–130 %, placed anywhere that keeps a partition of sea inside the ring, with seeded roughness. Land more than `bound` (4) partitions from sea becomes inland sea, so every land partition is within the bound by construction; with these footprints the backstop converts nothing on seeds 1–6. Test 7 searches outward from each land partition through the plan's own lookups, wrap included.
- Each land partition drains to the neighbour with the least potential (distance to the coast × 2000 + seeded relief below 2000), or to the sea. One interior partition in 10 is a closed basin with a terminal lake.
- Drainage area is summed over the continent's finite partition graph, with no cap.
- **Wrap-ready:** with `Config::wrapped(seed, n)` partition indices wrap modulo n (modulo n·4^k at level k). A wrap is only a modulus. The world size is a parameter (`world: Option<i64>`).

**Below (19.1)** (`build_block`):
- **Irregular cells.** A cell's parent is the parent square holding the cell's centre moved by smooth seeded noise (amplitude 0.3 of the parent, wavelength two parents, slope ≤ 0.45, so the moved lattice never folds). A child cut off from its parent's always-inside core joins a neighbour's parent instead. Parents are exact nested unions of children, so every divide wanders at every level. With plain squares, every cell edge at every level was a straight watershed and the land looked like a maze.
- **Routing.** A parent's children route among themselves, by a seeded shortest-path tree, to their roots:
  - the exit child (where the parent drains into its neighbour, chosen identically by both sides);
  - sea-facing children, which drain straight to the sea;
  - a closed partition's central child.
- **Areas.** Children share their parent's own area exactly, and inflows enter at the neighbour's exit pair, so areas always add up.
- **Levels.**
  - The exit root takes the parent's level.
  - Every other child takes its downstream sibling's level plus the steady-state slope law × its size. The law is S = 8 % × A^−0.45 (from a table, with a minimum of 0.01 %), scaled by a smooth uplift factor of 1–7× so there are uplands and lowlands.
  - Each child is capped by a linear share of every inflow's level above its root, so levels never rise downstream and stay below the water coming in.
- **Lakes.** Cells at 6.55 km, 1.64 km and 409.6 m may be lakes (6–14 % per level, twice as likely on gentle cells). A lake's water stands h above the cell's level, with h bounded by its inflows. The lake's ring of 102.4 m nodes is raised to the water plus the channel depth, and its exit node to exactly the spill. Closed partitions hold a terminal lake at their level.

**The ground (19.3)** (`ground.rs`):
- **Warp.** A bounded domain warp (five octaves, slope sum < 0.5 per axis, fold-free).
- **Base.** The 102.4 m nodes' levels, interpolated bilinearly, or linearly over two triangles where a channel runs along the quad's diagonal (one seeded diagonal per quad may carry one). This has no hollow except at sea and terminal lakes, because every node drains along a quad edge or the triangulated diagonal.
- **Smoothing.** Each node first moves toward its 3 × 3 mean, by at most half the gap to its downstream node and half the gap to its upstream nodes, so no planned step can reverse.
- **Ridges.** Plus 4 % × the distance to the nearest channel.
- **Rivers.** Minus river channels where the catchment is at least 0.17 km²: a parabola with half width 0.6 m × A^¼ (A in 102.4 m cells), at most 30 m, and depth 0.3 m + width/10.
- **Noise.** Plus fine noise (25.6 m and 6.4 m features). It is never negative, zero on channels, and at most min(0.8 m, local channel slope × 51.2 m), so flat ground is smooth ground.

**Water at rest** (`fill.rs`):
- From the plan:
  - the sea at 0 wherever the ground is below it;
  - planned lakes at their level inside their ring;
  - rivers 0.7 of their channel depth deep.
- Then the exact local Priority-Flood (Barnes et al. 2014) over fixed 409.6 m tiles with a 102.4 m margin, sampled every 40 cm, for the small hollows the noise leaves.

## Commands

From `spikes/drainage`:

| Command | What |
|---|---|
| `cargo test --release` | the gate's tests at test size |
| `cargo run --release --bin gate` | the gate on seeds 1–6, as a markdown table (`results/gate.md`) |
| `cargo run --release --bin gate -- wrap` | the wrapping 8 × 8-partition world (`results/gate-wrap.md`) |
| `cargo run --release --bin gate -- costs` | the costs alone (`results/costs.md`) |
| `cargo run --release --bin today` | today's generator's costs on this machine (`results/today-costs.txt`) |
| `cargo run --release --bin render -- continent SEED OUT.png` | one whole continent at partition scale (plan space, 1.64 km cells) |
| `cargo run --release --bin render -- world SEED OUT.png` | 3 × 3 continent squares (6.55 km cells), to show how continents are spaced |
| `cargo run --release --bin render -- coast SEED OUT.png` | the 26.2 km coastal cell at 6.4 m |
| `cargo run --release --bin render -- close SEED OUT.png` | 2 km around an inland river at 40 cm, with the local fill's pools |
| `cargo run --release --bin render -- today SEED OUT.png` | 2 km of today's generator (fv-core `gen.rs`) at 40 cm |
| `cargo run --release --bin render -- shift SEED OUT.png` | the window-shift difference (red where any window differs from the tiles) |
| `cargo run --release --bin render -- pan SEED OUT.mp4` | a pan over the coastal cell at 6.4 m |

Results, renders (downscaled) and the full table are in `results/`; full-size renders and notes are in the store's `research/drainage-2026-12-09/`.
