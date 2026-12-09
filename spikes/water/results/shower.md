# Work order 9: the 3-D shower (7 Dec 2026)

Brief 17's build item 1 on WO7's coarse air (`src/air3d.rs`): moisture and microphysics (`src/moist3d.rs`), the surface (`src/shower.rs`), a two-way 102.4 m patch in 409.6 m (`src/nest3d.rs`), second-order limited momentum advection and a relaxation zone at open edges (`src/air3d.rs`). Runs: `src/bin/shower.rs`, `src/bin/nest3d.rs`, `src/bin/press3d.rs`. Tests: `tests/shower.rs`, `tests/nest3d.rs`, `tests/air3d.rs`, `tests/press3d.rs`.

Machine: the 4-core cloud VM, one thread per run. Other runs often shared the machine, so treat ns figures as ±20 %. Iteration counts, books and physics are exact and reproducible.

## 1. The gate

| gate item | result |
|---|---|
| Books exact: air mass, energy with latent heat, total water across air and ground; nothing negative | **Yes, every step of every run and test**: water exact across air and ground; the air's energy and the ground's enthalpy each exact, with the surface's energy prescribed (below). Checked each step: air m; Σe + buoyancy work = start + from the surface − to the ground; air water = start + evaporated − landed; ground water (surface water, soil, groundwater, snow) = start + landed − evaporated; air water + ground water constant; ground enthalpy = start + landed − evaporation's share − edge; no negative air, vapour, cloud, precipitation, surface water, soil water or snow. |
| Dry bubble at least as close to Bryan & Fritsch 2002 as WO7 (w max, θ′max at 102.4 and 51.2 m), with the new advection | **Yes** (§3): 102.4 m w max 13.80 against WO7's 12.96 (ref. 14.54), θ′max 1.795 against 1.722 K (ref. 2.07); 51.2 m 14.60 against 13.58, 1.913 against 1.908 K. |
| A shower from conservation alone, landing in brief 14's stores; sounding cited | **Yes** (§2). Weisman & Klemp (1982) sounding, still air, the sun from 10:00, the generated terrain. First cloud 10:57 (409.6 m) / 10:35 (102.4 m); rain on the ground from 11:04 / 10:49. Rain lands in `Grid` (surface water); snow on `Frost` (tested in cold air). |
| Cost per km² per 50 ms tick at 409.6 m and 102.4 m, one thread, next to WO7 | §4: **0.40 µs at 409.6 m** (WO7 dry: 0.16–0.26), **97 µs at 102.4 m** with 96 levels (WO7's estimate for 96 levels: 48–72 µs, without moisture). |
| A video of the shower forming | store `videos/weather/shower_dx102400_frames.mp4` (`shower --dx 102400 --n 64 --frames DIR`) and `shower_frames.mp4` (`shower --n 40 --frames DIR`, 409.6 m). |

## 2. The shower

**Setup** (`cargo run --release --bin shower -- [--dx 409600|102400] [--n N]`):
- **Terrain:** the generator (seed 1) sampled every 102.4 m from (0, 0). At these scales the generated valley is gentle: the ground is 9–42 m (column means 15–40 m at 409.6 m), with a river valley about 30 m deep along the west edge. At 409.6 m that is less than the 120 m lowest level, so there are no solid cells. At 102.4 m (30 m lowest level) 4 012 cells are solid (stepped).
- **Sounding:** Weisman & Klemp (1982, *Mon. Wea. Rev.* 110, 504–520), the standard idealised warm-season convective sounding:
  - θ = 300 K + 43 K·(z/12 km)^1.25;
  - relative humidity 1 − 0.75·(z/12 km)^1.25;
  - vapour capped at 14 g/kg (WK82 varied the cap from 11 to 16).
  
  It is the base state, so θ′ = 0 at the start. Still air, closed box, lid at 10.07 km.
- **Sun:** latitude 45° N, equinox, local solar time from 10:00 for 6 h.
  - Available energy Q = 600 W/m² × max(0, n̂·ŝ) on the terrain's slope, so 424 W/m² on flat ground at noon.
  - Bowen ratio 0.1 over standing water; over land, 0.2 to 2.0 by the soil's water.
  - Soil water starts at 30–100 % of field capacity from the terrain: low ground wetter. That and the river are the only heterogeneity.
  - Evaporation is drawn first from surface water, then from soil.
- **Moisture (`moist3d`):** three fields (vapour, cloud, rain or snow) carried by the air's integer face fluxes.
  - Saturation adjustment over water and ice, by temperature.
  - Kessler warm rain: KW78's autoconversion rate and accretion. The autoconversion threshold is 0.5 g/kg, the 6 Dec spike's value; KW78 use 1 g/kg. Precipitation evaporates by a simplified (1 − RH)·q_r over 600 s, not KW78's ventilated formula.
  - Ice by temperature (0 to −20 °C ramp).
  - Rain falls at 5 m/s, snow at 1 m/s.
  - Moist buoyancy: virtual θ and condensate loading.
  - One energy with every water phase counted from ice at 0 K and L₀ = 3 069 kJ/kg (decision 14.4), so phase changes are exact by construction. (These runs used c_v = 2 010 and L₀ = 3 069. `moist3d` now reads both from fv-core, which has c_v = 1 870 and L₀ = 3 121 since the c_v fix; the runs below weren't redone.)
- **Pressure solve:** decision 17.7. MG V(1,1), warm, 0.1 %, an integer check every step, capped at 8 cycles. The cap was never reached; the most a step took was 3 cycles.

**409.6 m, 40² columns (16.4 km × 16.4 km), new advection** (`shower --n 40`; 1 470 steps of 14.7 s on average):

| time | w max (m/s) | q_c max (g/kg) | cloud (mm) | precip aloft (mm) | landed (mm) | evaporated (mm) |
|---|---|---|---|---|---|---|
| 10:00 | 0.0 | 0.00 | 0.000 | 0.000 | 0.000 | 0.001 |
| 11:00 | 3.8 | 0.18 | 0.000 | 0.000 | 0.000 | 0.261 |
| 12:00 | 22.7 | 2.30 | 0.091 | 1.046 | 0.202 | 0.680 |
| 13:00 | 21.6 | 2.05 | 0.065 | 0.739 | 1.288 | 1.246 |
| 14:00 | 14.5 | 2.16 | 0.069 | 0.815 | 2.094 | 1.777 |
| 15:00 | 6.6 | 1.85 | 0.037 | 0.609 | 2.933 | 2.234 |
| 16:00 | 3.3 | 1.23 | 0.055 | 0.155 | 3.294 | 2.584 |

- First cloud (q_c ≥ 0.1 g/kg) at 10:57; first rain on the ground at 11:04.
- By 16:00: domain mean 3.29 mm; the wettest column 17.2 mm; median 2.3 mm. Every column got at least 0.1 mm over the afternoon.
- No snow reached the ground. Precipitation is mixed ice and water from about 4 to 6.5 km and all ice above; it melts as it falls.
- Process totals (t): condensed 2.24·10⁶, cloud re-evaporated 0.58·10⁶, autoconverted 0.08·10⁶, accreted 1.56·10⁶, precipitation evaporated 0.72·10⁶, landed 0.88·10⁶ (3.3 mm), evaporated from the ground 0.69·10⁶ (2.6 mm).
- With WO7's first-order momentum the shower is much the same: first cloud 11:03, rain from 11:16, wettest column 23.0 mm, median 2.5 mm.

**102.4 m, 64² columns (6.6 km × 6.6 km), 96 levels, new advection** (`shower --dx 102400 --n 64`; 5 717 steps of 3.8 s on average):

| time | w max (m/s) | q_c max (g/kg) | cloud (mm) | precip aloft (mm) | landed (mm) | evaporated (mm) |
|---|---|---|---|---|---|---|
| 10:00 | 0.0 | 0.00 | 0.000 | 0.000 | 0.000 | 0.000 |
| 11:00 | 5.7 | 1.56 | 0.003 | 0.000 | 0.000 | 0.270 |
| 12:00 | 14.8 | 2.66 | 0.104 | 0.651 | 0.399 | 0.705 |
| 13:00 | 25.3 | 1.71 | 0.050 | 0.919 | 1.624 | 1.268 |
| 14:00 | 5.9 | 1.97 | 0.030 | 0.275 | 2.502 | 1.787 |
| 15:00 | 13.9 | 1.44 | 0.027 | 0.032 | 2.810 | 2.226 |
| 16:00 | 10.4 | 2.24 | 0.051 | 0.017 | 2.864 | 2.527 |

- First cloud at 10:35; first rain on the ground at 10:49.
- By 16:00: domain mean 2.86 mm; the wettest column 23.0 mm; median 2.0 mm; every column got at least 0.1 mm. The strongest updraft was 31.9 m/s (12:30). With WO7's first-order momentum: first cloud 10:38, rain from 10:48, 3.91 mm mean, wettest 34.2 mm, median 2.8 mm.
- Evaporation collects in the 30 m lowest layer, since there is no sub-grid mixing: by 16:00 it averages 20 g/kg of vapour with a little cloud at the ground. The 409.6 m run's 120 m lowest layer doesn't show it.
- Process totals (t): condensed 0.37·10⁶, cloud re-evaporated 0.17·10⁶, autoconverted 0.015·10⁶, accreted 0.18·10⁶, precipitation evaporated 0.07·10⁶, landed 0.12·10⁶ (2.9 mm), evaporated from the ground 0.11·10⁶ (2.5 mm).

**What it looks like** (the videos; one frame per 2 simulated minutes):
- *Left:* a west–east cut through the row with the most condensate. Cloud is white, rain blue, ice and snow pale.
- *Right:* the view from above. Terrain is green; standing water darkens it; rain that reached the ground since the last frame is bright blue; cloud water path is white.
- *409.6 m:* scattered one-column cumulus by 11:00. By 12:00 a field of towers with rain shafts and a spreading anvil near 7–9 km. Later the cells organise into a few larger storms that wet the ground in patches. The towers are one column (409.6 m) wide: the grey zone, as brief 17 warned. Convection there is resolved only crudely, and its updrafts reach 20–30 m/s.
- *102.4 m:* small cumuli first, then cumulonimbus with anvils, separate rain shafts, and wet circles on the ground under each cell. This is the convincing one.

## 3. The dry bubble with the new momentum advection

`press3d bubble --dx D --tol 1000` (Bryan & Fritsch 2002's dry bubble, 0.1 % solve). The new advection is limited second order (Fromm-type upwind-biased midpoint reconstruction weighted by (1 − c)/2) with the superbee limiter. MC is selectable with `--mc`; WO7's first-order upwind with `--mom1` (bit-identical to WO7).

| dx | scheme | w min…max (m/s) | θ′max (K) | top of 0.2 K (km) | half-width (km) | steps | solve / rest (ns per cell-step) |
|---|---|---|---|---|---|---|---|
| 409.6 m | WO7, first order | −4.68…9.60 | 1.020 | 9.14 | 2.87 | 67 | 75 / 166 |
| 409.6 m | **new (superbee)** | −5.79…11.56 | 0.824 | 8.60 | 3.28 | 67 | 74 / 261 |
| 409.6 m | new (MC) | −5.63…11.39 | 0.865 | 8.65 | 3.28 | 67 | 77 / 366* |
| 102.4 m | WO7 | −6.64…12.96 | 1.722 | 8.57 | 2.97 | 250 | 85 / 185 |
| 102.4 m | **new (superbee)** | −7.37…13.80 | 1.795 | 8.27 | 2.97 | 250 | 82 / 291 |
| 102.4 m | new (MC) | −7.36…13.22 | 1.773 | 8.24 | 2.97 | 250 | 83 / 375* |
| 51.2 m | WO7 | −7.05…13.58 | 1.908 | 8.72 | 2.92 | 334 | 95 / 201 |
| 51.2 m | **new (superbee)** | −8.95…14.60 | 1.913 | 8.40 | 3.02 | 362 | 97 / 302 |
| 51.2 m | new (MC) | −8.21…14.18 | 1.905 | 8.51 | 2.97 | 359 | 91 / 386* |
| BF02, 100 m | reference | −8.6…14.5 | 2.07 | ≈ 8.0 | ≈ 3.2 | | |

\* before the speed-ups (`perf` commits). Superbee's rest is after them, with bit-identical results.

- **The gate is met with superbee.** At 102.4 and 51.2 m, w max and θ′max are both closer to the reference than WO7's.
- MC misses the gate by 3 mK in θ′max at 51.2 m (1.905 against WO7's 1.908 K), at every solve tolerance tried. Superbee is the default for that reason.
- **The cap top** comes down by roughly half the excess: 8.27 km at 102.4 m and 8.40 km at 51.2 m, against WO7's 8.57 and 8.72 (reference ≈ 8.0). So WO7's high top was largely the first-order momentum. At 51.2 m this measure moves by about ±0.2 km between solve tolerances.
- **w min overshoots** at 51.2 m (−8.95 against −8.58).
- **At 409.6 m** w and the half-width move toward the reference, but θ′max falls from 1.02 to 0.82 K: the cap spreads wider and its peak is lower.
- **Cost:** the non-solve part of a step is 1.4–1.6× first order's. In the 3-D shower it is 1.8× (dynamics 500 against 284 ns per cell-step, §4). This is a trade the owner can take back with `mom2 = false`.

## 4. Cost (one thread)

Per cell-step, and per km² per 50 ms tick (the step's cost spread over its ticks).

| run | solve | rest of dynamics | moisture | surface & ground | total per cell-step | per km² per 50 ms tick | solve cycles per step (max) |
|---|---|---|---|---|---|---|---|
| 409.6 m shower, new advection | 104 | 500 | 184 | 27 | **815 ns** | **0.40 µs** | 1.61 (3) |
| 409.6 m shower, first order | 97 | 284 | 185 | 25 | 590 ns | 0.30 µs | 1.48 (2) |
| 102.4 m shower, new advection | 117 | 519 | 160 | 8 | **804 ns** | **97 µs** | 1.62 (3) |
| 102.4 m shower, first order | 97 | 295 | 160 | 8 | 560 ns | 67 µs | 1.26 (2) |
| WO7 dry bubble/hill, 409.6 m | 42–63 | 130–260 | – | – | 0.33–0.55 µs (with the spike's tracers) | 0.16–0.26 µs | 0.7–1.0 |
| WO7 estimate, 100 km² at 102.4 m, 32 levels | | | | | 0.42–0.63 µs | 16–24 µs (×3 for 96 levels: 48–72) | 1.7–2.0 |

- **Maps:** a 64 km² map at 409.6 m costs about 25 µs a tick (WO7: 10–17 µs). 100 km² at 102.4 m with 96 levels costs about 9.7 ms a tick (6.7 ms with first-order momentum): a fifth of a 50 ms tick on one thread, so 102.4 m belongs only where something needs it (D1).
- **Moisture** (buoyancy from the moist state, saturation adjustment, Kessler, fall) adds 160–185 ns per cell-step. That is within brief 17's 160–225 ns estimate for the spike's tracers and microphysics in 3-D. The temperature diagnosis is run up to three times per cell a step and could be cached (not measured separately).
- **The solve** takes 1.3–1.6 cycles a step in the shower, against WO7's 0.7–1.0 in bubbles. Convection's divergence is stronger, but the cap of 8 was never reached.

## 5. Two-way coarse–fine solve (`nest3d`)

A 102.4 m patch nested in 409.6 m, both `Air`.
- **Grids:** ×4 sideways, and each coarse level splits into 4 fine levels.
- **Composite operator:** each coarse–fine face is 16 sub-faces, each with flux `c·(ψ_c − ψ_f)`. The operator is symmetric and conservative (Ewing, Lazarov & Vassilevski 1991).
- **Solve:** multiplicative FAC (McCormick & Thomas 1986). Each iteration takes one coarse V-cycle on the composite residual, then one patch V-cycle. The stop is the 0.1 % integer check on every cell, capped at 8.
- **Fluxes:** every sub-face moves one integer each of m, e, q, qc and qr, applied to both sides. The coarse face carries the sum of its 16 (refluxing, Berger & Colella 1989). Covered coarse cells are set to the sums of their children.
- **Time:** one dt for both levels.
- **A fix it needed:** the patch's multigrid had to set its open-edge ghost coefficient to the true distance on each coarse level. Plain coarsening diverged (×1.4 a cycle).

`nest3d bench --steps 150`: 32² coarse columns with a 16² patch (64² × 96 fine cells, like WO7's patch); open sides (so the relaxation zone acts at the coarse edges), 5 m/s, 3 K/km, bubbles; 0.1 %; 600 s; second-order momentum.

| coupling | iterations per step (max) | fine / coarse V-cycles per step | solve ns per fine cell-step | whole step ns per cell-step |
|---|---|---|---|---|
| **two-way FAC** | 1.03 (3) | 1.03 / 1.03 | 119 | 627 |
| one-way, edge ψ from coarse | 2.01 (6) | 2.01 / 0.63 | 153 | 668 |
| one-way, ψ = 0 (WO7's case) | 0.96 (2) | 0.85 / 0.59 | 79 | 610 |
| WO7's open patch alone | 1.7–2.0 | | 91–129 | |

`nest3d straddle`: a 2 K bubble centred on the patch's west edge, 1.5 km up; 24×16 coarse columns, 32²×96 patch, closed, neutral, 600 s, second-order momentum.

| coupling | w max (m/s) | θ′max at end (K) | θ′ jump at interface (K, run max) | w jump at interface (m/s, run max) | air left in coarse cells next to the patch (ppm) | iterations per step |
|---|---|---|---|---|---|---|
| **two-way** | 12.27 | 0.797 | 0.33 (0.77) | 5.67 (5.67) | **121** | 1.57 |
| one-way, from coarse | 12.27 | 0.798 | 0.33 (0.77) | 5.68 (5.68) | 2 390 | 1.69 |
| one-way, ψ = 0 | 14.24 | 0.698 | 0.35 (0.71) | 12.26 (12.67) | 5 420 | 1.65 |

- **Books:** composite air, energy plus work, and water are exact every step in every mode, open and closed.
- **What two-way buys:** about 20× less air left unbalanced next to the patch than one-way-from-coarse, and a solve that converges in about 1 iteration instead of up to 6 (bench). The bubble itself is the same either way.
- **ψ = 0 is visibly wrong:** w is 16 % too high, the bubble cooler, and the interface w jump 2.2× larger.
- **The remaining interface jumps** are about the size of the jumps between coarse neighbours (0.35 K, 8.1 m/s). They are mostly the patch resolving a stronger updraft than the coarse level.
- **Cost of one dt:** the coarse level stepping at the fine dt (150 steps instead of 40 over 600 s) costs 1.8 s instead of 0.5 s of coarse work here. That is small beside the patch, but it grows with the coarse domain, and subcycling isn't built.
- **Earlier numbers:** the first measurements (before second-order momentum and the relaxation zone became defaults) gave the same picture: two-way 1.01 iterations at 108 ns; 16× less unbalanced air.
- **Not yet:** moisture through the nest; terrain in the patch; a quadratic ghost (first order now).
- **Video:** store `videos/weather/nest3d_straddle_frames.mp4` (`nest3d straddle --frames DIR`), θ′ on a cut through the bubble. Left to right: two-way, one-way from coarse, ψ = 0.

## 6. Relaxation zone at open edges

`press3d edge --hours 3 --relax 4,8`: WO7's hill (1 km bell, 10 m/s through open sides, 3 h).
- **Zone:** 4 columns inside each open side, where the predicted u, v and w are nudged toward a boundary state, φ −= (φ − φ_b)·dt/τ·(1 − s/N)², with τ = 60 s (Davies 1976).
- **The hook:** the boundary state is `Air::bound` (`Bound`: u, v, θ′ and q per level), what D5 B's seeded weather will set. Only momentum is relaxed now, so no new book terms; relaxing θ and q must be booked when the boundary weather comes.
- **Reference:** the same hill with the inflow edge 13.1 km further upstream.

| setting | inflow cols 0–3: w against reference, RMS / max (mm/s) | inflow max \|w\| above 1 km (m/s) | interior: RMS / max (mm/s) | interior w, centre plane (m/s) |
|---|---|---|---|---|
| reference | – | – | – | −1.51…1.17 |
| no zone, first order (WO7) | 727 / 1 519 | 2.05 | 167 / 603 | −1.35…1.15 |
| no zone, new advection | 740 / 1 427 | 1.97 | 228 / 871 | −1.71…1.49 |
| **4-column zone** | **302 / 890** | **1.49** | 236 / 1 616 | −1.79…1.69 |
| 8-column zone | 224 / 768 | 0.84 | 306 / 1 688 | −1.95…1.19 |

- **What it does:** the zone cuts the inflow-edge error 2.4× and leaves the interior's RMS almost unchanged. Lee waves keep their amplitude.
- **What remains:** the zone relaxes toward undisturbed inflow, while the real flow there is already slowed by the hill only 8 km downstream. So one interior spot gets worse (max error 871 → 1 616 mm/s). The proper fix is edges far enough from the terrain, or a boundary state that knows about it, which is D5 B's job.
- **Video:** store `videos/weather/press3d_edge_relax_frames.mp4`, w on the hill's centre plane. Top: no zone; bottom: the 4-column zone.

## 7. Limits and not done

- **No sub-grid mixing near the ground:** at 102.4 m, evaporation collects in the 30 m lowest layer (20 g/kg by 16:00, a little cloud at the ground).
- **Grey zone at 409.6 m:** towers one column wide with 20–30 m/s updrafts. Decision 17.2's moist convective adjustment at 400 m and coarser isn't in this work order.
- **The surface is prescribed:** available energy from the sun's angle, no radiation (17.4), no surface drag, and no ground heat store.
  - Soil water has no enthalpy in brief 14's model (see the next point).
  - Infiltration is off: rain stays as surface water.
  - Snow is put on the pack but not melted here; that comes with radiation (build item 3).
- **Energy reference:** water carries g·z in the air. Where precipitation lands or vapour leaves the ground, the g·z relative to sea level stays in, or is taken from, the lowest air cell's heat: about 0.02 % of the latent exchange here.
- **The surface's energy is prescribed, and booked per side, not combined.**
  - The air's book takes in sensible heat and the vapour's energy at the air's temperature.
  - The ground's book loses the evaporated surface water's enthalpy.
  - The difference (the latent heat, and for soil water, whose enthalpy brief 14 doesn't track, the liquid's whole enthalpy) is the prescribed sun's. It is not booked as one term.
  - If the ground runs out of water, the evaporation it can't supply is dropped rather than turned into sensible heat. That needs soil at its residual water and didn't happen here.
- **Base vapour** is the sounding's RH times saturation over ice below 0 °C (WK82 use water), so the air above the freezing level starts up to ~18 % drier than WK82's.
- **Inflow at open sides** brings the base profile's dry energy with its vapour. The shower runs are closed boxes.
- **Ice microphysics** is Kessler applied by a temperature split (crude; snow from Kessler-ice needs 0.5 g/kg of cloud ice to start).
- **The base state and tables** (saturation, pressure, q^0.875, the sun) are built once with f64; in the engine they'd be baked constants. Every per-step phase is integer.
