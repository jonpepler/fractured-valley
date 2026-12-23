//! Flesh and food spoil, and carcasses rot, on the literature's clocks
//! (decomposition note §4–5).

use fv_core::cell::Cell;
use fv_core::rad::Sky;
use fv_core::sim::Sim;
use fv_core::units::*;
use fv_core::world::World;
use fv_rot::kin::DAY_MS;
use fv_rot::*;

/// A single cell of flesh or food held at `t_c`, on the slow clock.
fn held(flesh: bool, moisture: i64, t_c: i64) -> (Sim, Rot) {
    let mut w = World::new(4, 4, 4, 1, celsius(t_c));
    let (fl, fo) = subs::add_local(&mut w.subs);
    let s = if flesh { fl } else { fo };
    w.set(1, 1, 1, Cell::solid_of(s, 1000, moisture, celsius(t_c), &w.subs));
    let sim = Sim::new(w, Sky::NIGHT);
    let mut rot = Rot::new();
    // The spoilage and decay clocks on their own: a lone 10 cm cube in the
    // air has six faces drying (a carcass's surface to volume is far
    // smaller), and the curves these test are for tissue that stays moist
    // (wrapped meat; insect-excluded decay before it dries).
    rot.params.carcass_drying = false;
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
    rot.params.carcass_drying = false;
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
    assert!(f0.iter().all(|c| c.wet > 200), "fresh tissue mats the coat");
    // The animal's own coat colour.
    rot.set_coat([2, 2, 2], [90, 70, 50]);
    assert!(fur(&rot, &sim).iter().any(|c| c.at == [2, 2, 2] && c.growth == Growth::Fur { coat: [90, 70, 50] }));
    // A fortnight at 20 °C with insects: the coat has slipped to patches.
    for _ in 0..14 { rot.advance(&mut sim, DAY_MS) }
    assert_eq!((sim.energy_gap(), sim.mass_gap()), (0, 0));
    let f1 = fur(&rot, &sim);
    let mean = f1.iter().map(|c| c.amount as i64).sum::<i64>() / f1.len().max(1) as i64;
    eprintln!("coat after 14 days at 20 °C: {} faces, mean amount {mean}", f1.len());
    assert!(mean < 200, "the coat has slipped as the carcass rotted ({mean})");
}
