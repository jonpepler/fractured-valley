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

Status (11:32 UTC): steps 1-3 done. Tests 2/3 failed at first (shallow ponds on the coastal
plain: ridges and noise added on top of the coast ramp); fixed by making the ramp its own min
term. Crate tests pass; full 6-seed gate and the fv-core suite running. Next: costs (quiet),
renders, grid check by crops at each scale, notes, one review, push, note to the manager.
