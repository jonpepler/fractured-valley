# Work order 14: the weather on water at rest, and a statistical cloud scheme (8 Dec 2026)

WO13 (`results/weather-wo13.md`) left three gaps:
1. every weather run and the 102.4 m reference started from the painted water;
2. 409.6 m rain was 14–16 % short, because it condensed 27–30 % less;
3. the display cloud fraction was not yet in the renderer.

**State: DRAFT.** Waiting for the 102.4 m reference on water at rest (third start, 23:25 UTC). Every 409.6 m number below is final.

(These runs used c_v = 2 010 and L₀ = 3 069 kJ/kg. `moist3d` now reads both from fv-core, which has c_v = 1 870 and L₀ = 3 121 since the c_v fix; the runs below weren't redone.)

## 0. Before anything: the mass unit and the version word

- **`ground3d.rs` and `shower.rs` on grids with a mass unit** (WO12's 2^`mass_shift` µg).
  - Whatever crosses between the air (µg) and the ground's stores (surface water, soil, snow; in grid units) is a whole number of units: evaporation, dew and snowmelt.
  - Landed rain smaller than a unit waits per column in `Shower::owed` (µg). It counts as ground water, and its energy is already in the store.
  - Test: `tests/ground3d.rs`, `the_ground_keeps_exact_books_with_a_coarse_mass_unit`. A 256 µg unit with sun, evaporation, rain landing, dew and snowmelt; every book exact in µg each step.
  - At the default unit nothing changes. The 17.10 default, seed 1, reproduces WO13's `runs/A5000_L1600_s1.txt` exactly: every record but the command and the cost, and the condensed total 2 287 649.4 t.
- **Version word.** fv-core's generator has no version number.
  - Every `shower` run prints and saves (`genword`) a 64-bit FNV-1a hash of exactly the lattice it samples: every ground height and water depth.
  - Any generator change that reaches the run changes the word. Brief 19's drainage-first terrain will show as a new word.
  - Seed 1: painted `f2a40b924e1c1d13`, at rest `eedfc4f1bb748923`.
  - `gate13` shows the word and the condensed mass (`processes`, saved by every run now).
- **Lattice cache.** The generator's water at rest took about 45 min to sample on this domain (fv-core's lake tiles; see the store's `research/weather-2026-12-06/wo14/README.md`). `shower` keeps the sampled lattice in `$FV_LATTICE_CACHE` and reloads it, and the word is recomputed from what it loads.

## 1. Water at rest

**The painted water was a sea, not a lake.** Data: `wo14/lake_check.md`, `wo14/lake_painted_vs_rest.png`; script `scripts/lake_check.py`.
- Painted: one level at 11.8 m over all lower ground, 12 838 of 25 600 columns wet (50 %), 12.8 m deep on average.
- At rest: 37 columns, the river along the west edge.
- The generator drains the plateau beyond the valley rim by rule (`fv_core::gen`'s `Water` docs). The ground's closed hollows there stay dry.
- **The lead ruled (8 Dec): the weather references, gates and fit use the generated world at rest.** The painted column below is kept for comparison: it is the painted sea that the generator doesn't make.

**409.6 m, the 17.10 default** (`shower --water-rest --tseed S`), against the same on the painted water:

| seed | first cloud / rain, painted | at rest | rain landed kt, painted | at rest | condensed Mt, painted | at rest |
|---|---|---|---|---|---|---|
| 1 | 11:23 / 11:38 | 11:23 / 11:37 | 945 | 745 (−21 %) | 2.29 | 1.97 (−14 %) |
| 2 | 10:59 / 11:11 | 10:59 / 11:12 | 960 | 687 (−28 %) | 2.34 | 1.87 (−20 %) |
| 3 | 11:15 / 11:24 | 11:16 / 11:26 | 943 | 764 (−19 %) | 2.40 | 1.96 (−18 %) |

- Onset barely moves.
- Rain and condensation fall: with no sea, ground evaporation is 596–599 against 786–790 kt.
- Books exact every step in every run.

TBD: the reference at rest; the full table (§4).

## 2. The statistical cloud scheme

**Sources, checked** (a subagent searched them; the AMS and Wiley full texts were not reachable, so the evidence is abstracts, Crossref, and open secondary texts that quote the formulas). Used:
- **Sommeria & Deardorff (1977)**, *J. Atmos. Sci.* 34, 344–355: the idea. A grid cell condenses the mean over a sub-grid distribution of the saturation deficit, and so holds partial cloud.
- **Smith (1990)**, *Q. J. R. Meteorol. Soc.* 116, 435–460: the triangular distribution, and the deficit's linear form s = a_L(q_t − q_s(T_L)). Seen through Rotstayn (1997) and Wood & Field (2000).
- **Sundqvist, Berge & Kristjánsson (1989)**, *Mon. Wea. Rev.* 117, 1641–1657: the RH cover for item 3. Tompkins (2005, ECMWF lecture notes) shows it is the cover of a uniform distribution of half-width (1 − RH_c)q_s.

Checked but not used: Mellor (1977, Gaussian), Tompkins (2002, a prognostic beta distribution) and Bechtold et al. (1995, Gaussian blended with a skewed distribution).

**How it works** (`moist3d::SgsCloud`, `--cloud-pdf`):
- The saturation adjustment's own variable is s = (q_v − q_s(T)) + γ q_c, with γ = 1 + L²q_s/(c_p R_v T²), the adjustment's linearisation. All-or-nothing cloud is max(s, 0)/γ.
- The scheme sets q_c = E[max(s, 0)]/γ over a uniform or symmetric triangular distribution of half-width b = q_s·b‰(z/z_i).
- Closed forms, x = s̄/b:
  - uniform: b(1 + x)²/4 for |x| < 1;
  - triangular: b(1 + x)³/6 for −1 < x ≤ 0, and s̄ + b(1 − x)³/6 for 0 < x < 1.
- z is the cell's middle above the column's ground. z_i is the previous step's base of the lowest cell whose θ_v exceeds the lowest air's by 500 mK.
- Integer, with one move of mass at constant energy per cell. Books exact; width 0 gives the old adjustment bit for bit.
- Tests: `tests/sgs_cloud.rs` (4).

**The fit** (`scripts/fit_sgs.py`, `wo14/fit_sgs.md`):
- Done once, on the at-rest reference's dumps (`shower --dump-s`, every 5 min from 11:00 to 11:30; the reference's first cloud is 11:18 and first rain 11:35).
- The spread of s across each 409.6 m cell's 16 columns, level by level, over the cell's q_s, binned by z/z_i (0.1 bins). Bins with under 100 cells are filled by interpolation.
- z_i is 0.93 km median in the reference, and the same in the scheme's own value at 11:30.
- σ/q_s: 3–5 ‰ in the mixed layer, 9–14 ‰ at 0.6–1.0 z_i, near 0 above 2.5 z_i.
- Uniform half-widths, ‰ of q_s: `5,6,5,6,8,9,15,17,20,24,16,9,9,8,3,7,7,4,4,4,3,2,2,2,1,1,1,0,1,0`.

**Result** (3 seeds, at rest, against the default at rest):

| | condensed Mt | rain landed kt | first cloud / rain |
|---|---|---|---|
| default | 1.87–1.97 | 687–764 | 10:59–11:23 / 11:12–11:37 |
| uniform, fitted | 1.84–1.90 | 704–741 | 10:59–11:23 / 11:12–11:37 |
| triangular, fitted | 1.81–2.01 | 680–769 | the same |
| uniform, σ over all 64 sub-cells (26–40 ‰) | 1.79–1.92 | 670–734 | about the same |
| uniform, constant 30 / 60 / 120 ‰ (seed 1) | 1.80 / 1.80 / 1.52 | 695 / 661 / 524 | |

- **No effect within the seeds' spread.** Onsets are unchanged. Condensed mass and rain lie inside the default's own seed range. Wider constant widths only cut condensation: at 120 ‰ the extra cloud shades the ground (net radiation 373 → 316 W/m², seed 1), and the ground evaporates less.
- **Why** (`scripts/cloud_sizes.py`, `wo14/cloud_sizes_1100.md`; the fit's 7 dumps):
  - Every cloud the reference makes from 11:15 to 11:30 is narrower than one 409.6 m cell (equal-area width under 0.41 km at every level).
  - Averaged into 409.6 m blocks, none of that cloud water survives as grid-scale cloud (0 %).
  - The 409.6 m blocks holding reference cloud are on average 49 ‰ below saturation (median; p10–p90 29–71 ‰). Their spread across 16 columns is 21 ‰ (9–27 ‰), and the cloud fills 3.1 % of the block (1.6–8.9 %).
  - So the cloud sits about 2.7 spreads into the moist tail. The fitted half-width there is 15–24 ‰: the fit is the rms over every block, mostly clear ones, and cloudy blocks spread about twice as much. A symmetric distribution of that width never reaches a 49 ‰ deficit.
  - The distribution that holds the reference's first clouds is skewed: a few narrow moist plumes in a drier block. A symmetric one centred on the block mean can't carry it, at any width that doesn't also cloud the clear blocks.
- **As the manager ruled, the width is not tuned past the fit to chase rain.** A valid outcome: the fitted scheme has no effect.
- **Cost:** the moisture phase goes from 185–189 to 204–206 ns per cell-step. That is +18 ns of 829–874 ns per cell-step, about +2 %, under the +5 % limit. Whole-run costs on this shared machine vary by more than that (0.39–0.43 µs/km²/tick for the same run).

⟨GATE: gate13 against the at-rest reference, §4⟩

## 2b. The gradient closure (built at the manager's request, 9 Dec)

After §5's diagnosis, the manager asked for the proposed lever, inside WO14, to the same gate.

**How it works** (`moist3d::SgsCloud::gradient`, `--cloud-grad C`):
- The same scheme and closed forms as §2, uniform, with half-width √3·σ. Instead of the height table, σ = c·Δ·|∇s̄|: Sommeria & Deardorff's (1977) closure on the grid's own gradients.
- Δ·|∇s̄| comes from each cell's neighbours. It uses centred differences of s (ppb) in x, y and z, halved, and one-sided where a neighbour is an edge or solid. It reads last step's s, stored as each cell is adjusted (the same one-step lag as z_i), so it needs no second saturation pass.
- Integer, fixed order, books exact. c = 0 is the all-or-nothing adjustment bit for bit.
- Tests in `tests/sgs_cloud.rs`:
  - the neighbour arithmetic on a set field;
  - c = 0 identical to the plain adjustment;
  - no cloud in a uniform 97 % box, which has almost no gradient;
  - sub-grid cloud under a dry layer, where the plain adjustment makes none, with exact books and identical reruns;
  - a raining bubble with exact books.

**The fit** (`scripts/width_predictors.py`, `wo14/width_fit_c.md`):
- c through the origin on the reference's pre-rain dumps (11:00–11:30, all blocks): **0.287**, the same (0.286–0.287) in each of the 7 dumps.
- Check only, not fitted: 0.30–0.36 at 12:00–14:00, up to 25 % higher in the storm hours.

**Result** (`--cloud-grad 287`, 3 seeds, at rest; `wo14/grad/`):

| seed | condensed Mt, default → closure | rain landed kt | first cloud / rain |
|---|---|---|---|
| 1 | 1.97 → 1.94 | 745 → 740 | 11:23 / 11:37 → 11:21 / 11:33 |
| 2 | 1.87 → 1.96 | 687 → 808 | 10:59 / 11:12 → 10:59 / 11:11 |
| 3 | 1.96 → 1.95 | 764 → 830 | 11:16 / 11:26 → 11:02 / 11:25 |

- Condensed mass stays at 1.94–1.96 Mt, inside the default's own seed range. Cloud re-evaporates less (418–445 kt against 538 kt for seed 1's default), and seeds 2 and 3 rain 9–18 % more. ⟨gate against the reference: §4⟩
- Cost: the moisture phase goes from 182–195 to 231–253 ns per cell-step on this shared machine. That is +45–60 ns of 870–980 ns per cell-step, about +5–6 %, at or just over the +5 % limit. Not optimised: the gradient could be skipped where the deficit is far beyond any width.
- c is not tuned past the fit.

**What limits it** (`scripts/grad_compare.py`; `wo14/grad_compare.md`, `wo14/closure_recovery.md`):
- **The closure's own ceiling is small.** Applied to the reference's own 409.6 m block means, so with perfect inputs, it raises the cloud water a 409.6 m grid holds below 3 km from 44 % to 49 %, 68 → 73, 55 → 61, 65 → 70 and 70 → 75 % of the reference's actual (12:00–14:00). At 11:15–11:30 it recovers none: those first clouds are the 2.7σ moist tail (§2), which a symmetric distribution of this width doesn't reach.
- **The default's gradients are smaller, but that is the lesser limit.**
  - In the cloud layer (1.1–1.9 km), the median Δ·|∇s̄| on the default's grid is 15–35 ‰ against 20–44 ‰ in the reference's blocks, 25–35 % lower in most dumps from 12:30.
  - Its top tenth at 12:30 is half the reference's (36–42 against 65–89 ‰). So the closure reaches saturation in 3.8–8.2 % of the default's cells against 6.7–12.5 % of the reference's blocks.
  - Even with the reference's gradients, it would add 5–6 points.
- **The larger miss is resolved.** 44–70 % of the reference's cloud water below 3 km is grid-scale for a 409.6 m grid (12:00–14:00). Yet at 12:30 the default saturates about a third as many cells as the reference's blocks (1.8–2.4 % against 5.1–6.4 %, §5), from the same mean state. A sub-grid width can't make that up. The lever after this one acts on the resolved moist columns: why the 409.6 m updrafts don't moisten and saturate as many cells as the reference's merging cumulus do (WO13's `conv3d` note on detrainment at cloud base is one candidate).

## 3. Display cloud fraction

`src/cloudfrac.rs`: `cloud_cover_permille(qv, qc, qs, rhc, qc_full)`.
- Sundqvist et al. (1989), RH_c 950 ‰. Integer, self-contained, with its own test.
- `wx13::cover_rh` (the run reports) now calls it, so reported cover is what the renderer will show.
- Handed to the coding session through the manager for fv-render's atmosphere layer. fv-render has no weather drawing yet.
- Display only: nothing in the model reads it.

## 4. The table

⟨table14 output⟩

## 5. The reference at rest, and what limits 409.6 m

**Three starts, the same run.** The reference (`shower --dx 102400 --n 160 --mix --ground --water-rest`) was stopped twice by the machine: a worker restart at 20:40 UTC (simulated 11:36) and a container restart at about 23:20 UTC (simulated 13:30).
- The second start (20:41) reproduced the first bit for bit: first cloud 11:18, first rain on the ground 11:35, and every record the first run saved, identical but the command line (the first also had `--dump-s`).
- The third start (23:25) adds `--dump-at` (saturation dumps at 12:00–15:00 for §5). Dumps only read the state: the 409.6 m default with the same dumps is identical to the run without them in every record but the cost.
- ⟨third start against the second, to 13:30⟩

**The condensation gap at rest.** ⟨final condensed Mt, reference against the default's 1.87–1.97⟩
- Up to 13:30, from the stopped second start: cloud + precipitation aloft + landed is 2.41 mm in the reference against 1.83–2.06 mm (mean 1.94) in the default, +24 %; landed alone 1.27 against 0.68–0.82 mm, +69 %.
- So the gap does not close at rest. The painted sea was not most of WO13's gap.

**What limits 409.6 m.** Saturation dumps from the reference at 12:00–14:00, set against the 409.6 m default (seed 1) with dumps at the same minutes. Scripts `compare_gap.py`, `cloud_sizes.py`, `width_predictors.py`; data `wo14/compare_gap.md`, `wo14/cloud_sizes_1200.md`, `wo14/width_predictors.md`. The reference is averaged into 4 × 4 × 4 blocks, which are exactly the default's cells.
- **The mean state matches; the spread doesn't.**
  - At 1.1–1.9 km, where the cloud is, the median saturation deficit of the reference's blocks and the default's cells agree within 0–26 ‰ at every dump (e.g. 12:30, 1.14–1.37 km: 76 / 76 ‰).
  - The spread between columns is larger in the reference from 12:30 on: 38–86 against 26–74 ‰.
  - So more of the reference's 409.6 m blocks are saturated (12:30: 5.1–6.4 % against 1.8–2.4 %), and they hold 1.0–3.1× the default's cloud water (1.1–1.9 km, every dump; 1.7–2.8× at 12:30 and 13:30).
- **Most of the reference's cloud is wide enough for 409.6 m, after the first hour.**
  - 11:15–11:30: all of it is narrower than one 409.6 m cell, and none is grid-scale.
  - From 12:00: 48 %, then 70–76 % of its cloud water lies in blocks whose mean is saturated. Most clouds are 0.8–1.6 km or wider.
  - The rest, 24–30 % from 12:30 on, is sub-grid: cloud in blocks whose mean is unsaturated. That is about the size of the condensation gap.
- **The sub-grid spread where cloud is, is large and depends on the local field, not on height.**
  - In blocks holding cloud, s spreads 76 ‰ of q_s over 64 cells (median; p10–p90 29–187 ‰). The fitted width was 9–14 ‰ rms over all blocks.
  - The skew is mild: median 0.30 (p10–p90 −0.51 to 1.75); 0.62 in the first hour.
  - Which predictor a 409.6 m model could use, fitted over 9 dumps (34 409 blocks each):
    - Height alone, the fitted scheme's form: R² 0.43 over all blocks, 0.02 in cloudy ones.
    - The local gradient of the block-mean field, Δ·|∇s̄|/q̄_s: R² 0.68 over all, 0.58 in cloudy blocks. The slope is steady: 0.27–0.35 at every dump from 11:15 to 14:00.

**The next lever (proposed, not built): a gradient-closed width.** Keep `SgsCloud` and its closed forms. Replace the height table with σ = c·Δ·|∇s̄| from the cell's own neighbours, fitted once (c ≈ 0.3, uniform half-width √3σ). This is Sommeria & Deardorff's (1977) original closure on the grid's own gradients.
- Why this lever and not the other two:
  - Not a skewed or bimodal PDF: the skew is mild (median 0.30), so that is a second-order fix.
  - Not a wider height table: height explains 2 % of the spread in cloudy blocks.
  - The gradient explains 58 % there, and gives a width that is large at cloud edges and updrafts and small in quiet air. That is what a single table can't do: the 120 ‰ constant width shaded the clear sky and cut rain.
- Cost: one centred difference in three directions per cell, about the same as the scheme now (+2 %).
- Risks:
  - The default's own spread between columns is 11–32 % smaller than the reference's at 13:30–14:00 (1.1–1.9 km), so its gradients and widths will be smaller. The gate will tell.
  - The cloud it adds heats where the reference's sub-grid cumulus would. Whether that grows the resolved updrafts (the 1.0–3.1× cloud water) is not tested.
