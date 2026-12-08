# Work order 12: variant runs behind §17's choices

Each file is a `valley` run against the 1.6 m references in `../wo12-gate/`, with only the grids named (`--only`), on the current generator (water at rest). Measures as in the gate files. Settings as named:
- `seed1-16strips-edgetables.md`: 16 equal strips with map-edge tables (WO12 before the strip change).
- `*-graded*`: graded stage curves (`--graded`; `graded-from-1.6m-cell`: `--graded-from 16`); `seed1-graded-engine-routing.md` also routes the fine flow by the engine's face law (`--engine-routing`).
- `*-32strips*`, `*-64strips*`: equal strips (`--strips K`).
- `*-conveyance-interp*`: n interpolated between rates by conveyance (1/n) instead of n; tried and reverted.
- `seed1-6m4-*`: the 6.4 m grid only, for item 4: the fine derivation on the small-hollows-filled ground (`--fine-small-filled`), no pools or lifted hollows (`DerivedPlain`), 8 or 4 strips, the coarse step capped at 140 ms (`--coarse-cap 140`). These were run with 16 strips, except the strip and step-cap ones (32 strips, the WO12 setting).
- `patch512-*`: `fine_check --seed 2 --side 1280 --x0 3000 --y0 3000 --raw --storm 30 --coarse-s 64 [--graded]`, a 512 m patch at 25.6 m (the "6.4 m" in its first line is the coarse grid, here 25.6 m).
