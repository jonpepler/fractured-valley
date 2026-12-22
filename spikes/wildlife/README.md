# Spike: wildlife (WO26)

Wild animals as individuals with bodies (booked matter and energy), minds (the mind lab's one mind model, used as a library) and ecology, in a labelled stand-in valley on 8 m tiles. Design, research and gates: `research/wildlife-2026-12-22/` in the private store.

```bash
cargo test --release                          # books exact every tick, determinism
cargo run --release --example probe           # three years with the test driver (not behaviour)
cargo run --release --example perf -- 30 125 1 4 [bounded|foraging]   # cost per animal, state hash
cargo run --release --example long -- SEED SIZE YEARS OUTDIR           # long run with minds, monthly checkpoints, resumes
cargo run --release --example record -- --minds ...                   # CPU clip; GPU clips: render/ (own workspace)
```

Status: bodies, books, minds (mind lab), predation, the open edge, saves, measures and drawing are in. Switches `open_edge`, `patch_foraging` and bounded minds (`WILD_BOUNDED=1`) are off by default; population gates (8 seeds × 20 years) are running. Off by default: nothing in the engine or the mind lab uses this crate.

| Module | What |
|---|---|
| `units` | Ticks (15 s), tiles (8 m), substances and their energy per mg, `Mass` bags |
| `species` | Roe deer, brown hare, red fox, great tit by parameters, with sources |
| `world` | The valley: habitats, plant tissue (fleshy fruit among it) with seasonal regrowth from a reserve, vole, insect, earthworm and rabbit fields (worms up on damp nights; rabbits near cover), dung, litter, carcasses and foxes' food caches, decay by the month's warmth (microbes, and blowfly larvae in summer) |
| `body` | Pools (gut, fat, lean, pregnancy), digestion, growth, burn, starvation |
| `sim` | Stepping, births, nursing, conception (stand-in), deaths, the open edge (switch), books and the state hash |
| `brain` | Minds per animal: founding graphs per species, senses (sight, smell, looming), instincts (R3), hunger and fear, mapping decisions to intents; bounded minds (ruling C) |
| `save` | Sectioned save format with brains (`BRN1`); exact resume |
| `measure` | Census, home ranges (MCP, kernel), CV, trends, density dependence, gate reports, seed sweeps |
| `draw` | Animals as `fv_draw` figures (shapes, coat marks, gait hints) for the CPU recorder and the GPU `render/` crate |
| `drivers` | A test driver that sees world truth. Not behaviour, never in a gate |
