//! Tufts of grass far smaller than a cell's worth, wet and dry, in sunlight:
//! no store may go negative and the books stay exact. A wet tuft of a few
//! milligrams once took off in one tick all the water its surface held,
//! about twice the heat that surface had, and its surface energy went
//! negative within two ticks.

use fv_core::cell::Cell;
use fv_core::rad::Sky;
use fv_core::sim::Sim;
use fv_core::substance::*;
use fv_core::units::*;
use fv_core::world::World;

/// A tuft of `mg` milligrams of grass holding `moisture` per mille of its
/// mass as water, with the cell's pores full of fresh air, at `t`.
fn tuft(mg: i64, moisture: i64, t: Temperature, subs: &[Substance]) -> Cell {
    let mut c = Cell::solid_of(GRASS, 1000, moisture, t, subs);
    let full = c.solid_mass().0;
    let want = mg * 1_000;
    for p in c.solid.iter_mut() { p.0 = p.0 * want / full }
    c.water = Mass(c.solid_mass().0 * moisture / 1_000);
    c.set_temperature(t, subs);
    c
}

#[test]
fn tiny_tufts_of_grass_stay_possible_and_the_books_exact() {
    let mut w = World::new(16, 16, 8, 1, celsius(18));
    let subs = w.subs.clone();
    let t = celsius(18);
    for y in 0..16 { for x in 0..16 { for z in 0..4 { w.set(x, y, z, Cell::solid_of(SOIL, 1000, 150, t, &subs)) } } }
    for y in 0..16 { for x in 0..16 { w.set(x, y, 4, Cell::air(t, &subs)) } }
    // Wet (1 200 ‰) and dry (150 ‰) tufts of 1, 4 and 16 mg, apart from each other.
    for (i, mg) in [1, 4, 16].into_iter().enumerate() {
        w.set(2 + 5 * i, 3, 4, tuft(mg, 1_200, t, &subs));
        w.set(2 + 5 * i, 11, 4, tuft(mg, 150, t, &subs));
    }
    let mut sim = Sim::new(w, Sky::afternoon());
    for tick in 0..300 {
        sim.step();
        assert_eq!(sim.first_impossible(), None, "impossible store at tick {tick}");
        assert_eq!((sim.energy_gap(), sim.mass_gap()), (0, 0), "books at tick {tick}");
    }
}

/// A fuel bed burns away over Anderson's residence time, τ = 75 600/σ s, from
/// what it held when it caught: kept hot, a full tuft and a fresh scrap of
/// the same grass each burn out in about τ, and a tuft half burnt goes on at
/// the rate it caught at and is gone in the half of τ left. (At a full
/// tuft's rate whatever is there, a scrap went in a tick or two, WO31 bug 65;
/// at a rate following what is left, the last tenth would take longer than
/// the first half and never quite finish.)
#[test]
fn a_tuft_a_half_burnt_tuft_and_a_scrap_kept_hot_each_burn_out_on_time() {
    let subs = fv_core::substance::table();
    let hot = celsius(400);
    let ambient = celsius(15);
    let tau_ticks = 75_600.0 / subs[GRASS as usize].surface_per_volume as f64 / 0.05;
    // Ticks until it has none left, held at `hot`, its front caught when it held `caught_mg`.
    let burn = |caught_mg: i64, now_mg: i64| -> f64 {
        let mut c = tuft(caught_mg, 0, hot, &subs);
        fv_core::chem::advance_front(&mut c, &subs, ambient);
        assert!(c.front > 0 && c.caught > 0, "a hot tuft catches");
        let keep = c.solid[0].0 * now_mg / caught_mg;
        c.solid[0] = Mass(keep);
        c.set_temperature(hot, &subs);
        let mut ticks = 0;
        while c.solid[0].0 > 0 && ticks < 10_000 {
            let dm = fv_core::chem::pyrolysis_rate(&c, &subs, fv_core::tables::tables());
            c.solid[0] -= dm;
            c.set_temperature(hot, &subs);
            ticks += 1;
        }
        ticks as f64
    };
    let full = subs[GRASS as usize].full_mass.0 / 1_000;
    let tuft_ticks = burn(full, full);
    let scrap_ticks = burn(full / 20, full / 20);
    let half_ticks = burn(full, full / 2);
    eprintln!("τ {tau_ticks:.0} ticks: tuft {tuft_ticks}, scrap {scrap_ticks}, half-burnt tuft {half_ticks}");
    for (what, got, want) in [("a full tuft", tuft_ticks, tau_ticks), ("a scrap", scrap_ticks, tau_ticks), ("a half-burnt tuft", half_ticks, tau_ticks / 2.0)] {
        assert!((got - want).abs() <= want * 0.05 + 2.0, "{what} burnt out in {got} ticks, not about {want:.0}");
    }
}

/// A lone cell of `sub` (`moist` ‰ water) on stone in a 9 × 9 × 10 box at
/// night, lit by a 400 J held flame a tick until it catches; 10 ticks after
/// it caught, `put_out` is done to it. Ticks alight after that (`None`: it
/// never went out in 3 000), the share of its fuel burnt, its coldest
/// surface after, °C, and the books and the first impossible state at the end.
fn lit_then(sub: u8, moist: i64, put_out: impl Fn(&mut Sim)) -> (Option<u64>, f64, f64, i128, Option<String>) {
    use fv_core::sim::{Command, Scheduled};
    let mut w = World::new(9, 9, 10, 9, celsius(15));
    let subs = w.subs.clone();
    let stone = Cell::solid_of(STONE, 1000, 2, celsius(15), &subs);
    for z in 0..4 { for y in 0..9 { for x in 0..9 { w.set(x, y, z, stone) } } }
    w.set(4, 4, 4, Cell::solid_of(sub, 1000, moist, celsius(15), &subs));
    let m0 = w.get(4, 4, 4).solid[0].0 as f64;
    let mut sim = Sim::new(w, Sky::NIGHT);
    let (mut caught, mut out, mut cold) = (None::<u64>, None::<u64>, f64::MAX);
    for t in 0..3_000u64 {
        if caught.is_none() { sim.schedule(Scheduled { tick: t, peer: 0, seq: t as u32, command: Command::Heat { x: 4, y: 4, z: 4, energy: joules(400) } }) }
        if caught.is_some_and(|c| t == c + 10) { put_out(&mut sim) }
        sim.step();
        let c = *sim.world.get(4, 4, 4);
        let on = c.lit || c.front > 0;
        if on && caught.is_none() { caught = Some(t) }
        if let Some(c0) = caught { if t > c0 + 10 {
            cold = cold.min(c.surface_temperature(&sim.world.subs).celsius_f64());
            if !on && out.is_none() { out = Some(t - c0 - 10) }
            if on { out = None }
        } }
    }
    assert!(caught.is_some(), "it caught");
    let c = sim.world.get(4, 4, 4);
    (out, 1.0 - c.solid[0].0 as f64 / m0, cold, sim.energy_gap(), sim.first_impossible().map(|i| format!("{i:?}")))
}

/// 20 g of water at 15 °C into the burning cell itself, its mass and heat
/// booked as a command's (no command can: water poured on a cell holding
/// solid matter stays a puddle on top, `Fill::Water`). Each store is given
/// the water's heat for what it now holds more.
fn soak(sim: &mut Sim) {
    let subs = sim.world.subs.clone();
    let old = *sim.world.get(4, 4, 4);
    let mut new = old;
    new.water.0 += 20_000_000;
    let core = HeatCapacity(new.core_capacity(&subs).0 - old.core_capacity(&subs).0);
    let skin = HeatCapacity(new.skin_capacity(&subs).0 - old.skin_capacity(&subs).0);
    new.solid_energy.0 += (core * celsius(15)).0;
    new.skin.0 += (skin * celsius(15)).0;
    let (mut before, mut after) = (fv_core::ledger::Totals::default(), fv_core::ledger::Totals::default());
    before.add_n(&old, &subs, 1);
    after.add_n(&new, &subs, 1);
    sim.books.commands += after.energy() - before.energy();
    sim.books.commands_mass += after.mass() - before.mass();
    sim.world.set(4, 4, 4, new);
}

/// Lit fine fuel isn't unstoppable (lead, 30 Dec): water soaked into a
/// burning tuft of grass, a cell of moss and kindling puts each out (grass
/// and kindling within a few ticks; moss stops burning, under 10 % of it
/// burnt, but holds the water at boiling, and its front with it, until it
/// cools: within 200, as a wet surface spends only the heat above boiling
/// on its gas), or stone
/// put round it, taking its air, within 200; and in a gale of 15 m/s grass
/// goes out (a check that the fire stays possible and the books exact
/// under it: no source gives a bound on the wind that blows a lone tuft
/// out, so none is asserted for moss or kindling). Each time the books
/// close, nothing impossible on the way, the surface cold after (below
/// 40 °C, above freezing).
#[test]
fn lit_fine_fuel_is_put_out_by_water_by_taking_its_air_and_by_a_gale() {
    use fv_core::sim::{Command, Fill, Scheduled};
    let stone = |sim: &mut Sim| {
        let t = sim.world.tick;
        for (i, (x, y, z)) in [(4u16, 4u16, 5u16), (3, 4, 4), (5, 4, 4), (4, 3, 4), (4, 5, 4)].into_iter().enumerate() {
            sim.schedule(Scheduled { tick: t, peer: 1, seq: i as u32, command: Command::Put { x, y, z, fill: Fill::Solid { substance: STONE, moisture: 2, bonds: 0 }, t: celsius(15) } });
        }
    };
    let gale = |sim: &mut Sim| sim.flow.wind_mean = [15_000, 0];
    let check = |what: &str, r: (Option<u64>, f64, f64, i128, Option<String>), within: u64| {
        let (out, burnt, cold, gap, bad) = r;
        eprintln!("{what}: out {out:?} ticks after, {:.1} % burnt, coldest surface after {cold:.1} °C", burnt * 100.0);
        assert!(out.is_some_and(|o| o <= within), "{what}: out {out:?} ticks after, {within} at most");
        assert_eq!((gap, bad), (0, None), "{what}: the books and possible states");
        assert!((0.0..40.0).contains(&cold), "{what}: its coldest surface after, {cold:.1} °C");
    };
    for (name, sub, moist) in [("grass", GRASS, 100), ("kindling", KINDLING, 100), ("moss", MOSS, 300)] {
        let soaked = lit_then(sub, moist, soak);
        assert!(soaked.1 < 0.1, "{name}, soaked: {:.1} % burnt", soaked.1 * 100.0);
        check(&format!("{name}, soaked"), soaked, if sub == MOSS { 200 } else { 5 });
        check(&format!("{name}, no air"), lit_then(sub, moist, stone), 200);
    }
    check("grass, in a gale", lit_then(GRASS, 100, gale), 200);
}
