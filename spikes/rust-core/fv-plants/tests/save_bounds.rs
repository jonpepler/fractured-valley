//! A flora save's light timing and day within what the engine sets (the v4
//! review, 25 Dec; WO25's ranges): light traced over 1 to 1 000 ticks
//! (u32::MAX cost some 9 days of `refresh_light`), every 0 (never) to 366
//! days, the trees' every 1 to 366, and at most day 10 000 000. Past them,
//! refused, saying why; the real values read.

use fv_core::rad::Sky;
use fv_core::sim::Sim;
use fv_plants::flora::Flora;

#[test]
fn a_flora_saves_light_timing_or_day_past_the_engines_is_refused() {
    let v = fv_core::scene::valley(3, 16, 24, 1_200);
    let sim = Sim::new(v.world, Sky::afternoon());
    let base = Flora::new(&sim, 1, 120);
    let cases: [(&str, fn(&mut Flora), bool); 13] = [
        ("as made", |_| {}, true),
        ("light over 4 ticks every 30 days, the trees' every 60", |f| { f.light_ticks = 4; f.light_every = 30; f.tree_light_every = 60 }, true),
        ("light never, over 1 000 ticks", |f| { f.light_every = 0; f.light_ticks = 1_000 }, true),
        ("light every 366 days, the trees' too, at day 10 000 000", |f| { f.light_every = 366; f.tree_light_every = 366; f.day = 10_000_000 }, true),
        ("light over 0 ticks", |f| f.light_ticks = 0, false),
        ("light over 1 001 ticks", |f| f.light_ticks = 1_001, false),
        ("light over u32::MAX ticks", |f| f.light_ticks = u32::MAX, false),
        ("light every 367 days", |f| f.light_every = 367, false),
        ("the trees' light every 0 days", |f| f.tree_light_every = 0, false),
        ("the trees' light every 367 days", |f| f.tree_light_every = 367, false),
        ("the trees' light never (u32::MAX)", |f| f.tree_light_every = u32::MAX, false),
        ("day 10 000 001", |f| f.day = 10_000_001, false),
        ("day near u64::MAX", |f| f.day = u64::MAX - 5, false),
    ];
    for (name, set, ok) in cases {
        let mut f = base.clone();
        set(&mut f);
        let bytes = fv_plants::save::encode(&f).unwrap();
        match fv_plants::save::decode(&bytes, &sim) {
            Ok(_) => assert!(ok, "{name}: read"),
            Err(e) => assert!(!ok && e.contains("fv-plants save: light over"), "{name}: {e}"),
        }
    }
}
