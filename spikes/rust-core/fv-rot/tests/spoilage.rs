//! Flesh and food spoil, and carcasses rot, on the literature's clocks
//! (decomposition note §4–5).

use fv_core::cell::Cell;
use fv_core::rad::Sky;
use fv_core::sim::Sim;
use fv_core::units::*;
use fv_core::world::World;
use fv_rot::kin::DAY_MS;
use fv_rot::*;

/// Air at the climate's temperature that holds all the water it can, so that
/// nothing dries in it.
fn damp_air(sim: &mut Sim) {
    let t = sim.world.ambient;
    let w = &mut sim.world;
    let sat = fv_core::tables::tables().saturated_at(t);
    let ml = w.outside_air.gas_volume_ml(&w.subs);
    w.outside_air.gas[fv_core::substance::Gas::Vapour as usize] = Mass(sat * ml / 1_000);
    w.outside_air.set_temperature(t, &w.subs);
}

/// A single cell of flesh or food held at `t_c`, on the slow clock.
fn held(flesh: bool, moisture: i64, t_c: i64) -> (Sim, Rot) {
    let mut w = World::new(4, 4, 4, 1, celsius(t_c));
    let (fl, fo) = subs::add_local(&mut w.subs);
    let s = if flesh { fl } else { fo };
    w.set(1, 1, 1, Cell::solid_of(s, 1000, moisture, celsius(t_c), &w.subs));
    let mut sim = Sim::new(w, Sky::NIGHT);
    damp_air(&mut sim);
    let air = sim.world.outside_air;
    let mut w = sim.world.clone();
    for z in 0..4 { for y in 0..4 { for x in 0..4 { if [x, y, z] != [1, 1, 1] { w.set(x, y, z, air) } } } }
    let sim = Sim::new(w, Sky::NIGHT);
    let mut rot = Rot::new();
    // The spoilage and decay clocks on their own: a lone 10 cm cube in the
    // air has six faces drying (a carcass's surface to volume is far
    // smaller), and the curves these test are for tissue that stays moist
    // (wrapped meat; insect-excluded decay before it dries): the air is damp.
    rot.params.food_drying = false;
    // Microbes alone: no insects (the curves are insect-excluded).
    rot.params.insects = false;
    assert!(rot.adopt(&sim, [1, 1, 1]));
    (sim, rot)
}

/// Days until the store counts as spoiled (hour resolution), or None.
fn days_to_spoil(flesh: bool, moisture: i64, t_c: i64, limit_days: i64) -> Option<f64> {
    let (mut sim, mut rot) = held(flesh, moisture, t_c);
    for h in 0..limit_days * 24 {
        rot.advance(&mut sim, DAY_MS / 24);
        if rot.rot_state([1, 1, 1]).unwrap().spoiled { return Some((h + 1) as f64 / 24.0) }
    }
    assert_eq!(sim.energy_gap(), 0);
    assert_eq!(sim.mass_gap(), 0);
    None
}

#[test]
fn flesh_spoils_on_the_fish_and_meat_clock() {
    // Huss 1995 (cod 9–15 d in ice); meat at 4 °C 4–8 d; ~2 d at 15 °C; ~1 d at 25 °C.
    let bands = [(0, 9.0, 15.0), (4, 4.0, 8.0), (15, 1.4, 2.6), (25, 0.6, 1.3)];
    for (t, lo, hi) in bands {
        let d = days_to_spoil(true, 2_300, t, 30).expect("spoils");
        eprintln!("flesh at {t} °C: spoiled after {d:.2} d (band {lo}–{hi})");
        assert!((lo..=hi).contains(&d), "{t} °C: {d:.2} d");
    }
}

#[test]
fn bread_moulds_on_legans_clock_and_dry_grain_never_does() {
    let bands = [(22, 3.0, 7.0), (30, 2.0, 3.5)];
    for (t, lo, hi) in bands {
        let d = days_to_spoil(false, 600, t, 30).expect("moulds");
        eprintln!("bread at {t} °C: mould after {d:.2} d (band {lo}–{hi})");
        assert!((lo..=hi).contains(&d), "{t} °C: {d:.2} d");
    }
    let d22 = days_to_spoil(false, 600, 22, 30).unwrap();
    let d4 = days_to_spoil(false, 600, 4, 120).unwrap();
    eprintln!("bread at 4 °C: mould after {d4:.1} d");
    assert!(d4 > 3.0 * d22, "cold delays mould more than 3-fold");
    // Grain dried to 14 % (a_w ≈ 0.65) never moulds.
    assert_eq!(days_to_spoil(false, 140, 22, 60), None);
}

/// Dry soft tissue left (per mille) after `add` degree-days at `t_c`.
fn carcass_left_after(t_c: i64, add: i64) -> i64 {
    let (mut sim, mut rot) = held(true, 2_300, t_c);
    rot.advance(&mut sim, add * DAY_MS / t_c.max(1));
    assert_eq!(sim.energy_gap(), 0);
    assert_eq!(sim.mass_gap(), 0);
    rot.check(&sim).unwrap();
    rot.rot_state([1, 1, 1]).unwrap().left_permille
}

#[test]
fn a_carcass_rots_slowly_without_insects() {
    for t in [10, 20, 30] {
        let at300 = carcass_left_after(t, 300);
        let at2000 = carcass_left_after(t, 2_000);
        eprintln!("carcass at {t} °C: {at300} ‰ left at 300 ADD, {at2000} ‰ at 2 000 ADD");
        // Microbes only: ≥ 50 % at 300 ADD (insect-excluded), but most soft
        // tissue gone by ~2 000 ADD (Vass: soft tissue done by ~1 285 ADD with insects).
        assert!(at300 >= 500, "{t} °C at 300 ADD: {at300}");
        assert!(at2000 <= 400, "{t} °C at 2 000 ADD: {at2000}");
    }
    // Near freezing almost nothing happens in two weeks (< 60 ADD).
    let (mut sim, mut rot) = held(true, 2_300, 3);
    rot.advance(&mut sim, 14 * DAY_MS);
    let st = rot.rot_state([1, 1, 1]).unwrap();
    eprintln!("carcass at 3 °C after 14 d: {st:?}");
    // "Almost no change" (< 60 ADD): under 5 % of the soft tissue gone, no active decay yet.
    assert!(st.left_permille >= 950 && st.stage <= Stage::Bloat, "{st:?}");
}

/// Days until a wet surface shows visible mould (M ≥ 3), held at `t_c`.
fn days_to_visible_mould(sub: u8, moisture: i64, t_c: i64) -> Option<f64> {
    let mut w = World::new(4, 4, 4, 1, celsius(t_c));
    w.set(1, 1, 1, Cell::solid_of(sub, 1000, moisture, celsius(t_c), &w.subs));
    let mut sim = Sim::new(w, Sky::NIGHT);
    let mut rot = Rot::new();
    rot.adopt(&sim, [1, 1, 1]);
    for h in 0..120 * 24 {
        rot.advance(&mut sim, DAY_MS / 24);
        if rot.patches[&[1, 1, 1]].mould as i32 >= 3 * fv_rot::mould::M_UNIT { return Some((h + 1) as f64 / 24.0) }
    }
    None
}

#[test]
fn wet_wood_grows_visible_mould_on_the_vtt_clock_and_dry_wood_does_not() {
    use fv_core::substance::WOOD;
    // Ojanen et al. 2010 (derived in the note): pine at 22 °C, saturated
    // surface: M = 3 in ~19 days; about 2.7× slower at 5 °C.
    let warm = days_to_visible_mould(WOOD, 600, 22).expect("moulds");
    let cold = days_to_visible_mould(WOOD, 600, 5).expect("moulds in the cold, slowly");
    eprintln!("wet wood: visible mould after {warm:.1} d at 22 °C, {cold:.1} d at 5 °C");
    assert!((12.0..=28.0).contains(&warm), "{warm}");
    assert!(cold > 2.0 * warm);
    assert_eq!(days_to_visible_mould(WOOD, 120, 22), None, "dry wood (12 %) stays clean");
}

#[test]
fn covers_show_mould_on_open_faces_only() {
    use fv_core::substance::WOOD;
    let t = celsius(22);
    let mut w = World::new(6, 6, 6, 1, t);
    // A wet log of two cells lying on stone: the shared face isn't drawn.
    w.set(2, 2, 1, Cell::solid_of(WOOD, 1000, 600, t, &w.subs));
    w.set(3, 2, 1, Cell::solid_of(WOOD, 1000, 600, t, &w.subs));
    for x in 0..6 { for y in 0..6 { w.set(x, y, 0, Cell::solid_of(fv_core::substance::STONE, 1000, 2, t, &w.subs)) } }
    let mut sim = Sim::new(w, Sky::NIGHT);
    let mut rot = Rot::new();
    rot.adopt_all(&sim);
    assert!(rot.patches.is_empty(), "wood is never adopted unless the plant layer says it's dead");
    rot.adopt(&sim, [2, 2, 1]);
    rot.adopt(&sim, [3, 2, 1]);
    assert!(rot.covers(&sim).is_empty(), "nothing visible on fresh wood");
    rot.advance(&mut sim, 40 * DAY_MS);
    let covers = rot.covers(&sim);
    eprintln!("{} covers, e.g. {:?}", covers.len(), covers.first());
    // Each cell: top, ±y and its free x end = 4 faces (bottom on stone, shared face hidden).
    assert_eq!(covers.len(), 8);
    assert!(covers.iter().all(|c| c.amount > 0 && c.growth == fv_draw::Growth::Mould));
}

#[test]
fn a_carcass_makes_a_decomposition_island_in_the_soil_under_it() {
    use fv_core::substance::SOIL;
    let t = celsius(20);
    let mut w = World::new(6, 6, 6, 1, t);
    let (flesh, _) = subs::add_local(&mut w.subs);
    for x in 0..6 { for y in 0..6 { for z in 0..2 { w.set(x, y, z, Cell::solid_of(SOIL, 1000, 250, t, &w.subs)) } } }
    w.set(2, 2, 2, Cell::solid_of(flesh, 1000, 2_300, t, &w.subs));
    let mut sim = Sim::new(w, Sky::NIGHT);
    let mut rot = Rot::new();
    rot.adopt_all(&sim);
    let under0 = rot.soil_n([2, 2, 1]);
    for _ in 0..6 { rot.advance(&mut sim, 10 * DAY_MS) }
    assert_eq!(sim.energy_gap(), 0);
    assert_eq!(sim.mass_gap(), 0);
    rot.check(&sim).unwrap();
    let (under, side, beside) = (rot.soil_n([2, 2, 1]), rot.soil_n([3, 2, 1]), rot.soil_n([4, 4, 1]));
    eprintln!("soil mineral N after 60 days at 20 °C: under the carcass {} mg (from {} mg), at its edge {} mg, beside it {} mg", under / 1_000, under0 / 1_000, side / 1_000, beside / 1_000);
    // Carter et al. 2007: NH₄ under a carcass rises sharply.
    assert!(under > 10 * beside, "an N pulse under the carcass");
    // The fluids spread sideways as they soak in: the island is wider than
    // the body, strongest under it.
    assert!(side > 5 * beside && under > side, "the island spreads past the body's edge");
    for to in [[1, 2, 1], [2, 1, 1], [2, 3, 1]] { assert!(rot.soil_n(to) > 5 * beside, "all four sides") }
}

#[test]
fn leaf_litter_on_soil_draws_nitrogen_up_from_it() {
    use fv_core::substance::{LEAVES, SOIL};
    let t = celsius(15);
    let run = |with_soil: bool| {
        let mut w = World::new(4, 4, 4, 1, t);
        if with_soil { w.set(1, 1, 0, Cell::solid_of(SOIL, 1000, 250, t, &w.subs)) }
        w.set(1, 1, 1, Cell::solid_of(LEAVES, 1000, 1500, t, &w.subs));
        let mut sim = Sim::new(w, Sky::NIGHT);
        let mut rot = Rot::new();
        rot.adopt_all(&sim);
        rot.adopt(&sim, [1, 1, 1]); // alone, it has no ground under it: adopt it by hand
        rot.advance(&mut sim, 365 * DAY_MS);
        assert_eq!(sim.energy_gap(), 0);
        assert_eq!(sim.mass_gap(), 0);
        rot.check(&sim).unwrap();
        (rot.rot_state([1, 1, 1]).unwrap().left_permille, rot.soil_n([1, 1, 0]), rot.patches[&[1, 1, 1]].n.iter().map(|&v| v as i64).sum::<i64>())
    };
    let (on_soil, soil_n_after, litter_n) = run(true);
    let (alone, _, litter_n_alone) = run(false);
    eprintln!("leaf litter after a year at 15 °C: {on_soil} ‰ left on soil, {alone} ‰ alone; organic N {litter_n} vs {litter_n_alone} µg; soil mineral N now {soil_n_after} µg");
    // Litter immobilises soil N: it holds more N on soil than alone.
    assert!(litter_n > litter_n_alone);
    // N addition does not speed litter decay much and can slow it late
    // (Knorr, Frey & Curtis 2005, Ecology 86:3252): within ±25 %.
    let r = on_soil as f64 / alone as f64;
    assert!((0.8..1.25).contains(&r), "{r}");
}

#[test]
fn a_rotting_carcass_slumps_height_first_and_books_it() {
    use fv_core::substance::SOIL;
    let t = celsius(25);
    let mut w = World::new(6, 6, 6, 1, t);
    let (flesh, _) = subs::add_local(&mut w.subs);
    for x in 0..6 { for y in 0..6 { w.set(x, y, 0, Cell::solid_of(SOIL, 1000, 100, t, &w.subs)) } }
    // (dry ground, so the purge fluid has somewhere to go)
    // A carcass two cells high.
    for z in 1..3 { w.set(2, 2, z, Cell::solid_of(flesh, 1000, 2_300, t, &w.subs)) }
    let mut sim = Sim::new(w, Sky::NIGHT);
    let mut rot = Rot::new();
    // The slump's mechanics (a two-cell column dries too fast to rot that far).
    damp_air(&mut sim);
    rot.adopt_all(&sim);
    let ground0 = sim.world.get(2, 2, 0).water.0;
    for k in 0..12 {
        rot.advance(&mut sim, 10 * DAY_MS);
        // A half-slumped cell's surface heat is shared out again when its
        // solid crosses the engine's 5 % line, so it never reads hot.
        let w = &sim.world;
        for z in 0..w.nz { for y in 0..w.ny { for x in 0..w.nx {
            let c = w.get(x, y, z);
            if c.substance == fv_core::substance::NONE { continue }
            let t = c.surface_temperature(&w.subs);
            assert!(t.0 < celsius(80).0, "day {}: surface of {:?} at {:.0} °C", (k + 1) * 10, [x, y, z], t.celsius_f64());
        }}}
        assert_eq!(sim.energy_gap(), 0);
        assert_eq!(sim.mass_gap(), 0);
        assert!(sim.first_impossible().is_none());
        rot.check(&sim).unwrap();
    }
    eprintln!("after 120 days at 25 °C: settled {} times; top cell substance {}", rot.settled, sim.world.get(2, 2, 2).substance);
    assert!(rot.settled > 0, "the carcass slumps");
    assert_eq!(sim.world.get(2, 2, 2).substance, fv_core::substance::NONE, "its top has settled into the cell below");
    assert!(sim.world.get(2, 2, 1).solid_mass().0 > 0, "the remains lie below");
    let ground = sim.world.get(2, 2, 0);
    let wet = ground.water.0 * 1_000 / ground.water_capacity(&sim.world.subs).0;
    eprintln!("ground under it: water {} g (was {} g), {wet} ‰ of its pores", ground.water.0 / 1_000_000, ground0 / 1_000_000);
    assert!(ground.water.0 > ground0, "the purge fluid soaked into the ground");
    // The slump fills it to 65 % at most; purge and respiration water add
    // a little after, but it is nowhere near waterlogged.
    assert!(wet < 800, "without waterlogging it");
    // On the slow clock the tissue water the cell below can't hold soaks
    // into the ground or dries off: none is left lying in the air.
    assert_eq!(sim.world.get(2, 2, 2).water.0, 0, "no pool of fluid left in the air");

}

/// A pig-sized carcass (24 cells, ~16 kg of water) on soil, in air at `t`
/// and relative humidity `rh` (per mille), dried on the slow clock: the
/// share of its water left after each of `days`.
fn drying(t: Temperature, rh: i64, days: &[i64]) -> Vec<i64> {
    use fv_core::substance::{Gas, NONE, SOIL};
    let mut w = World::new(10, 9, 6, 1, t);
    let (flesh, _) = subs::add_local(&mut w.subs);
    let sat = fv_core::tables::tables().saturated_at(t);
    for z in 0..w.nz { for y in 0..w.ny { for x in 0..w.nx {
        let c = w.get_mut(x, y, z);
        if c.substance == NONE { let ml = c.gas_volume_ml(&fv_core::substance::table()); c.gas[Gas::Vapour as usize].0 = sat * rh / 1_000 * ml / 1_000; c.set_temperature(t, &fv_core::substance::table()) }
    }}}
    for y in 0..w.ny { for x in 0..w.nx { w.set(x, y, 0, Cell::solid_of(SOIL, 1000, 250, t, &w.subs)) } }
    for x in 3..7 { for y in 3..6 { for z in 1..3 { w.set(x, y, z, Cell::solid_of(flesh, 1000, 2_300, t, &w.subs)) } } }
    let mut sim = Sim::new(w, Sky::NIGHT);
    let water = |sim: &Sim| -> i64 {
        let w = &sim.world;
        let mut s = 0;
        for z in 1..3 { for y in 3..6 { for x in 3..7 { let c = w.get(x, y, z); if subs::is_flesh(&w.subs, c.substance) { s += c.water.0 } } } }
        s
    };
    let w0 = water(&sim);
    let mut rot = Rot::new();
    // Drying alone, insects excluded (the literature figures are).
    rot.params.insects = false;
    rot.adopt_all(&sim);
    let mut out = Vec::new();
    let mut done = 0;
    for &d in days {
        rot.advance(&mut sim, (d - done) * DAY_MS);
        done = d;
        assert_eq!(sim.energy_gap(), 0);
        assert_eq!(sim.mass_gap(), 0);
        rot.check(&sim).unwrap();
        out.push(water(&sim) * 1_000 / w0);
    }
    eprintln!("{:.0} °C, RH {} %: water {:.1} kg at the start; left (‰) after {days:?} days: {out:?}; dried {} g", t.celsius_f64(), rh / 10, w0 as f64 / 1e9, rot.dried / 1_000_000);
    out
}

#[test]
fn a_carcass_dries_on_the_slow_clock_faster_in_warm_dry_air() {
    // Adams et al. 2024: summer bodies desiccate, a 15 °C / 79 % RH one
    // stalls wet. Literature expectation for a pig at 20 °C / 60 % RH in
    // shade, insects excluded: 0.3–0.6 kg a day at first with the skin
    // slipped, 40–60 % of the water gone by day 14–21 (×2 uncertain).
    let warm = drying(celsius(20), 600, &[1, 14, 21]);
    let cool = drying(celsius(15), 790, &[1, 14, 21]);
    // The first day, skin still intact (× 0.3): 0.1–0.6 kg of ~16.6 kg,
    // i.e. 5–40 ‰.
    let first_day = 1_000 - warm[0];
    assert!((5..=40).contains(&first_day), "first day: {first_day} ‰ of the water");
    // 40–60 % by day 14–21, within the ×2 uncertainty: 20–80 %.
    assert!((200..=800).contains(&(1_000 - warm[1])), "by day 14: {} ‰ gone", 1_000 - warm[1]);
    assert!((200..=800).contains(&(1_000 - warm[2])), "by day 21: {} ‰ gone", 1_000 - warm[2]);
    assert!(cool[2] > warm[2] + 100, "cool damp air dries it far less");
}

/// Share of a pig-sized carcass's N (‰) gone to the air as ammonia after
/// `days` at `t` (less what the same bare soil gives off on its own), and
/// the soil under it: peak ammonium (mg N/kg). `minutes`: step by the
/// minute on the slow clock's booking instead of by the day.
/// Returns the share in ‰ and in ppm (the ‰ alone is too coarse to compare
/// two runs to a few per cent), and the soil's peak.
fn ammonia(t: Temperature, days: i64, minutes: bool) -> (i64, i64, i64) { let r = ammonia_run(t, days, minutes); (r.0, r.1, r.2) }

/// [`ammonia`], with the carcass's respired matter and dried water (µg).
fn ammonia_run(t: Temperature, days: i64, minutes: bool) -> (i64, i64, i64, i64, i64) {
    use fv_core::substance::SOIL;
    let run = |carcass: bool| {
        let mut w = World::new(10, 9, 6, 1, t);
        let (flesh, _) = subs::add_local(&mut w.subs);
        for y in 0..w.ny { for x in 0..w.nx { w.set(x, y, 0, Cell::solid_of(SOIL, 1000, 250, t, &w.subs)) } }
        if carcass { for x in 3..7 { for y in 3..6 { for z in 1..3 { w.set(x, y, z, Cell::solid_of(flesh, 1000, 2_300, t, &w.subs)) } } } }
        let mut sim = Sim::new(w, Sky::NIGHT);
        let mut rot = Rot::new();
        rot.adopt_all(&sim);
        let n0: i64 = rot.patches.values().filter(|p| p.kind == Kind::Flesh).map(|p| { let q = p.work(); q.n.iter().sum::<i64>() + q.nh4 + q.no3 }).sum();
        let mut peak = 0;
        for _ in 0..days {
            if minutes { for _ in 0..24 * 60 { rot.step(&mut sim, 60_000, fv_rot::book::Clock::Climate) } } else { rot.advance(&mut sim, DAY_MS) }
            for x in 3..7 { for y in 3..6 {
                let c = sim.world.get(x, y, 0);
                peak = peak.max((rot.patches[&[x, y, 0]].nh4 as i128 * 1_000_000 / c.solid_mass().0 as i128) as i64);
            }}
        }
        assert_eq!(sim.energy_gap(), 0);
        assert_eq!(sim.mass_gap(), 0);
        rot.check(&sim).unwrap();
        (rot.volatilised, n0, peak, rot.respired[Kind::Flesh as usize], rot.dried)
    };
    let (with, n0, peak, respired, dried) = run(true);
    let (bare, _, _, _, _) = run(false);
    let ppm = ((with - bare) as i128 * 1_000_000 / n0 as i128) as i64;
    let share = ppm / 1_000;
    eprintln!("{:.0} °C, {days} d{}: {share} ‰ ({ppm} ppm) of the carcass's N ({} g) gone as ammonia (bare soil alone {} mg); soil under it peaked at {peak} mg NH4-N/kg",
        t.celsius_f64(), if minutes { " by the minute" } else { "" }, n0 / 1_000_000, bare / 1_000);
    (share, ppm, peak, respired, dried)
}

#[test]
fn a_carcass_loses_some_of_its_nitrogen_as_ammonia() {
    let (warm, _, peak) = ammonia(celsius(20), 28, false);
    let (cool, _, _) = ammonia(celsius(10), 28, false);
    // Urine-patch and aerobic-manure analogues: 10–30 % within weeks.
    assert!((100..=300).contains(&warm), "20 °C: {warm} ‰");
    // Colder, much less (the analogues: about half or less; here ≤ 70 %).
    assert!(cool * 10 <= warm * 7, "10 °C: {cool} ‰ against {warm} ‰ at 20 °C");
    // The soil under it gets an ammonium pulse (Keenan et al. 2019: ~10 →
    // ~2 500 mg N/kg in the top 5 cm; this cell is 10 cm deep): ≥ 1 000.
    assert!(peak >= 1_000, "soil peak {peak} mg/kg");
}
#[test]
fn ammonia_is_the_same_by_the_minute_or_by_the_day() {
    // The exact first-order share: a week of minute steps against day steps.
    // A carcass over a week, day steps against minute steps: what it
    // respires, the water it dries off, its ammonia and the soil's peak
    // ammonium agree within ~1 % (the lead's rule for step sizes).
    let d = ammonia_run(celsius(20), 7, false);
    let m = ammonia_run(celsius(20), 7, true);
    for (what, a, b, tol) in [("ammonia (ppm)", d.1, m.1, 10), ("soil peak", d.2, m.2, 30), ("respired", d.3, m.3, 10), ("dried", d.4, m.4, 10)] {
        eprintln!("{what}: by the day {a}, by the minute {b} ({:+.2} %)", (a - b) as f64 * 100.0 / b as f64);
        assert!(b > 0 && (a - b).abs() * 1_000 <= b * tol, "{what}: by the day {a}, by the minute {b}");
    }
}

/// A pig-sized carcass on soil at `t` in the open, insects (the blowfly
/// larvae stand-in) on or off: the organic matter left (‰) after each day.
fn open_carcass(t: Temperature, insects: bool, days: i64) -> Vec<i64> {
    use fv_core::substance::SOIL;
    let mut w = World::new(10, 9, 6, 1, t);
    let (flesh, _) = subs::add_local(&mut w.subs);
    for y in 0..w.ny { for x in 0..w.nx { w.set(x, y, 0, Cell::solid_of(SOIL, 1000, 250, t, &w.subs)) } }
    for x in 3..7 { for y in 3..6 { for z in 1..3 { w.set(x, y, z, Cell::solid_of(flesh, 1000, 2_300, t, &w.subs)) } } }
    let mut sim = Sim::new(w, Sky::NIGHT);
    let organic = |sim: &Sim| -> i64 { let w = &sim.world; let mut s = 0; for z in 1..3 { for y in 3..6 { for x in 3..7 { let c = w.get(x, y, z); if subs::is_flesh(&w.subs, c.substance) { s += c.solid[fv_core::cell::VOLATILE].0 } } } } s };
    let o0 = organic(&sim);
    let mut rot = Rot::new();
    rot.params.insects = insects;
    rot.adopt_all(&sim);
    let mut out = Vec::new();
    for _ in 0..days {
        rot.advance(&mut sim, DAY_MS);
        out.push(organic(&sim) * 1_000 / o0);
    }
    assert_eq!(sim.energy_gap(), 0);
    assert_eq!(sim.mass_gap(), 0);
    rot.check(&sim).unwrap();
    eprintln!("{:.0} °C, insects {insects}: left ‰ by day {out:?}; eaten {} g", t.celsius_f64(), rot.eaten / 1_000_000);
    out
}

#[test]
fn blowfly_larvae_take_a_carcass_on_the_field_clock() {
    // Insect access at 20 °C (20 ADD a day): half the soft tissue gone by
    // ~140–180 ADD (days 7–9), 80 % by ~220–300 ADD (days 11–15), the
    // larvae leaving at ~240–270 ADD (Payne 1965; Woolf, Simmons & Singh
    // 2016; ±30 %). Insect-excluded, far slower (Payne: mummifies).
    let with = open_carcass(celsius(20), true, 30);
    let without = open_carcass(celsius(20), false, 30);
    let day = |v: &[i64], left: i64| v.iter().position(|&x| x <= left).map(|d| d as i64 + 1);
    let half = day(&with, 500).expect("half gone in 30 days");
    let most = day(&with, 200).expect("80 % gone in 30 days");
    assert!((6..=10).contains(&half), "half gone on day {half} (140–180 ADD: days 7–9)");
    assert!((9..=16).contains(&most), "80 % gone on day {most} (220–300 ADD: days 11–15)");
    assert!(without[14] > with[14] + 300, "without insects far more is left at day 15");
}

#[test]
fn a_lone_exposed_piece_dries_and_cools_alike_by_the_minute_or_by_the_day() {
    // One flesh cell on soil, five faces open (the case where evaporative
    // cooling against the air's warming could ring or run away on long
    // steps): a week by the minute against 6-hour sub-steps.
    use fv_core::substance::SOIL;
    let run = |minutes: bool| {
        let t = celsius(20);
        let mut w = World::new(5, 5, 4, 1, t);
        let (flesh, _) = subs::add_local(&mut w.subs);
        for y in 0..5 { for x in 0..5 { w.set(x, y, 0, Cell::solid_of(SOIL, 1000, 250, t, &w.subs)) } }
        w.set(2, 2, 1, Cell::solid_of(flesh, 1000, 2_300, t, &w.subs));
        let mut sim = Sim::new(w, Sky::NIGHT);
        let mut rot = Rot::new();
        rot.params.insects = false;
        rot.adopt_all(&sim);
        let mut temps = Vec::new();
        for _ in 0..7 {
            if minutes { for _ in 0..1_440 { rot.step(&mut sim, 60_000, fv_rot::book::Clock::Climate) } } else { rot.advance(&mut sim, DAY_MS) }
            temps.push(sim.world.get(2, 2, 1).solid_temperature(&sim.world.subs).0);
        }
        assert_eq!(sim.energy_gap(), 0);
        assert_eq!(sim.mass_gap(), 0);
        (rot.dried, temps)
    };
    let (d, td) = run(false);
    let (m, tm) = run(true);
    eprintln!("dried: by the day {d}, by the minute {m}; temperatures (mK) {td:?} / {tm:?}");
    assert!((d - m).abs() * 100 <= m, "dried within 1 %");
    for (a, b) in td.iter().zip(&tm) { assert!((a - b).abs() <= 300, "temperature within 0.3 K: {a} vs {b}") }
    assert!(tm[6] < celsius(20).0 - 500, "a wet piece runs cooler than the air");
}

#[test]
fn a_fresh_carcass_shows_its_coat_and_loses_it_as_it_rots() {
    use fv_core::substance::SOIL;
    use fv_draw::{Face, Growth};
    let t = celsius(20);
    let mut w = World::new(6, 6, 6, 1, t);
    let (flesh, _) = subs::add_local(&mut w.subs);
    for x in 0..6 { for y in 0..6 { for z in 0..2 { w.set(x, y, z, Cell::solid_of(SOIL, 1000, 250, t, &w.subs)) } } }
    for x in 2..4 { w.set(x, 2, 2, Cell::solid_of(flesh, 1000, 2_300, t, &w.subs)) }
    let mut sim = Sim::new(w, Sky::NIGHT);
    let mut rot = Rot::new();
    rot.adopt_all(&sim);
    let fur = |rot: &Rot, sim: &Sim| rot.covers(sim).into_iter().filter(|c| matches!(c.growth, Growth::Fur { .. })).collect::<Vec<_>>();
    // Fresh: a full coat on every exposed face, none on the shared one or
    // the one resting on the soil.
    let f0 = fur(&rot, &sim);
    assert_eq!(f0.len(), 2 * 4, "top and three open sides of each of the two cells");
    assert!(f0.iter().all(|c| c.amount == 255 && c.face != Face::Bottom && c.growth == Growth::Fur { coat: Growth::COAT }));
    assert!(f0.iter().all(|c| c.wet == 0), "a fresh coat is dry, however wet the flesh under it");
    // The animal's own coat colour.
    rot.set_coat([2, 2, 2], [90, 70, 50]);
    assert!(fur(&rot, &sim).iter().any(|c| c.at == [2, 2, 2] && c.growth == Growth::Fur { coat: [90, 70, 50] }));
    // A week on, the body's own fluids have fouled what coat is left.
    for _ in 0..7 { rot.advance(&mut sim, DAY_MS) }
    assert!(fur(&rot, &sim).iter().any(|c| c.wet > 100), "a rotting carcass's coat is matted");
    // A fortnight at 20 °C with insects: the coat has slipped to patches.
    for _ in 0..7 { rot.advance(&mut sim, DAY_MS) }
    assert_eq!((sim.energy_gap(), sim.mass_gap()), (0, 0));
    let f1 = fur(&rot, &sim);
    let mean = f1.iter().map(|c| c.amount as i64).sum::<i64>() / f1.len().max(1) as i64;
    eprintln!("coat after 14 days at 20 °C: {} faces, mean amount {mean}", f1.len());
    assert!(mean < 200, "the coat has slipped as the carcass rotted ({mean})");
}

/// Two cells of carcass, one on the other, lying on `under` (over soil).
fn lying_on(under: u8) -> (Sim, Rot) {
    use fv_core::substance::SOIL;
    let t = celsius(15);
    let mut w = World::new(7, 7, 10, 1, t);
    let (flesh, _) = subs::add_local(&mut w.subs);
    for x in 0..7 { for y in 0..7 {
        for z in 0..5 { w.set(x, y, z, Cell::solid_of(SOIL, 1000, 100, t, &w.subs)) }
        if under != SOIL { w.set(x, y, 5, Cell::solid_of(under, 1000, 300, t, &w.subs)) }
    } }
    let z = if under == SOIL { 5 } else { 6 };
    for k in 0..2 { w.set(3, 3, z + k, Cell::solid_of(flesh, 1000, 2_300, t, &w.subs)) }
    let sim = Sim::new(w, Sky::NIGHT);
    let mut rot = Rot::new();
    rot.adopt_all(&sim);
    (sim, rot)
}

fn body(sim: &Sim) -> Vec<Cell> { sim.world.cells.iter().filter(|c| subs::is_flesh(&sim.world.subs, c.substance)).copied().collect() }

#[test]
fn a_carcass_on_turf_drains_into_the_soil_as_one_on_bare_soil_does() {
    use fv_core::cell::VOLATILE;
    use fv_core::substance::{GRASS, SOIL};
    let run = |under: u8| {
        let (mut sim, mut rot) = lying_on(under);
        let soil = |sim: &Sim| (0..5).map(|z| sim.world.get(3, 3, z).water.0).sum::<i64>();
        let wet0 = soil(&sim);
        rot.advance(&mut sim, 30 * DAY_MS);
        assert_eq!((sim.energy_gap(), sim.mass_gap(), sim.first_impossible()), (0, 0, None));
        rot.check(&sim).unwrap();
        let n: i64 = rot.patches.iter().filter(|(k, p)| p.kind == Kind::Soil && k[2] == 4).map(|(_, p)| { let p = p.work(); p.nh4 + p.no3 }).sum();
        let fullest = (0..5usize).flat_map(|z| (0..49usize).map(move |k| [k % 7, k / 7, z])).map(|p| { let c = sim.world.get(p[0], p[1], p[2]); c.water.0 * 1_000 / c.water_capacity(&sim.world.subs).0 }).max().unwrap();
        eprintln!("fullest soil: {fullest} ‰ of its pores");
        assert!(fullest <= book::DRAIN_TO, "{fullest} ‰: wetter than decomposers like");
        (body(&sim).iter().map(|c| c.solid[VOLATILE].0).sum::<i64>(), n, soil(&sim) - wet0)
    };
    let (bare, turf) = (run(SOIL), run(GRASS));
    eprintln!("30 days at 15 °C, soft tissue left, mineral N in the soil, water run into it (µg): on soil {bare:?}, on turf {turf:?}");
    assert!((bare.0 - turf.0).abs() * 100 < bare.0 * 5, "rots alike");
    assert!(turf.1 * 100 > bare.1 * 80, "and feeds the soil");
    assert!(bare.2 > 0 && turf.2 > 0, "its water runs into the ground");
}

#[test]
fn remains_darken_then_dry_to_leather_or_if_kept_damp_come_down_to_pale_bone() {
    use fv_core::cell::VOLATILE;
    use fv_core::substance::GRASS;
    for damp in [false, true] {
        let (mut sim, mut rot) = lying_on(GRASS);
        // No rain falls in a box: "damp" is remains in air that dries nothing.
        if damp { damp_air(&mut sim) }
        // The dry one out of insects' reach, or beetles would finish it.
        rot.params.insects = damp;
        let start: i64 = body(&sim).iter().map(|c| c.solid[VOLATILE].0).sum();
        let mut seen = Vec::new();
        for day in 1..=540 {
            rot.advance(&mut sim, DAY_MS);
            for c in body(&sim) {
                let x = sim.world.subs[c.substance as usize].name;
                if !seen.contains(&x) { eprintln!("damp {damp}: {x} from day {day}"); seen.push(x) }
            }
            if day == 3 { assert_eq!(seen, [subs::FLESH_NAME], "still fresh to look at") }
            if day % 30 == 0 { assert_eq!((sim.energy_gap(), sim.mass_gap(), sim.first_impossible()), (0, 0, None), "day {day}") }
        }
        rot.check(&sim).unwrap();
        let left = body(&sim).iter().map(|c| c.solid[VOLATILE].0).sum::<i64>() * 1_000 / start;
        let most = body(&sim).iter().map(|c| c.water.0 * 1_000 / c.solid_mass().0).max().unwrap();
        eprintln!("damp {damp}: {left} ‰ of the soft tissue left, water at most {most} ‰ of dry");
        let coats = rot.covers(&sim).iter().filter(|c| matches!(c.growth, fv_draw::Growth::Fur { .. })).count();
        if damp {
            assert_eq!(seen, [subs::FLESH_NAME, subs::REMAINS_NAME, subs::BONE_NAME], "in that order");
            assert_eq!(coats, 0, "no coat on bone");
            // Drawn pale: rotted away, not burnt.
            let view = fv_core::view::Viewer::new().view_sim(&sim);
            assert!(view.cells.iter().filter(|c| subs::is_bone(&sim.world.subs, c.substance)).all(|c| c.char == 0), "bone isn't drawn charred");
            assert!(most < 800, "bone lets the water go: {most} ‰");
        } else {
            assert_eq!(seen, [subs::FLESH_NAME, subs::REMAINS_NAME]);
            assert!(left > 60 && most < 300, "too dry to rot on");
        }
    }
}

/// Rain wets a carcass, so remains that dried to leather rot on. In real
/// weather, day by day (RAF Lyneham, Wiltshire, from January 1962: measured
/// rain and temperature; humidity from ERA5's dew point: `fv-weather/README.md`),
/// a small body comes to bone within a year and a quarter whichever season it
/// dies in, and without the rain it never does.
/// (Insects kept away, so that only rain could: the beetles do it to dry
/// remains by themselves.)
#[test]
fn rain_on_dry_remains_wets_them_and_they_rot_on() {
    use fv_weather::Lyneham;
    let run = |died: u32, rain: bool| {
        let (mut sim, _) = lying_on(fv_core::substance::GRASS);
        let mut rot = Rot::new();
        rot.adopt_all(&sim);
        rot.params.insects = false;
        let mut bone = None;
        for d in 0..730 {
            let mut day = Lyneham::on(died + d);
            if !rain { (day.rain_um, day.snow_um) = (0, 0) }
            rot.weather_ahead([day]);
            rot.advance(&mut sim, DAY_MS);
            if bone.is_none() && body(&sim).iter().all(|c| subs::is_bone(&sim.world.subs, c.substance)) { bone = Some(d + 1) }
        }
        assert_eq!((sim.energy_gap(), sim.mass_gap(), sim.first_impossible()), (0, 0, None));
        rot.check(&sim).unwrap();
        eprintln!("died on day {died}, rain {rain}: bone after {bone:?} days");
        bone
    };
    for died in [15, 105, 196, 288] {
        assert!(run(died, true).is_some_and(|d| d < 456), "bone in a year and a quarter, died on day {died}");
        assert_eq!(run(died, false), None, "without rain it stays leather, died on day {died}");
    }
}

/// The rain a body and the soil under it get is the same however long the
/// skips, none falls through a roof, and the soil holds what ran into it.
#[test]
fn rain_is_the_same_however_its_skipped_and_stops_at_a_roof() {
    use fv_core::substance::{SOIL, STONE};
    let run = |um: i64, roof: bool, skip: i64| {
        let (mut sim, _) = lying_on(fv_core::substance::GRASS);
        if roof {
            let c = Cell::solid_of(STONE, 1000, 2, celsius(15), &sim.world.subs);
            for x in 0..7 { for y in 0..7 { sim.world.set(x, y, 9, c) } }
        }
        let mut sim = Sim::new(sim.world.clone(), Sky::NIGHT);
        let mut rot = Rot::new();
        rot.adopt_all(&sim);
        rot.rain_ahead(vec![um; 120]);
        let ground = |sim: &Sim| sim.world.cells.iter().filter(|c| c.substance == SOIL).map(|c| c.water.0).sum::<i64>();
        let wet = ground(&sim);
        for _ in 0..120 / skip { rot.advance(&mut sim, skip * DAY_MS) }
        assert_eq!((sim.energy_gap(), sim.mass_gap(), sim.first_impossible()), (0, 0, None));
        rot.check(&sim).unwrap();
        assert_eq!(ground(&sim) - wet, rot.watered + rot.seeped, "the soil holds what ran into it");
        // (Bare soil further off takes longer steps: `advance`.)
        (rot.wetted, rot.watered, body(&sim))
    };
    let once = run(2_200, false, 120);
    assert!(once.0 > 0);
    assert_eq!(run(2_200, false, 30), once);
    assert_eq!(run(2_200, true, 120).0, 0, "no rain under a roof");
}

/// How much rain a body takes in 30 days with `over` three cells above it.
fn wetted_under(over: u8) -> i64 {
    let (mut sim, _) = lying_on(fv_core::substance::GRASS);
    let c = Cell::solid_of(over, 1000, 100, celsius(15), &sim.world.subs);
    sim.world.set(3, 3, 9, c);
    let mut sim = Sim::new(sim.world.clone(), Sky::NIGHT);
    let mut rot = Rot::new();
    rot.adopt_all(&sim);
    rot.rain_ahead(vec![5_000; 30]);
    rot.advance(&mut sim, 30 * DAY_MS);
    assert_eq!((sim.energy_gap(), sim.mass_gap()), (0, 0));
    rot.wetted + rot.watered
}

#[test]
fn rain_gets_through_a_tree_to_a_body_but_not_through_stone() {
    use fv_core::substance::{LEAVES, STONE, WOOD};
    assert!(wetted_under(LEAVES) > 0 && wetted_under(WOOD) > 0);
    assert_eq!(wetted_under(STONE), 0);
}

/// A known gap: a plank can't be told from a branch, so a wooden roof keeps
/// neither a body nor the grass under it dry.
#[test]
#[should_panic(expected = "a wooden roof keeps the rain off")] // known-gaps/
fn a_wooden_roof_keeps_rain_off_a_body() {
    assert_eq!(wetted_under(fv_core::substance::WOOD), 0, "a wooden roof keeps the rain off");
}

/// Each day's rain falls on its own day, to the µg, whatever the steps; what
/// is given for later waits for it.
#[test]
fn a_days_rain_falls_on_its_day() {
    let (mut sim, mut rot) = lying_on(fv_core::substance::SOIL);
    // Dried out first, so that it takes all that comes.
    rot.params.insects = false;
    rot.advance(&mut sim, 200 * DAY_MS);
    assert_eq!(rot.wetted, 0, "none was given");
    rot.rain_ahead([0, 1_234, 0, 777]);
    let mut seen = Vec::new();
    for _ in 0..12 { rot.advance(&mut sim, DAY_MS / 2); seen.push(rot.wetted) }
    // One column: a µm on a mm² is a µg.
    assert_eq!(seen, [0, 0, 617, 1_234, 1_234, 1_234, 1_622, 2_011, 2_011, 2_011, 2_011, 2_011].map(|um| um * fv_core::substance::FACE_MM2 + if um == 1_622 { fv_core::substance::FACE_MM2 / 2 } else { 0 }));
    assert_eq!((sim.energy_gap(), sim.mass_gap()), (0, 0));
}

/// Bone is what's left of a body: ~7.5 % of it, fresh (ICRP 89's reference
/// man: 5.5 kg of bone in 73).
#[test]
fn bone_is_a_bodys_right_share() {
    let (mut sim, mut rot) = lying_on(fv_core::substance::GRASS);
    let weight = |sim: &Sim| body(sim).iter().map(|c| c.solid_mass().0 + c.water.0).sum::<i64>();
    let whole = weight(&sim);
    // Kept damp to the bone, then left to dry.
    let dry = sim.world.outside_air;
    damp_air(&mut sim);
    rot.advance(&mut sim, 540 * DAY_MS);
    sim.world.outside_air = dry;
    rot.advance(&mut sim, 60 * DAY_MS);
    let pm = weight(&sim) * 1_000 / whole;
    eprintln!("what's left weighs {pm} ‰ of the fresh body");
    assert!((60..=90).contains(&pm), "{pm} ‰");
    assert!(body(&sim).iter().all(|c| subs::is_bone(&sim.world.subs, c.substance)));
}

/// A flesh-shaped cell with `left` ‰ of its soft tissue, as `sub`.
fn part(sub: &str, left: i64, w: &World) -> Cell {
    let id = subs::id_of(&w.subs, sub).unwrap();
    let mut c = Cell::solid_of(subs::id_of(&w.subs, subs::FLESH_NAME).unwrap(), 1000, 0, w.ambient, &w.subs);
    c.solid[0] = Mass(c.solid[0].0 * left / 1_000);
    c.substance = id;
    c.set_temperature(w.ambient, &w.subs);
    c
}

#[test]
fn a_change_of_look_changes_neither_strength_nor_how_burnt_it_is_drawn() {
    let mut w = World::new(4, 4, 4, 1, celsius(15));
    subs::add_local(&mut w.subs);
    let kpa = |c: &Cell| c.integrity_permille(&w.subs) * w.subs[c.substance as usize].strength.compressive_kpa as i64 / 1_000;
    for (a, b, left) in [(subs::FLESH_NAME, subs::REMAINS_NAME, 250), (subs::REMAINS_NAME, subs::BONE_NAME, 60)] {
        let (x, y) = (kpa(&part(a, left, &w)), kpa(&part(b, left, &w)));
        eprintln!("{a} to {b} at {left} ‰ left: {x} to {y} kPa");
        assert!((x - y).abs() <= 1 + x / 5, "{a} to {b}: {x} to {y} kPa");
    }
    // Never too weak for the few cells of carcass that can lie on one.
    for (s, left) in [(subs::REMAINS_NAME, 60), (subs::BONE_NAME, 0)] { assert!(kpa(&part(s, left, &w)) >= 5, "{s}") }
    // Rot takes soft tissue down to 60 ‰: not drawn as burnt on the way.
    for left in [1_000, 250, 100, 60] {
        let mut v = w.clone();
        v.set(1, 1, 1, part(subs::REMAINS_NAME, left, &w));
        let sim = Sim::new(v, Sky::NIGHT);
        let view = fv_core::view::Viewer::new().view_sim(&sim);
        let id = subs::id_of(&sim.world.subs, subs::REMAINS_NAME).unwrap();
        let ch = view.cells.iter().find(|c| c.substance == id).unwrap().char;
        assert!(ch <= 5, "{left} ‰ left: drawn {ch}/255 charred");
    }
}

#[test]
fn remains_that_slump_onto_bone_are_dark_again_and_found_remains_arent_fresh() {
    let t = celsius(15);
    let mut w = World::new(5, 5, 8, 1, t);
    subs::add_local(&mut w.subs);
    for x in 0..5 { for y in 0..5 { for z in 0..2 { w.set(x, y, z, Cell::solid_of(fv_core::substance::SOIL, 1000, 100, t, &w.subs)) } } }
    let (b, r) = (part(subs::BONE_NAME, 30, &w), part(subs::REMAINS_NAME, 700, &w));
    w.set(2, 2, 2, b);
    w.set(2, 2, 3, r);
    let mut sim = Sim::new(w, Sky::NIGHT);
    let mut rot = Rot::new();
    rot.adopt_all(&sim);
    // Found lying there: judged by its bone and char, not taken for fresh.
    let left = |rot: &Rot, z| rot.rot_state([2, 2, z]).unwrap().left_permille;
    assert!((25..=35).contains(&left(&rot, 2)) && (690..=710).contains(&left(&rot, 3)), "{} {}", left(&rot, 2), left(&rot, 3));
    let furs = |rot: &Rot, sim: &Sim| rot.covers(sim).into_iter().filter(|c| matches!(c.growth, fv_draw::Growth::Fur { .. })).collect::<Vec<_>>();
    assert!(furs(&rot, &sim).iter().all(|c| c.amount < 255), "no whole coat on old remains");
    rot.advance(&mut sim, DAY_MS);
    assert!(rot.settled > 0, "slumped");
    let c = sim.world.get(2, 2, 2);
    assert_eq!(sim.world.subs[c.substance as usize].name, subs::REMAINS_NAME, "soft tissue on it again");
    assert_eq!((sim.energy_gap(), sim.mass_gap(), sim.first_impossible()), (0, 0, None));
}

/// A dead thing indoors dries into the room's air, not the weather's.
#[test]
fn under_a_roof_a_carcass_dries_by_the_rooms_own_air() {
    use fv_core::substance::{Gas, STONE};
    let run = |roof: bool| {
        let t = celsius(20);
        let mut w = World::new(5, 5, 6, 1, t);
        let (flesh, _) = subs::add_local(&mut w.subs);
        let subs = w.subs.clone();
        // The room's air is as damp as it gets.
        for c in w.cells.iter_mut() { c.gas[Gas::Vapour as usize] = Mass(fv_core::tables::tables().saturated_at(t)); c.set_temperature(t, &subs) }
        if roof { for x in 0..5 { for y in 0..5 { w.set(x, y, 5, Cell::solid_of(STONE, 1000, 0, t, &subs)) } } }
        w.set(2, 2, 2, Cell::solid_of(flesh, 1000, 2_300, t, &subs));
        let mut sim = Sim::new(w, Sky::NIGHT);
        let mut rot = Rot::new();
        rot.adopt(&sim, [2, 2, 2]);
        rot.advance(&mut sim, 3 * DAY_MS);
        rot.dried
    };
    let (inside, outside) = (run(true), run(false));
    eprintln!("dried in 3 days: {inside} µg in a damp room, {outside} in the open");
    assert!(outside > 0 && inside * 10 < outside);
}

/// The day (from 1) an open, pig-sized carcass on soil at `t` °C, in air at
/// `rh` ‰ of saturation, comes to bone (under `spoil::BONE_BELOW` of its soft
/// tissue), if it does in `days`; and what's left every 20 days (day, ‰).
fn to_bone(t: i64, rh: i64, insects: bool, days: i64) -> (Option<i64>, Vec<(i64, i64)>) { to_bone_under(Sky::NIGHT, t, rh, insects, days) }

/// [`to_bone`] under a given sky.
fn to_bone_under(sky: Sky, t: i64, rh: i64, insects: bool, days: i64) -> (Option<i64>, Vec<(i64, i64)>) {
    use fv_core::substance::Gas;
    // On 10 cm of soil, 40 × 30 cm and 20 cm high, in cells of any size.
    let k = (100 / fv_core::substance::CELL_MM) as usize;
    let mut w = World::new(10 * k, 9 * k, 6 * k, 1, celsius(t));
    let (flesh, _) = subs::add_local(&mut w.subs);
    let subs = w.subs.clone();
    let sat = fv_core::tables::tables().saturated_at(celsius(t));
    let ml = w.outside_air.gas_volume_ml(&subs);
    w.outside_air.gas[Gas::Vapour as usize] = Mass(sat * rh / 1_000 * ml / 1_000);
    w.outside_air.set_temperature(celsius(t), &subs);
    for z in 0..k { for y in 0..w.ny { for x in 0..w.nx { w.set(x, y, z, Cell::solid_of(fv_core::substance::SOIL, 1000, 250, celsius(t), &w.subs)) } } }
    for x in 3 * k..7 * k { for y in 3 * k..6 * k { for z in k..3 * k { w.set(x, y, z, Cell::solid_of(flesh, 1000, 2_300, celsius(t), &w.subs)) } } }
    let mut sim = Sim::new(w, sky);
    let mut rot = Rot::new();
    rot.params.insects = insects;
    rot.adopt_all(&sim);
    let soft = |sim: &Sim| body(sim).iter().map(|c| c.solid[fv_core::cell::VOLATILE].0).sum::<i64>();
    let start = soft(&sim);
    let (mut bone, mut at) = (None, Vec::new());
    for day in 1..=days {
        rot.advance(&mut sim, DAY_MS);
        let left = soft(&sim) * 1_000 / start;
        if day % 20 == 0 { at.push((day, left)) }
        if left < spoil::BONE_BELOW && bone.is_none() { bone = Some(day) }
    }
    assert_eq!((sim.energy_gap(), sim.mass_gap(), sim.first_impossible()), (0, 0, None));
    rot.check(&sim).unwrap();
    eprintln!("{t} °C, RH {} %, insects {insects}: bone on day {bone:?} ({:?} ADD); (day, ‰ left) {at:?}", rh / 10, bone.map(|d| d * t));
    (bone, at)
}

/// Dried remains don't lie for ever: larder beetles take what the larvae
/// left, and an open carcass comes to bone at about 1 300 degree-days above
/// 0 °C, a third either way (`Params::beetle_rate`). That band is for open,
/// drier air only (50 % humidity here): damp shade is quicker, below.
/// Without insects it mummifies.
#[test]
fn in_open_air_beetles_bring_dried_remains_to_bone_on_the_field_clock() {
    for t in [15, 20, 25] {
        let add = to_bone(t, 500, true, 200).0.expect("bone in 200 days") * t;
        assert!((870..=1_730).contains(&add), "{t} °C: bone at {add} ADD");
    }
    assert_eq!(to_bone(20, 500, false, 200).0, None, "mummified");
}

/// The cool end and a damp, shady place. Somewhere that never gets above
/// 8 °C dries a carcass to leather and keeps it: too dry for microbes, too
/// cold for insects (a real place at 10 °C on average has its summers). In
/// damp shade (90 % humidity) it stays wet enough for microbes to go on, and
/// comes to bone sooner than in the open. (Shade means humid air and nothing
/// else here: neither is in the sun, for which see the next test.)
#[test]
fn a_carcass_mummifies_in_lasting_cold_and_rots_away_in_damp_shade() {
    let (cold, left) = to_bone(8, 500, true, 400);
    let last = left.last().unwrap().1;
    assert!(cold.is_none() && (200..=400).contains(&last), "8 °C: bone {cold:?}, {last} ‰ left");
    let shade = to_bone(15, 900, true, 200).0.expect("bone in damp shade");
    let open = to_bone(15, 500, true, 200).0.expect("bone in the open");
    assert!(shade < open, "day {shade} in damp shade, day {open} in the open");
}

/// The sun warms and dries a carcass on the slow clock too, whether it stands in the sky
/// or comes with the days' weather.
#[test]
fn a_carcass_in_the_sun_rots_at_another_pace_than_one_in_the_shade() {
    let sun = Sky { sun_w_m2: 800, sky_w_m2: 100, ..Sky::NIGHT };
    let (lit, shaded) = (to_bone_under(sun, 15, 500, true, 80).1, to_bone(15, 500, true, 80).1);
    assert_ne!(lit, shaded, "the sun warms and dries a carcass");
}

/// How much warmer than the shade, and how much sooner gone, on Lyneham's days: pigs in the
/// sun near Saskatoon were 5.1 °C above the air in their dry stage in spring, in the shade
/// 2.1, and dry after 42 days against 46; in summer 0.1 below the air in the sun and 3.0 above in the
/// shade, and dry after 26 days in both
/// (Sharanowski, Walker & Anderson 2008, read; one logger to each). Nothing is fitted to it, and it
/// matches badly: ours are 5.4 above and 1.9 below in spring, 3.6 above and 1.5 below in summer, so
/// the sun adds 7.3 and 5.1 °C to ours where it added 3.0 to theirs and took 3.1 off. The bounds
/// here only say that the sun warms, by no more than 8 °C (README, "Pigs in sun and shade").
/// Under a roof there is no sun.
#[test]
fn the_sun_warms_a_carcass_by_a_few_degrees() {
    let run = |light: i64, roof: bool, died: u32| {
        let c = celsius(12);
        let k = (100 / fv_core::substance::CELL_MM) as usize;
        let mut w = World::new(10 * k, 9 * k, 6 * k, 1, c);
        let (flesh, _) = subs::add_local(&mut w.subs);
        let table = w.subs.clone();
        for z in 0..k { for y in 0..w.ny { for x in 0..w.nx { w.set(x, y, z, Cell::solid_of(fv_core::substance::SOIL, 1000, 250, c, &table)) } } }
        for x in 3 * k..7 * k { for y in 3 * k..6 * k { for z in k..3 * k { w.set(x, y, z, Cell::solid_of(flesh, 1000, 2_300, c, &table)) } } }
        if roof { for x in 0..w.nx { for y in 0..w.ny { w.set(x, y, 6 * k - 1, Cell::solid_of(fv_core::substance::STONE, 1000, 0, c, &table)) } } }
        let mut sim = Sim::new(w, Sky::NIGHT);
        let mut rot = Rot::new();
        rot.adopt_all(&sim);
        let soft = |sim: &Sim| body(sim).iter().map(|c| c.solid[fv_core::cell::VOLATILE].0).sum::<i64>();
        let had = soft(&sim);
        let (mut above, mut bone, mut half) = (0.0, None, None);
        for d in 0..90 {
            let day = fv_weather::Lyneham::on(died + d);
            rot.weather_ahead([fv_weather::Day { global_j: day.global_j * light, ..day }]);
            rot.advance(&mut sim, DAY_MS);
            let left = soft(&sim) * 1_000 / had;
            if left < 500 && half.is_none() { half = Some(d + 1) }
            if left < 250 && bone.is_none() { bone = Some(d + 1) }
            let n = body(&sim).len() as f64;
            if d >= 30 { above += body(&sim).iter().map(|c| mean_solid_temperature(c, &table).0 as f64 / 1_000.0 - 273.15).sum::<f64>() / n / 60.0 - day.air_mc as f64 / 1_000.0 / 60.0 }
        }
        assert_eq!((sim.energy_gap(), sim.mass_gap(), sim.first_impossible()), (0, 0, None));
        rot.check(&sim).unwrap();
        (above, half, bone, soft(&sim))
    };
    for (season, died) in [("spring", 120), ("summer", 172)] {
        let (sun, shade) = (run(1, false, died), run(0, false, died));
        eprintln!("{season}: °C above the air from day 30 on, day half and three quarters gone: in the sun {:.1}, {:?}, {:?}; in the shade {:.1}, {:?}, {:?}", sun.0, sun.1, sun.2, shade.0, shade.1, shade.2);
        assert!((1.0..=8.0).contains(&(sun.0 - shade.0)), "{:.1} °C warmer", sun.0 - shade.0);
        assert!(sun.1.unwrap() <= shade.1.unwrap());
        if season == "spring" { assert_eq!(run(1, true, died).3, run(0, true, died).3, "no sun under a roof") }
    }
}

/// A pig-sized body dried out and stalled for 80 days (18 °C, 45 % humidity,
/// a dry Highveld season; beetles kept off, to see the flies alone), then
/// `mm` of rain in a day and twelve days at `t` °C: soft tissue left (‰)
/// before and after, what maggots ate since (µg), and whether flies are back.
fn rewetted(mm: i64, t: i64, later_brood: i64) -> (i64, i64, i64, bool) {
    let c = celsius(18);
    let mut w = World::new(16, 16, 8, 1, c);
    let (flesh, _) = subs::add_local(&mut w.subs);
    for x in 0..16 { for y in 0..16 { for z in 0..3 { w.set(x, y, z, Cell::solid_of(fv_core::substance::SOIL, 1000, 100, c, &w.subs)) } } }
    for x in 4..10 { for y in 4..7 { for z in 3..5 { w.set(x, y, z, Cell::solid_of(flesh, 1000, 2_300, c, &w.subs)) } } }
    let mut sim = Sim::new(w, Sky::NIGHT);
    let mut rot = Rot::new();
    rot.adopt_all(&sim);
    (rot.params.beetle_rate, rot.params.later_brood) = (0, later_brood);
    let soft = |sim: &Sim| body(sim).iter().map(|c| c.solid[0].0).sum::<i64>();
    let whole = soft(&sim);
    let day = |t: i64, um: i64| fv_weather::Day { air_mc: t * 1_000, rain_um: um, rel_humidity_permille: 450, ..Default::default() };
    rot.weather_ahead((0..80).map(|_| day(18, 0)));
    rot.advance(&mut sim, 80 * DAY_MS);
    let (stalled, eaten) = (soft(&sim), rot.eaten);
    rot.weather_ahead((0..12).map(|d| day(t, if d == 0 { mm * 1_000 } else { 0 })));
    rot.advance(&mut sim, 12 * DAY_MS);
    assert_eq!((sim.energy_gap(), sim.mass_gap(), sim.first_impossible()), (0, 0, None));
    rot.check(&sim).unwrap();
    let back = rot.patches.values().any(|p| p.kind == Kind::Flesh && p.work().later);
    let out = (stalled * 1_000 / whole, soft(&sim) * 1_000 / whole, rot.eaten - eaten, back);
    eprintln!("{mm} mm at {t} °C: {} ‰ left when stalled, {} ‰ twelve days on, {} g eaten, flies back {}", out.0, out.1, out.2 / 1_000_000, out.3);
    out
}

/// Du Toit et al. 2024: pigs dried out and stalled had flies back, and
/// rotted on, within days of about 10 mm of water; kept dry they stayed as
/// they were.
#[test]
fn rain_sets_a_dried_stalled_body_rotting_again_and_flies_come_back() {
    let (dry, storm, cold) = (rewetted(0, 18, 200), rewetted(10, 18, 200), rewetted(10, 8, 200));
    assert!(!dry.3 && dry.2 == 0 && dry.0 - dry.1 <= 3, "kept dry: no flies, and it stays as it was");
    assert!(storm.3 && storm.2 > 0, "10 mm brings the flies back");
    assert!(storm.0 - storm.1 > 20, "and it rots on");
    assert!(!cold.3 && cold.2 == 0, "too cold for them to lay");
    // Without them it goes on by its microbes alone, more slowly. How big a
    // brood it is [U] matters: printed.
    let of = |brood| { let r = rewetted(10, 18, brood); r.0 - r.1 };
    let (none, half, whole, double) = (of(0), of(100), of(200), of(400));
    eprintln!("gone in the twelve days: {none} ‰ with no later brood, {half} / {whole} / {double} with one of 100 / 200 / 400 ‰");
    assert!(none > 5 && none < half && half <= whole && whole <= double);
}

/// Flies don't lay on leather, only on what is wet enough for their young
/// (`README.md`). A body that dried out through a long cold, dry season is
/// left alone when it warms, until rain wets it, as a donor's body in
/// Tennessee was: mummified over winter, first laid on 115 days after it was
/// put out, when spring rain had partly wetted it.
#[test]
fn flies_leave_a_body_mummified_in_the_cold_until_rain_wets_it() {
    let run = |mm: i64| {
        let c = celsius(8);
        let mut w = World::new(16, 16, 8, 1, c);
        let (flesh, _) = subs::add_local(&mut w.subs);
        for x in 0..16 { for y in 0..16 { for z in 0..3 { w.set(x, y, z, Cell::solid_of(fv_core::substance::SOIL, 1000, 100, c, &w.subs)) } } }
        for x in 4..10 { for y in 4..7 { for z in 3..5 { w.set(x, y, z, Cell::solid_of(flesh, 1000, 2_300, c, &w.subs)) } } }
        let mut sim = Sim::new(w, Sky::NIGHT);
        let mut rot = Rot::new();
        rot.adopt_all(&sim);
        rot.params.beetle_rate = 0;
        let day = |t: i64, um: i64| fv_weather::Day { air_mc: t * 1_000, rain_um: um, rel_humidity_permille: 450, ..Default::default() };
        rot.weather_ahead((0..300).map(|_| day(8, 0)));
        rot.advance(&mut sim, 300 * DAY_MS);
        assert_eq!(rot.eaten, 0, "too cold for flies");
        let wettest = body(&sim).iter().map(|c| spoil::moisture(c, &sim.world.subs)).max().unwrap();
        let soft = |sim: &Sim| body(sim).iter().map(|c| c.solid[0].0).sum::<i64>();
        let before = soft(&sim);
        rot.weather_ahead((0..20).map(|d| day(18, if d == 0 { mm * 1_000 } else { 0 })));
        rot.advance(&mut sim, 20 * DAY_MS);
        assert_eq!((sim.energy_gap(), sim.mass_gap(), sim.first_impossible()), (0, 0, None));
        rot.check(&sim).unwrap();
        eprintln!("mummified at 8 °C (wettest cell {wettest} ‰), then 18 °C with {mm} mm: {} g eaten, {} ‰ of what was left gone", rot.eaten / 1_000_000, 1_000 - soft(&sim) * 1_000 / before);
        rot.eaten
    };
    assert_eq!(run(0), 0, "none on leather");
    assert!(run(10) > 0, "rain brings them");
}

/// One cell of carcass on soil under open sky, `organic` µg of soft tissue
/// (as much as a cell holds, at most) with `moisture` ‰ of water, in air at `rh` ‰: what lies there and its rot.
fn a_small_body(t: i64, rh: i64, organic: i64, moisture: u32) -> (Sim, Rot) { a_body_in(2..3, t, rh, organic, moisture) }

/// As [`a_small_body`], shared evenly among the cells `along` a row.
fn a_body_in(along: std::ops::Range<usize>, t: i64, rh: i64, organic: i64, moisture: u32) -> (Sim, Rot) {
    use fv_core::substance::Gas;
    let mut w = World::new(5, 5, 4, 1, celsius(t));
    let (flesh, _) = subs::add_local(&mut w.subs);
    let table = w.subs.clone();
    let sat = fv_core::tables::tables().saturated_at(celsius(t));
    let ml = w.outside_air.gas_volume_ml(&table);
    w.outside_air.gas[Gas::Vapour as usize] = Mass(sat * rh / 1_000 * ml / 1_000);
    w.outside_air.set_temperature(celsius(t), &table);
    for y in 0..5 { for x in 0..5 { w.set(x, y, 0, Cell::solid_of(fv_core::substance::SOIL, 1000, 250, celsius(t), &table)) } }
    let full = Cell::solid_of(flesh, 1000, moisture as _, celsius(t), &table).solid[fv_core::cell::VOLATILE].0;
    let each = organic as i128 / along.len() as i128;
    for x in along { w.set(x, 2, 1, Cell::solid_of(flesh, (each * 1_000 / full as i128).min(1_000) as _, moisture as _, celsius(t), &table)) }
    let sim = Sim::new(w, Sky::NIGHT);
    let mut rot = Rot::new();
    rot.adopt_all(&sim);
    (sim, rot)
}

/// The first week of a dead bird, chick or hen: 90 of them, in three sizes, on
/// the semi-arid eastern Canaries in March, flies free to come. Those not yet
/// past bloat had lain less than three days; by the seventh their soft tissue was
/// going, with maggots at work, and on average not yet gone, whatever their size
/// (Moraleda, Gómez-Catasús, Schuster & Carrascal 2022). Past the first week
/// they had too few small ones left to say. The chicks are given only as
/// under 100 g; ours of 40 g is done about a day sooner than theirs.
#[test]
fn a_dead_bird_big_or_small_is_past_bloat_and_not_yet_bone_in_a_week() {
    for (grams, rh) in [60, 80, 1_000].into_iter().flat_map(|g| [(g, 400), (g, 700)]) {
        let (mut sim, mut rot) = a_small_body(18, rh, grams * 235_500, 2_300);
        rot.advance(&mut sim, DAY_MS);
        let first = rot.rot_state([2, 2, 1]).unwrap();
        rot.advance(&mut sim, 6 * DAY_MS);
        let week = rot.rot_state([2, 2, 1]).unwrap();
        eprintln!("{grams} g, {} % humidity: {:?} on day 1, {:?} on day 7 ({} ‰ left)", rh / 10, first.stage, week.stage, week.left_permille);
        assert!(first.stage <= Stage::Bloat);
        assert!(matches!(week.stage, Stage::Active | Stage::Advanced), "{grams} g, {} %: {:?}", rh / 10, week.stage);
    }
}

/// A mouse in summer: dead rodents left out in England in summer and autumn
/// were found by flies at once, and "within 7-8 d a corpse is reduced to a
/// residue of bones and hair", its maggots crowded and short of food (Putman
/// 1977). At 16 °C and 75 % humidity, an English summer's.
#[test]
fn maggots_clear_a_dead_mouse_in_about_a_week() {
    for grams in [20, 30] {
        let (mut sim, mut rot) = a_small_body(16, 750, grams * 235_500, 2_300);
        let bone = (1..=30).find(|_| { rot.advance(&mut sim, DAY_MS); rot.rot_state([2, 2, 1]).is_none_or(|s| s.left_permille < spoil::BONE_BELOW) });
        eprintln!("a mouse of {grams} g at 16 °C, 75 % humidity: bone on day {bone:?}");
        assert!(bone.is_some_and(|d| (5..=9).contains(&d)));
    }
}

/// Maggots grow and eat no faster above 25 °C, and not at all above 34 °C, as on a body
/// beside a fire (Rivers 2024; Chen et al. 2026).
#[test]
fn maggots_eat_no_faster_in_great_heat() {
    let eaten = |t: i64| {
        let (mut sim, mut rot) = a_small_body(t, 750, 1_000 * 235_500, 2_300);
        rot.advance(&mut sim, 4 * DAY_MS);
        (rot.eaten, rot.patches[&[2, 2, 1]].larvae)
    };
    let at = [20, 25, 33, 36, 60].map(|t| (t, eaten(t)));
    eprintln!("µg eaten in four days, and the maggots' clock: {at:?}");
    let [cool, warm, hot, hotter, fire] = at.map(|a| a.1);
    assert!(cool.0 > 0 && cool.0 < warm.0);
    assert_eq!((warm.1, hot.1), (96, 96), "24 degree-days a day at 25 °C and above");
    assert!(hot.0 <= warm.0, "{hot:?} at 33 °C, {warm:?} at 25");
    assert_eq!((hotter.0, fire.0), (0, 0));
}

/// Heat kills them: a body heated through (its flesh at 60 °C for a minute) while they feed
/// has none left, loses no more to them while it is hot, and is laid on afresh once
/// it cools. Without that minute the first brood feeds on.
#[test]
fn cooking_a_body_kills_the_maggots_on_it() {
    let run = |cooked: bool| {
        let (mut sim, mut rot) = a_small_body(20, 750, 1_000 * 235_500, 2_300);
        rot.advance(&mut sim, 5 * DAY_MS);
        let (age, eaten) = (rot.patches[&[2, 2, 1]].larvae, rot.eaten);
        assert!(age > 80 && eaten > 0);
        let to = |sim: &mut Sim, tc: i64| {
            let mut w = sim.world.clone();
            let mut c = *w.get(2, 2, 1);
            c.set_temperature(celsius(tc), &w.subs);
            w.set(2, 2, 1, c);
            *sim = Sim::new(w, Sky::NIGHT);
        };
        if cooked { to(&mut sim, 60) }
        rot.step(&mut sim, 60_000, book::Clock::Local);
        let hot = (rot.patches[&[2, 2, 1]].work().larvae, rot.eaten - eaten);
        if cooked { to(&mut sim, 20) }
        rot.advance(&mut sim, DAY_MS);
        rot.check(&sim).unwrap();
        assert_eq!((sim.energy_gap(), sim.mass_gap(), sim.first_impossible()), (0, 0, None));
        (hot, rot.patches[&[2, 2, 1]].larvae)
    };
    let (cooked, raw) = (run(true), run(false));
    eprintln!("maggots' clock and what they ate in the hot minute, then their clock a day on: cooked {cooked:?}, raw {raw:?}");
    assert_eq!(cooked.0, (0, 0), "dead");
    assert_eq!(cooked.1, 19, "a fresh brood, a day old at 20 °C");
    assert!(raw.0.0 > 0 && raw.1 > 100, "undisturbed");
}

/// Piglets put out in the cool half of the year: Dutch ones of 0.8 to 2.7 kg, caged at
/// Den Ham from 2015 to 2019 (Biology 2023, 12:1164, read), were past active decay 38
/// days on in spring; in winter they were still in it after 38 days, and past it by 92.
/// Ours, of 1.75 kg, lies out on Lyneham's real days, a mean of twelve years. Maggots
/// that grew only above 9 °C left half of a spring one.
#[test]
fn a_piglet_goes_in_a_cool_spring_and_a_winter_as_dutch_ones_did() {
    let c = celsius(8);
    let left = |died: u32| {
        // Two cells of 10 cm side by side, or the sixteen of 5 cm in their place.
        let k = 100 / fv_core::substance::CELL_MM as usize;
        let mut w = World::new(8 * k, 7 * k, 5 * k, 1, c);
        let (flesh, _) = subs::add_local(&mut w.subs);
        let table = w.subs.clone();
        for z in 0..2 * k { for y in 0..7 * k { for x in 0..8 * k { w.set(x, y, z, Cell::solid_of(fv_core::substance::SOIL, 1000, 250, c, &table)) } } }
        let full = Cell::solid_of(flesh, 1000, 2_300, c, &table);
        let each = 1_750_000_000 * 1_000 / (2 * k * k * k) as i64 / (full.solid_mass().0 + full.water.0);
        assert!(each <= 1_000);
        for z in 2 * k..3 * k { for y in 3 * k..4 * k { for x in 3 * k..5 * k { w.set(x, y, z, Cell::solid_of(flesh, each as _, 2_300, c, &table)) } } }
        let mut sim = Sim::new(w, Sky::NIGHT);
        let mut rot = Rot::new();
        rot.adopt_all(&sim);
        let soft = |sim: &Sim| body(sim).iter().map(|c| c.solid[fv_core::cell::VOLATILE].0).sum::<i64>();
        let had = soft(&sim);
        [0..38, 38..92].map(|days| {
            for d in days { rot.weather_ahead([fv_weather::Lyneham::on(died + d)]); rot.advance(&mut sim, DAY_MS) }
            soft(&sim) * 1_000 / had
        })
    };
    let mean = |doy: u32| {
        let years: Vec<_> = (0..12).map(|y| left(y * 365 + doy)).collect();
        [0, 1].map(|k| years.iter().map(|y| y[k]).sum::<i64>() / 12)
    };
    let (spring, winter) = (mean(79), mean(354));
    eprintln!("‰ of a piglet left after 38 and 92 days: put out on 21 March {spring:?}, on 21 December {winter:?}");
    let stage = |left: i64| spoil::stage(spoil::FLESH, i32::MAX, left);
    assert!(stage(spring[0]) >= Stage::Advanced);
    assert_eq!(stage(winter[0]), Stage::Active);
    assert!(stage(winter[1]) >= Stage::Advanced);
}

/// With flies about, a dead tit is bone within ten days however dry the air:
/// dead rodents of its size were in 7 to 8 (Putman 1977), and small birds had
/// their maggots at work by day 7 (Moraleda and others 2022).
#[test]
fn maggots_clear_a_dead_tit_within_ten_days() {
    for rh in [300, 700, 850] {
        let (mut sim, mut rot) = a_small_body(17, rh, 4_280_000, 2_300);
        let bone = (1..=30).find(|_| { rot.advance(&mut sim, DAY_MS); rot.rot_state([2, 2, 1]).is_none_or(|s| s.left_permille < spoil::BONE_BELOW) });
        eprintln!("a dead tit at 17 °C, {} % humidity: bone on day {bone:?}", rh / 10);
        assert!(bone.is_some_and(|d| d <= 10), "{rh}: {bone:?}");
        assert_eq!((sim.energy_gap(), sim.mass_gap(), sim.first_impossible()), (0, 0, None));
        rot.check(&sim).unwrap();
    }
}

/// The fat a small body has mixed into its flesh is told apart there: it takes up no water
/// and rots as fat, so the lean is as wet as without it, and maggots get through nearly all
/// of both before the bird is leather. (A gram of fat lies there as 2.5 g of flesh, which
/// holds its energy.)
#[test]
fn fat_mixed_into_a_small_body_is_not_dry_meat() {
    use fv_core::cell::VOLATILE;
    let (sim, _) = a_small_body(17, 350, 4_280_000, 2_300);
    let bone_by = |sim: Sim| {
        let (mut sim, mut rot) = (sim, Rot::new());
        rot.adopt_all(&sim);
        let p = rot.patches[&[2, 2, 1]];
        rot.advance(&mut sim, 6 * DAY_MS);
        let left = rot.rot_state([2, 2, 1]).map_or(0, |s| s.left_permille);
        assert_eq!((sim.energy_gap(), sim.mass_gap(), sim.first_impossible()), (0, 0, None));
        rot.check(&sim).unwrap();
        (p, left)
    };
    let mut w = sim.world.clone();
    let mut c = *w.get(2, 2, 1);
    let (lean, fat) = (spoil::moisture(&c, &w.subs), 2_500_000);
    c.solid[VOLATILE].0 += fat;
    c.set_temperature(celsius(17), &w.subs);
    w.set(2, 2, 1, c);
    assert!((fv_core::hide::fat_in(&c, &w.subs) - fat).abs() < 1_000 && (spoil::moisture(&c, &w.subs) - lean).abs() <= 1, "{}", fv_core::hide::fat_in(&c, &w.subs));
    let ((alone, a), (with, b)) = (bone_by(sim), bone_by(Sim::new(w, Sky::NIGHT)));
    eprintln!("a dead tit in dry air has {a} ‰ left on day 6, with a gram of fat {b} ‰ (580 while it counted as dry meat)");
    assert_eq!(alone.pool[LIT_S], 0);
    assert!((with.pool[LIT_S] as i64 - fat).abs() < 1_000 && with.n.iter().sum::<u32>().abs_diff(alone.n.iter().sum()) < 200, "fat brings no nitrogen");
    // (What is left dries before they are done, as the last of a quail does, below.)
    assert!(a < spoil::BONE_BELOW && b < 200, "{a} and {b} ‰");
}

/// Food isn't fat. A cell of a dead body's flesh that holds only what was in its gut, and
/// has no bone in it, rots with flesh's nitrogen: half gone in a month and all of it in a
/// year, flies or none. (Taken for fat, it had no nitrogen, and without flies nearly a quarter was left.) The same
/// soft matter with the bone of lean tissue, as `fv_body::die::gut_parts` writes a meal, starts alike;
/// without flies that dries out before it is gone, as a small body does.
#[test]
fn food_alone_in_a_cell_rots_as_food_not_as_fat() {
    let g = fv_core::substance::CELL_MM.pow(3); // µg: a millionth of a cell's cm³, 1 g at 10 cm
    let run = |char: i64, insects: bool| {
        let c = celsius(15);
        let mut w = World::new(5, 5, 4, 1, c);
        let (flesh, _) = subs::add_local(&mut w.subs);
        let table = w.subs.clone();
        for y in 0..5 { for x in 0..5 { w.set(x, y, 0, Cell::solid_of(fv_core::substance::SOIL, 1000, 250, c, &table)) } }
        let mut food = Cell { substance: flesh, solid: [Mass(200 * g), Mass(char), Mass(60 * g)], water: Mass(600 * g), ..Cell::default() };
        food.set_temperature(c, &table);
        w.set(2, 2, 1, food);
        assert_eq!(fv_core::hide::fat_in(&food, &table), 0);
        let mut sim = Sim::new(w, Sky::NIGHT);
        let mut rot = Rot::new();
        rot.params.insects = insects;
        rot.adopt_all(&sim);
        let p = rot.patches[&[2, 2, 1]];
        let left: Vec<i64> = [30, 335].map(|d| { rot.advance(&mut sim, d * DAY_MS); let c = sim.world.get(2, 2, 1); if subs::is_tissue(&table, c.substance) { c.solid[0].0 / g } else { 0 } }).to_vec();
        assert_eq!((sim.energy_gap(), sim.mass_gap(), sim.first_impossible()), (0, 0, None));
        rot.check(&sim).unwrap();
        (p.pool[LIT_S], p.n.iter().map(|&n| n as i64).sum::<i64>() / (g / 1_000), left)
    };
    let bone = 200 * g * 60 / 785;
    for insects in [false, true] {
        let (food, lean) = (run(0, insects), run(bone, insects));
        eprintln!("200 g of food and of lean tissue, flies {insects}: fat, mg of nitrogen, g left after a month and a year: {food:?}, {lean:?}");
        assert_eq!((food.0, food.1), (0, lean.1), "no fat, and flesh's nitrogen");
        assert_eq!(lean.0, 0);
        assert!(food.2[0] < 120 && food.2[1] == 0, "{food:?}");
        if insects { assert!(lean.2[0] < 40 && lean.2[1] == 0, "maggots eat a meal with the rest: {lean:?}") }
    }
}

/// Without flies the same bird only dries or rots slowly. No source says how
/// fast, so this checks no pace: only that it never gains, and that the books
/// hold over a year.
#[test]
fn without_flies_a_dead_tit_only_ever_dwindles() {
    for rh in [300, 700, 850] {
        let (mut sim, mut rot) = a_small_body(17, rh, 4_280_000, 2_300);
        rot.params.insects = false;
        let left: Vec<i64> = (0..8).map(|_| { rot.advance(&mut sim, 50 * DAY_MS); rot.rot_state([2, 2, 1]).map_or(0, |s| s.left_permille) }).collect();
        eprintln!("a dead tit without flies at 17 °C, {} % humidity: {left:?} ‰ left every 50 days", rh / 10);
        assert!(left[0] < 1_000 && left.windows(2).all(|w| w[1] <= w[0]), "{rh}: {left:?}");
        assert_eq!((sim.energy_gap(), sim.mass_gap(), sim.first_impossible()), (0, 0, None));
        rot.check(&sim).unwrap();
    }
}

/// Soft tissue left (‰) after 20 days at 18 °C in dry air (40 % humidity) of a
/// body of `grams`.
fn left_in_dry_air(grams: i64) -> i64 {
    let (mut sim, mut rot) = a_small_body(18, 400, grams * 235_500, 2_300);
    rot.advance(&mut sim, 20 * DAY_MS);
    rot.rot_state([2, 2, 1]).map_or(0, |s| s.left_permille)
}

/// A rat that no scavenger can reach loses little in its first days: in three English
/// towns, May to September, about 5 % of its weight in 2 to 4 days where none found it,
/// and 9.6 % by ten caged controls (63 rats of 250 to 300 g; Inger et al. 2016, Ecology
/// and Evolution 6:7015, read). Ours is 257 g on Lyneham's real days, in one cell of
/// 10 cm or three of 5 cm. Not fitted. In the shade, as cages among town gardens may have been, and in the
/// open sun at 10 cm. (At 5 cm it lies along three cells, with half as much again of its skin
/// to the sun, and loses 10.7 % there: on the list of 5 cm gaps.)
#[test]
fn a_caged_rat_loses_as_little_in_three_days_as_in_english_towns() {
    use fv_weather::Lyneham;
    let weight = |sim: &Sim| body(sim).iter().fold((0, 0), |a, c| (a.0 + c.solid_mass().0 + c.water.0, a.1 + c.water.0));
    let along = if fv_core::substance::CELL_VOLUME_ML == 1_000 { 2..3 } else { 1..4 };
    for light in [0, 1] {
    let (mut lost, mut water, mut n) = (0.0, 0.0, 0.0);
    for year in 0..21 { for died in [125, 155, 185, 215, 245] {
        let (mut sim, mut rot) = a_body_in(along.clone(), 15, 750, 260 * 235_500, 2_300);
        let had = weight(&sim);
        assert!((250_000_000..=300_000_000).contains(&had.0), "a rat of {} µg", had.0);
        for d in 0..3 { let day = Lyneham::on(year * 365 + died + d); rot.weather_ahead([fv_weather::Day { global_j: day.global_j * light, ..day }]); rot.advance(&mut sim, DAY_MS) }
        let now = weight(&sim);
        lost += (had.0 - now.0) as f64 / had.0 as f64;
        water += (had.1 - now.1) as f64 / had.0 as f64;
        n += 1.0;
    } }
    let (lost, water) = (lost / n * 100.0, water / n * 100.0);
    eprintln!("a caged rat in the {} loses {lost:.1} % of its weight in three days, {water:.1} of it water", if light == 0 { "shade" } else { "sun" });
    assert!((5.0..=9.6).contains(&lost), "{lost:.1} % in three days");
    }
}

/// One batch of eggs is more than a small bird can feed, so it is eaten before
/// it can dry, even in dry air: with flies about, a smaller body goes sooner
/// (Simmons, Adlam & Moffatt 2010).
#[test]
fn a_small_bird_in_dry_air_is_gone_no_later_than_a_large_one() {
    let (tit, chick, hen) = (left_in_dry_air(18), left_in_dry_air(40), left_in_dry_air(1_000));
    eprintln!("left on day 20: {tit} ‰ of 18 g, {chick} ‰ of 40 g, {hen} ‰ of a kilogram");
    assert!(tit <= hen && chick <= hen, "a small bird is gone no later than a large one");
}

/// The wet inside of a drying body: next to nothing wetter than the whole in
/// a full cell, up to twice as wet in a body that is nearly all dried layer.
#[test]
fn a_small_body_stays_wetter_inside_than_on_the_whole() {
    use fv_core::hide::{moisture, moisture_inside};
    let share = |grams: i64, wet: u32| {
        let (sim, _) = a_small_body(18, 400, grams * 235_500, wet);
        moisture_inside(&sim.world, [2, 2, 1]) * 1_000 / moisture(sim.world.get(2, 2, 1), &sim.world.subs)
    };
    assert_eq!(share(120, 2_300), 1_000, "fresh: no dried layer yet");
    let (tit, quail, hen) = (share(18, 600), share(120, 600), share(1_000, 600));
    eprintln!("at 600 g of water a kg dry, the inside is {tit} / {quail} / {hen} ‰ of that for 18, 120 and 1 000 g");
    assert!(hen > 1_000 && hen < quail && quail < tit && tit <= 2_000);
}

/// A known gap, 24 December 2026: in dry air bodies of about 100 to 500 g end
/// a little slower than a large one. All are eaten alike to a third left (by
/// day 11), but the last of a smaller one dries before the maggots are done,
/// and beetles take months over it.
#[test]
#[should_panic(expected = "a quail is gone no later than a hen")] // fv-soak/known-gaps/
fn a_middling_bird_in_dry_air_is_gone_no_later_than_a_large_one() {
    let (quail, hen) = (left_in_dry_air(120), left_in_dry_air(1_000));
    eprintln!("left on day 20: {quail} ‰ of 120 g, {hen} ‰ of a kilogram");
    assert!(quail <= hen + 20, "a quail is gone no later than a hen");
}

/// A small body that dried before it could spoil isn't kept for ever: larder
/// beetles eat it as they do any dried meat, and it darkens to leather.
#[test]
fn beetles_take_a_body_that_dried_before_it_spoiled() {
    let (mut sim, mut rot) = a_small_body(20, 500, 4_280_000, 300);
    rot.advance(&mut sim, DAY_MS);
    assert_eq!(sim.world.subs[sim.world.get(2, 2, 1).substance as usize].name, subs::REMAINS_NAME, "leather to look at");
    rot.advance(&mut sim, 99 * DAY_MS);
    let s = rot.rot_state([2, 2, 1]).unwrap();
    eprintln!("dried before it spoiled: {} ‰ left on day 100", s.left_permille);
    assert!(!s.spoiled && s.left_permille < 850);
    assert_eq!((sim.energy_gap(), sim.mass_gap(), sim.first_impossible()), (0, 0, None));
    rot.check(&sim).unwrap();
}

/// `adopt_all` can be called again as things die: what is already rotting
/// goes on from where it was.
#[test]
fn adopting_everything_again_each_day_changes_nothing() {
    let run = |again: bool| {
        let (mut sim, mut rot) = a_small_body(17, 700, 200_000_000, 2_300);
        for _ in 0..15 {
            rot.advance(&mut sim, DAY_MS);
            if again { assert_eq!(rot.adopt_all(&sim), 0, "nothing new") }
        }
        (rot.rot_state([2, 2, 1]).unwrap(), *sim.world.get(2, 2, 1))
    };
    let once = run(false);
    assert!(once.0.left_permille < 900 && once.0.spoiled);
    assert_eq!(run(true), once);
}

/// Water one cell of carcass loses in a quarter of an hour at 17 °C and 50 %
/// humidity (µg), at night under a clear or a cloudy sky, played tick by
/// tick or skipped.
fn dried_in_a_quarter_hour(tick_by_tick: bool, organic: i64, moisture: u32, clear: bool) -> i64 {
    let (mut sim, mut rot) = a_small_body(17, 500, organic, moisture);
    let air = sim.world.outside_air;
    for z in 1..4 { for y in 0..5 { for x in 0..5 { if [x, y, z] != [2, 2, 1] { sim.world.set(x, y, z, air) } } } }
    let mut sim = Sim::new(sim.world.clone(), Sky { clear, ..Sky::NIGHT });
    let wet = sim.world.get(2, 2, 1).water.0;
    if tick_by_tick { for _ in 0..15 * 60 * 20 { sim.step(); rot.after_tick(&mut sim) } } else { rot.advance(&mut sim, 15 * 60_000) }
    assert_eq!((sim.energy_gap(), sim.mass_gap(), sim.first_impossible()), (0, 0, None));
    wet - sim.world.get(2, 2, 1).water.0
}

/// One rule dries a carcass at any speed: the engine leaves its water alone
/// below boiling (`fv_core::hide`).
#[test]
fn a_carcass_dries_alike_played_and_skipped() {
    // A full cell, part dried; a bird-sized body, fresh, under cloud (on a
    // clear night a known gap, below); and a cell a tenth
    // full (just enough to stop the air), which the engine warms less well
    // than the slow clock does, so that it dries more slowly played.
    for (organic, moisture, clear, within) in [(i64::MAX / 1_000_000, 1_000, true, 7), (4_280_000, 2_300, false, 7), (23_550_000, 2_300, true, 16)] {
        let organic = organic * fv_core::substance::CELL_VOLUME_ML / 1_000;
        let (played, skipped) = (dried_in_a_quarter_hour(true, organic, moisture, clear), dried_in_a_quarter_hour(false, organic, moisture, clear));
        eprintln!("dried in a quarter hour: played {} mg, skipped {} mg", played / 1_000, skipped / 1_000);
        assert!((played - skipped).abs() * 100 <= skipped * within, "a carcass dries as fast played as skipped");
    }
}

/// A known gap, 1 January 2027: the slow clock warms a carcass by the air
/// alone and has no heat lost to the sky. Played, a small bird (18 g) loses
/// that heat on a clear night, ends 2 °C cooler and dries 8 % slower; under
/// cloud the two agree (above). The 9 % is a guard so that the gap can't
/// grow unseen, not a bar.
#[test]
#[should_panic(expected = "a small bird dries as fast played as skipped on a clear night")] // fv-soak/known-gaps/
fn a_small_bird_dries_alike_played_and_skipped_on_a_clear_night() {
    let organic = 4_280_000 * fv_core::substance::CELL_VOLUME_ML / 1_000;
    let (played, skipped) = (dried_in_a_quarter_hour(true, organic, 2_300, true), dried_in_a_quarter_hour(false, organic, 2_300, true));
    eprintln!("dried in a quarter hour of a clear night: played {played} µg, skipped {skipped} µg");
    assert!((played - skipped).abs() * 100 <= skipped * 9, "guard: the gap has grown past 9 %");
    assert!((played - skipped).abs() * 100 <= skipped * 7, "a small bird dries as fast played as skipped on a clear night");
}

/// Below boiling fv-rot dries a carcass, at boiling the engine boils it. A
/// cell put in at a temperature either side of 100 °C loses the same as it
/// comes to 100 °C from either side: above, only what its heat beyond boiling
/// pays for comes on top (so the loss bends there, and doesn't jump).
#[test]
fn a_heated_carcass_goes_from_drying_to_boiling_without_a_break() {
    let lost = |mc: i64| {
        let (sim, mut rot) = a_small_body(17, 500, i64::MAX / 1_000, 2_300);
        let mut w = sim.world.clone();
        let mut c = *w.get(2, 2, 1);
        c.set_temperature(Temperature(273_150 + mc), &w.subs);
        w.set(2, 2, 1, c);
        let mut sim = Sim::new(w, Sky::NIGHT);
        for _ in 0..60 * 20 { sim.step(); rot.after_tick(&mut sim) }
        assert_eq!((sim.energy_gap(), sim.mass_gap(), sim.first_impossible()), (0, 0, None));
        let beyond = c.solid_capacity(&sim.world.subs).0 as f64 * (mc - 100_000).max(0) as f64 / 1e6; // µJ
        let now = sim.world.get(2, 2, 1);
        ((c.water.0 - now.water.0) as f64 / 1e6, beyond / 2_257.0 / 1e6, now.solid_temperature(&sim.world.subs).0 - 273_150)
    };
    let at = [96_000, 98_000, 99_000, 99_900, 100_100, 101_000, 102_000, 104_000];
    let got = at.map(lost);
    for (t, (l, flash, end)) in at.iter().zip(&got) { eprintln!("from {:.1} °C, a minute on: {l:.3} g gone, {flash:.3} g of it by its heat beyond boiling; now {:.2} °C", *t as f64 / 1e3, *end as f64 / 1e3) }
    assert!(got.windows(2).all(|w| w[1].0 > w[0].0), "hotter loses more");
    let (under, over) = (got[3].0, got[4].0 - got[4].1);
    assert!((over / under - 1.0).abs() < 0.03, "the two rules meet at 100 °C: {under:.3} g under, {over:.3} g over it");
}

/// With no rot at all a body dries just the same: the engine does it itself
/// (as in the sandbox before anyone skips ahead).
#[test]
fn a_body_dries_the_same_with_no_rot_running() {
    for (organic, moisture) in [(i64::MAX / 1_000, 1_000), (4_280_000, 2_300)] {
        let run = |with: bool| {
            let (sim, mut rot) = a_small_body(17, 500, organic, moisture);
            let mut sim = Sim::new(sim.world.clone(), Sky::NIGHT);
            let wet = sim.world.get(2, 2, 1).water.0;
            for _ in 0..5 * 60 * 20 { sim.step(); if with { rot.after_tick(&mut sim) } }
            assert_eq!((sim.energy_gap(), sim.mass_gap(), sim.first_impossible()), (0, 0, None));
            wet - sim.world.get(2, 2, 1).water.0
        };
        let (with, without) = (run(true), run(false));
        eprintln!("dried in five minutes: {} mg with rot, {} mg without", with / 1_000, without / 1_000);
        assert!(without > 0 && (with - without).abs() * 100 <= with, "the same, rot or no rot");
    }
}

/// A thin piece whose surface is held over 100 °C while its inside is cooler:
/// it boils and doesn't dry as well, so it loses what boiling alone takes.
#[test]
fn a_piece_boiling_at_its_surface_isnt_dried_as_well() {
    let lost = |sealed: bool| {
        let (sim, _) = a_small_body(17, 500, 4_280_000, 2_300);
        let mut w = sim.world.clone();
        // Sealed: a hide that lets nothing through, so only boiling is left.
        if sealed { for s in w.subs.iter_mut() { s.hide.through_20 = 0 } }
        let mut sim = Sim::new(w, Sky::NIGHT);
        let wet = sim.world.get(2, 2, 1).water.0;
        for _ in 0..60 * 20 {
            let mut c = *sim.world.get(2, 2, 1);
            let (skin, core) = (c.skin_capacity(&sim.world.subs), c.core_capacity(&sim.world.subs));
            c.skin = skin * Temperature(273_150 + 104_000);
            c.solid_energy = core * Temperature(273_150 + 90_000);
            sim.world.set(2, 2, 1, c);
            sim.step();
        }
        wet - sim.world.get(2, 2, 1).water.0
    };
    let (both, boiling) = (lost(false), lost(true));
    eprintln!("a minute with its surface at 104 °C: {} mg gone, {} mg by boiling alone", both / 1_000, boiling / 1_000);
    assert!(boiling > 0 && (both - boiling).abs() * 100 <= boiling * 3);
}

/// A dried body buried in ground of `soil` ‰ water, at 10 °C: its water (‰ of its dry matter)
/// at first and after `days`, stepped by the minute or in one go; and its water, µg, then.
fn buried(soil: u32, days: i64, minutes: bool) -> (i64, i64, i64) {
    use fv_core::substance::SOIL;
    let t = celsius(10);
    let mut w = World::new(5, 5, 5, 1, t);
    let (flesh, _) = subs::add_local(&mut w.subs);
    for z in 0..5 { for y in 0..5 { for x in 0..5 { w.set(x, y, z, Cell::solid_of(SOIL, 1000, soil as _, t, &w.subs)) } } }
    w.set(2, 2, 2, Cell::solid_of(flesh, 1000, 200, t, &w.subs));
    let mut sim = Sim::new(w, Sky::NIGHT);
    let mut rot = Rot::new();
    rot.adopt_all(&sim);
    let wet = |sim: &Sim| spoil::moisture(sim.world.get(2, 2, 2), &sim.world.subs);
    let dry = wet(&sim);
    if minutes { for _ in 0..days * 24 * 60 { rot.step(&mut sim, 60_000, book::Clock::Climate) } } else { rot.advance(&mut sim, days * DAY_MS) }
    assert_eq!((sim.energy_gap(), sim.mass_gap(), sim.first_impossible()), (0, 0, None));
    rot.check(&sim).unwrap();
    (dry, wet(&sim), sim.world.get(2, 2, 2).water.0)
}

/// A body that dried before it was buried takes up water from wet ground, as real buried
/// ones follow the soil's water (Carter, Yellowlees & Tibbett 2010), as fast as its hide lets
/// water through (`fv_core::hide::soaked_up`; no measured rate of uptake was found), and by
/// the minute as in one go. In soil too dry for plants it stays dry.
#[test]
fn a_dried_body_buried_in_wet_soil_takes_up_water() {
    let (dry, wet, _) = buried(300, 30, false);
    let parched = buried(80, 30, false);
    eprintln!("a dried body a month in wet soil: {dry} to {wet} ‰ of water; in parched soil {}", parched.1);
    assert!(wet > dry, "wet soil wets a dried body");
    assert!(wet > 600, "no longer leather");
    assert!(parched.1 <= parched.0);
    // Bone holds little, and doesn't draw the ground dry to drain it below.
    let bone = {
        use fv_core::substance::SOIL;
        let t = celsius(10);
        let mut w = World::new(3, 3, 5, 1, t);
        subs::add_local(&mut w.subs);
        for z in 0..5 { for y in 0..3 { for x in 0..3 { w.set(x, y, z, Cell::solid_of(SOIL, 1000, 110, t, &w.subs)) } } }
        w.set(1, 1, 3, part(subs::BONE_NAME, 0, &w));
        let water = |s: &Sim| s.world.get(1, 1, 3).water.0;
        let mut sim = Sim::new(w, Sky::NIGHT);
        let mut rot = Rot::new();
        rot.adopt_all(&sim);
        rot.advance(&mut sim, 200 * DAY_MS);
        rot.check(&sim).unwrap();
        assert_eq!((sim.energy_gap(), sim.mass_gap(), sim.first_impossible()), (0, 0, None));
        let c = sim.world.get(1, 1, 3);
        assert!(water(&sim) <= book::tissue_holds(c, &sim.world.subs), "{} µg in bone", water(&sim));
        rot.seeped
    };
    assert_eq!(bone, 0, "µg drained through bone");
    let (minutes, once) = (buried(300, 5, true).2, buried(300, 5, false).2);
    assert!((minutes - once).abs() * 200 <= once, "{minutes} µg by the minute, {once} in one go");
}

/// Where a rabbit goes: Barton et al. 2019 (Food Webs) weighed 1 456 g
/// carcasses, the maggots on them and the soil under them for 20 days at a mean
/// of 23 °C. Nothing here is fitted to it: each share of the fresh body within
/// 8 points, in dry air and in middling (they give no humidity).
#[test]
fn a_rabbits_mass_goes_where_barton_found_it() {
    use fv_core::substance::{Gas, SOIL};
    for rh in [400, 600] {
        let t = celsius(23);
        let mut w = World::new(8, 8, 6, 1, t);
        let (flesh, _) = subs::add_local(&mut w.subs);
        let table = w.subs.clone();
        let sat = fv_core::tables::tables().saturated_at(t);
        let ml = w.outside_air.gas_volume_ml(&table);
        w.outside_air.gas[Gas::Vapour as usize] = Mass(sat * rh / 1_000 * ml / 1_000);
        w.outside_air.set_temperature(t, &table);
        for z in 0..2 { for y in 0..8 { for x in 0..8 { w.set(x, y, z, Cell::solid_of(SOIL, 1000, 150, t, &table)) } } }
        // Three cells, half full: 1 485 g.
        for x in 2..5 { w.set(x, 3, 2, Cell::solid_of(flesh, 500, 2_300, t, &table)) }
        let mut sim = Sim::new(w, Sky::NIGHT);
        let mut rot = Rot::new();
        rot.adopt_all(&sim);
        let weight = |sim: &Sim| body(sim).iter().map(|c| c.solid_mass().0 + c.water.0).sum::<i64>();
        let soil = |sim: &Sim| sim.world.cells.iter().filter(|c| c.substance == SOIL).map(|c| c.water.0).sum::<i64>();
        let (whole, ground) = (weight(&sim), soil(&sim));
        rot.advance(&mut sim, 20 * DAY_MS);
        assert_eq!((sim.energy_gap(), sim.mass_gap(), sim.first_impossible()), (0, 0, None));
        let pc = |v: i64| v as f64 * 100.0 / whole as f64;
        let got = [("evaporated", pc(rot.dried), 45.0), ("maggots", pc(rot.eaten / 3 + rot.carried), 22.0), ("remains", pc(weight(&sim)), 9.3), ("water into the soil", pc(soil(&sim) - ground), 9.2)];
        for (what, mine, theirs) in got { eprintln!("humidity {} %: {what} {mine:.1} % of the fresh body (Barton {theirs} %)", rh / 10) }
        for (what, mine, theirs) in got { assert!((mine - theirs).abs() <= 8.0, "humidity {} %: {what} {mine:.1} %, not {theirs} %", rh / 10) }
    }
}

/// Bodies rot at the paces in `fv-rot-rates`, which the wildlife's valley shares: a rate changed here alone would make two rot models again.
#[test]
fn the_paces_are_the_shared_ones() {
    use fv_rot_rates as shared;
    let p = Params::default();
    let paces = [p.k_flesh, p.k_fat, p.k_food];
    assert_eq!(paces, [shared::FLESH_A_YEAR_MILLI, shared::FAT_A_YEAR_MILLI, shared::FOOD_A_YEAR_MILLI].map(shared::per_year_milli));
    assert_eq!(p.larvae_rate, shared::LARVAE_RATE_PM);
}
