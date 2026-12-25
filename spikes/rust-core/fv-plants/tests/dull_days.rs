//! What a day's sunshine does to the day's growth.

use fv_core::{cell::Cell, rad::Sky, sim::Sim, substance::*, units::celsius, world::World};
use fv_plants::{calendar::{self, Climate}, flora::Flora};
use fv_weather::{light, planet::{self, Day}};

const JUNE_21: u16 = 171;

/// Mild and damp, with 6 hours of sun a day but for 21 June's `sun_dh` (0.1 h).
struct Midsummer { sun_dh: i64 }
impl planet::Climate for Midsummer {
    fn day(&self, _year: u32, doy: u16, _lat: i64, _lon: i64) -> Day {
        let global_j = light::from_sunshine(doy as u32, if doy == JUNE_21 { self.sun_dh } else { 60 });
        Day { air_mc: 15_000, min_mc: 15_000, max_mc: 15_000, global_j, diffuse_permille: light::diffuse_permille(doy as u32, global_j), rain_um: 4_000, rel_humidity_permille: 800, ..Default::default() }
    }
}

/// What a short, well-watered sward grows on 21 June, roots and all, as the
/// chemical energy it stores.
fn grown(sun_dh: i64, light_every: u32) -> i128 {
    let t = celsius(12);
    let mut w = World::new(16, 16, 24, 11, t);
    let subs = w.subs.clone();
    for y in 0..16 { for x in 0..16 {
        for z in 0..2 { w.set(x, y, z, Cell::solid_of(STONE, 1_000, 2, t, &subs)) }
        for z in 2..8 { w.set(x, y, z, Cell::solid_of(SOIL, 1_000, 250, t, &subs)) }
        w.set(x, y, 8, Cell::solid_of(GRASS, 300, 1_000, t, &subs));
    }}
    fv_core::scene::bond_all(&mut w, fv_core::scene::natural_bonds);
    let mut sim = Sim::new(w, Sky::afternoon());
    let mut f = Flora::new(&sim, 3, JUNE_21 as u32 - 12);
    f.climate = Climate::planet(Box::new(Midsummer { sun_dh }), calendar::LAT_UDEG, calendar::LON_UDEG);
    (f.step_days, f.light_every, f.light_ticks) = (1, light_every, 4);
    f.grow_days(&mut sim, 12);
    let had = f.tally.stored;
    f.grow_days(&mut sim, 1);
    f.tally.stored - had
}

/// Leaves make more of dim light than of full sun, so a day with no sun at all, with a
/// fifth of a clear day's light, grows more than a fifth of what the clear one does.
/// (A quarter is the lead's estimate. The rule is LINGRA's, `grass::lue_x10k`.)
#[test]
fn a_sunless_june_day_grows_at_least_a_quarter_of_a_clear_one() {
    let (dull, clear) = (grown(0, 1), grown(200, 1));
    eprintln!("a sunless June day grows {} % of a clear one", dull * 100 / clear.max(1));
    assert!(clear > 0 && dull * 4 >= clear, "a sunless June day grows at least a quarter of a clear one: {} % of it", dull * 100 / clear.max(1));
}

/// The grass's light is measured now and then, but it grows by each day's
/// own. 21 June grows as much whether its light was measured that morning or
/// five days before, in ordinary weather: within a tenth, the limit the quick
/// light itself is held to (`light_fast.rs`), as a dull day's light comes from
/// all of the sky and an ordinary one's partly from the sun. (Until 25
/// December 2026 the light of the day it was measured on stood for all the
/// days up to the next time, a week, or 35 days in steps of five: 21 June
/// without sun grew two and a half times too much.)
#[test]
fn each_day_grows_by_its_own_sunshine() {
    for sun_dh in [0, 200] {
        let (daily, weekly) = (grown(sun_dh, 1), grown(sun_dh, 7));
        eprintln!("{} h of sun: light measured that day {daily} µJ, five days before {weekly}", sun_dh / 10);
        assert!((weekly - daily).abs() * 100 <= daily * 10, "{} h of sun: {weekly} against {daily}", sun_dh / 10);
    }
}
