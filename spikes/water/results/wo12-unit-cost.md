# Work order 12, item 1: what the per-grid mass unit costs

`RAYON_NUM_THREADS=1 unit_cost [SHIFT]`: 1 km² of the seed-1 valley at 6.4 m (160² columns), generated water, 2 minutes of 30 mm/h rain after 1 minute still. One thread; three interleaved runs while the 1.6 m references ran on the other cores (so ±10 %).

| run | before (fe26007, no unit) | after, shift 0 | after, shift 4 |
|---|---|---|---|
| 1 | 483.7 ns | 485.4 ns | 493.8 ns |
| 2 | 504.4 ns | 505.0 ns | 556.0 ns |
| 3 | 509.6 ns | 535.1 ns | 528.8 ns |

- State hash after 788 steps: before and after with shift 0 both `9c3d3c7603bd8cc7` (bit-identical). Shift 4 differs (`06b7fcdcc12132b4`), as it should: face masses round to 16 µg.
- Memory: none. The column's mass stays one i64; the unit is one constant per grid.
- Units that hold 10 km of water (`Grid::unit_for`): shift 0 up to about 30 m columns (25.6 m and finer unchanged), 4 at 102.4 m, 8 at 409.6 m, 12 at 1 638.4 m.
