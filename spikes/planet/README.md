# spikes/planet: a whole-planet weather level (WO17)

A spike for decision 20 (a finite world that wraps). It's a 64 × 64 torus of ~105 km cells. Latitude repeats twice along y: equator, north pole, equator, south pole. Sunlight has seasons, and the Coriolis parameter is `f0·sin(2πy/L)`. The model is integer-only per tick, and the CPU (any thread count) and the GPU (WGSL) give the same bits.

Standalone crate with its own workspace, like `spikes/drainage`. Land comes from `drainage::plan::land_field`, the global plan's field, thresholded at 35 % land.

## What's in a tick

Four gather passes. Each is a pure function of the previous buffers, so the split across threads or GPU invocations can't change the result:

1. `diag`: cell temperatures.
2. `u_pass`, then 3. `v_pass`: momentum on a C-grid, forward–backward. The pieces:
   - the two-level σ pressure gradient;
   - Coriolis (u first, then v from the new u);
   - upwind advection and a little viscosity;
   - drag on the lower layer;
   - momentum mixing between the layers, strongest in the deep tropics.
4. `cell`, which does, in order:
   - transport of mass, heat and vapour;
   - the vertical exchange that keeps the layers at half the column's mass each;
   - ocean heat transport and river routing;
   - sunlight and grey two-layer infrared;
   - sensible heat, evaporation, condensation and convection;
   - rain into soil, rivers or sea;
   - the kinetic-energy debit.

Units are i64: mPa, µm/s, J/m², mK, and 2 mg/m² of water (so the latent heat of a unit is exactly 5 J).

## Books

- `Planet::energy()` counts surface heat, both layers' heat, latent heat in vapour, and kinetic energy.
- Each tick it changes by exactly `Σ sunlight absorbed − Σ infrared to space`; those are the only open terms, logged as `sun_total` and `olr_total`.
- Heat turned into kinetic energy is internal, logged as `ke_total`.
- Water (vapour, soil, rivers, sea) and air mass are exact, with no open terms.

## Commands

```
cargo test --release                                       # all but the GPU test
VK_ICD_FILENAMES=/usr/share/vulkan/icd.d/lvp_icd.json \
  cargo test --release --test gpu_equal                    # needs mesa-vulkan-drivers
cargo run --release --bin run -- 1095 out/                 # 3 years, books checked daily, frames for year 3
cargo run --release --example cost                         # one-core cost per simulated day
python3 render.py out/ renders/                            # video + zonal-mean chart (numpy, matplotlib, ffmpeg)
```

The tests:
- `books`: every tick of a year.
- `threads`: 1, 2 and 4 threads.
- `gpu_equal`: a spun-up state, and a stress state that reaches the flux limiter and the clamps.
- `rest`: a hydrostatic rest state over the real terrain stays at rest.

The write-up, renders and Earth comparison are in the private store: `research/planet-2026-12-13/`.
