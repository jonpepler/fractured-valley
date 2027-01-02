//! Water freezes and ice melts toward 0 °C, store by store, with the
//! latent heat booked exactly (`chem::freeze_and_melt`).
use fv_core::cell::Cell;
use fv_core::chem::{freeze_and_melt, MELT};
use fv_core::rad::Sky;
use fv_core::sim::Sim;
use fv_core::substance::*;
use fv_core::units::*;
use fv_core::world::World;

fn total(c: &Cell, subs: &[Substance]) -> i64 { c.thermal().0 + c.chemical(subs).0 }

/// Wet soil at −5 °C: its water freezes until the soil is back at 0 °C (the
/// latent heat warms it), every µJ accounted for.
#[test]
fn wet_soil_below_zero_freezes_until_it_holds_at_zero() {
    let subs = World::new(4, 4, 4, 9, celsius(0)).subs.clone();
    let mut c = Cell::solid_of(SOIL, 1000, 200, celsius(-5), &subs);
    let (water, e0) = (c.water, total(&c, &subs));
    assert!(water.0 > 0);
    freeze_and_melt(&mut c, &subs);
    assert_eq!(total(&c, &subs), e0, "energy exact");
    assert_eq!(c.water + c.ice, water, "water exact");
    assert!(c.ice.0 > 0 && c.water.0 > 0, "some froze, not all: {:?} ice, {:?} water", c.ice, c.water);
    for t in [c.surface_temperature(&subs), c.solid_temperature(&subs)] {
        // (Within 2 mK: the other store's step moves heat with rounding.)
        assert!((t.0 - MELT.0).abs() <= 20 && t.0 <= MELT.0 + 2, "held at 0 °C: {:.3} °C", t.celsius_f64());
    }
    // Run again: at rest.
    let before = c;
    freeze_and_melt(&mut c, &subs);
    assert!((c.ice.0 - before.ice.0).abs() <= 1_000, "at rest at 0 °C");
}

/// The same soil frozen hard at −20 °C with little water: all of it
/// freezes, and the latent heat leaves the soil still below 0 °C.
#[test]
fn dry_soil_far_below_zero_freezes_all_its_water() {
    let subs = World::new(4, 4, 4, 9, celsius(0)).subs.clone();
    let mut c = Cell::solid_of(SOIL, 1000, 5, celsius(-20), &subs);
    let (water, e0) = (c.water, total(&c, &subs));
    freeze_and_melt(&mut c, &subs);
    assert_eq!(total(&c, &subs), e0);
    assert_eq!((c.water, c.ice), (Mass(0), water), "all frozen");
    assert!(c.solid_temperature(&subs) < MELT);
}

/// Frozen soil at +5 °C: its ice melts, taking the latent heat, until it
/// is back at 0 °C; melting then freezing again returns the same cell.
#[test]
fn frozen_soil_above_zero_melts_until_it_holds_at_zero() {
    let subs = World::new(4, 4, 4, 9, celsius(0)).subs.clone();
    let mut c = Cell::solid_of(SOIL, 1000, 200, celsius(-5), &subs);
    // Freeze it all at −5 °C first, then warm it to +5 °C.
    let w = c.water;
    c.water = Mass(0);
    c.ice = w;
    c.set_temperature(celsius(5), &subs);
    let e0 = total(&c, &subs);
    freeze_and_melt(&mut c, &subs);
    assert_eq!(total(&c, &subs), e0);
    assert_eq!(c.water + c.ice, w);
    assert!(c.water.0 > 0 && c.ice.0 > 0, "some melted, not all");
    for t in [c.surface_temperature(&subs), c.solid_temperature(&subs)] {
        assert!((t.0 - MELT.0).abs() <= 20 && t.0 >= MELT.0 - 2, "held at 0 °C: {:.3} °C", t.celsius_f64());
    }
}

/// How much freezes is the latent heat: wet soil 2 K below zero freezes
/// about C·2 K / 334 J/g of its water.
#[test]
fn what_freezes_is_the_heat_below_zero_over_the_latent_heat() {
    let subs = World::new(4, 4, 4, 9, celsius(0)).subs.clone();
    let mut c = Cell::solid_of(SOIL, 1000, 200, celsius(-2), &subs);
    let cap = c.solid_capacity(&subs);
    freeze_and_melt(&mut c, &subs);
    let expect = (cap * Temperature(2_000)).0 / LATENT_HEAT_FUSION.0;
    assert!((c.ice.0 - expect).abs() * 100 <= expect * 3, "froze {} µg, about {expect} expected", c.ice.0);
}

/// A thin puddle on stone at −10 °C, under −10 °C air on a clear night,
/// freezes; the books stay exact every tick.
#[test]
fn a_thin_puddle_on_frozen_stone_freezes() {
    let cold = celsius(-10);
    let mut w = World::new(8, 8, 8, 9, cold);
    let subs = w.subs.clone();
    let stone = Cell::solid_of(STONE, 1000, 0, cold, &subs);
    for y in 0..8 { for x in 0..8 { for z in 0..3 { w.set(x, y, z, stone) } w.set(x, y, 3, Cell::puddle_um(200, celsius(1), &subs)) } }
    let water0: i64 = w.cells.iter().map(|c| c.water.0 + c.ice.0).sum();
    let mut sim = Sim::new(w, Sky { clear: true, ..Sky::NIGHT });
    sim.flow.wind_mean = [0, 0];
    let mut frozen_at = None;
    for t in 0..6_000 {
        sim.step();
        assert_eq!((sim.energy_gap(), sim.mass_gap()), (0, 0), "tick {t}: books");
        assert_eq!(sim.first_impossible(), None, "tick {t}");
        let (ice, water): (i64, i64) = (sim.world.get(4, 4, 3).ice.0, sim.world.get(4, 4, 3).water.0);
        if frozen_at.is_none() && ice > 0 && water * 10 < ice { frozen_at = Some(t) }
    }
    let ice: i64 = sim.world.cells.iter().map(|c| c.ice.0).sum();
    assert!(frozen_at.is_some(), "the puddle froze: {ice} µg of ice of {water0} µg of water");
    let c = sim.world.get(4, 4, 3);
    assert!(c.solid_temperature(&subs) <= MELT, "and the ice is at or below 0 °C");
}

/// Melting takes 334 J a gram exactly, and freezing gives it back: a gram,
/// a kilogram, a few µg, at 0 °C, to the µJ or two each cell's sums round to.
#[test]
fn melting_takes_334_joules_a_gram_exactly() {
    let subs = table();
    assert_eq!(LATENT_HEAT_FUSION, kj_per_kg(334));
    // (c_w − c_ice)·273.15 K less what the ice holds as chemical energy.
    assert_eq!((WATER_SPECIFIC_HEAT.0 - ICE_SPECIFIC_HEAT.0) * MELT.0 - ICE_CHEMICAL_MJ_PER_KG, 334 * 1_000_000);
    for ug in [1i64, 7, 1_000, 999_983, 1_000_000, 123_456_789, 1_000_000_000] {
        let water = |water: i64, ice: i64| { let mut c = Cell { water: Mass(water), ice: Mass(ice), ..Cell::default() }; c.set_temperature(MELT, &subs); total(&c, &subs) };
        let took = water(ug, 0) - water(0, ug);
        assert!((took - 334 * ug).abs() <= 2, "{ug} µg took {took} µJ");
        // Half melted, half the heat: no step on the way.
        let half = water(ug / 2, ug - ug / 2) - water(0, ug);
        assert!((half - 334 * (ug / 2)).abs() <= 3, "half of {ug} µg took {half} µJ");
    }
    // And by the rule itself: a kilogram of 0 °C ice given 33.4 kJ melts a tenth.
    let mut c = Cell { ice: Mass(1_000_000_000), ..Cell::default() };
    c.set_temperature(MELT, &subs);
    c.solid_energy += Energy(33_400_000_000);
    freeze_and_melt(&mut c, &subs);
    assert!((c.water.0 - 100_000_000).abs() <= 20, "melted {:?}", c.water);
    assert!((c.solid_temperature(&subs).0 - MELT.0).abs() <= 1);
}

/// A cell brim-full of water has no room for gas, and so nothing evaporates
/// from it, but it freezes and thaws like any other.
#[test]
fn a_cell_full_of_water_freezes_and_thaws() {
    let subs = table();
    let mut c = Cell::puddle(CELL_MM, celsius(-3), &subs);
    assert_eq!(c.gas_volume_ml(&subs), 0);
    let e0 = total(&c, &subs);
    c = react(c, &subs);
    assert!(c.ice.0 > 0 && (c.solid_temperature(&subs).0 - MELT.0).abs() <= 1, "{c:?}");
    assert_eq!(total(&c, &subs), e0);
    c.solid_energy += Energy(100_000_000_000);
    c = react(c, &subs);
    assert_eq!(c.ice, Mass(0), "all thawed");
    assert_eq!(total(&c, &subs), e0 + 100_000_000_000);
}

/// Air holds less vapour over ice than over water below 0 °C (a tenth less
/// at −10 °C: 2.60 against 2.86 hPa in any table), and the same from 0 °C up;
/// so frost settles on cold blades from air in which no dew would form.
#[test]
fn frost_settles_from_air_short_of_the_dew_point() {
    let t = fv_core::tables::tables();
    let ratio = t.saturated_over_ice_at(celsius(-10)) as f64 / t.saturated_at(celsius(-10)) as f64;
    assert!((ratio - 2.60 / 2.86).abs() < 0.01, "{ratio}");
    for mk in 200_000..280_000 {
        let (ice, water, next) = (t.saturated_over_ice_at(Temperature(mk)), t.saturated_at(Temperature(mk)), t.saturated_over_ice_at(Temperature(mk + 1)));
        assert!(ice <= water && ice <= next, "{mk} mK: {ice} over ice, {water} over water, {next} a mK on");
        if mk >= MELT.0 { assert_eq!(ice, water) }
    }
    let subs = table();
    let mut c = Cell::solid_of(GRASS, 1000, 0, celsius(-10), &subs);
    let ml = c.gas_volume_ml(&subs);
    c.gas[Gas::Vapour as usize] = Mass(t.saturated_at(celsius(-10)) * 96 / 100 * ml / 1_000);
    c.set_temperature(celsius(-10), &subs);
    let e0 = total(&c, &subs);
    for _ in 0..50 { c = react(c, &subs) }
    assert!(c.ice.0 > 0 && c.water.0 == 0, "frost: {:?} ice, {:?} water", c.ice, c.water);
    assert_eq!(total(&c, &subs), e0);
}

/// What holds a cell's water back holds its ice too: a hide's water is
/// `hide.rs`'s to dry, frozen or not, and a living leaf's goes through its
/// stomata, not off its whole surface.
#[test]
fn a_hide_and_a_leaf_keep_their_ice_as_they_keep_their_water() {
    let mut hides = table();
    hides[WOOD as usize].hide = Hide { whole_skin: 300, through_20: 14_400, crust_um: 1_000, fresh: 2_300, wettable: 1_000, char_part: 60, soft_part: 0 };
    let plain = table();
    let lost = |subs: &[Substance], sub: u8, share: i64, t: i64, living: bool| {
        let mut c = Cell::solid_of(sub, share, subs[sub as usize].typical_moisture, celsius(t), subs);
        c.living = living;
        if t < 0 { (c.ice, c.water) = (c.water, Mass(0)) }
        // Dry air blown through it each tick.
        let dry = |c: &mut Cell| { c.gas[Gas::Vapour as usize] = Mass(0); c.set_temperature(celsius(t), subs) };
        dry(&mut c);
        let wet = c.water.0 + c.ice.0;
        for _ in 0..200 { c = fv_core::chem::react_cell(c, subs, fv_core::tables::tables(), celsius(t), 0, 0, 500); dry(&mut c) }
        wet - c.water.0 - c.ice.0
    };
    assert_eq!((lost(&hides, WOOD, 300, 2, false), lost(&hides, WOOD, 300, -2, false)), (0, 0), "a hide");
    let (thawed, frozen, dead) = (lost(&plain, LEAVES, 1000, 1, true), lost(&plain, LEAVES, 1000, -1, true), lost(&plain, LEAVES, 1000, -1, false));
    assert!(frozen <= thawed && frozen * 20 < dead, "a living leaf loses {thawed} µg thawed and {frozen} frozen, a dead one {dead}");
}

/// `first_impossible` finds liquid water well below 0 °C and ice well above
/// it, and nothing in what freezing leaves.
#[test]
fn water_and_ice_in_the_wrong_place_are_impossible() {
    use fv_core::world::wrong_phase;
    let subs = table();
    for (sub, moisture) in [(SOIL, 200), (GRASS, 1_200), (WOOD, 600), (NONE, 0)] {
        let make = |t: i64, frozen: bool| {
            let mut c = if sub == NONE { Cell::puddle(5, celsius(t), &subs) } else { Cell::solid_of(sub, 1000, moisture, celsius(t), &subs) };
            if frozen { (c.ice, c.water) = (c.water, Mass(0)); c.set_temperature(celsius(t), &subs) }
            c
        };
        for (t, frozen, wrong) in [(-10, false, true), (-10, true, false), (20, false, false), (20, true, true), (0, true, false), (0, false, false)] {
            let c = make(t, frozen);
            assert_eq!(wrong_phase(&c, &subs), wrong, "substance {sub} at {t} °C, frozen {frozen}");
            let mut w = World::new(8, 8, 8, 9, celsius(t));
            w.set(3, 3, 3, c);
            assert_eq!(w.first_impossible().is_some(), wrong, "in a world");
            let mut c = c;
            for _ in 0..3 { c = react(c, &subs); assert!(!wrong_phase(&c, &subs), "substance {sub} from {t} °C, a tick on: {c:?}") }
        }
    }
}

fn react(c: Cell, subs: &[Substance]) -> Cell { fv_core::chem::react_cell(c, subs, fv_core::tables::tables(), celsius(0), 0, 0, 0) }

/// Grass at −5 °C in air at its dew point: dew forms on the blades and
/// freezes as frost, every µJ and µg accounted for.
#[test]
fn humid_air_on_grass_below_zero_leaves_frost() {
    let subs = World::new(4, 4, 4, 9, celsius(0)).subs.clone();
    let mut c = Cell::solid_of(GRASS, 1000, 0, celsius(-5), &subs);
    let ml = c.gas_volume_ml(&subs);
    // Air holding what saturates it at 0 °C, chilled on the blades to −5 °C.
    c.gas[Gas::Vapour as usize] = Mass(fv_core::tables::tables().saturated_at(celsius(0)) * ml / 1_000);
    c.set_temperature(celsius(-5), &subs);
    let wet = |c: &Cell| c.water.0 + c.ice.0 + c.gas[Gas::Vapour as usize].0 + c.gas[Gas::Droplets as usize].0;
    let (e0, m0) = (total(&c, &subs), wet(&c));
    for _ in 0..200 { c = react(c, &subs) }
    assert_eq!(total(&c, &subs), e0, "energy exact");
    assert_eq!(wet(&c), m0, "water exact (some as mist)");
    assert!(c.ice.0 > 0, "frost formed: {:?} ice, {:?} water", c.ice, c.water);
    assert!(c.water.0 * 10 <= c.ice.0, "as ice, not water below 0 °C: {:?} water", c.water);
}

/// Frost in dry air at −5 °C sublimates: the ice goes to vapour without
/// melting, and the blades cool by its L_v + L_f.
#[test]
fn frost_in_dry_cold_air_sublimates() {
    let subs = World::new(4, 4, 4, 9, celsius(0)).subs.clone();
    let mut c = Cell::solid_of(GRASS, 1000, 0, celsius(-5), &subs);
    c.ice = Mass(200_000);
    c.gas[Gas::Vapour as usize] = Mass(0);
    c.set_temperature(celsius(-5), &subs);
    let (e0, m0, t0) = (total(&c, &subs), c.ice.0, c.surface_temperature(&subs));
    for _ in 0..20 { c = react(c, &subs) }
    assert_eq!(total(&c, &subs), e0, "energy exact");
    assert_eq!(c.ice.0 + c.water.0 + c.gas[Gas::Vapour as usize].0, m0, "water exact");
    assert!(c.ice.0 < m0 && c.water.0 == 0, "sublimated, not melted: {:?} ice, {:?} water", c.ice, c.water);
    assert!(c.surface_temperature(&subs) < t0, "and the blades cooled");
}

/// A pond on a clear −15 °C night freezes from the top: ice forms in its
/// surface layer (2 mm lying on a cell full of 4 °C water; a quarter of it
/// frozen) while the water under it stays liquid, every µJ accounted for. (A whole cell of water
/// takes hours to freeze: too long for a test.)
#[test]
fn a_pond_freezes_from_the_top() {
    let cold = celsius(-15);
    let mut w = World::new(8, 8, 10, 9, cold);
    let subs = w.subs.clone();
    let soil = Cell::solid_of(SOIL, 1000, 250, celsius(4), &subs);
    for y in 0..8 { for x in 0..8 {
        for z in 0..2 { w.set(x, y, z, soil) }
        w.set(x, y, 2, Cell::puddle_um(100_000, celsius(4), &subs));
        w.set(x, y, 3, Cell::puddle_um(2_000, celsius(1), &subs));
    }}
    let mut sim = Sim::new(w, Sky { clear: true, ..Sky::NIGHT });
    sim.flow.wind_mean = [0, 0];
    let mut frozen = None;
    for t in 0..40_000 {
        sim.step();
        if t % 100 == 0 {
            assert_eq!((sim.energy_gap(), sim.mass_gap()), (0, 0), "tick {t}: books");
            assert_eq!(sim.first_impossible(), None, "tick {t}");
        }
        let top = sim.world.get(4, 4, 3);
        if top.ice.0 * 4 >= top.ice.0 + top.water.0 { frozen = Some(t); break }
    }
    let (top, under) = (sim.world.get(4, 4, 3), sim.world.get(4, 4, 2));
    assert!(frozen.is_some(), "a quarter of the top froze: {:?} ice, {:?} water, {:.2} °C", top.ice, top.water, top.solid_temperature(&subs).celsius_f64());
    assert_eq!(under.ice, Mass(0), "the water under it stays liquid");
    assert!(under.solid_temperature(&subs) > MELT, "and above 0 °C: {:.2} °C", under.solid_temperature(&subs).celsius_f64());
    eprintln!("a quarter of the top 2 mm froze by tick {} ({:.0} s); the water under it at {:.2} °C", frozen.unwrap(), frozen.unwrap() as f64 / 20.0, under.solid_temperature(&subs).celsius_f64());
}

/// Matter of any kind set down cold, wet as it usually is, or frozen and warm: a tick later
/// nothing counts as in the wrong phase, though the surface may be some ticks behind the core.
#[test]
fn cold_wet_matter_sets_off_no_false_alarm() {
    let subs = table();
    for (sub, moisture) in [(SOIL, 150), (SOIL, 300), (GRASS, 1_200), (WOOD, 600), (LEAVES, 1_200), (STONE, 2), (BRICK, 50), (KINDLING, 900)] {
        for t in -90..=0 {
            let mut c = Cell::solid_of(sub, 1000, moisture, celsius(t), &subs);
            for k in 1..=5 { c = react(c, &subs); assert!(!fv_core::world::wrong_phase(&c, &subs), "substance {sub} at {t} °C, {k} ticks on: {c:?}") }
            let mut hot = Cell::solid_of(sub, 1000, moisture, celsius(-t), &subs);
            (hot.ice, hot.water) = (hot.water, Mass(0));
            hot.set_temperature(celsius(-t), &subs);
            for k in 1..=5 { hot = react(hot, &subs); assert!(!fv_core::world::wrong_phase(&hot, &subs), "frozen, substance {sub} at {} °C, {k} ticks on: {hot:?}", -t) }
        }
    }
}

/// Soil and grass put in below 0 °C come frozen, at the temperature asked for, in the grid or
/// let go high up: nothing is out of place at any tick of the fall.
#[test]
fn matter_put_in_cold_comes_frozen() {
    use fv_core::sim::{Command, Fill, Scheduled};
    for t in [-1, -10, -33, -60] {
        let mut w = World::new(16, 16, 24, 7, celsius(t));
        let subs = w.subs.clone();
        for y in 0..16 { for x in 0..16 { w.set(x, y, 0, Cell::solid_of(STONE, 1000, 0, celsius(t), &subs)) } }
        let mut sim = Sim::new(w, Sky::NIGHT);
        for (k, (z, substance, moisture)) in [(1, SOIL, 150), (20, SOIL, 150), (2, GRASS, 1_200)].into_iter().enumerate() {
            sim.schedule(Scheduled { tick: 0, peer: 0, seq: k as u32, command: Command::Put { x: 4 + 4 * k as u16, y: 8, z, fill: Fill::Solid { substance, moisture, bonds: 0 }, t: celsius(t) } });
        }
        sim.schedule(Scheduled { tick: 0, peer: 0, seq: 9, command: Command::Put { x: 2, y: 2, z: 1, fill: Fill::Water { um: 5_000 }, t: celsius(t) } });
        for k in 0..60 {
            sim.step();
            assert_eq!((sim.energy_gap(), sim.mass_gap(), sim.first_impossible()), (0, 0, None), "{t} °C, tick {k}");
            if k == 0 { assert!(sim.world.cells.iter().all(|c| c.water.0 * 100 <= c.ice.0), "{t} °C: all as ice") }
        }
    }
}

/// A little warm water poured on thick ice doesn't melt it: the ice keeps its cold, and
/// what the pour brings in is its own heat.
#[test]
fn water_poured_on_ice_brings_only_its_own_heat() {
    use fv_core::sim::{Command, Fill, Scheduled};
    let t = celsius(-10);
    let mut w = World::new(8, 8, 8, 3, t);
    let subs = w.subs.clone();
    for y in 0..8 { for x in 0..8 { w.set(x, y, 0, Cell::solid_of(STONE, 1000, 0, t, &subs)) } }
    let mut ice = Cell::puddle(90 * CELL_MM / 100, t, &subs);
    (ice.ice, ice.water) = (ice.water, Mass(0));
    ice.set_temperature(t, &subs);
    w.set(4, 4, 1, ice);
    let mut sim = Sim::new(w, Sky::NIGHT);
    sim.schedule(Scheduled { tick: 0, peer: 0, seq: 0, command: Command::Put { x: 4, y: 4, z: 1, fill: Fill::Water { um: 1_000 }, t: celsius(15) } });
    sim.step();
    assert_eq!((sim.energy_gap(), sim.mass_gap(), sim.first_impossible()), (0, 0, None));
    let poured = Mass(1_000 * FACE_MM2);
    // (The air over it is changed for as much less, at 15 °C: under a few joules.)
    let own = (poured * WATER_SPECIFIC_HEAT * celsius(15)).0;
    assert!((sim.books.commands - own as i128).abs() < 20_000_000, "{} µJ came in, {own} of them the water's", sim.books.commands);
    let c = sim.world.get(4, 4, 1);
    assert!(c.ice.0 >= ice.ice.0 * 99 / 100 && c.ice.0 + c.water.0 > ice.ice.0 + poured.0 * 99 / 100, "{c:?}");
    assert!(c.solid_temperature(&subs) <= fv_core::chem::MELT, "{:?}", c.solid_temperature(&subs));
}

/// Pours `um` µm of water at `t` °C on `there` (a puddle, or nothing) in a box as cold as
/// `air`, and gives that cell after one tick, and what the commands brought in, µJ.
fn poured(there: Option<Cell>, um: u32, t: i64, air: i64) -> (Cell, i128) {
    use fv_core::sim::{Command, Fill, Scheduled};
    let mut w = World::new(8, 8, 8, 3, celsius(air));
    let subs = w.subs.clone();
    for y in 0..8 { for x in 0..8 { w.set(x, y, 0, Cell::solid_of(STONE, 1000, 0, celsius(air), &subs)) } }
    if let Some(c) = there { w.set(4, 4, 1, c) }
    let mut sim = Sim::new(w, Sky::NIGHT);
    sim.schedule(Scheduled { tick: 0, peer: 0, seq: 0, command: Command::Put { x: 4, y: 4, z: 1, fill: Fill::Water { um }, t: celsius(t) } });
    sim.step();
    assert_eq!((sim.energy_gap(), sim.mass_gap(), sim.first_impossible()), (0, 0, None));
    (*sim.world.get(4, 4, 1), sim.books.commands)
}

/// A puddle `percent` of a cell deep at `t` °C, all of it ice with `frozen`.
fn pool(percent: i64, t: i64, frozen: bool) -> Cell {
    let subs = table();
    let mut c = Cell::puddle(percent * CELL_MM / 100, celsius(t), &subs);
    if frozen { (c.ice, c.water) = (c.water, Mass(0)); c.set_temperature(celsius(t), &subs) }
    c
}

/// Water poured below 0 °C brings its own cold and no more: a drop at −10 °C leaves a pool at
/// +10 °C as it is, and much of it freezes just what its cold takes the heat of.
#[test]
fn cold_water_poured_on_water_freezes_only_what_its_cold_can() {
    let subs = table();
    let deep = pool(90, 10, false);
    let (c, came) = poured(Some(deep), 1, -10, 10);
    assert!(c.ice.0 == 0 && c.water.0 >= deep.water.0 * 999 / 1000 && c.solid_temperature(&subs) > celsius(9), "{c:?}");
    assert!(came.abs() < 20_000_000, "{came} µJ came in with a drop");
    // 40 mm at −30 °C on 40 mm at 0 °C: its ice, warmed to 0 °C, freezes c·30/L of its mass more.
    let shallow = pool(40, 0, false);
    let (c, _) = poured(Some(shallow), 40_000 * CELL_MM as u32 / 100, -30, 0);
    let more = ((shallow.water * ICE_SPECIFIC_HEAT) * Temperature(30_000)).0 / LATENT_HEAT_FUSION.0;
    let ice = c.ice.0 - shallow.water.0;
    assert!((ice - more).abs() * 20 < more, "{ice} µg of the pool froze, against {more}: {c:?}");
}

/// And on ice as into an empty cell: it comes as ice.
#[test]
fn cold_water_poured_on_ice_comes_as_ice() {
    let um = 50_000 * CELL_MM as u32 / 100;
    for there in [None, Some(pool(1, -30, true)), Some(pool(1, -5, true))] {
        let (c, _) = poured(there, um, -30, -30);
        assert!(c.water.0 == 0 && c.ice.0 >= um as i64 * FACE_MM2 * 99 / 100, "on {:?}: {c:?}", there.map(|t| t.ice));
    }
}

/// Burning moss on frozen ground warms the ground's surface past 0 °C for a few ticks as its
/// steam settles there: no fault. Ground whose ice is warm right through is one, beside a fire
/// or not.
#[test]
fn a_fire_on_frozen_ground_sets_off_no_false_alarm() {
    for (floor, moisture) in [(BRICK, 50), (SOIL, 200), (MOSS, 2_000)] {
        let t = celsius(-4);
        let mut w = World::new(16, 16, 16, 7, t);
        let subs = w.subs.clone();
        let mut frozen = Cell::solid_of(floor, 1000, moisture, t, &subs);
        (frozen.ice, frozen.water) = (frozen.water, Mass(0));
        frozen.set_temperature(t, &subs);
        for z in 0..3 { for y in 0..16 { for x in 0..16 { w.set(x, y, z, if z == 2 { frozen } else { Cell::solid_of(STONE, 1000, 0, t, &subs) }) } } }
        for (x, y) in [(7, 7), (8, 7), (7, 8), (8, 8)] { w.set(x, y, 3, Cell::solid_of(MOSS, 1000, 0, celsius(900), &subs)) }
        let mut sim = Sim::new(w, Sky::NIGHT);
        for k in 0..400 {
            sim.step();
            assert_eq!(sim.first_impossible(), None, "fire on substance {floor}, tick {k}");
            if floor != MOSS && k % 100 == 0 {
                let mut warm = frozen;
                warm.set_temperature(celsius(5), &subs);
                for at in [(7, 7, 2), (1, 1, 2)] {
                    let mut w = sim.world.clone();
                    w.set(at.0, at.1, at.2, warm);
                    assert_eq!(w.first_impossible(), Some(at), "ice at 5 °C in substance {floor}, tick {k}");
                }
            }
        }
    }
}
