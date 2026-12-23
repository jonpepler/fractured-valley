//! What the plants hand rot (WO22) as live matter, by its volatile part.

use fv_core::rad::Sky;
use fv_core::scene::valley;
use fv_core::sim::Sim;
use fv_core::substance::GRASS;
use fv_plants::flora::{volatile_part, Flora};

#[test]
fn live_volatile_matches_live_dry_mass_by_make_up() {
    let v = valley(5, 16, 24, 1_200);
    let mut sim = Sim::new(v.world, Sky::afternoon());
    let mut flora = Flora::new(&sim, 5, 120);
    flora.grow_days(&mut sim, 30);
    let dry = flora.live_soil_cells(&sim);
    let vol = flora.live_soil_volatile(&sim);
    assert!(!vol.is_empty());
    let dry_at: std::collections::BTreeMap<_, _> = dry.into_iter().collect();
    for (at, v) in &vol {
        let c = sim.world.get(at[0], at[1], at[2]);
        assert!(*v <= c.solid[fv_core::cell::VOLATILE].0, "never more than the cell's volatile");
        let d = dry_at.get(at).copied().unwrap_or(0);
        assert!(*v <= d.max(*v) && *v * 1_000 <= d.max(1) * 1_000, "volatile part {v} of dry {d} at {at:?}");
    }
    let mut n = 0;
    for (g, live) in flora.grass_cells(&sim) {
        let v = flora.grass_volatile_at(&sim, g).unwrap();
        let want = volatile_part(&sim.world.subs, GRASS, live).min(sim.world.get(g[0], g[1], g[2]).solid[fv_core::cell::VOLATILE].0);
        assert_eq!(v, want);
        n += 1;
    }
    assert!(n > 0);
    let c = sim.world.subs[GRASS as usize].composition;
    assert_eq!(volatile_part(&sim.world.subs, GRASS, 1_000_000), 1_000_000 * c[0] / (c[0] + c[1] + c[2]));
}
