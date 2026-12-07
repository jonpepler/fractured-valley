# spikes/water

Surface water as an integer, exactly-booked shallow-water layer, at several resolutions over fv-core's generated terrain. A standalone crate: it reads `fv-core` (the generator) and changes nothing in it.

- `src/lib.rs`: the surface layer.
  - Water mass per column (µg) is the only booked quantity. The level is derived from the column's stage–volume curve (sub-grid ground heights).
  - Each face carries a velocity, in the velocity form of the shallow-water equations (Stelling & Duinmeijer 2003): gravity, Manning friction and momentum-conservative advection.
  - Mass moves as one integer per face per step, with a per-column outflow limiter, so the books are exact and nothing goes negative, whatever the thread count.
  - Water below the ground's spill height can be held as dead storage, so generated lakes start at rest.
- `src/layers.rs`: layered columns at 10 cm (rooms, upper floors, caves).
- `src/soil.rs`: bucket stores: Green–Ampt infiltration, soil water, groundwater (Darcy and seepage).
- `src/ice.rs`: snow and ice by enthalpy; flowing water carries its heat.
- `src/atmos.rs`: a moist x–z slice where cloud and rain emerge from conservation laws (for brief 17).
- `src/press3d.rs`, `src/air3d.rs`: work order 7's pressure solve for brief 17's coarse air levels (integer SOR, line SOR, multigrid with z-line smoothing, MG-preconditioned CG) and the minimal buoyant anelastic air that drives it, books exact.
- `src/levels.rs`: two levels with Berger–Colella refluxing.
- `src/terrain.rs`: samples `fv_core::gen` ground and its river and lakes; fills hollows to spill height (Priority-Flood).

```sh
cargo test --release              # books, lake at rest, Manning, dam breaks, threads, two levels, rest, layers, soil, ice
cargo run --release --bin valley  # 1 km² of generated valley at 1.6 / 6.4 / 25.6 m, settle + storm + drain
cargo run --release --bin valley -- --frames DIR   # also write PPM frames
cargo run --release --bin pour    # a pour across a 10 cm / 40 cm level edge vs all 10 cm
POUR_BUMP_UM=0 cargo run --release --bin pour      # the same on a smooth floor
cargo run --release --bin scale   # cost per column-step at each resolution
cargo run --release --bin dambreak  # dam breaks against Ritter and Stoker
cargo run --release --bin rest    # generated water at rest; a river spun up to steady flow
cargo run --release --bin day -- --frames DIR     # a day of (scripted) weather: water, soil, ice, snow
cargo run --release --bin weather -- --frames DIR # moist air over a ridge: cloud, rain, rain shadow
cargo run --release --bin press3d -- bench        # pressure solvers × tolerance × domain size (also --dx 102400 --sizes 16,32,64)
cargo run --release --bin press3d -- tolsweep     # the warm bubble at each tolerance vs Bryan & Fritsch (2002)
cargo run --release --bin press3d -- ridge --hours 3 [--frames DIR]  # wind over a hill, open sides
cargo run --release --bin press3d -- frames DIR   # the bubble at 1 ppm | 1 % | 50 %
```

Outputs from the 4-core cloud VM are in `results/`.
