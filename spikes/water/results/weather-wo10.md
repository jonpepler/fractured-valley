# Work order 10: decision 17.8's gaps (7–8 Dec 2026)

WO9's 3-D shower (`results/shower.md`) left these gaps:
1. 17.2's moist convective adjustment at 409.6 m;
2. moisture through the nested patch;
3. the ground's radiation, drag, infiltration and snowmelt;
4. sub-grid mixing;
5. a test for `ice::Frost`'s i64 overflow.

New code: `src/conv3d.rs` (1), `src/mix3d.rs` (4, and 3's drag), `src/ground3d.rs` (3), `src/nest3d.rs` (2), `src/shower.rs` and the bins `shower`, `nest3d`. Tests: `tests/conv3d.rs`, `tests/ground3d.rs`, and the moist test in `tests/nest3d.rs`. WO8's water code is untouched and only called through its public functions (`Soil::step`, `Frost`'s fields, `ice::{state, e_im, e_lm, e_water}`).

Every per-tick phase is integer only. Floating point appears only in set-up tables and reports, plus one-off constants such as C_d per column. Every run below checked its books at every step and stopped on any gap; none stopped.

Machine: the 4-core cloud VM, one thread per run, usually shared with other runs, so ns figures are ±20 % unless marked quiet. Timings, totals and books are exact and reproducible.

## 0. Reproducing WO9, and the base these numbers are on

`shower` (409.6 m, 40², 24 levels, WK82, sun from 10:00) at 6c2ef98 reproduced WO9 exactly: first cloud 10:57, rain 11:04, 3.29 mm domain mean by 16:00, wettest column 17.2 mm, median 2.32 mm. The WO9 paths stay bit-identical when no new option is set.

**All the numbers below are on the current base** (fractured-valley 4ef0b9c, after WO8's d8d834d, which keeps the generated rivers and lakes in place). That changes the shower's starting surface water, so it moves WO9's own figures: 409.6 m 10:44 / 10:57 / 3.31 mm, and 102.4 m 10:40 / 10:56 / 2.88 mm.

- The first round of WO10 runs, which the lead's ruling on item 1 was based on, used the old base. They are kept in §9 for the record.
- **Domains differ.** The 409.6 m run covers 16 km square, which now includes a large lake. The 102.4 m run covers its 6.5 km corner, which has none. So 409.6 m against 102.4 m compares different areas, as in WO9 but more so now. A 102.4 m run over the whole 16 km (2.3 M cells, about 3 h) would remove the confound.

**Scatter.** Starting the chosen setting 4–11 s later moves the 16:00 total by up to 0.03 mm and the timing by nothing (`--start 10.001`, `10.003`).
On the old base, WO9's setting scattered by up to 0.07 mm.

## 1. Moist convection at 409.6 m (decision 17.2)

### The scheme (`conv3d`)

One bulk entraining plume per column with a CAPE closure, written so the books are exact by construction:
- **Plume:** after Tiedtke 1989 (bulk mass flux, compensating subsidence, rain-out c₀ = 2·10⁻³ m⁻¹ above 0.5 g/kg, Lord et al. 1982).
- **Trigger and closure:** Kain & Fritsch 1990 and Kain 2004 give the dilute parcel, the trigger across a cap of under 10 J/kg, and the closure that removes CAPE over τ. The closure's sensitivity is estimated from what unit flux does: subsidence warming, and the source taking in the air above it.
- **Entrainment:** ε = 2·10⁻⁴ m⁻¹ + 0.4/z (Siebesma et al. 2007), so boundary-layer thermals entrain strongly.
- **Trigger excess:** the plume starts from the lowest air cell. Its trigger diagnosis adds Troen & Mahrt's (1986) surface-flux excess, b·(w'θ')₀/w_s and b·(w'q')₀/w_s with b = 6.5, w_s = 1.5 m/s. That is about 0.8 K at 200 W/m². What is moved is the cells' own air.
- **Transfer:** the plume is an intermediary.
  - The source cell gives A of its air.
  - At each level the plume and the cell exchange ε·dz·A both ways.
  - Rain-out goes into that cell's `qr` (which falls and evaporates in `moist3d`).
  - At the top the plume is put into the cell as vapour and cloud.
  - Between source and top, each cell sends A of its air to the one below.
  - So every cell keeps its air, and air, energy (moist static: `e` holds g·z and the latent heat from 0 K) and water are moved, never made.
  - A is capped at a third of any cell's air, so nothing goes negative.
- **Scale awareness** (Arakawa & Wu 2013; Grell & Freitas 2014):
  - A condensing plume's flux is scaled by (1 − σ)², where σ = πR²/Δx² is the share of the column an updraft of radius R = 1 km covers.
  - Where σ ≥ 1, that is Δx ≤ 1.77 km including 409.6 m, deep convection is left to the resolved flow. A plume that reaches its condensation level stops there: sub-grid thermals deliver the boundary layer's moisture to cloud base, and the resolved air builds the cloud.
- **Every 4 steps** (60 s at 409.6 m), τ = 40 min.

**Why this rather than Betts–Miller.**
- Betts–Miller relaxes T and q toward reference profiles. Its energy is conserved only by a column correction, and it has no transport to carry the dry morning thermals, which set the timing.
- A mass flux is integer fluxes, so the books are exact for free.
- It covers dry, shallow and deep plumes with one plume.
- It is cheap: one pass up a column.

### What was measured (current base)

409.6 m: 40² columns, 269 km². 102.4 m: 64², 43 km².
- "Cores" are connected regions with w > 1 m/s on the face nearest 3 km, sampled every simulated minute from 11:00 to 16:00. Diameter is the equivalent circle's.
- `shower` with no flags is WO9's setting. `--mix` is Smagorinsky mixing (C_s 0.25 at 409.6 m, 0.18 at 102.4 m). `--conv` is the scale-aware plumes, τ 40 min, every 4th step.

| case (command) | first cloud | first rain | rain by 16:00: mean, max, median (mm) | cores: per 100 km², diameter |
|---|---|---|---|---|
| 409.6 m WO9 (`shower`) | 10:44 | 10:57 | 3.31, 18.8, 2.22 | 3.2, 0.69 km (1.7 col) |
| 409.6 m `--mix` | 11:09 | 11:19 | 3.61, 24.3, 1.82 | 2.2, 0.86 km (2.1 col) |
| 409.6 m `--conv` | 10:47 | 10:57 | 3.92, 36.7, 2.09 | 2.8, 0.81 km (2.0 col) |
| 409.6 m `--mix --conv` (the setting the lead accepted) | 10:31 | 10:50 | 3.75, 36.8, 2.05 | 1.7, 1.04 km (2.5 col) |
| … τ 30 / τ 45 | 10:26 / 10:37 | 10:40 / 10:59 | 4.03 / 3.79 | |
| 102.4 m (`--dx 102400 --n 64`) | 10:40 | 10:56 | 2.88, 17.5, 1.99 | 24.0, 0.36 km (3.5 col) |
| 102.4 m `--mix` | 10:45 | 10:56 | 3.35, 14.2, 2.36 | 24.3, 0.41 km (4.0 col) |

**Findings on the current base:**

1. **A full-strength scheme is wrong at 409.6 m** (old base, §9). It turns the shower into a domain-wide drizzle: rain from 10:01–10:19, wettest column only 5.5–8.3 mm, and resolved updrafts held to 2.6–3.5 m/s against WO9's 20–30. This is the classic "parameterized convection too early, too uniform" bias. Operational models at 1.3–3 km run without a deep scheme for the same reason (AROME, UKV, HRRR). So at 409.6 m deep convection stays resolved.

2. **On the current base the plumes no longer help.** WO9's setting already starts within 4 min of 102.4 m (10:44 / 10:57 against 10:40 / 10:56), with 15 % more rain.
   - Against 102.4 m with mixing, the accepted `--mix --conv` starts 14 min early (cloud) and 6 min early (rain), with 12 % more rain.
   - Mixing alone starts 24 min late, with 8 % more rain.
   - Every new setting is wetter than WO9's.
   - On the old base the accepted setting moved both onset and total toward 102.4 m (§9). That doesn't hold on the current base: the result is sensitive to the starting surface water and to τ (onset moves 11 min between τ 30 and 45). **So the lead's ruling on item 1 should be revisited** (§10).

3. **Tower width is not the problem; count and strength are.**
   - 102.4 m's cores are 0.36–0.41 km across, about 24 per 100 km².
   - 409.6 m's (WO9) are 0.69 km, 3.2 per 100 km². In km they are already wider than the resolved cores; one or two 409.6 m columns is about a core's physical size.
   - Mixing and plumes make them fewer and wider still: 1.7 per 100 km² and 1.04 km with both. That is away from 102.4 m.
   - The remaining gap is count and strength (§8).

4. **How it looks** (`videos/weather/shower_compare_frames.mp4`: WO9 | `--mix --conv` | 102.4 m with mixing; resolved cloud only).
   - With the plumes, moisture left at cloud base condenses into a **thin, nearly uniform cloud layer** at about 1.2 km over most of the domain, where 102.4 m has scattered cumuli. That is the plumes' main visual cost.
   - Rendering the plumes themselves (per column, then in a seeded third of the columns) read as an overcast or as confetti, so neither is used.

Cost: see §5.

## 2. Moisture through the nested patch (`nest3d`)

- `Nest::new_sounding` and `Nest::add_moisture`: both levels get `Moist` (saturation, Kessler, ice by temperature, fall) and moist buoyancy.
- After the transport, each level's microphysics runs, the coarse level's on uncovered columns only (`Moist::micro_skip`). The covered cells are then averaged down again.
- Convection and mixing, when set, run per level. The coarse level skips covered columns. Mixing does not yet cross the interface.
- The 16 sub-faces of each coarse–fine face already carried vapour, cloud and rain as one integer each (WO9). What was missing was the energy of moist air entering the patch.
  - It now enters at the coarse cell's temperature with the base state's sub-cell profile, T + T̄_f − T̄_c, at the fine level's height.
  - That temperature is applied to its air, vapour and condensate alike, each phase's energy counted from 0 K with g·z.
  - For dry air this equals WO9's anomaly rule algebraically (to within the mK rounding of T).
- The composite books are exact by construction: every sub-face moves one integer of each field, applied to both sides.

`nest3d moist` (16×12 coarse columns, a 4×4-column patch = 16×16×96 at 102.4 m, closed, WK82, a 3 K bubble of 1.5 km radius 1 km up on the patch's west edge, 30 min):
- Every step checked: composite air; water plus what landed; energy plus buoyancy's work plus what landed; nothing negative.
- Cloud and rain form on both levels. Peak cloud: patch 6.7 kt, coarse 7.4 kt.
- Net water across the interface into the patch peaked at 26.5 kt (12 min), with a second hump of 11 kt at 25 min, and was 2.4 kt at the end; 5.6 kt landed.
- 2.10 FAC iterations per step; 764 ns per composite cell-step, of which the solve is 155 (contended).
- Video: `videos/weather/nest3d_moist_frames.mp4`.

The test `a_moist_bubble_carries_cloud_and_rain_across_the_interface_with_exact_books` checks the sub-face identity and the average-down at every step too.

**Not yet:** the shower over terrain with a patch (the patch has no terrain or surface yet, as in WO9); mixing across the interface.

## 3. The ground (`ground3d`)

**Radiation.**
- Decision 10.9.1's quiet-land column isn't built in either repo yet. So this is written as the surface end of 17.4's column, using fv-core's sky: `rad::sky_temperature` (Swinbank 1963) and `rad::Sky`.
- Sun: S₀τ = 1 020 W/m² · cos i, shaded by the model's own cloud with T = 1/(1 + ¾(1 − g)τ_c). τ_c = 3·LWP/(2ρ_w r_e), r_e = 10 µm, g = 0.85 (Stephens 1978; Meador & Weaver 1980).
- Sky longwave: clear sky blended toward the air by cloud cover LWP/(LWP + 10 g/m²).
- Emission σT⁴; albedo 0.2 / 0.06 / 0.8 (land, water, snow).

**Turbulent fluxes.**
- Bulk, neutral C_h = (κ/ln(z₁/z₀))², z₀ = 0.1 m, with Louis's (1979) stability functions (constants of Louis, Tiedtke & Geleyn 1982; up to 10× in free convection).
- U = √(|V|² + (2 m/s)²): Beljaars' (1995) convective gustiness.
- Land evaporates through a surface resistance r_s = 60 s/m/β, with β the soil's wetness (Jarvis 1976; Noilhan & Planton 1989). Water and snow have no resistance.
- E < 0 is dew, or frost below 0 °C. It lands on the surface water or the snow, with its latent heat, taking at most half the lowest cell's vapour per step.

**Ground heat.** A force-restore slab, C = 10⁵ J/(m²K), restored over a day toward a deep temperature (22 °C here) (Deardorff 1978).

**Snowmelt.**
- Under snow the snowpack is the surface: its net energy goes into `Frost::snow_e`.
- Liquid beyond what the pack holds (`snow_holds`) drains into the surface water at the melting point, by `Frost`'s own rule.

**Infiltration.**
- `Soil::step` (WO8: Green–Ampt, percolation, Darcy, seepage) runs each step.
- Soil water has no enthalpy in brief 14's model, so the subsurface is booked as an energy reservoir at the deep temperature: infiltrating water takes its enthalpy there (`sub_out`); seepage, and soil water that evaporates, bring e_water(T_d) (`sub_in`).

**Drag.** Bulk τ = ρC_d|V|V on the lowest air cell, implicit, in `mix3d` (item 3's drag; also for runs without `ground`).

**Books.** The air's energy changes only by H and the vapour's energy (relative, as WO9). The ground's energy (slab + surface water + snow, from 0 K) changes only by net radiation − H − the vapour's enthalpy − deep flux + subsurface in/out + precipitation landed − heat over the edges. Water is exact across air, surface, soil, groundwater and snow. All are asserted every step.

Tests (`tests/ground3d.rs`); three of the four check every book each step:
- the noon sun heats and dries the ground, and standing water soaks in and takes its heat with it;
- a cloud of 2 g/kg through 1–3 km cuts a column's net radiation by more than 100 W/m²;
- a clear night puts dew on cold ground, and it soaks in;
- the noon sun melts 5 mm of snow into the surface water.

**The shower with the ground on** (current base):

| case | first cloud | first rain | rain by 16:00: mean, max, median (mm) | evaporated | infiltrated | 10–16 h means: R_n, H, LE, restore flux to the deep (W/m²) |
|---|---|---|---|---|---|---|
| 409.6 m `--ground` | 11:52 | 12:01 | 3.47, 16.9, 2.27 | 2.94 mm | 16.2 mm | 429, 42, 334, 55 |
| 409.6 m `--mix --conv --ground` | 11:02 | 11:24 | 3.57, 33.9, 1.78 | 2.91 mm | 16.6 mm | 415, 34, 330, 53 |
| 102.4 m `--mix --ground` | 11:29 | 11:44 | 2.53, 11.3, 1.96 | 2.26 mm | 3.7 mm | 385, 67, 256, 61 |

- With the ground on, showers start about 45–70 min later than with WO9's prescribed surface, at both resolutions.
  - WO9 prescribed H + LE = 600 W/m² × cos i (424 W/m² on flat ground at noon), split by a Bowen ratio of 0.2–2.
  - Now the ground keeps some heat, and land evaporates through a surface resistance, so less sensible heat reaches the air.
- The 409.6 m domain's lake dominates its fluxes: latent heat 330 against 256 W/m², and 16 mm infiltrated through lake beds against 3.7 mm. So the two resolutions aren't comparable on these runs (§0).
- Against 102.4 m with the ground, `--ground` at 409.6 m starts 23 / 17 min late and `--mix --conv --ground` 27 / 20 min early, both wetter.
- Cloud shades the ground, so a shower cools its own surface.
- The "restore flux" is the force-restore term toward the deep temperature, not the full ground heat flux.
- Standing water's temperature isn't coupled to the slab: radiation heats the slab only.
- Test notes:
  - `cloud_shades_the_ground` runs one step and checks the net radiation, not the books;
  - `the_sun_melts_snow…` checks that some snow melts, not how much.

## 4. Sub-grid mixing (`mix3d`)

**Smagorinsky–Lilly:**

K_m = (C_s Δ)²·√max(0, |S|² − N²/Pr), K_h = K_m/Pr, with:
- Δ = (dx²dz)^⅓ and Pr = ⅓;
- N² from the moist buoyancy, so a sunlit, unstable surface layer mixes without shear;
- C_s = 0.18 at 102.4 m (Lilly) and 0.25 at 409.6 m (grey zone; Deardorff's 0.21–0.25).

**Scalars:** e (moist static), q, qc move by explicit face fluxes ν·min(m)·Δφ, ν = K dt/d² ≤ ⅛.
- Each face moves one integer of each field, so the books are exact and no cell gives more than ¾ of what it holds.
- Air itself isn't mixed.
- Momentum diffuses with the same K, free slip at walls.

**The gate (102.4 m, evaporation pooling in the lowest 30 m), at 11:15:**

| | lowest 30 m | 45 m | 75 m | 105 m | excess of the lowest layer |
|---|---|---|---|---|---|
| WO9 (`--dx 102400 --n 64 --hours 1.25`) | 16.25 g/kg | 14.60 | 14.34 | 14.31 | +1.65 g/kg |
| with mixing (`… --mix`) | 14.79 | 14.49 | 14.40 | 14.34 | +0.30 g/kg |

Pooling is cut 5.5× (old base, 11:15).

On the current base at 16:00, the lowest layer's excess over 45 m:
- no mixing: +1.63 g/kg (16.68 against 15.05);
- with mixing: −0.49 g/kg (the lowest layer is slightly drier);
- mixing with the ground: +0.47 g/kg.

With mixing, the 102.4 m onset is 10:45 / 10:56 against 10:40 / 10:56, and the total is 3.35 against 2.88 mm (+16 %). The wettest column falls from 17.5 to 14.2 mm.

## 5. Cost, one thread, per km² per 50 ms tick

Each 409.6 m run below (40², 24 levels, 6 h, old base) ran alongside two other single-thread jobs on the 4 cores. Cost per cell-step doesn't depend on the base.

| 409.6 m case | µs per km² per tick | ns per cell-step: solve / rest of dynamics / moisture / surface | of which: mixing, plumes, ground |
|---|---|---|---|
| WO9 (`shower`) | **0.41** | 102 / 500 / 183 / 50 | — |
| `--mix` | 0.48 | 95 / 642 / 181 / 52 | mixing 157 |
| `--conv` | 0.46 | 106 / 569 / 188 / 47 | plumes 61 |
| **`--mix --conv` (item 1, chosen)** | **0.50** | 100 / 691 / 185 / 42 | mixing 140, plumes 66 |
| `--ground` | 0.41 | 99 / 494 / 171 / 55 | ground 15 |
| `--mix --conv --ground` (all) | **0.50** | 91 / 697 / 176 / 61 | mixing 148, plumes 61, ground 15 |

- All of WO10 together costs about +22 % at 409.6 m: 0.50 against 0.41 µs. A 64 km² map is about 32 µs a tick.
- Mixing is most of it.
- The plumes run every 4th step (60 s), so they cost 61–66 ns per cell-step.
- The ground costs 15 ns per cell-step.
- At 102.4 m, mixing takes 189 ns per cell-step by its own timer; the whole step goes 612 → 788 ns (70 → 90 µs per km² per tick, +29 %, 10:00–11:15, contended). Over the full 6 h on the current base: 130 → 150 µs, heavily contended.
- The moist nest costs 764 ns per composite cell-step (contended), like a plain step at either level.

## 6. Item 5: `Frost`'s i64 enthalpy

WO8 has already landed the fix. Its 2078988 made `Frost`'s enthalpies i128, and its test `deep_water_on_a_wide_column_keeps_exact_heat` (tests/ice.rs) covers more than 46 mm on a 409.6 m column. Nothing to add.

## 7. Limits and not done

- **Item 1 doesn't meet its gate on the current base** (§1, finding 2). The scheme is built, tested and exact, but whether to switch it on is the lead's call again (§10).
- **Core count and strength,** not width, is 409.6 m's remaining difference from 102.4 m: about 3 against 24 cores per 100 km², each stronger. Mixing and plumes make it fewer still (§8).
- **The plumes make a thin, uniform cloud layer** at cloud base, where 102.4 m makes scattered cumuli.
- **τ sensitivity:** onset moves 11 min between τ 30 and 45. On the old base, onset changed sharply between 40 and 45 min.
- **Scale awareness:** where σ ≥ 1, cutting the plume at cloud base at full closure strength is WO10's own extension, not part of Arakawa & Wu or Grell & Freitas. Their (1 − σ)² alone would switch the scheme off at 409.6 m.
- **Comparisons cross different areas:** 409.6 m covers 16 km with a lake, 102.4 m a 6.5 km corner without (§0).
- **Ground:**
  - sky longwave and sunlight are external sources, not taken from the model air (17.4's two-stream through the air isn't built);
  - one slab per column, no lateral conduction, no canopy, constant albedos, standing water not coupled to the slab;
  - the subsurface is an energy reservoir at T_d.
- **Nest:** no terrain or surface in the patch; no mixing across the interface; one dt for both levels (as WO9).
- **Mixing:** a first-order closure. The ν cap binds in strong 409.6 m updrafts and only limits mixing there.

## 8. Next: core count and strength at 409.6 m (lead's ruling, 8 Dec)

The lead accepted item 1 with the chosen setting (`--mix --conv`) and changed its gate from "towers aren't one column wide" to **"core count and strength look right"**. The remaining gap, about 3 cores per 100 km² against 102.4 m's 24 on the current base (4 against 38 on the old base) and each too strong, is a known gap outside WO10. The proposed fix:

**Will a 102.4 m patch always cover what the player sees? No.**
- Decision 10.4 (detail follows events, never players) and 10.9.7 (presence doesn't refine) rule out refining around the player.
- Brief 17 D1 gives 102.4 m only "where something needs it" (a storm, a fog, a plume). WO9 measured it at about 100 µs per km² per tick, for patches only.
- So the air a player looks at is usually 409.6 m, and the 409.6 m look matters near the player, not only for distant clouds and timing.
- A convection tag that refines a starting storm to 102.4 m is possible within 10.4 (an event, not a player), but it costs about 200× per km² wherever it fires.
- The cheap fix below should come first either way.

**The fix: a deterministic stochastic trigger.**
- Each column's plume trigger gets a seeded integer perturbation of its Troen–Mahrt excess (a multiplier of about 0–3, hashed from the world seed, the column and a 10–20 min window).
- In the spirit of stochastic boundary-layer perturbations: Kober & Craig 2016, *J. Atmos. Sci.* 73, 2893–2911; Clark et al. 2021, *Q. J. R. Meteorol. Soc.* 147, 1877–1898.
- Thermals then reach cloud base in some columns and not others. That should give more, smaller, scattered cells, and should break the uniform cloud-base layer (§1, point 5).
- Integer, seeded, independent of who is watching. Books stay exact because the perturbation only steers the trigger diagnosis, as the excess does now.
- Optionally, the same seeded field as a small integer θ′/q′ perturbation exchanged between neighbouring cells of the lowest layer (zero-sum, so books stay exact).

**Gate:**
- core count per 100 km² and updraft strength (w at 3 km, e.g. the 90th percentile of cores) toward 102.4 m's;
- how rain is spread across the map against the 102.4 m reference: fraction of columns over 1 and 5 mm, max/median, and a spatial-scale measure such as rain-cell sizes, not only the domain mean;
- onset and total no worse than WO9's setting;
- run against a 102.4 m reference over the same area (§0), or on a domain without the lake.
- no visible grid-scale noise in the video.

**Cost estimate.**
- Runtime: one hash per column per plume call (every 4th step), under 2 ns per cell-step, negligible beside the 0.50 µs per km² per tick.
- Work: about half a day, mostly runs: a parameter sweep of the amplitude and the time window, each run about a minute at 409.6 m, plus one new 102.4 m reference run for the rain-distribution measures (about 30 min).

## 9. The old base (first round, superseded)

Before rebasing onto WO8's lake fix (6c2ef98 + WO10). These runs are kept for the record; the lead's first ruling on item 1 was based on them.

| case | cloud | rain | mean, max, median (mm) | cores |
|---|---|---|---|---|
| WO9 | 10:57 | 11:04 | 3.29, 17.2, 2.32 | 4.0, 0.62 km |
| full-strength plume, no trigger | 10:07 | 10:01 | 7.98 (drizzle) | — |
| full-strength plume, τ 20, heated-layer trigger | 10:59 | 10:14 | 5.11, 8.3, 4.74 | — |
| … plus ε = 0.4/z, τ 20 / 60 | 11:18 / 11:42 | 10:19 / 10:18 | 3.42 / 3.29, 5.5, 3.3 | w max 2.6–3.5 m/s |
| mixing only, C_s 0.18 / 0.25 (isotropic) | 11:08 / 11:11 | 11:19 / 11:21 | 2.83 / 2.94 | 0.63 / 0.66 km |
| `--mix --conv` | 10:26 | 10:38 | 3.12, 23.0, 1.94 | 4.3, 0.65 km |
| 102.4 m / with mixing | 10:35 / 10:36 | 10:49 / 10:53 | 2.86 / 2.86 | 37.6, 0.36 km (11:00–13:30 window) |

On that base the accepted setting moved onset from 22 min late to 9 min early, and the total from 3.29 to 3.12 mm against 2.86. With the ground: `--ground` 11:45 / 11:54 / 2.47 mm, and `--mix --conv --ground` 10:55 / 11:08 / 2.45 mm.

## 10. For the lead: item 1 on the current base

- **On the current base, WO9's own 409.6 m setting matches 102.4 m's onset best** (within 4 min). Its total is 15 % high. Every WO10 option makes the total higher still and the cores fewer and wider.
- **Recommendation:** keep `conv3d` and `mix3d` built and tested but **off by default at 409.6 m**.
- Keep mixing on at 102.4 m and finer, for item 4's pooling.
- Do the core-count work (§8) against a same-area 102.4 m reference before choosing a 409.6 m setting.
- All of this is switches (`Air::conv`, `Air::mix`); no code change is needed either way.
