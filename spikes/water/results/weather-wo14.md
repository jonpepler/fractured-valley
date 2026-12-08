# Work order 14: the weather on water at rest, and a statistical cloud scheme (8 Dec 2026)

WO13 (`results/weather-wo13.md`) left three gaps:
1. every weather run and the 102.4 m reference started from the painted water;
2. 409.6 m rain was 14–16 % short, because it condensed 27–30 % less;
3. the display cloud fraction was not yet in the renderer.

**State: DRAFT.** Waiting for the restarted 102.4 m reference on water at rest. Every 409.6 m number below is final.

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

TBD: the gate against the reference.

## 3. Display cloud fraction

`src/cloudfrac.rs`: `cloud_cover_permille(qv, qc, qs, rhc, qc_full)`.
- Sundqvist et al. (1989), RH_c 950 ‰. Integer, self-contained, with its own test.
- `wx13::cover_rh` (the run reports) now calls it, so reported cover is what the renderer will show.
- Handed to the coding session through the manager for fv-render's atmosphere layer. fv-render has no weather drawing yet.
- Display only: nothing in the model reads it.
