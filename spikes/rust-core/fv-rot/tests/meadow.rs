//! A model meadow's soil, year by year, beside what is known of real ones.
//! It isn't a copy of any: its starting soil is a round profile of ours, its
//! dead leaves and roots are the plants' worker's figures and all stay on it,
//! and how rot slows with depth (`kin::slower_with_depth`) is a guess. What it
//! shows rests on those three.

use fv_core::{cell::*, rad::Sky, sim::Sim, substance::SOIL, units::*, world::World};
use fv_rot::{kin::DAY_MS, Rot, LIT_M, LIT_S};

/// Carbon a year (% of what is there) that each layer gained in the last ten
/// years up to each decade (0 to 30 cm, 30 to 50, 50 to 70, 70 to 100), and the
/// nitrogen given that year, kg/ha.
///
/// 1.2 m of soil at 10 °C, kept moist, with 6 % organic matter at the top down
/// to 1 % [own]. Each year 700 g/m² of dead leaves (0.74 % nitrogen) falls on it
/// and 500 g/m² of roots (0.70 %) die, evenly in the top 40 cm: the plants'
/// worker's figures. Nothing washes or is carried down, and nothing is mown.
/// The books are checked every month.
fn sixty_years() -> Vec<([f64; 4], f64)> {
    let t = celsius(10);
    let mut w = World::new(1, 1, 13, 1, t);
    let subs = w.subs.clone();
    for z in 0..12 {
        let permille = [60, 34, 22, 18, 13, 10][(11 - z) / 2];
        let mut c = Cell::solid_of(SOIL, 1000, 200, t, &subs);
        let all = c.solid_mass().0;
        let v = all * permille / 1_000 * 2 / 3;
        (c.solid[VOLATILE].0, c.solid[CHAR].0, c.solid[MINERAL].0) = (v, v / 2, all - v - v / 2);
        c.set_temperature(t, &subs);
        w.set(0, 0, z, c);
    }
    let mut sim = Sim::new(w, Sky::NIGHT);
    let mut rot = Rot::new();
    rot.adopt_all(&sim);
    let layers = |r: &Rot| [(9, 12), (7, 9), (5, 7), (2, 5)].map(|(a, b)| (a..b).map(|z| r.patches[&[0, 0, z]].organic() as f64).sum::<f64>());
    let mineral = |r: &Rot| { let s = r.sums(); (s.nh4 + s.no3) as i64 + r.volatilised };
    let held = |r: &Rot| r.sums().n.iter().sum::<i128>() as i64;
    let mut out = vec![];
    let mut was = layers(&rot);
    for year in 1..=60 {
        let (n, org) = (mineral(&rot), held(&rot));
        let mut brought = 0;
        for _ in 0..12 {
            let mut w = sim.world.clone();
            for (z, dry, n_permyriad) in [(11, 583_000i64, 74), (11, 104_000, 70), (10, 104_000, 70), (9, 104_000, 70), (8, 104_000, 70)] {
                let mut c = *w.get(0, 0, z);
                c.solid[VOLATILE].0 += dry;
                c.set_temperature(t, &subs);
                w.set(0, 0, z, c);
                let p = rot.patches.get_mut(&[0, 0, z]).unwrap();
                let tough = dry - dry * 7 / 10;
                let tough_n = tough * 484 / 1_000 / 150;
                p.pool[LIT_M] += (dry * 7 / 10) as u32;
                p.pool[LIT_S] += tough as u32;
                p.n[LIT_S] += tough_n as u32;
                p.n[LIT_M] += (dry * n_permyriad / 10_000 - tough_n) as u32;
                brought += dry * n_permyriad / 10_000;
            }
            sim = Sim::new(w, Sky::NIGHT);
            rot.advance(&mut sim, 365 * DAY_MS / 12);
            rot.check(&sim).unwrap();
            assert_eq!((sim.energy_gap(), sim.mass_gap(), sim.first_impossible()), (0, 0, None));
        }
        // What the soil gave is what it was brought and what it lost.
        assert_eq!(mineral(&rot) - n, brought - (held(&rot) - org), "year {year}");
        // µg from a 10 cm square to kg from a hectare: 10⁻⁹ × 10⁶.
        let given = (mineral(&rot) - n) as f64 / 1e3;
        if year % 10 == 0 {
            let now = layers(&rot);
            out.push((std::array::from_fn(|k| ((now[k] / was[k]).powf(0.1) - 1.0) * 100.0), given));
            was = now;
        }
    }
    out
}

/// A known gap, 25 December 2026: it loses 0.32 to 0.45 % a year, where real old
/// grassland keeps its own. On Park Grass at Rothamsted the topsoil (0 to 23 cm,
/// the mean of plots 3 and 14) neither gained nor lost, within 0.05 % a year
/// (Jenkinson, Poulton & Bryant 2008, table 3).
///
/// Not like for like: ours is 0 to 30 cm; plot 14 gets 96 kg of nitrogen a
/// hectare a year as nitrate of soda, with phosphorus, potassium and magnesium
/// (plot 3 nothing); and their hay is carted off twice a year, where ours all
/// stays. The first decade is left out, while microbes and fresh litter build up
/// from none.
///
/// It doesn't hang on how steeply rot slows with depth. With microbes that kept a
/// little more of poor litter (Manzoni 2017's figures), over decades 2 to 6 the
/// topsoil changed by −0.28 to −0.20 % a year at 0.04 a cm, −0.26 to −0.19 at our
/// 0.06, −0.24 to −0.18 at 0.08 and −0.22 to −0.17 at 0.10. (An earlier version
/// kept its carbon, but only as it had the topsoil rot at two thirds of RothC's
/// pace.) Carbon carried down, when we have it, would take more from here.
#[test]
#[should_panic(expected = "a year in the topsoil")] // fv-soak/known-gaps/
fn a_model_meadows_topsoil_keeps_its_carbon() {
    let years = sixty_years();
    for (k, (carbon, n)) in years.iter().enumerate() { eprintln!("decade {}: carbon {carbon:.2?} % a year by layer, {n:.0} kg/ha of nitrogen given", k + 1) }
    for (carbon, _) in &years[1..] { assert!(carbon[0].abs() <= 0.05, "{:.3} % a year in the topsoil", carbon[0]) }
}

/// A known gap, 24 December 2026: the soil under the same plots, below 23 cm,
/// gained 0.12 to 0.30 % a year, where ours loses a little: nothing carries dead
/// matter down (worms, water, mixing). RothPC-1 does carry it, a share of all
/// that rots each month. Tried by hand with the share we had for it (63 % stays),
/// it overdid the gain (0.40 to 0.63 % a year), so it was left out: by its
/// result, not because it isn't real. It has to be settled together with how
/// rot slows with depth, as RothPC-1 fits the two together.
#[test]
#[should_panic(expected = "a year deeper down")] // fv-soak/known-gaps/
fn a_model_meadows_deep_soil_gains_carbon() {
    let (carbon, _) = sixty_years().pop().unwrap();
    assert!(carbon[1..].iter().all(|c| (0.06..=0.45).contains(c)), "{:.2?} % a year deeper down", &carbon[1..]);
}
