//! WO25's plant layer and the rotters together: the plants say which soil
//! matter is alive (`Flora::live_soil_cells`), rot labels it live
//! (`Rot::set_live`) and leaves it alone, while the dead thatch and litter
//! rot. The engine's books stay exact throughout.

use fv_core::rad::Sky;
use fv_core::scene::valley;
use fv_core::sim::Sim;
use fv_plants::flora::Flora;
use fv_rot::kin::DAY_MS;
use fv_rot::{Rot, LIT_M, LIT_S, LIVE};
use std::collections::BTreeMap;

fn exact(sim: &Sim, what: &str) {
    assert_eq!(sim.energy_gap(), 0, "{what}: energy gap");
    assert_eq!(sim.mass_gap(), 0, "{what}: mass gap");
    assert!(sim.first_impossible().is_none(), "{what}: impossible store {:?}", sim.first_impossible());
}

/// Hands the plant layer's live soil matter to rot: cells that were live
/// and no longer are get 0 (their roots died and become litter).
fn hand_over(flora: &Flora, rot: &mut Rot, sim: &Sim, last: &mut BTreeMap<[usize; 3], i64>) -> i64 {
    let now: BTreeMap<_, _> = flora.live_soil_cells(sim).into_iter().collect();
    for (&c, _) in last.iter() { if !now.contains_key(&c) { rot.set_live(c, 0, sim) } }
    for (&c, &m) in &now { rot.set_live(c, m, sim) }
    // Rot's live pool holds the tissue's volatile part (grass's make-up,
    // as set_live takes the plants' dry tissue figure).
    *last = now.into_iter().map(|(c, m)| (c, m * 760 / 1_000)).collect();
    last.values().sum()
}

#[test]
fn live_plant_matter_survives_while_dead_thatch_rots() {
    let v = valley(7, 16, 16, 1_200);
    let mut sim = Sim::new(v.world, Sky::afternoon());
    let mut flora = Flora::new(&sim, 7, 90);
    let mut rot = Rot::new();
    let mut last = BTreeMap::new();
    flora.grow_days(&mut sim, 30);
    rot.adopt_all(&sim);
    let mut live = hand_over(&flora, &mut rot, &sim, &mut last);
    exact(&sim, "start");
    let mut most = live;
    let mut kept = 0;
    let respired0: i64 = rot.respired.iter().sum();
    for month in 0..14 {
        rot.advance(&mut sim, 30 * DAY_MS);
        rot.check(&sim).unwrap();
        exact(&sim, &format!("month {month}, rot"));
        // Rot never ate what the plants count as alive.
        for (c, &m) in &last {
            let p = rot.patches[c].work();
            assert_eq!(p.pool[LIVE] as i64, m, "month {month}: live matter at {c:?} kept");
            assert_eq!(rot.live(*c), m);
        }
        let checked = last.len();
        flora.grow_days(&mut sim, 30);
        exact(&sim, &format!("month {month}, plants"));
        rot.adopt_all(&sim);
        live = hand_over(&flora, &mut rot, &sim, &mut last);
        rot.check(&sim).unwrap();
        most = most.max(live);
        let s = rot.sums();
        if checked > 0 { kept += 1 }
        eprintln!("month {month}: live {} g in {} cells, litter {} g, respired {} g",
            live / 1_000_000, last.len(), (s.pool[LIT_M] + s.pool[LIT_S]) / 1_000_000, rot.respired.iter().sum::<i64>() / 1_000_000);
    }
    assert!(most > 0 && kept > 0, "the plant layer reported live roots and rot kept them");
    let respired: i64 = rot.respired.iter().sum::<i64>() - respired0;
    assert!(respired > 0, "dead plant matter rots");
}
