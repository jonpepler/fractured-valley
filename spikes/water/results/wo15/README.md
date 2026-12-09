# Work order 15: runs behind the store's write-up (research/water-2026-12-06, "Work order 15")

Gate runs are `valley --derived --only "25.6m pools + derived;6.4m pools + derived"` against WO12's references in `../wo12-gate/`
(identical to WO15's reruns in `../wo15-gate/`, see there), with the settings named:
- `gate-raintop/`: WO15 with `--strips 32`: 32 equal strips, tables ended at 409.6 mm/h (seed 1 and seed 2 run with the then-option `--rain-top`, the burst and steep with the default; the same code path).
- `gate-final/`: **WO15's default form**: adaptive strips (10 cm), tables ended at 409.6 mm/h.
- `gate-z0flow/` (seed 1), `gate-flow/`, `gate-drown/` (three cases): tried and dropped. `z0flow`: the tables' coarse routing on each column's lowest strip, together with n also looked up by inflow (the two weren't run apart); `flow`: n the lower of n at the level and n at the inflow, with flow points to 409.6 mm/h; `drown`: n relaxed only when the inflow exceeds the column's own flow at 409.6 mm/h. Their code was removed before WO15's commit and is not kept.
- `steady-seed1-r9.md`: `valley --derived --steady-check 9,60` (25.6 mm/h for 60 min, WO12 tables): each column's live storage and throughflow against its table's target, classes by contributing area and slope. `-flown`: the same with the flow lookup. `discarded/`: n derived with the steady water surfaces' fall across each face (+245 % storage).
- `steady-seed1-r9-percolumn.md`, `river-n-wo12tables.md`: per-column analyses of dumps not kept (17 MB), by `../../scripts/wo15_steady.py`.
- `river-drown.md`: the drown variant's river rows, copied from the session's output (its code was removed).
- `seed2-25m6-16strips-raintop.md`: seed 2 at 25.6 m with 16 equal strips and the tables ended at the top rain rate (why adaptive strips beat both 16 and 32 there).
- `river-*.md`: `gen_river --minutes 60 --only ...` (reference: 9 131 m³, `../wo12-gen-river-seed1.md`). `base`: WO12; `flown`: flow lookup; `final`: WO15's default form (adaptive strips, `--adaptive 100` in `gen_river`; tables ended at the top rain rate); `final-32strips`: 32 strips, tables ended at the top rain rate.
- `river-stall-*.md`: `river_stall 64 strips32|adaptive100|adaptive50`: the 25.6 m river's level per row after the settle (WO12's ponding check).
- `adaptive-strip-count-seed1.md`: `gen_river --strip-count`: columns that keep 32 strips at five tolerances.
- `hollows-seed2-raintop.md`: `valley --derived --rain-top --seed 2 --hollows` (32 strips): what the small hollows and lake bodies hold at the end.
- `gate-calib/`: `--calibrate 9,60`: each derived grid run 60 min at 25.6 mm/h at generation, each hillslope column's n scaled so it would hold its fine storage at the flow it carried. 1–1.6 points at 6.4 m, up to 2.8 at 25.6 m; not the default (a simulated hour per km² at generation).
- `cost-min/`: `valley --derived --cost --no-oneoff --strips 16|32` (adaptive: no flag, the default), one thread, the fastest of 10 chunks per figure; repeats 3–8 with the other runs on the machine paused; repeats 6–8 with adaptive strips' implicit double weight (an empty weight vector, no table read). Noisy at 6.4 m even so: compare the minima over repeats.
- `energy/`: the energy-head contraction (`--energy`) on every grid, references included.
