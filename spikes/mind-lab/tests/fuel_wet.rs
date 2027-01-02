//! Lead notes kln3, 2zd5: the lab's world, before arms are judged. `fuelwet`: a hearth's fuel and
//! tinder, and dead wood, have their own wetness from rain and air; lighting reads them, and a lit
//! fire drowns only when rain takes more heat than it gives. `woodland`: woodland holds dead wood.
use fv_mind_lab::wild::sim::{expand_mode, Sim, Spec, GAME_ARM_1JAN as GAME_ARM};
use fv_mind_lab::wild::world::*;

fn mode(parts: &str) -> String { expand_mode(&format!("{GAME_ARM}{parts}")) }

#[test]
fn both_off_by_default_and_change_the_hash() {
    let a = Sim::build(&Spec::new(&mode(""), 1, 1));
    assert!(!a.setup.sw.fuelwet && !a.setup.sw.wood3);
    let b = Sim::build(&Spec::new(&mode("+fuelwet"), 1, 1));
    let c = Sim::build(&Spec::new(&mode("+woodland"), 1, 1));
    assert!(b.setup.sw.fuelwet && c.setup.sw.wood3);
    assert_ne!(a.state_hash(), b.state_hash());
    assert_ne!(a.state_hash(), c.state_hash());
    // (The game's arm since 2 Jan, lead notes 9pay, 888y, has all three on, with the river drunk
    // where you stand and the mind's doubt of what brings nothing.)
    let g = Sim::build(&Spec::new(&expand_mode(fv_mind_lab::wild::sim::GAME_ARM), 1, 1));
    assert!(g.setup.sw.fuelwet && g.setup.sw.wood3 && g.setup.sw.fvweather && g.setup.sw.riverside && g.setup.bridge.no_gain);
}

#[test]
fn wood_dries_by_its_timelag_and_rain_wets_it() {
    // (Moisture in hundredths of a per mille. A 10-hour stick from 30 % toward 10 % goes about 63 %
    // of the way, to 17.4 %, in 10 hours.)
    let mut m = 30_000;
    for _ in 0..(LAG_STICK / TICK) { m = wet_tick(m, 10_000, LAG_STICK, 0); }
    assert!((16_800..=18_000).contains(&m), "{m}");
    // (Tinder, 1-hour fuel, gets there in an hour.)
    let mut t = 30_000;
    for _ in 0..(LAG_TINDER / TICK) { t = wet_tick(t, 10_000, LAG_TINDER, 0); }
    assert!((16_800..=18_000).contains(&t), "{t}");
    // Rain wets, more in heavier rain, never past what rain can bring it to.
    let (mut l, mut h) = (10_000, 10_000);
    for _ in 0..(3 * HOUR / TICK) { l = wet_tick(l, 10_000, LAG_STICK, rain_mm100(250)); h = wet_tick(h, 10_000, LAG_STICK, rain_mm100(1000)); }
    assert!(l > 10_000 && h > l, "{l} {h}");
    let mut s = 10_000;
    for _ in 0..(400 * HOUR / TICK) { s = wet_tick(s, 10_000, LAG_STICK, rain_mm100(1000)); }
    assert!(s <= WET_RAIN_MAX && s > 200_000, "{s}");
    // (A trickle of 0.05 mm/h or less wets nothing.)
    assert_eq!(wet_tick(10_000, 10_000, LAG_STICK, WET_RAIN_MIN100), 10_000);
}

#[test]
fn a_full_fire_lives_through_rain_a_dying_one_drowns() {
    // A hearth burning its full 80 g a tick of dry fuel gives 1 280 kJ; 5 mm/h on a square metre
    // takes 753 kJ to boil off in a tick.
    let mm = rain_mm100;
    for rain in [250, 500, 1000] { assert!(!drowns(mm(rain), 80, 0), "{rain}"); }
    // With 20 g left to burn (320 kJ), moderate rain puts it out, a light one doesn't.
    assert!(drowns(mm(1000), 20, 0) && drowns(mm(500), 20, 0));
    assert!(!drowns(mm(250), 20, 0));
    assert!(!drowns(0, 1, 0));
    // Damper wood gives less: at 45 % a full fire still lives through 5 mm/h, but its water takes
    // heat, so a fire that just lives on dry wood goes out on wet.
    assert!(!drowns(mm(1000), 80, 45_000));
    assert!(!drowns(mm(1000), 48, 0) && drowns(mm(1000), 48, 45_000));
    // Past `WET_BURN` it will not burn at all.
    assert!(drowns(0, 80, WET_BURN));
}

#[test]
fn the_sky_is_lynehams() {
    // (`fvweather`, note f557: the year's rain is the station's, about 700 mm, with rain in some
    // 10-13 % of the hours; the old chain gave about 9 500 mm. Each seed's first year.)
    let (mut hours, mut mm) = (0u64, 0i64);
    for seed in 1..=8 {
        let s = Sim::build(&Spec::new(&mode("+fuelwet+woodland+fvweather"), seed, 400));
        let (h, m, _) = s.w.rain_year();
        hours += h; mm += m;
    }
    let (hours, mm) = (hours / 8, mm / 8);
    assert!((750..=1250).contains(&hours), "{hours} h");
    assert!((500..=950).contains(&mm), "{mm} mm");
    let old = Sim::build(&Spec::new(&mode("+fuelwet+woodland"), 1, 400)).w.rain_year();
    assert!(old.1 > 5_000, "{old:?}");
    // The air is the station's day, low to high; day 0 is 20 March.
    assert_eq!(fv_mind_lab::wild::sky::station_day(1, 0), 365 + 78);
}

#[test]
fn wet_fuel_or_tinder_will_not_light() {
    // (Note s5fv: tinder and kindling, the 1-hour class, light it; the fuel need only be under
    // what a going fire burns.)
    assert!(light_odds(40_000, 45_000, 10_000, false, 0, 0) > 0);
    assert_eq!(light_odds(40_000, 45_000, 10_000, false, 0, 0), light_odds(40_000, 10_000, 10_000, false, 0, 0));
    assert_eq!(light_odds(40_000, WET_BURN, 10_000, false, 0, 0), 0);
    assert_eq!(light_odds(40_000, 10_000, WET_OUT, false, 0, 0), 0);
    // Embers need no tinder, but still fuel that will burn.
    assert!(light_odds(40_000, 10_000, WET_OUT, true, 0, 0) > 800);
    assert_eq!(light_odds(40_000, WET_BURN, 10_000, true, 0, 0), 0);
    // Drier tinder catches more often; too little fuel never.
    assert!(light_odds(40_000, 10_000, 8_000, false, 0, 0) > light_odds(40_000, 10_000, 25_000, false, 0, 0));
    assert_eq!(light_odds(200, 0, 0, false, 0, 0), 0);
}

#[test]
fn woodland_puts_dead_wood_near_huts() {
    let near = |s: &Sim| {
        let ws: Vec<&Place> = s.w.places.iter().filter(|q| q.what == What::Wood).collect();
        s.w.places.iter().filter(|q| matches!(q.what, What::Hut(_))).map(|h| ws.iter().map(|q| (((q.x - h.x) as i64).pow(2) + ((q.y - h.y) as i64).pow(2)) as f64).fold(f64::MAX, f64::min).sqrt() as i64).max().unwrap()
    };
    let a = Sim::build(&Spec::new(&mode(""), 1, 1));
    let b = Sim::build(&Spec::new(&mode("+woodland"), 1, 1));
    let (na, nb) = (a.w.places.iter().filter(|q| q.what == What::Wood).count(), b.w.places.iter().filter(|q| q.what == What::Wood).count());
    assert!(nb > 5 * na, "{na} {nb}");
    assert!(near(&b) < near(&a) && near(&b) <= 2_500, "{} {}", near(&a), near(&b));
    // A stand starts full, with three years of its patch's fine dead wood.
    assert!(b.w.places.iter().filter(|q| q.what == What::Wood).all(|q| q.amount == WOOD3_CAP && q.cap == WOOD3_CAP));
    // The villages are where they were.
    let huts = |s: &Sim| s.w.places.iter().filter(|q| matches!(q.what, What::Hut(_))).map(|q| (q.x, q.y)).collect::<Vec<_>>();
    assert_eq!(huts(&a), huts(&b));
}

#[test]
fn saved_and_a_loaded_run_goes_on_the_same() {
    use fv_mind_lab::wild::save::{load, save};
    let mut a = Sim::build(&Spec::new(&mode("+fuelwet+woodland"), 1, 3));
    a.run_days(2, 1);
    assert!(!a.w.x_wet.place.is_empty());
    let f = save(&mut a, &[]);
    let mut b = load(&f).expect("loads").sim;
    assert_eq!(a.state_hash(), b.state_hash());
    assert_eq!(a.w.x_wet, b.w.x_wet);
    a.run_days(1, 1); b.run_days(1, 1);
    assert_eq!(a.state_hash(), b.state_hash(), "a day after loading");
}

#[test]
fn rain_wets_a_pile_on_its_outside_and_the_inside_stays_dry_for_a_while() {
    // (Note 3kk9. A shower of three hours at 5 mm/h soaks the skin past burning; the core, which a
    // fire is lit with, is still dry enough. Days of rain soak the core too.)
    let (mut sk, mut co) = (10_000, 10_000);
    for _ in 0..(3 * HOUR / TICK) { (sk, co) = pile_tick(sk, co, 10_000, rain_mm100(1000)); }
    assert!(sk >= WET_OUT && co < WET_OUT && co > 10_000, "{sk} {co}");
    for _ in 0..(72 * HOUR / TICK) { (sk, co) = pile_tick(sk, co, 10_000, rain_mm100(1000)); }
    assert!(co >= WET_OUT, "{co}");
    // Dry air dries the skin first, then the core.
    let (s0, c0) = pile_tick(sk, co, 10_000, 0);
    assert!(s0 < sk && sk - s0 > c0.abs_diff(co) as i32, "{sk} {s0} {co} {c0}");
    // Wood put on lands on the skin; what overflows it goes in to the core.
    assert_eq!(pile_add(1_000, 20_000, 0, 1_000, 40_000), (30_000, 0));
    let (s1, c1) = pile_add(10_000, 20_000, 10_000, 2_000, 40_000);
    assert_eq!(s1, (2_000 * 20_000 + 2_000 * 40_000) / 4_000);
    assert_eq!(c1, (8_000 * 10_000 + 2_000 * s1) / 10_000);
}
