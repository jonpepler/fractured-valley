# world-scale: measurements for brief 10

Small, measured spikes behind the world-scale brief (the brief itself lives in the private planning repo). This crate stands alone: it reads `fv-core` as a path dependency and changes nothing in it.

```
cargo run --release --bin cells      # bytes per cell: fv-core today, and compact brick layouts
cargo run --release --bin reflux     # heat across a coarse–fine boundary, exact books (Berger–Colella)
cargo run --release --bin genedits   # a 1 km² valley as generator(seed) + edits
cargo run --release --bin spikeb     # spike B: moving gas and fire across a level edge (the Appendix C matrix)
cargo test --release                 # spike B's matrix as assertions (~40 s)
cargo run --release --bin walk       # spike C: walk a 1 km² valley of seed + edits + coarse fields past a fire
cargo test --release --bin walk      # its checks: books, sleep/wake, determinism, quiet world
```

Each run's output, as committed, is in `results/`. Machine: 4-core Xeon @ 2.1 GHz cloud VM, one thread unless said otherwise.

## cells

- Counts every byte the process holds with a counting allocator, on the dead-tree scene (48³ = 110 592 cells).
- Records the widest value each store reaches over 60 ticks, to choose lossless narrow widths.
- Prices layouts per 8³ brick, where a brick stores a field group only if one of its cells uses it.

## reflux

- An 8 m cube of stone in 1 m coarse cells. Cells are refined ×10 to 10 cm where the temperature spread exceeds a threshold, with a 1-cell buffer, and regridded every 5 coarse steps.
- The fine level subcycles: 10 fine steps per coarse step.
- It runs four ways: all fine (the reference), adaptive with a flux register (refluxing), adaptive without one, and all coarse.
- Energy is whole µJ and every face flux is antisymmetric, so the only possible leak is at the coarse–fine boundary.
- Refinement prolongs a coarse cell's energy as a limited linear profile, then places the integer remainder so the sum is exact. Coarsening sums the fine cells back.

## genedits

- A 1 km × 1 km × 64 m valley at 10 cm, from integer value noise. It has a meandering floor, a river, soil over stone, ore and grass.
- Counts the bricks that hold the surface, and prices the valley dense, as sparse palette bricks, and as generator + edits.
- Times materialisation per cell, and what streaming costs a player who moves through the valley.
- Builds a canonical (sorted) edit log for a long game: digs, buildings, a 10 ha fire and logs. It reports the log raw and deflated.
- Only materials are edited. The live state of a quiet region goes back to the coarse level, not into the log.

## spikeb

- Code: `src/levels.rs` (the two levels, flux register, prolong/restrict, reaction) and `src/spikeb.rs` (the scenes). The tests in `tests/spike_b.rs` assert the matrix; the binary prints it.
- A 9.6 × 3.2 × 3.2 m box of air: 40 cm coarse cells and 10 cm fine cells in 8³ bricks (ratio 4, 4 substeps of 50 ms per 200 ms coarse step).
- Integers throughout: heat (µJ), oxygen, soot, exhaust and fuel (µg). The air moves in a prescribed roll from an integer stream function, so it is divergence-free exactly at both levels.
- Transport is upwind flux form like fv-core's `advect`, plus diffusion. Grass on the floor burns above 600 K, using oxygen and making heat, soot and exhaust.
- Every scene is compared with a uniform 10 cm run of the same scene. The flux register keeps mass and energy exact at every step, and nothing goes negative.

## walk (spike C)

- A 1 km² valley from a seed: terrain, soil, green grass, a 20 m dry meadow and trees. A 6.4 m coarse field everywhere holds the air's deviation (heat, O₂, combustion products) from a steady background climate.
- 8³ bricks of 10 cm cells are materialised (materials only) within 32 m of an observer on a scripted walk. They are awake (full state, simulated) only where something deviates from ambient.
- A fire is lit in the meadow as the observer passes. When the observer walks off it folds into a far-field sweep on the 6.4 m columns, and it returns to 10 cm when they come back. Fuel and heat stay booked throughout: the energy and mass gaps are 0, checked every 10 ticks on the walk and every tick in the tests.
- The fine physics is a stand-in for fv-core: integer conduction with a buoyant term, gas diffusion, and one combustion reaction. Its costs are scaled to fv-core and to the M4 Pro GPU in the output.
- It runs three times: the walk, a rerun (hashes must match), and a reference that keeps the fire at 10 cm all along (the far field's declared error).
