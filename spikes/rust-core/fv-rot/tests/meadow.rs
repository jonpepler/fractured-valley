//! A model meadow's soil, year by year, beside what is known of real ones.
//! It isn't a copy of any: its starting soil is a round profile of ours, its
//! dead leaves and roots are the plants' worker's figures and all stay on it,
//! and how rot slows with depth (`kin::slower_with_depth`) is a guess. What it
//! shows rests on those three.

use fv_core::{cell::*, rad::Sky, sim::Sim, substance::{CELL_MM, FACE_MM2, SOIL}, units::*, world::World};
use fv_rot::{kin::DAY_MS, Rot, LIT_M, LIT_S};

/// A decade of it: carbon a year that each layer gained over it (0 to 30 cm, 30
/// to 50, 50 to 70, 70 to 100), % of all the organic matter there, the inert part too; and
/// the nitrogen given in its last year, kg/ha; and what the first layer gained, %
/// of what can rot there.
type Decade = ([f64; 4], f64, f64);

/// [`run`] under grass for sixty years.
fn sixty_years() -> Vec<Decade> { run(60, 0, 100).0 }

/// So many years under grass, then so many bare with nothing growing or falling.
/// Also gives what is left in the top 20 cm after each bare year, of what the
/// grass left there: the share of what can rot, and of all, the inert part too.
///
/// 1.2 m of soil at 10 °C, kept moist, with 6 % organic matter at the top down
/// to 1 % [own]. Each year 700 g/m² of dead leaves (0.74 % nitrogen) falls on it
/// and 500 g/m² of roots (0.70 %) die, evenly in the top 40 cm: the plants'
/// worker's figures. Nothing washes or is carried down, and nothing is mown.
/// The books are checked every month.
fn run(green: usize, bare: usize, percent: i64) -> (Vec<Decade>, Vec<(f64, f64)>) {
    let t = celsius(10);
    // Layers are told by the 10 cm; `k` cells make one.
    let k = (100 / CELL_MM) as usize;
    let cells = 12 * k;
    let mut w = World::new(1, 1, cells + 1, 1, t);
    let subs = w.subs.clone();
    for z in 0..cells {
        let permille = [60, 34, 22, 18, 13, 10][(cells - 1 - z) / (2 * k)];
        let mut c = Cell::solid_of(SOIL, 1000, 200, t, &subs);
        let all = c.solid_mass().0;
        let v = all * permille / 1_000 * 2 / 3 * percent / 100;
        (c.solid[VOLATILE].0, c.solid[CHAR].0, c.solid[MINERAL].0) = (v, v / 2, all - v - v / 2);
        c.set_temperature(t, &subs);
        w.set(0, 0, z, c);
    }
    let sim0 = w.clone();
    let mut sim = Sim::new(w, Sky::NIGHT);
    let mut rot = Rot::new();
    rot.adopt_all(&sim);
    rot.set_covered([[0, 0]]); // a meadow is green all year
    // The soil's inert carbon, as char that rot has set apart.
    let inert_ug: Vec<f64> = (0..cells).map(|z| (sim0.get(0, 0, z).solid[CHAR].0 - rot.patches[&[0, 0, z]].rots_char as i64) as f64).collect();
    let inert = |z: usize| inert_ug[z];
    let rots = |r: &Rot, z: usize| { let p = &r.patches[&[0, 0, z]]; (p.organic() + p.rots_char as i64) as f64 };
    let layers = |r: &Rot| [(9, 12), (7, 9), (5, 7), (2, 5)].map(|(a, b)| (a * k..b * k).map(|z| rots(r, z) + inert(z)).sum::<f64>());
    let top = |r: &Rot| ((10 * k..cells).map(|z| rots(r, z)).sum::<f64>(), (10 * k..cells).map(inert).sum::<f64>());
    let mineral = |r: &Rot| { let s = r.sums(); (s.nh4 + s.no3) as i64 + r.volatilised };
    let held = |r: &Rot| r.sums().n.iter().sum::<i128>() as i64;
    let (mut out, mut left, mut at_first) = (vec![], vec![], None);
    let can_rot = |r: &Rot| (9 * k..cells).map(|z| rots(r, z)).sum::<f64>();
    let mut was = (layers(&rot), can_rot(&rot));
    for year in 1..=green + bare {
        if year == green + 1 { rot.set_covered([]); at_first = Some(top(&rot)) }
        let (n, org) = (mineral(&rot), held(&rot));
        let mut brought = 0;
        for _ in 0..12 {
            let mut w = sim.world.clone();
            // Leaves on the top, roots all the way down to 40 cm.
            let fall = std::iter::once((cells - 1, 583_000 * FACE_MM2 / 10_000, 74)).chain((0..4 * k).map(|d| (cells - 1 - d, 104_000 * FACE_MM2 / 10_000 / k as i64, 70)));
            for (z, dry, n_permyriad) in fall.take(if year <= green { 4 * k + 1 } else { 0 }) {
                let mut c = *w.get(0, 0, z);
                // Grass's own make-up: 76 % volatile, 20 % char, 4 % ash.
                let (v, ch) = (dry * 76 / 100, dry / 5);
                c.solid[VOLATILE].0 += v;
                c.solid[CHAR].0 += ch;
                c.solid[MINERAL].0 += dry - v - ch;
                c.set_temperature(t, &subs);
                w.set(0, 0, z, c);
                let p = rot.patches.get_mut(&[0, 0, z]).unwrap();
                p.rots_char += ch as u32;
                let tough = v - v * 7 / 10;
                let tough_n = (v + ch) * 3 / 10 * 484 / 1_000 / 150;
                p.pool[LIT_M] += (v * 7 / 10) as u32;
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
        // µg from a cell's face (mm²) to kg from a hectare: 10⁻⁹ × 10¹⁰.
        let given = (mineral(&rot) - n) as f64 * 10.0 / FACE_MM2 as f64;
        if let Some((r0, c)) = at_first { let r1 = top(&rot).0; left.push((r1 / r0, (r1 + c) / (r0 + c))) }
        if year % 10 == 0 {
            let now = (layers(&rot), can_rot(&rot));
            let a_year = |a: f64, b: f64| ((b / a).powf(0.1) - 1.0) * 100.0;
            out.push((std::array::from_fn(|l| a_year(was.0[l], now.0[l])), given, a_year(was.1, now.1)));
            was = now;
        }
    }
    (out, left)
}

/// A known gap, 25 December 2026: it loses 0.25 to 0.33 % of its organic matter a
/// year (0.29 to 0.36 % of what can rot), where real old grassland keeps its own.
/// On Park Grass at Rothamsted the topsoil (0 to 23 cm, the mean of plots 3 and
/// 14) neither gained nor lost, within 0.05 % a year (Jenkinson, Poulton & Bryant
/// 2008, table 3).
///
/// Not like for like: ours is 0 to 30 cm; plot 14 gets 96 kg of nitrogen a
/// hectare a year as nitrate of soda, with phosphorus, potassium and magnesium
/// (plot 3 nothing); and their hay is carted off twice a year, where ours all
/// stays. The first decade is left out, while microbes and fresh litter build up
/// from none.
///
/// It is the starting soil that is too rich for its litter: with 60 % of its
/// organic matter all the way down it would lose 0.01 to 0.03 % a year. That is
/// about 53 t of carbon a hectare in the top 23 cm, where ours starts with 88 and
/// Park Grass had 69 [own sums, at 48.4 % carbon]. The start is a round guess and
/// isn't changed to suit.
///
/// It doesn't hang on how steeply rot slows with depth: tried from 0.04 to 0.10 a
/// cm (with earlier rates) it moved the loss by no more than a fifth. Carbon
/// carried down, when we have it, would take more from here.
#[test]
#[should_panic(expected = "a year in the topsoil")] // fv-soak/known-gaps/
fn a_model_meadows_topsoil_keeps_its_carbon() {
    let years = sixty_years();
    for (k, (carbon, n, can_rot)) in years.iter().enumerate() { eprintln!("decade {}: carbon {carbon:.2?} % a year by layer ({can_rot:.2} of what can rot in the topsoil), {n:.0} kg/ha of nitrogen given", k + 1) }
    for (carbon, ..) in &years[1..] { assert!(carbon[0].abs() <= 0.05, "{:.3} % a year in the topsoil", carbon[0]) }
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
    let (carbon, ..) = sixty_years().pop().unwrap();
    assert!(carbon[1..].iter().all(|c| (0.06..=0.45).contains(c)), "{:.2?} % a year deeper down", &carbon[1..]);
}

/// Of the top 20 cm of a meadow kept bare for 49 years: what is left of all that
/// can rot, and of all, the inert part too, as [`run`] says it.
///
/// At Rothamsted old grassland was kept bare from 1959 to 2008. Its top 23 cm
/// went from 71.7 to 28.6 t of carbon a hectare, of which 8.9 (3.5 to 23.1) is
/// put down as never rotting (Barré et al. 2010, Biogeosciences 7:3839, tables 1
/// and 3, read).
fn kept_bare() -> (f64, f64) {
    let left = run(60, 49, 100).1;
    for y in [5, 10, 20, 30, 49] { eprintln!("after {y} bare years: {:.2} of what can rot, {:.2} of all", left[y - 1].0, left[y - 1].1) }
    left[48]
}

/// What can rot does so at the pace it did there: 0.31 of it was left (0.05 to
/// 0.41, by the paper's own margins on the three figures). RothC, whose rates
/// these are, was made at Rothamsted, so this shows that we use it rightly more
/// than that it is right. Ours is kept moist and at 10 °C, whose pace is that of
/// their 9.5 °C with its winters and summers [own sum].
#[test]
fn bare_ground_loses_what_can_rot_as_fast_as_at_rothamsted() {
    let (rots, _) = kept_bare();
    assert!((0.05..=0.41).contains(&rots), "{rots:.2} of what can rot left after 49 bare years");
}

/// Of all its carbon 0.40 was left there (0.35 to 0.46), what never rots counted
/// too. (Ours kept 0.57 until rot told soil's char apart: only a tenth of soil's
/// carbon is inert, by RothC's rule, and not the third that is char.)
#[test]
fn bare_ground_loses_as_much_of_all_its_carbon_as_at_rothamsted() {
    let (_, all) = kept_bare();
    assert!((0.35..=0.46).contains(&all), "{all:.2} of all its carbon left after 49 bare years");
}
