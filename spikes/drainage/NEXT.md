# NEXT (WO16b look pass, started 09:10 UTC 9 Dec)

Scope: smooth coasts (field crossing, not cell membership); rivers as curves with meanders, carved
with today's valley profile; smooth slopes (no facets, no cliffs at cell edges); lake bowls (1-6 km).
Gate: tests 1-3, 7, 8 on 6 seeds; costs within 19.5; renders again (continents, 3x3, 26 km,
2 km side by side, pan); check close crops at every scale for any grid.

Plan:
1. plan.rs: lift each child toward a smooth interpolation of its parent level (kills cliffs);
   lake bowls in raw_node; a shared coast function (warped distance to the plan's sea).
2. ground.rs: B-spline base over 4x4 nodes; channels as Catmull-Rom curves through jittered
   node points, carved to an absolute bed; valley banks; coast ramp; ring floor for lakes.
3. render.rs: coarse maps with smooth coasts (coast function) and curved rivers.
4. gate on 6 seeds, costs, renders, notes, one review, push, note to the manager.

Status (13 Dec 02:40 UTC): costs fixed (per-patch curve lists; bit-identical pruning, checked
against no pruning). Review done; its findings fixed (bank bound, flat banks past 102.4 m, finite
worlds a multiple of 32). Unbounded finite worlds are now one global plan (land from a smooth
field, ~35 % land, no squares); partitions route by a seeded shortest-path tree.
Running: scratchpad final3 chain (gate, renders, quiet costs).
Next: notes (store research/drainage-2026-12-09/look-pass.md), results/, push both repos, note.
Open (to report): world-scale river networks still show 4-connected stair steps and many
parallel coastal rivers; partition-scale level blocks visible in coarse shading.
