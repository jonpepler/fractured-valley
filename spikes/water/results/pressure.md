# Pressure in the layered columns (`src/pressure.rs`)

`cargo test --release --test pressure --test layers -- --nocapture`, `cargo run --release --bin pressure_cost`, `cargo run --release --bin siphon -- --frames DIR` (video: the store's `videos/water/siphon_frames.mp4`).

The machine has 4 cores and was running another long job throughout, so every timing here is noisy (±20 % or worse).

## Design

- **Unknowns.** A span full to its ceiling (within 1 mm) has an unknown head η, in µm (1/256 µm inside the solve). The head can sit above the ceiling (pushing) or below it (suction). A pocket of trapped air is one unknown too, its pressure head π, so each of its spans has η = level + π. Every other span is a free surface, with η = its level, explicit as before.
- **Equations.** Each link keeps the free-surface law (velocity form, advection, semi-implicit Manning), with gravity acting on the heads. Its mass is u'·(lid − sill)·dx·dt. For each unknown, the net inflow over the step equals its room (0 for air). Together these give a Poisson-like system per connected region, with the touching free surfaces as fixed heads. This follows the semi-implicit mixed free-surface/pressurised idea of Casulli (2009) and Casulli & Stelling (2013), except that the free surface stays explicit. So pressure waves are instantaneous and the step is still set by the free-surface CFL (it was not reduced anywhere).
- **Solver.** Per region, residual-form SOR in fixed index order: each unknown moves by ω·(net inflow − target)/K, using each link's linearisation f0 + k·Δη, all integer.
  - ω is the chain optimum for the region's depth from its fixed heads.
  - The warm start is last step's head plus last step's change. A new unknown starts at the head of the neighbour that reaches it first, so water at rest is exactly hydrostatic from the start.
  - A region whose start heads already balance exactly is not swept. Otherwise each full span targets its room minus a 1 000 µg/link margin, so the residual lands in the margin and not on the limiter.
  - It stops when no head moves more than 1/16 µm, or at the cap of 100 + 20·m sweeps.
  - Sweep counts follow from the integer state alone. A rerun of the siphon is bit-identical (asserted).
- **Sealed regions** pin their lowest-numbered unknown at last step's head (new: at its ceiling, or π = 0), and all their targets are 0.
- **Venting.** After a solve, an unknown with an opening to air (the neighbour's level is below the link's lid) must be pushing water out through it, or it is vented: it becomes a free surface again and the region is re-solved. The opening's head is a free jet at mid-height (or the water below it, if higher). Suction past 10 m also vents. So a running outlet keeps a siphon primed, and it breaks when the flow stops. A pipe at rest open at both ends drains.
- **Trapped air.**
  - Air reaches an opening when the lid is above the water. Air groups that share an opening use their mean level, so a jet's drawdown is not a gap for air.
  - Air passes through full spans, as bubbling or exchange flow that 10 cm cells can't resolve.
  - Air that can't reach the sky this way is trapped, and the pocket's volume is fixed (air treated as incompressible). A full span its air touches joins the pocket.
- **Limiter** (in `layers.rs`). As before, each link carries one integer, scaled by min(sender scale, receiver scale). The receiver's allowance is now room + its own *limited* outflow, iterated (Jacobi, order-free, monotone) to a fixed point, so a full pipe can pass water through. After 64 rounds it falls back to the old inflow ≤ room rule, which is safe on its own; this never happened in any run here.
  - Books are exact, nothing goes negative and nothing overfills in every test.
- **Energy-head contraction** (`energy_contraction`, default on). Where |u| exceeds the discharge-weighted upstream velocity, advection is −dt·(u² − u_up²)/(2dx), as in Stelling & Duinmeijer (2003). Elsewhere it stays momentum-conservative.

## Tests (`tests/pressure.rs`, all pass; the 3 tests in `tests/layers.rs` still pass)

### U-tube

Two one-column shafts and a full pipe 30 columns long (10 cm high). The water starts at 700 / 300 mm.

- **Period (n = 0).** Measured 2.497 s over 6 half-periods.
  - Theory with L = 3.1 m, the horizontal path: 2.498 s, so +0.0 %.
  - Theory with L = 3.8 m, including the vertical legs to the mean level: 2.765 s, so the model is 9.7 % short.
  - The model has no vertical inertia inside a column (a column is one node), so its L is the horizontal path. Say so wherever this is used.
- **Damping (n = 0).** The swing falls from 398 to 383, 368, 354, 341 and 329 mm. The cause is the scheme's Borda (exit) loss where the pipe opens into a shaft column, which the model sees as a reservoir. A real equal-bore U-tube has no such loss.
- **Settling (n = 0.035).** At 575–600 s the mean levels are 499.997 / 500.007 mm (exact mean 500). A ±3 mm swing remains, because Manning friction is quadratic and so very weak at low speed.
- **Control.** Without pressure, nothing moves (700 / 300 mm after 30 s).

### Siphon

A tank 4 m long, floor at 0.5 m, water at 1.3 m. A primed pipe runs from the tank's bottom up to a crest at 1.5–1.6 m, then down to a free outlet at 0.7–0.8 m (mid-height 750 mm) over a pit.

- The tank's mean level was never above 1 300 mm, and the crest floor is at 1 500 mm. The lowest crest head was 740 mm, i.e. 860 mm of suction below the crest ceiling.
- The siphon stopped (air drawn in at the outlet) at 16.6 s, with the tank at **727.4 mm**. The pipe's inertia overshoots the 750 mm mid-height by 2.3 cm; the tank sloshes too.
- The up-leg's water then ran back, leaving the tank at **750.3 mm** from 20 s to 180 s.
- Tolerance stated and asserted: the tank stops and stays within the outlet's opening, 700–800 mm.
- Solver: 3.0 sweeps per region-step (max 24), 49 vent events (5 before the stop).
- Limiter: 3 solved links cut, 44 g out of 1 750 kg carried. These are transients when a span fills.
- **Control.** Without pressure the tank stays at 1 300.0 mm after 60 s.

### Sealed

- **Irregular sealed full space.** 8 × 6 columns with stepping floors and ceilings, pillars and a two-storey slab: 24 spans and 36 links. **0 µg moved** in 2 000 steps, and every head is 700 000 µm (spread 0). The solve takes 0 sweeps because it starts balanced.
- **Two open tanks at 600 mm joined by a full pipe.** **0 µg moved** in 2 000 steps, and every pipe head is exactly 600 000 µm.

### Torricelli

A tank 30 m long, with an opening 10 cm high whose centre is 1.05 m up. It is either 1 column (10 cm) or 4 columns (40 cm) long, and pours freely into a pit. Speeds are averaged over 4–8 s against √(2gh), with h = level beside the wall plus the approach velocity head − centre ≈ 0.87 m.

| opening | Manning n | advection at the contraction | pressure | speed / √(2gh) |
|---|---|---|---|---|
| 10 cm | 0 | energy head | on | **1.000** |
| 10 cm | 0 | momentum | on | 0.745 |
| 10 cm | 0.010 | energy head | on | 0.996 |
| 40 cm | 0.010 | energy head | on | 0.990 |
| 40 cm | 0.010 | momentum | on | 0.741 |
| 10 cm | 0.010 | momentum (the old model) | off | 0.683 (entry); 0.944 at the exit link, which is a free overfall and not the jet |
| 40 cm | 0.010 | momentum (the old model) | off | 0.443 |

- **Which coefficient to compare against.** The model's opening has no vena contracta: its discharge is u × the full area. So its speed should be compared with the velocity coefficient **Cv** of an opening without separation, and its discharge with Cd = Cv·Cc where Cc = 1.
  - Textbook values for a well-rounded (bell-mouth) opening are Cd ≈ Cv ≈ 0.97–0.99. The velocity coefficient of a free jet from a sharp-edged orifice is ≈ 0.98 (Univ. of Houston note on velocity coefficients, below).
  - So with energy-head contraction the model (0.99–1.00) matches a rounded opening, within friction.
  - It **overstates a sharp-edged orifice's discharge** by about 1/Cc ≈ 1.6. The USBR *Water Measurement Manual* (3rd ed., 2001, ch. 2 and 9) gives Cd ≈ 0.61 for full contraction, and its examples run 0.607–0.611.
  - It also overstates a sharp-entrance short tube. The usual textbook value is Cd ≈ 0.82, from entrance loss K ≈ 0.5, e.g. Munson, Young & Okiishi, *Fundamentals of Fluid Mechanics*, entrance loss figure. I quoted 0.82 and 0.5 from memory and did not confirm them online.
  - To represent sharp edges, the game would need an explicit loss or contraction coefficient on the link.
- **Known bias.** The momentum-conservative upwind form gives u²/dx instead of u²/(2dx) at a contraction, a speed of 1/√2 = 0.707 of Bernoulli. Measured: 0.745 / 0.741. The rest of the gap is the approach velocity in the tank column, which that form also counts. It acts like an entrance loss of K ≈ 0.8–1.
  - The fix is Stelling & Duinmeijer's (2003) energy-head form in contractions. Before → after: 0.745 → 1.000 (n = 0), and 0.741 → 0.990 (40 cm, n = 0.010).
  - The same bias exists in the surface `Grid` in `lib.rs`. That file is untouched.

### Trapped air in a closed cave

A cave reached only by a low tunnel; the tunnel roof is at 400 mm and the cave roof at 600 mm.

- **With pressure:** the cave is held at **411.3 mm**, with the pond at 884 mm and an air head of 476 mm.
- **Without pressure:** the cave reaches 530.7 mm.
- The 11 mm overshoot comes from the inflow before the mouth closes.

### Existing tests (`tests/layers.rs`)

- **House:** room 511.0 mm and yard 508.4 mm (was 521.3 / 522.3).
  - The change comes from the energy-head contraction, not from pressure: on/off pressure gives identical numbers.
  - The mean of all ground spans is identical at 585.751 mm either way. The two 30 s point averages just catch a different slosh phase.
- **Two storeys:** 94.7 L (unchanged).
- **Cave:** 85 % (unchanged). That test's cave is in fact open along y = 9, where the pond's basin row runs the full width, so it fills to the pond's level either way. I corrected its doc comment and added the closed cave above.

## Cost (`cargo run --release --bin pressure_cost`, one thread, noisy)

| scene | ns per span-step, solve on | solve off | sweeps per step |
|---|---|---|---|
| house (943 spans, 1 804 links, none pressurised) | 296 | 273 | – |
| siphon running (99 spans, 6 pressurised) | 254 | 206 | 8.0 |
| U-tube (32 spans, 30 pressurised in one chain) | 1 347 | 143 | 51.5 |

- On the house the overhead is the air and venting classification, about +8 %. The prior figure for the house was 210 ns per span-step; 273–285 ns today without pressure, on a busier machine.
- Per unknown per sweep: **20 ns** in a chain (2 links each), and **31–38 ns** in a 2-D slab (4 links each).

Sweeps against region size. The region is a full layer between two open tanks. Cold is the first step; warm is the mean of the next 100 steps of 20 ms.

| region | unknowns | cold sweeps | warm sweeps |
|---|---|---|---|
| 8 × 1 | 8 | 27 | 18 |
| 16 × 1 | 16 | 47 | 30 |
| 32 × 1 | 32 | 85 | 50 |
| 64 × 1 | 64 | 164 | 83 |
| 128 × 1 | 128 | 340 | 134 |
| 8 × 8 | 64 | 58 | 34 |
| 16 × 16 | 256 | 107 | 56 |
| 32 × 32 | 1 024 | 199 | 87 |
| 64 × 64 | 4 096 | 379 | 138 |

- Sweeps grow with the region's linear size n, not its cell count: cold ≈ 2.7–6·n, warm ≈ n^0.7, i.e. about 2·n for n ≥ 64.
- **For a 3-D weather model,** the cost of a pressure solve per cell per step ≈ (ns per cell per sweep) × sweeps.
  - With 6 neighbours, the cost per sweep should be about 45–55 ns. This is extrapolated from 20 ns (2 links) and 31–38 ns (4 links), not measured.
  - With SOR, the sweeps follow the domain's linear size in cells. At 64 cells across, that is ~140 warm sweeps, and ~400 sweeps cold, giving ~6–22 µs per cell-step (45–55 ns × 140–400). That is roughly 30–140× brief 17's 107–150 ns × 1.5 (160–225 ns).
  - SOR is not viable there. A multigrid or preconditioned-CG solve, typically 10–30 sweep-equivalents per step, would be ~0.5–1.5 µs per cell-step. That is an estimate, not measured here.
  - Either way, brief 17's figure is a lower bound by a large factor if the weather needs an incompressible or anelastic pressure solve.
- The pressure solve is serial. Regions are independent, so they could be solved in parallel by region without changing results; not done.

## Doesn't work, or I'm unsure

- **Vertical inertia.** A column has no vertical inertia, so vertical legs of pipes and U-tubes add no mass. The U-tube period is that of the horizontal path, 10 % short here.
- **Scheme losses.** A pipe opening into a column loses its velocity head (Borda), even where physically the flow just turns. Manning friction has no laminar, linear part, so small sloshes die slowly.
- **Siphon overshoot.** The siphon overshoots the outlet mid-height by 2.3 cm before it breaks. When it breaks, the full up-leg runs back into the tank, which is physically right.
- **Sharp edges.** Openings behave as rounded, Cd ≈ 1. Sharp edges, with Cd 0.61 and a short-tube value of 0.82, are not represented.
- **Air.**
  - Air is incompressible: at 0.5 m of head, real air would compress ~5 %, about 1 cm in this cave.
  - Air passing through full spans is a heuristic for exchange flow.
  - A sealed building is airtight in this model. The two-storey test only works because its overfilled span joins the pocket.
- **Limiter cuts.** The limiter still cuts solved links when a span fills mid-step (jets into a nearly full span). The cut mass is 0.0025 % of solved flow in the siphon and up to ~0.5 % in a violent cave fill (seen while developing; not asserted). Books stay exact regardless.
- **Cost.** SOR cost per step grows with region length (50 sweeps for 30 cells). Long flooded tunnels, or one big flooded basement, would be expensive. A direct or tridiagonal solve for chains, or multigrid, would fix it.
- **Other.** The vapour limit (10 m suction vents) is untested. Venting can flip a span back and forth between steps; this is deterministic but not studied.

## Sources

- **Casulli, V. (2009).** A high-resolution wetting and drying algorithm for free-surface hydrodynamics. *Int. J. Numer. Meth. Fluids* 60.
- **Casulli, V. and Stelling, G.S. (2013).** A semi-implicit numerical model for urban drainage systems. *Int. J. Numer. Meth. Fluids* 73. (Mixed free-surface/pressurised flow.)
- **Stelling, G.S. and Duinmeijer, S.P.A. (2003).** A staggered conservative scheme for every Froude number in rapidly varied shallow water flows. *Int. J. Numer. Meth. Fluids* 43. (Momentum-conservative form in expansions, energy-head form in contractions.)
- **U.S. Bureau of Reclamation (2001).** *Water Measurement Manual*, 3rd ed., ch. 2 (orifice and contraction coefficients, ≈ 0.61 for full contraction) and ch. 9 (submerged orifices). https://www.usbr.gov/tsc/techreferences/mands/wmm/chap02_08.html and https://www.usbr.gov/tsc/techreferences/mands/wmm/chap09_05.html
- **University of Houston.** Velocity coefficients (free jet from a sharp-edged orifice, Cv ≈ 0.98). https://engines.egr.uh.edu/sites/engines/files/talks/VelocityCoefficients.pdf
- **Munson, B.R., Young, D.F. and Okiishi, T.H.** *Fundamentals of Fluid Mechanics* (Wiley). Entrance loss coefficients: sharp-edged K ≈ 0.5, well-rounded ≈ 0.04. Quoted from memory, not checked online.
