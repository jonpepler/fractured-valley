# Work order 13: a same-area reference and a stochastic trigger at 409.6 m (8 Dec 2026)

WO10 (`results/weather-wo10.md`) left the 409.6 m shower with these gaps:
1. its 102.4 m reference covered only the 6.5 km corner of the 16 km domain, without the lake;
2. about 3 storm cores per 100 km² against the reference's 24, each too strong;
3. plumes and mixing at 409.6 m to be chosen again;
4. a thin, uniform cloud layer the plumes leave at cloud base.

**Recommended 409.6 m default:**

    shower --ground --trig --theat 5000 --tvap 5000 --tlen 1600

That is the ground, plus the seeded stochastic trigger: a 1.6 km lattice, a 10 min window, heat and vapour amplitude 5 000 ‰. Plumes and sub-grid mixing are off.

**The lead accepted it as decision 17.10 (provisional; the owner may overrule).** `shower` at 409.6 m now runs it with no flags: the ground and the trigger are on, and `--no-ground` / `--no-trig` turn them off. A plain run reproduces `runs/A5000_L1600_s1.txt` exactly. 17.2's moist convective adjustment is superseded at 409.6 m only. At 1.6 km and coarser it stands, and the plumes stay behind `--conv` as that closure.

Against the same-area 102.4 m reference, over 3 seeds:

| | default | reference |
|---|---|---|
| first rain | 11:11–11:38 | 11:31 |
| rain | 3.51–3.57 mm | 4.16 mm |
| rain spread (FSS 1 mm) | 0.88–0.90 (no trigger: 0.91) | |
| cores on the common grid, per 100 km² | 3.7 | 4.6 |
| cloud-base layer | none | |
| cost, µs per km² per tick | 0.43 (WO9: 0.40) | |

New code (`spikes/water`):
- `src/trig3d.rs`: the stochastic trigger (item 2);
- `src/wx13.rs`: the measures, the summary file a run saves (`shower --save`), and a display-only sub-grid cloud fraction (item 4);
- `src/bin/gate13.rs`: compares summaries against the reference;
- `src/conv3d.rs`: `mult` (the trigger's plume multiplier), plus `below_base` and `spread_mm` (item 4 trials). All are off by default.
- `src/moist3d.rs`: `qc0`, Kessler's threshold as a field (default 0.5 g/kg, unchanged), and `sgs_width`, a sub-grid autoconversion (default off; with it off a run is bit-identical, `g_chk13`);
- `src/shower.rs`: the trigger after the surface fluxes, and each column's fluxes kept;
- `src/bin/shower.rs`: the 17.10 defaults at 409.6 m (`--no-ground`, `--no-trig`), `--save`, `--trig …` (including `--tbilinear`), `--below-base`, `--spread`, `--qc0`, `--sgs`, and `--water-rest`;
- `scripts/stack_frames.py`: the video;
- tests: `tests/trig3d.rs` (5), and one more in `tests/conv3d.rs`.

The water code (surface flow, pools, `subgrid`, ground water, `ice`, `soil`) is untouched and called through its public functions. Every per-tick phase is integer only; floating point appears only in reports and set-up.

Every run below checked its books at every step and would have stopped on a gap. Each run's `.done` line says "books exact every step". The books are:
- air mass;
- air energy with work;
- water across air and ground;
- ground enthalpy;
- landed equals what left the air.

Nothing went negative.

**Water.**
- Every run here, and the reference, starts from the **painted** global water level (`terrain::sample_painted`, now `shower`'s default), as before WO12's 8c5630b.
- Pulling 8c5630b left the 409.6 m baseline's rain, cloud and onset records identical (`extras.md`, "Checks").
- On the generator's water at rest (`--water-rest`), the no-trigger run changes as follows (`g_rest`), with cores 3.9 against 3.7 per 100 km² (strong cores the same, 1.7):
  - first cloud 9 min earlier;
  - first rain 8 min later;
  - 3.01 mm instead of 3.47 (−13 %).
- **The weather gates should be rerun on water at rest.** Expect a shift of about that size.

**Review.** An independent review of the first draft found three method problems, now fixed:
- **The trigger field.** With bilinear weights, the trigger's net forcing vanished inside each lattice cell and sat on the lattice's lines. It now uses smoothstep weights. `--tbilinear` keeps the old field for comparison.
- **Core height.** Cores were counted at 3.36 km at 409.6 m but 3.05 km in the reference. Both are now at the face nearest 3 km: 2.94 km and 3.05 km.
- **Onset grid.** Onset is measured on each run's own grid. This is now stated (§1).

It also corrected many figures and labels. All 409.6 m runs were rerun after the fixes, and every number below is from the reruns. A second independent review then checked every figure here against `results/wo13/`; its corrections (nine wording and figure errors, no method problems) are in.

**Machine.** The 4-core cloud VM. Sweep runs went three or four at a time, so their costs (the last column of `wo13/scores.md`) are not comparable. Costs quoted in the text come from runs alone on the machine (`wo13/quiet/`). Totals, timings and books are exact and reproducible.

**Files.** Everything quoted is in `results/wo13/`:
- `scores.md`: every setting × measure, aggregated over seeds;
- `gate.md`: `gate13`'s full table, every run and every column;
- `extras.md`: checks, updraft distributions, rain per hour and cloud profiles;
- `runs/*.txt.gz` and `quiet/*.txt.gz`: every run's summary, with its command as the `args` line. Use `gunzip -k`, then `gate13 ref102_16km.txt runs/….txt --md`.
- `runs/*.done` and `quiet/*.done`: each run's books line, cost and trigger cost;
- `ref102_16km.txt.gz` and `ref102_16km.log`: the reference.

## 1. The same-area 102.4 m reference

    shower --dx 102400 --n 160 --mix --ground --every 15 --save ref102_16km.txt --frames ref_frames

The run covers:
- the whole 16.4 km domain with the lake, 160² columns × 96 levels;
- the ground and mixing, on painted water;
- 10:00–16:00, in 7 756 steps (mean 2.8 s);
- 5.4 h of wall time on one thread, with books exact every step.

It cost 998 ns per cell-step, which is **164 µs per km² per 50 ms tick**. 409.6 m costs 0.41–0.57.

Unless marked, measures are on the 409.6 m grid: `gate13` sums the reference's rain and averages its w and cloud water onto 4×4 blocks.

| measure | reference |
|---|---|
| first cloud / first rain (own grid) | 11:10 / 11:31 |
| mean rain at 16:00 | 4.16 mm |
| max / median / p90 | 21.6 / 2.67 / 10.5 mm (own grid: 23.6 / 2.54) |
| area ≥ 1 / 5 / 10 mm | 66 / 36 / 12 % |
| cores at the face nearest 3 km (3.05 km), own grid | 14.7 per 100 km² (w > 5 m/s: 2.5) |
| cores on the 409.6 m grid | **4.6 per 100 km² (w > 5: 0.9)** |
| core peak w p50 / p90 / max, from 11:00 | 1.7 / 7.0 / 16.8 m/s (own grid: 1.4 / 8.2 / 19.8) |
| low cloud, hourly 12:00–15:00 | at most 4–5 % per 102.4 m level and 8–11 % per 409.6 m block, in a layer from 1.1 km (12:00) or 0.8 km (15:00) up to about 2 km, with 1–3 % above it to about 3 km |

**Onset is on each run's own grid**, as `shower` records it:
- first cloud is q_c ≥ 0.1 g/kg in any cell;
- first rain is anything landing anywhere.

First rain is the same on either grid. First cloud comes earlier on a finer grid, because a 102.4 m cell saturates before its 409.6 m block's mean does. The reference's 11:10 is therefore early against a 409.6 m count.

**WO10's "3 against 24 cores" mostly came from counting at different resolutions.**
- A 102.4 m core 0.4 km across is one or two 409.6 m blocks.
- Counted on the same 409.6 m grid, the reference has 4.6 per 100 km² and plain 409.6 m (`g`) has 3.7.
- All comparisons below are on that common grid.

## 2. The stochastic trigger (`trig3d`)

**Prior art.** The design draws on the following; full references are in `src/trig3d.rs`.
- Kober & Craig 2016 (PSP): boundary-layer θ and q perturbations scaled by the surface fluxes, on a correlation length of a few grid lengths, renewed every eddy turnover (10 min).
- Hirt et al. 2019 (PSP2): time-correlated, zero-mean fields.
- Clark et al. 2021: the Met Office's 1.5 km model.
- Plant & Craig 2008: the number of clouds in a box is random, so a grid-mean trigger is too uniform.
- Bright & Mullen 2002: a stochastic Kain–Fritsch trigger.

**What it does.**
- **The field.** A field η(x, y, t) in ±1000 ‰ is hashed (SplitMix64) from the world seed, a lattice node in world coordinates, and a 10 min window. It is interpolated between nodes with smoothstep weights and linearly between windows.
  - It depends only on world position, time and seed: the same on every machine and for every observer, and the same at 409.6 m and 102.4 m.
  - Players never feed it.
- **The exchange.**
  - Across each face between columns, the lowest air exchanges heat α·(η_a − η_b)/4·H̄·A·dt and vapour α·(η_a − η_b)/4·Ē/L·A·dt. H̄ and Ē are the two columns' mean surface fluxes, and the vapour carries its energy at the base-state temperature.
  - Summed over a column's faces, the net is α·(η − η̄_neighbours)·H, a discrete Laplacian of η.
  - With smoothstep weights on a 1.6 km lattice at 409.6 m, that Laplacian's spread is 56 ‰ (rms; 99th percentile 164 ‰), against η's 430 ‰ (`extras.md`, last section, over 3 seeds × 6 windows).
  - So at α = 5 000 ‰ a column's heating varies by ±0.3 H (rms) and ±0.8 H at the 99th percentile.
  - With the first draft's bilinear weights, 59 % of columns had almost no net forcing (under 20 ‰), and the rest sat on the lattice's lines. With smoothstep, 35 % do. `tests/trig3d.rs` checks that the forcing is non-zero inside lattice cells, where bilinear weights leave it zero.
- **Exactness.**
  - The exchange is zero-sum between neighbours: each face moves one integer of energy and one of water from one cell to the other, so the books are exact by construction.
  - A face moves at most 1/16 of the donor's vapour, so a cell loses at most 1/4.
  - All faces are computed from one state and then applied, so nothing depends on order or threads.
  - It runs every 4th step, with the summed dt.

**Cost.** 0.9 ns per cell-step (`quiet/def.done`), against a target of under 2 ns.

**Tests** (`tests/trig3d.rs`):
- the field depends only on position, time and seed, is continuous, and matches between 409.6 m and 102.4 m;
- every book is exact, and reruns are bit-identical;
- a uniform field moves nothing, and a varying one makes the lowest air vary;
- the net forcing is spread through the lattice cells, where bilinear weights left about zero;
- the display cloud fraction (§4).

**Sweep.** Amplitude α (3 000–20 000 ‰, heat = vapour) × lattice length (0.8, 1.6, 2.4 km) × 3 seeds, at 409.6 m with the ground on. 13 of the combinations were run. "w p50" is the median peak w of cores at 2.94 km, every minute from 11:00, averaged over seeds.

| setting (`--theat = --tvap`, `--tlen`) | first cloud | first rain | mean mm (ref 4.16) | FSS 1 mm / 5 mm, 5 cells | cores all / w>5 (ref 4.6 / 0.9) | w p50 / p90 (ref 1.7 / 7.0) |
|---|---|---|---|---|---|---|
| no trigger (`g`) | 11:52 | 12:01 | 3.47 | 0.91 / 0.81 | 3.7 / 1.7 | 4.3 / 9.8 |
| 3 000, 0.8 km | 11:23–11:30 | 11:36–11:47 | 3.29–3.72 | 0.85–0.92 / 0.76–0.84 | 4.1 / 1.8 | 4.1 / 9.7 |
| 3 000, 1.6 km | 11:26–11:36 | 11:35–11:46 | 3.34–3.55 | 0.89–0.91 / 0.73–0.82 | 3.9 / 1.7 | 4.1 / 9.7 |
| 5 000, 0.8 km | 11:12–11:33 | 11:35–11:47 | 3.02–3.54 | 0.89–0.93 / 0.71–0.80 | 4.0 / 1.7 | 3.8 / 9.5 |
| **5 000, 1.6 km (default)** | **10:59–11:23** | **11:11–11:38** | **3.51–3.57** | **0.88–0.90 / 0.72–0.81** | **3.7 / 1.6** | **4.0 / 9.7** |
| 7 000, 1.6 km | 10:56–11:16 | 11:07–11:25 | 3.33–3.52 | 0.88–0.90 / 0.68–0.76 | 3.6 / 1.6 | 3.8 / 9.7 |
| 7 000, 2.4 km | 11:00–11:40 | 11:07–11:57 | 3.48–3.58 | 0.86–0.89 / 0.70–0.76 | 3.6 / 1.5 | 3.7 / 9.6 |
| 10 000, 0.8 km | 11:01–11:08 | 11:13–11:20 | 2.77–3.12 | 0.92–0.93 / 0.55–0.69 | 4.3 / 1.7 | 3.6 / 9.2 |
| 10 000, 1.6 km | 10:52–11:16 | 11:01–11:24 | 3.23–3.42 | 0.86–0.91 / 0.65–0.78 | 3.5 / 1.5 | 4.1 / 10.0 |
| 10 000, 2.4 km | 10:56–11:01 | 11:02–11:11 | 3.30–3.68 | 0.86–0.91 / 0.73–0.82 | 3.6 / 1.6 | 4.0 / 10.0 |
| 15 000, 1.6 km | 10:49–10:54 | 10:56–11:03 | 2.77–3.48 | 0.88–0.92 / 0.51–0.78 | 3.7 / 1.5 | 3.7 / 9.7 |
| 15 000, 2.4 km | 10:53–10:56 | 10:58–11:06 | 3.28–3.69 | 0.82–0.90 / 0.62–0.81 | 3.3 / 1.4 | 3.7 / 10.1 |
| 20 000, 0.8 km | 10:50–10:52 | 10:59–11:14 | 1.95–2.00 | 0.87–0.89 / 0.19–0.24 | 4.4 / 1.6 | 3.4 / 9.0 |
| 20 000, 1.6 km | 10:47–10:52 | 10:52–11:00 | 2.70–3.11 | 0.87–0.92 / 0.51–0.68 | 3.6 / 1.4 | 3.4 / 9.7 |
| 10 000, 1.6 km, bilinear (first draft's default) | 11:06–11:28 | 11:19–11:43 | 3.45–3.62 | 0.87–0.88 / 0.65–0.75 | 3.7 / 1.5 | 3.7 / 10.0 |

What the sweep shows:
- **Amplitude sets onset.** Mean first rain moves from 12:01 with no trigger, to about 11:40 at 3 000, about 11:15 at 10 000 and about 11:00 at 15 000–20 000.
- **Amplitude also costs rain, most at 0.8 km.** Against the no-trigger total:

  | lattice | 3 000–5 000 | 10 000 | 20 000 |
  |---|---|---|---|
  | 1.6 km | −4 to +3 % | −7 to −1 % | −22 to −10 % |
  | 0.8 km | | −20 to −10 % | −44 to −42 % |

  At 0.8 km (two columns) the trigger makes many small cells that rain less. The FSS at 5 mm falls with them: 0.19–0.24 at 20 000 / 0.8 km.
- **Seeds** spread first rain over 27 min at 5 000 / 1.6 km (11:11–11:38), and the total by ±1 %.

**The choice.** It was made on looks first: onset, then the rain pattern and total, then cores.
- 5 000 / 1.6 km has first rain that brackets the reference's 11:31.
  - It has the highest seed-mean total of any trigger setting (3.53 mm; 7 000 / 2.4 km has 3.52), 1–3 % above no trigger.
  - Its FSS is close to no trigger's: 0.88–0.90 against 0.91 at 1 mm, and 0.72–0.81 against 0.81 at 5 mm.
- 7 000 / 2.4 km also brackets 11:31, with the same total, but its seeds spread first rain over 50 min (11:07–11:57) instead of 27.
- The FSS at 1 mm discriminates weakly here. About 66 % of the domain is wet, so a field with no skill scores about 0.83. The 5 mm score is the more telling one.

The w perturbation (`--tw 1000`) changed nothing measurable: 10 000 / 1.6 km with and without it gives 3.25–3.67 against 3.23–3.42 mm, the same onset, and w p50 3.8 against 4.1. It is off in the default.

## 3. Plumes and mixing with the trigger

Same measures. The cost is µs per km² per 50 ms tick from runs alone on the machine; WO9's was 0.40.

| setting | first cloud / rain | mean mm | FSS 1 / 5 mm | cores all / w>5 | w p50 | low cloud, most-covered level (12–16 h mean) | cost |
|---|---|---|---|---|---|---|---|
| reference 102.4 m | 11:10 / 11:31 | 4.16 | 1 | 4.6 / 0.9 | 1.7 | 7 % at 1.17 km | 164 |
| no trigger (`g`) | 11:52 / 12:01 | 3.47 | 0.91 / 0.81 | 3.7 / 1.7 | 4.3 | 2 % | 0.41 |
| **default: trigger** | 10:59–11:23 / 11:11–11:38 | 3.51–3.57 | 0.88–0.90 / 0.72–0.81 | 3.7 / 1.6 | 4.0 | 2 % | **0.43** |
| trigger + plumes (`--conv`) | 10:59–11:00 / 11:11–11:13 | 3.09–3.42 | 0.86–0.91 / 0.64–0.81 | 3.6 / 1.4 | 3.6 | 8–10 % at 1.26 km | 0.46* |
| trigger + mixing (`--mix`) | 11:43–11:47 / 11:51–11:54 | 3.69–3.78 | 0.87–0.88 / 0.80–0.84 | 2.9 / 1.3 | 3.8 | 3 % | 0.51 |
| trigger + plumes + mixing | 11:00–11:03 / 11:12–11:19 | 3.42–3.71 | 0.83–0.89 / 0.82–0.86 | 2.4 / 0.9 | 3.3 | 14 % at 1.26 km | 0.54* |
| plumes, 4 start times 3.6 s apart | 11:00 / 11:15 | 3.56–3.61 | 0.85–0.86 / 0.73–0.74 | 3.2 / 1.4 | 3.9 | 9 % at 1.26 km | 0.45 |
| mixing | 12:01 / 12:10 | 3.79 | 0.89 / 0.79 | 2.9 / 1.3 | 4.2 | 3 % | 0.49* |
| plumes + mixing (WO10's accepted) | 11:02 / 11:24 | 3.57 | 0.87 / 0.72 | 2.0 / 0.7 | 3.0 | 13 % at 1.26 km | 0.57 |

The trigger rows are 3 seeds at the default trigger. \* Sweep runs, three at a time: not comparable.

- **Plumes.**
  - They start cloud at 10:59–11:03 in every combination. That is 52–59 min before the matching run without plumes and without the trigger, up to 44 min before the matching run with the trigger (up to 23 min without mixing, 43–44 with it), and 7–11 min before the reference.
  - They put a layer at 1.26 km (item 4) and lower the core count.
  - With the trigger, they lower the rain to 3.09–3.42 mm.
- **Mixing.**
  - It delays first rain by 9 min alone (no trigger), and by 14–43 min with the trigger (per seed). With the trigger, rain starts 20–23 min after the reference's.
  - It raises the total: 3.69–3.78 mm with the trigger, the closest to 4.16.
  - It cuts cores from 3.7 to 2.9.
  - It costs about 18 % (0.51 against 0.43).
- **Plumes and mixing together** restore onset and the total, but halve the cores (2.4, and 0.9 strong) and give the strongest layer (14 %).
- **Recommendation at 409.6 m: plumes off, mixing off, trigger on.**
  - Mixing is the alternative if total rain matters more than onset: −10 % rain against −15 %, but first rain 20 min late.
  - WO10 recommended plumes and mixing off before the trigger existed; this agrees.
  - Mixing stays on at 102.4 m, as in the reference.

## 4. The cloud layer at cloud base: an artefact, removed with its cause

Profiles by hour are in `extras.md`.

**The reference's low cloud** is at most 4–5 % per 102.4 m level, 12:00–15:00. Per 409.6 m block it is at most 8–11 %. The layer runs from 1.1 km (12:00) or 0.8 km (15:00) to about 2 km, with 1–3 % above it up to about 3 km; there is almost none at 16:00. Its levels are 4× thinner than 409.6 m's, so a per-level comparison favours the coarse runs by up to 4×.

**The plumes' layer is an artefact.**
- At 12:00, plumes put 24 % cover into the single level at 1.26 km (`c`). With mixing it is 34 % (`mc`), with 19 % in the level below. With the trigger it is 19 %.
- `conv3d` cuts a condensing plume at cloud base (σ ≥ 1 at 409.6 m) and detrains all of it into the level above. A real cumulus field spreads its tops over the cloud layer.

**Trials inside the plumes:**
- **`--below-base`** (detrain below cloud base only): cover falls to 1 % at 12:00, but onset goes back to 11:48 / 11:56. That overcorrects.
- **`--spread 600`** (a truncated plume rises 600 m above its base and detrains evenly over that range): the layer moves up to 1.50–1.77 km (11 % at 12:00). Rain starts at 10:35, before any cloud (10:56).
- **`--spread 1000`**: the layer moves to 2.07 km (17 % at 12:00), rain also starts at 10:35, and the total falls to 2.55 mm.
- Both spreads are rejected.
- **The trigger's plume multiplier** alone (`--tconv 2000` with no heat or vapour, `cx2_only`) leaves the layer (11 %, against plumes' 9 %). It is off in the default.

**Fix: remove the cause.** The default runs without plumes, so the layer is gone. What remains is 409.6 m's all-or-nothing cloud. The default's binary cover has these maxima at 12–16 h (on 409.6 m levels):

| | 12:00 | 13:00 | 14:00 | 15:00 | 16:00 |
|---|---|---|---|---|---|
| default, binary | 1 % | 4 % | 4 % | 4 % | 0 % |
| reference, 102.4 m cells | 4 % | 4 % | 5 % | 5 % | 1 % |

The first cumulus at 12:00 is what's missing. The video shows it too: at 14:00 the reference has many small cumulus over the lake, and 409.6 m has few.

**For the renderer: a sub-grid cloud fraction for display** (`wx13::cover_rh`; Sundqvist et al. 1989).
- C = 1 − √((1 − RH)/(1 − RH_c)) from total-water relative humidity, and 1 where the cell holds cloud.
- It is integer and only reads the air.
- Maxima per level at 12–16 h:

  | | 12:00 | 13:00 | 14:00 | 15:00 | 16:00 |
  |---|---|---|---|---|---|
  | RH_c 0.95 | 3 % | 5 % | 5 % | 6 % | 1 % |
  | RH_c 0.90 | 26 % | 9 % | 9 % | 9 % | 2 % |
  | reference, 102.4 m cells | 4 % | 4 % | 5 % | 5 % | 1 % |

- At 0.95, the levels with at least 2 % at 12:00 are 1.26–1.77 km, against the reference's 1.17–1.95 km at 102.4 m cells (2–4 %, plus 2 % at 2.8–2.9 km).
- At 0.95 it adds 1–2 points to the binary cover; at 0.90 it overshoots.
- **Proposed:** fv-render draws 409.6 m cloud with this fraction at RH_c 0.95. It costs nothing per tick and only applies when drawing. It is a proposal (not my code), and it gives more cover at the right heights, not the small, separate clouds the reference shows.

## 5. The gaps left, what limits each, and the fix

**Rain total: −16 to −14 % (3.51–3.57 against 4.16 mm).**

The trigger doesn't cause this: no trigger is −17 %. The deficit is all in the first two hours of storms (`extras.md`, rain per hour ending):

| | 13:00 | 14:00 | 15:00 | 16:00 |
|---|---|---|---|---|
| reference | 0.81 | 1.63 | 0.87 | 0.85 |
| no trigger | 0.19 | 1.33 | 1.02 | 0.93 |
| default, seeds 1–3 | 0.31–0.36 | 1.24–1.25 | 1.02–1.25 | 0.72–0.88 |

- After 14:00, 409.6 m rains about as hard as the reference.
- Ground evaporation by 16:00 matches: 2.90 mm in the reference, 2.94 with no trigger, 2.93 with the default (seed 1). The moisture supply is the same.

**Tested: does coarse cloud water turn into rain too late?** Kessler's threshold was lowered to 0.35, 0.25 and 0.15 g/kg (`--qc0`), as the sub-grid variance of cloud water suggests (Pincus & Klein 2000).
- First rain moved 3–6 min earlier with no trigger, and up to 8 min earlier with the trigger.
- **The total didn't rise:** 3.43–3.52 mm against 3.47 with no trigger, and 3.22–3.54 against 3.23–3.42 at 10 000 / 1.6 km.
- Ruled out.

**What limits it.** The reference's first hour of rain comes from many small, short-lived cells, 14.7 per 100 km² on its own grid. A 409.6 m column can't resolve cells under about 2 km. The trigger makes them start on time, but not small and many.

**Tested: rain from the cloudiest part of each cell** (`--sgs`, time-boxed to 1 h).
- Kessler's rate is averaged over a uniform sub-grid distribution of total water about the cell mean (Smith 1990; the in-cloud water of Pincus & Klein 2000 and Morrison & Gettelman 2008). Its half-width is 5, 10 or 20 % of q_s.
- Integer; only the rate changes, capped by q_c as before, so the books are exact.
- **Result, against the default (3 seeds):**

  | half-width | first cloud | first rain | mean mm | FSS 1 / 5 mm |
  |---|---|---|---|---|
  | off (default) | 10:59–11:23 | 11:11–11:38 | 3.51–3.57 | 0.88–0.90 / 0.72–0.81 |
  | 5 % | 10:59–11:24 | 10:57–11:18 | 3.46–3.68 | 0.87–0.89 / 0.68–0.76 |
  | 10 % | 11:00–11:28 | 10:57–11:17 | 3.33–3.49 | 0.87–0.89 / 0.68–0.79 |
  | 20 % | 11:04–11:29 | 10:57–11:17 | 3.31–3.59 | 0.89–0.91 / 0.68–0.80 |

  With no trigger, the total goes from 3.47 to 3.47 / 3.57 / 3.68 mm.
- **It fails the gate.**
  - The total doesn't rise with the trigger.
  - First rain comes before first cloud: drizzle from cells whose mean is not cloudy.
  - FSS at 5 mm falls by up to 0.05.
  - Off by default.
- **What limits it is condensation, not conversion** (`extras.md`, water budget by 16:00).
  - At 20 %, autoconversion doubles (82 → 172 kt), but rain landed doesn't change (945 → 936 kt).
  - The 409.6 m runs condense 27–30 % less water than the reference: 2 288–2 401 kt against 3 220. They already turn more of it into rain: 39–42 % lands, against 35 %.
  - So the gap is too little resolved ascent through cloud base in the first hours. That is the same missing population of small cumulus that §4 sees in cloud cover and the updraft median sees below.

**Next step, proposed: a statistical (partial) cloud scheme in the saturation adjustment.** For the lead to schedule; not built.
- **What.**
  - Condense in each cell the mean over a sub-grid distribution of the saturation deficit s = q_t − q_s(T), instead of the cell mean's excess alone. That is Sommeria & Deardorff 1977, Mellor 1977, Smith 1990 and Tompkins 2002, as in most kilometre-scale models.
  - A 409.6 m cell near saturation then holds the cloud its sub-grid cumulus would, heats where they would, and drives the resolved ascent and condensation the grid now misses.
  - Unlike `--sgs` above (which changed only the rain rate), this changes condensation itself.
  - It reuses `wx13::cover_rh`'s cloud fraction for the display, so drawn cloud and model cloud agree.
- **Form.**
  - A triangular or uniform PDF of s with half-width b(z): q_c = E[max(s, 0)] in closed form, integer, with no square root on the uniform form.
  - It is a transfer q_v ↔ q_c at constant e, as now, so the books stay exact and nothing goes negative.
- **What it is fitted from.** Once, never to a storm:
  - the reference's 102.4 m field gives the variance of s across the 16 columns × 4 levels of each 409.6 m cell;
  - averaged over the domain in the cumulus hour before the first rain (11:00–11:30), as a profile b(z/z_i) in boundary-layer depths;
  - it is one profile for every column and time, from the boundary layer's own variability, like Bechtold et al. 1995's.
  - It needs one more record in `shower --save` and a 2 h 102.4 m run (about 2 h of wall time).
- **Cost.** A few integer operations in a loop that already runs per cell: about +5–10 ns per cell-step on 870, so about +1 % (≈0.43 → 0.44 µs per km² per tick).
- **Size, expected and untested.** The gap is 0.93 Mt of condensation (27–30 %), concentrated in 12–14 h. Gate it on condensed mass within 10 % of 3.22 Mt, rain against 4.16 mm, first cloud and rain, FSS, and low-cloud cover against the reference's 4–5 % per level at 12:00.

**Median updraft: 3.8–4.3 against 1.7 m/s.**

The evidence (`extras.md`, core peak w from 11:00):

| | w p50 | p90 | max | cores |
|---|---|---|---|---|
| reference, single 102.4 m columns | 1.4 | 8.2 | 19.8 | 0.48 km across |
| reference, 409.6 m block means | 1.7 | 7.0 | 16.8 | 0.80 km |
| no trigger | 4.3 | 9.8 | 14.7 | 0.65 km |
| default, seeds 1–3 | 3.8–4.3 | 9.7–9.8 | 14.5–15.7 | 0.63 km (seed 1) |

Median by trigger amplitude at 1.6 km, from the sweep:

| amplitude | none | 3 000 | 5 000 | 7 000 | 10 000 | 15 000 | 20 000 |
|---|---|---|---|---|---|---|---|
| w p50 | 4.3 | 4.1 | 4.0 | 3.8 | 4.1 | 3.7 | 3.4 |

- **The strong cores are close.**
  - p90 is 9.7 against 7.0 on the common grid, and 8.2 on the reference's own grid.
  - The maximum is 14.5–15.7 against 16.8.
- **The median gap is the grid, not the trigger's heating.**
  - The reference's own-grid median is 1.4 m/s: most of its cores are weak. Its cores average 0.48 km across (equivalent diameter, own grid; 0.80 km on the 409.6 m grid; `extras.md`), at the limit of what a 409.6 m column can show.
  - 409.6 m can't resolve them, so its cores are only the stronger, wider ones.
  - The trigger lowers the median a little rather than raising it: 4.3 with none, 3.8–4.3 at 5 000, and 3.4 at 20 000.
  - Plumes and mixing lower it to 3.0 by moving the thermals' work into sub-grid transport.
- **Fix.** None is needed for looks: the weak thermals are invisible, and cloud and rain are what show. If a measure must match, use the resolved upward mass flux rather than the core-peak median. That needs a `gate13` column, which isn't built yet.
- **The real excess is strong cores:** w > 5 m/s at 1.6 against 0.9 per 100 km². That is 0.7 per 100 km², about 1.9 cores across the 268 km² domain.

## 6. Video

`fractured-valley-store/videos/weather/shower_trig_compare_frames.mp4`:
- top: the default at 409.6 m, seed 1;
- bottom: the reference over the same area;
- 10:00–16:00, every 2 min.

    shower --ground --trig --theat 5000 --tvap 5000 --tlen 1600 --frames frames_def5
    shower --dx 102400 --n 160 --mix --ground --every 15 --frames ref_frames
    python3 scripts/stack_frames.py shower_trig_compare_frames.mp4 10 "409.6 m: …" frames_def5 "102.4 m reference: …" ref_frames
