# spikes/water

Surface water as an integer, exactly-booked shallow-water layer, at several resolutions over fv-core's generated terrain. A standalone crate: it reads `fv-core` (the generator) and changes nothing in it.

- `src/lib.rs`: the model. Water mass per column (µg) is the only booked quantity. The level is derived from the column's stage–volume curve (sub-grid ground heights). Each face carries a discharge updated with the local-inertial shallow-water law and Manning friction (Bates et al. 2010). Mass moves as one integer per face per step, with a per-column outflow limiter, so the books are exact and nothing goes negative, whatever the thread count.
- `src/levels.rs`: two levels with Berger–Colella refluxing.
- `src/terrain.rs`: samples `fv_core::gen` ground and its river and lakes.

```sh
cargo test --release              # books, lake at rest, Manning depth, dam break, threads, two levels
cargo run --release --bin valley  # 1 km² of generated valley at 1.6 / 6.4 / 25.6 m, settle + storm + drain
cargo run --release --bin valley -- --frames DIR   # also write PPM frames
cargo run --release --bin pour    # a pour across a 10 cm / 40 cm level edge vs all 10 cm
POUR_BUMP_UM=0 cargo run --release --bin pour      # the same on a smooth floor
cargo run --release --bin scale   # cost per column-step at each resolution
```

Outputs from the 4-core cloud VM are in `results/`.
