# spikes/drainage: drainage-first terrain (decision 19, WO16 and the WO16b look pass)

A standalone spike of decision 19: drainage planned coarse to fine, from continents and seas down to 102.4 m, then the ground shaped from the plan, and water at rest from the plan plus a local Priority-Flood. It reads fv-core only to render today's generator for comparison; `gen.rs` is untouched. Integers only in the terrain (`plan.rs`, `ground.rs`, `fill.rs`; a test checks it); the renders shade with floats.

## How it works

**Levels** (cells of 10 cm, powers of two, ratio 4): partition 104.9 km, 26.2 km, 6.55 km, 1.64 km, 409.6 m, 102.4 m (the finest planned).

**The top (19.2: seas, continental potential and partitions together)** (`plan.rs`, `build_continent`):
- Sea level is z = 0.
- **On the open plane, and on a finite world with a bound,** partitions are grouped in continent squares (12 × 12 on the plane, 16 × 16 on a finite world). On a finite world the squares themselves are irregular: each partition belongs to the square holding its centre moved by smooth seeded noise, and a ring of sea partitions is kept only where one square meets another. Each square holds 1–3 masses (each with a lobe), spread ±0.35 of a square, sized 60–130 %, and capped so they stay clear of the ring.
- **On a finite world with no bound (20.5: the default),** there are no squares: one global plan covers the whole torus. Land is where a smooth periodic field (octaves of 1678, 839 and 419 km) is above a threshold that leaves 40 % of partitions' middles on land, about 35 % of the world after the coast's detail. A partition is land if the field comes within its largest possible change of the threshold anywhere on it (5 × 5 samples), so the smooth footprint always lies on planned land. Continents run from islands to thousands of km.
- **Bound.** Land more than `bound` partitions from the sea becomes inland sea, so every land partition is within the bound by construction. On the open plane the bound is 4; on a finite world it defaults to none (20.5) and stays a parameter (`Config::finite(seed, n, bound)`). Test 7 searches outward from each land partition through the plan's own lookups, wrap included.
- **Coastlines** are where a smooth seeded field crosses sea level, not cell membership: a warped distance to discs round the plan's sea cells at 6.55 km, offset by noise of 1.5–6.8 km, as a ramp (0.5 % for 3 km, then 10 %, down to −8 m). The partition mask only bounds where land may be.
- **Continental relief.** Each partition has a smooth target height: rising inland at 15–40 m per partition (a chamfer distance to the sea, so the land falls to the coast in every direction, not along the axes; blurred, times smooth relief), plus valleys and spurs of ±95 m and finer octaves of ±30 m at 210 km and ±15 m at 105 km.
- **Continental courses.** One shortest-path tree from the sea over the partitions (4 neighbours, and a quad's diagonal where the two partitions' children touch). A step costs:
  - a smooth seeded field (210, 420 and 840 km, offset lattices, equal weights, squared so courses share cheap corridors);
  - a per-step random share, so neighbouring streams don't run in lockstep;
  - any climb against the target relief.
  A step that turns from the one below costs 0.7, so a staircase costs about what a diagonal would. Courses wander at every scale, merge at acute angles and run at any angle, not in rows of cells. A partition's level is the level it was reached at (never below the target), never less than the slope law's step. One interior partition in 10 is a closed basin with a terminal lake.
- Drainage area is summed over the continent's finite partition graph, with no cap.
- **Finite worlds (brief 20).** `Config::finite(seed, n, bound)` is a torus of n × n partitions (n a multiple of 32; 128 in the renders). Indices wrap modulo n·4^k at level k, and every smooth noise is periodic with the world, so the wrap has no seam. `Config::wrapped` is the 8 × 8 world of WO16.

**Below (19.1)** (`build_block`):
- **Irregular cells.** A cell's parent is the parent square holding the cell's centre moved by smooth seeded noise (amplitude 0.3 of the parent, wavelength two parents, slope ≤ 0.45, so the moved lattice never folds). A child cut off from its parent's always-inside core joins a neighbour's parent instead. Parents are exact nested unions of children, so every divide wanders at every level. With plain squares, every cell edge at every level was a straight watershed and the land looked like a maze.
- **Routing.** A parent's children route among themselves, by a seeded shortest-path tree over their 4 neighbours and the quad's one allowed diagonal (above 102.4 m only where the two cells' children touch, so the next level finds the exit pair), to their roots:
  - the exit child (where the parent drains into its neighbour, chosen identically by both sides);
  - sea-facing children, which drain straight to the sea;
  - a closed partition's central child.
  A step's cost follows the parent level's river curve (a quadratic B-spline through the parents' chain points, which average the lattice centres along the river and add each cell's own offset of up to ±0.45: 90 % a sine along the cell's column for x and along its row for y, period 3–6 cells with a seeded phase per column or row (`WAVE_PCT`), 10 % seeded jitter. Independent jitter alone let 4–5 points in a row line up now and then, drawing rivers dead straight along a row or column for 100 km or more; with the waves a straight run swings across its width every few cells), a smooth seeded field, a per-step random share, and the climb on the relief the children follow (below). A turn costs 0.35 of a straight step (`TURN_PCT`; it was 0.7): a staircase then costs less than a straight run, so courses cut across their parent's bends on the diagonal instead of turning square at them (square corners with legs of 3+ cells on trunks at 1.64 km: 23 → 13 per 1 000 cells; 0.3 gave 9 but pushed the step across cells' edges at 409.6 m to 1.24). Where a river crosses into a lake's cell (or one inside it), its crossing level is never below the lake's water plus its channel, so it never enters a lake below the surface. The exit pair is the one nearest where the parent's curve crosses into its neighbour. So rivers follow one smooth curve across cells at every level, not rows of cells (`OLD_ROUTING` keeps the old costs).
- **Areas.** Children share their parent's own area exactly, and inflows enter at the neighbour's exit pair, so areas always add up.
- **Levels.**
  - Every child takes at least its downstream sibling's level plus the steady-state slope law × its size. The law is S = 8 % × A^−0.45 (from a table, with a minimum of 0.01 %), scaled by a smooth uplift factor of 1–7× so there are uplands and lowlands.
  - Every level's children follow the relief of the courses above (partitions' children too; with only the smooth surface they showed as 26 km squares on the continent map). Each child is lifted to the parents' smooth surface plus a hillside: it rises with distance from the parent level's river curves (this parent's and its neighbours', so it carries on across cell edges), to 20 % of the slope law's step for the cell's own area at 26.2 km, 50 % at 6.55 km and 150 % below, half a parent away. The slope law's step is then only a minimum (1/16). The exit root and each inflow's cap take the smooth surface where the river crosses (between the two parents' levels; both sides work it out the same).
  - So divides lie between courses, not on cells' edges. Before, each block of children was a plane tilted toward its own exit, and the hillshade showed light and dark rectangles. The gate reports the step between neighbours across cell edges over the step within (1.6–1.8 before; about 1 when edges don't show).
  - Lake bowls keep the parent's surface. Every block finds the lakes near it from the lakes' own levels (3 × 3 round its ancestor there), so the fade is the same on both sides of a cell's edge. The hillside fades in from one cell (of each level) beyond the water's own irregular ring, as the ground draws it, over the bowl's radius or 3 cells of the level, whichever is wider: a round bowl wider than the water left a flat dry ring round it, a fade under two cells wide made a step between them, and a cell centred just past the ring lifted water out of its whole footprint. Beside a higher lake cell, children mirror the lake's level, so land falls away inside the lower cell, not in a step on its edge.
  - **Valleys of big rivers** (`VALE_*`). At 1.64 km, near a parent course draining about 690 km² or more, the relief the children follow is capped at the river's level there (interpolated along its curve) plus 10 % of the distance for the first 200 m and 3 % beyond, out to 2 km; the finer levels inherit it through the parent surface. So plains and hills dip toward big rivers instead of standing over them in hard dark banks. Applied at 409.6 m too, the step across cells' edges there reached 1.26 (bound 1.25); a single 3 % slope left flat valley floors that held a shallow hollow beyond the tile margin (seed 2, test 3).
  - A ridge on each cell's divides (`RIDGE_E_PCT`) lowers the ratio to 1.1–1.2 but draws the cells' edges as light bands and stacks into cliffs, so it is off.
- **Divides placed by the courses (`Plan::home`).** A cell's geometric parent (`parent_of`) wanders but is still a cell; a divide between two blocks that no river crosses used to sit on that edge, and the block draining away from it stood higher than its neighbour (the last of the light/dark edges). So the parent a child is planned in is its geometric parent, unless all of these hold:
  - it lies on that parent's edge with a neighbouring land parent that no river crosses to or from;
  - the neighbour's river curve is under 0.8 × as far as its own (`MOVE_PCT`);
  - it isn't an exit or inflow child, and neither parent is a lake's own cell, a closed basin or the sea (cells inside a lake's cell but clear of its water, beyond the widest ring by a cell, move like any other: else the divide beside them stayed on their straight edge, a wall along the lake's inflows; under the ring they stay, or the shore was clipped straight along them);
  - its own parent stays safe: every child the parent keeps still reaches its outlets (exit child, sea-facing children) through the others it keeps (an unsafe parent keeps all its children);
  - it reaches the neighbour's outlets through the children the neighbour keeps and the other arrivals.
  Then it joins the neighbour, and divides lie between the courses. The decision reads only the level above (cells, curves) and geometry: exit pairs, diagonal checks and `kids` stay geometric, so no level needs itself. Both blocks work it out the same way, and no child is cut off. `cell()` looks in the geometric parent's block, then in its neighbours' (`Plan::locate`). The step across cells' edges / within drops to about 1.0 at 6.55 km and 1.64 km, and 1.13–1.16 at 26.2 km.
  - Levels are then capped by a linear share of every inflow's level above its root, so they never rise downstream and stay below the water coming in.
- **Lakes.** Cells at 6.55 km and 1.64 km may be lakes (6 %, twice as likely on gentle cells), so lakes are 1–6 km across. A lake's water stands up to 2 m (1.5 m) above the cell's level, bounded by its inflows. Its bowl lowers the 102.4 m nodes inside its ring by 20 m (10 m at 1.64 km): 0.35 of the cell times 0.78 + Σ aₙ cos(nθ + φₙ) for n = 2–5, seeded per lake (0.62–0.94 in all), so shores are irregular, not circles, and owe nothing to a lattice (value noise sampled on the rim made rounded squares) (`lake_rad`); its exit node sits at exactly the spill. The bowl reaches past its own cell: a 102.4 m node of a neighbouring cell inside the ring joins the lake when it and its 8 neighbours stand at or above the water, or are in the lake (`LAKE_JOIN`), so shores follow the ring, not the cell's warped, straight-edged outline (ring samples outside the lake's nodes: 5.9 % → 0.3 %). Beside a lake, 102.4 m cells out to 2 nodes past 1.15 × its ring (where the ground draws water) stand at least 30 cm above its water, falling away at 5 % beyond (`LIFT_*`), never on its outlet: a floor on the level the drainage falls from, so water still runs downhill past the rim (raising the nodes afterwards made small rises). Where that can't hold (a river passing just below a lake, a block's exit), the lake's node beside it is dry shore at the water. Before this, about 9 % of lakes stood above lower dry ground beside them; `gate::lake_spills` checks it (a gate column and a crate test). Closed partitions hold a terminal lake (bowl 0.12 of the cell, 30 m deep) at their level.

**The ground (19.3)** (`ground.rs`), with no lattice at any scale:
- **Warp.** A bounded domain warp (three octaves, 26 km down to 3.3 km, fold-free), on 20-bit smooth noise.
- **Base.** A cubic B-spline over the 4 × 4 nearest 102.4 m nodes (each node first smoothed toward its 3 × 3 mean, by at most half the gap to its downstream and upstream nodes). Smooth everywhere: no facets, no cliffs.
- **Rivers as curves.** Each node's channel is a quadratic B-spline curve through jittered node points (±0.25 of a node): from the midpoint with its main tributary, round its own point, to the midpoint with its downstream node. A tributary ends on its main channel's curve. Every point then moves sideways by smooth noise of the place (meanders: wavelength about 200 m for streams, 800 m for wide rivers; amplitude 20–45 m, scaled down where the river turns sharply, so bends never fold). The bed is absolute along the curve (start → node → end, never rising), carved with today's valley profile scaled by discharge: a parabola inside the half width, then banks of 8 % steepening to meet the hills within 100 m.
- **Valley sides.** Plus an S-shaped rise (concave toe, convex shoulder) of 2.1 m over 45 m from the nearest curve, flat beyond, so hillsides are curved and ridgelines flat, not faceted. Banks meet the hills through a smooth minimum over 1.5 m (a rounded shoulder).
- **Noise.** Plus bounded fine noise (25.6 m and 6.4 m features, the 240/60 m octaves of 19.3 at this scale) on rotated coordinates, at most min(0.8 m, local slope × 51.2 m), fading to zero at channels.
- **Coast.** The ground is the minimum of hills and channels, and of the coast ramp. The hills (not the channels) meet the ramp through a smooth minimum over 3 m, so they end at the coastal plain in a rounded toe, not a lit crease along a scalloped line.
- **Speed.** Each 409.6 m window keeps, per 25.6 m patch, only the curves that can shape the ground there.

**Water at rest** (`fill.rs`):
- From the plan:
  - the sea at 0 wherever the ground is below it;
  - planned lakes at their level inside their ring;
  - rivers 0.7 of their channel depth deep.
- Then the exact local Priority-Flood (Barnes et al. 2014) over fixed 409.6 m tiles with a 102.4 m margin, sampled every 40 cm, for the small hollows the noise leaves. Tiles in a band share one sampled grid (each tile with its margin is cut from it), with the same result as sampling each on its own.
- Before sampling, the plan the window needs is built level by level from the coarsest, each level's blocks in parallel (`Plan::warm`). Planned lazily from many threads at once, the threads all waited on the same coarse blocks.

## Commands

From `spikes/drainage`:

| Command | What |
|---|---|
| `cargo test --release` | the gate's tests at test size |
| `cargo run --release --bin gate` | the gate on seeds 1–6, as a markdown table (`results/gate.md`) |
| `cargo run --release --bin gate -- wrap` | the wrapping 8 × 8-partition world (`results/gate-wrap.md`) |
| `cargo run --release --bin gate -- costs` | the costs alone (`results/costs.md`) |
| `cargo run --release --bin today` | today's generator's costs on this machine (`results/today-costs.txt`) |
| `cargo run --release --bin singlebench -- ROUNDS SEEDS...` | one lone 409.6 m tile, fresh plan, against today's generator on the same tile, alternating rounds |
| `cargo run --release --bin fillbench -- shared\|pertile\|single SEEDS...` | lake fill per km² over 3 × 3 tiles (shared or per-tile grids) or one tile |
| `cargo run --release --bin render -- continent SEED OUT.png` | one whole continent at partition scale (plan space, 1.64 km cells); on a global plan, 24 partitions round the probed coast |
| `cargo run --release --bin render -- world SEED OUT.png` | 3 × 3 continent squares (6.55 km cells), to show how continents are spaced; on a global plan, the whole world |
| `cargo run --release --bin render -- coast SEED OUT.png` | the 26.2 km coastal cell at 6.4 m |
| `cargo run --release --bin render -- close SEED OUT.png` | 2 km around an inland river at 40 cm, with the local fill's pools |
| `cargo run --release --bin render -- today SEED OUT.png` | 2 km of today's generator (fv-core `gen.rs`) at 40 cm |
| `cargo run --release --bin render -- shift SEED OUT.png` | the window-shift difference (red where any window differs from the tiles) |
| `cargo run --release --bin render -- pan SEED OUT.mp4` | a pan over the coastal cell at 6.4 m |
| `cargo run --release --bin render -- planet SEED OUT.png` | the whole finite world at 6.4 km per pixel, tiled 1.5× to show the wrap (needs `FV_WORLD`) |

`FV_WORLD=128` makes every render use the finite 128-partition world; `FV_BOUND=4` gives it a bound; `FV_SPOT=ci,cj,rx,ry` renders a given coastal cell and river point (to compare versions at the same spot).

Results, renders (downscaled) and the full table are in `results/`; full-size renders and notes are in the store's `research/drainage-2026-12-09/`.
