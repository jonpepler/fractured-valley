# Spike: wildlife (WO26)

Wild animals as individuals with bodies (booked matter and energy), minds (the mind lab's one mind model, used as a library) and ecology, in a labelled stand-in valley on 8 m tiles. Design, research and gates: `research/wildlife-2026-12-22/` in the private store.

```bash
cargo test --release                          # books exact every tick, determinism
cargo run --release --example probe           # three years with the test driver (not behaviour)
```

Status: M0 (world, species tables, bodies and books). Minds come in M1. Off by default: nothing in the engine or the mind lab uses this crate.

| Module | What |
|---|---|
| `units` | Ticks (15 s), tiles (8 m), substances and their energy per mg, `Mass` bags |
| `species` | Roe deer, brown hare, red fox, great tit by parameters, with sources |
| `world` | The valley: habitats, plant tissue with seasonal regrowth from a reserve, vole and insect fields, dung, litter, carcasses, decay |
| `body` | Pools (gut, fat, lean, pregnancy), digestion, growth, burn, starvation |
| `sim` | Stepping, births, nursing, conception (stand-in), deaths, the open edge (switch), books and the state hash |
| `drivers` | A test driver that sees world truth. Not behaviour, never in a gate |
