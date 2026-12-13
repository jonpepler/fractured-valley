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

Status (13 Dec, done): WO16b finished. Gate passes on 6 seeds and the wrapping world; costs within
19.5 (height() 124-152 ns, fill mean 0.86 vs today 0.90). Notes: store
research/drainage-2026-12-09/look-pass.md. Open (reported to the manager): stream and hill
directions follow the 4-connected lattice axes (est. 2-4 h: 8-direction or jittered-graph routing);
world-scale river networks step and run parallel (est. half a day: continental relief routing).
