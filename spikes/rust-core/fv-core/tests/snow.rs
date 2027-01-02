//! Lying snow (`fv_core::snow`): the books, the physics on paper, and the
//! layer's snow against 21 winters at RAF Lyneham, 1962 to 1982.
use fv_core::{checkpoint, chem::MELT, rad::Sky, sim::Sim, snow::*, substance::*, tables::tables, units::*, world::World};
use fv_weather::Lyneham;
use fv_weather_hourly::Hours;

const HOURS_3: i64 = 3 * 3_600_000;

/// The ground 0.5 m down, m°C: the mean of the last 30 days' air [U], and how
/// well the soil above passes its warmth up, mW/(m²·K): 1 W/(m·K) over 0.5 m [U].
struct Ground { last: Vec<i64> }
const GROUND_G: i64 = 2_000;
impl Ground {
    fn before(day: u32) -> Ground { Ground { last: (1..=30).map(|k| Lyneham::on(day + 21 * 365 - k).air_mc).collect() } }
    fn temperature(&self) -> i64 { self.last.iter().sum::<i64>() / 30 }
    fn next(&mut self, day: u32) { self.last.rotate_right(1); self.last[0] = Lyneham::on(day).air_mc }
}

/// The station's block `b` of day `day`.
fn block(day: u32, b: usize, ground_mc: i64) -> Block {
    let w = Lyneham::blocks(day)[b];
    let hours: Vec<_> = (0..3).map(|h| Lyneham::hour(day, (b * 3 + h) as u8)).collect();
    let air = Temperature(273_150 + w.air_mc);
    Block {
        ms: HOURS_3, air,
        vapour_ug_per_l: tables().saturated_at(air) * w.rel_humidity_permille / 1_000,
        sun_j: w.global_j,
        cloud_permille: hours.iter().map(|h| h.okta as i64).sum::<i64>() * 125 / 3,
        wind_mm_s: hours.iter().map(|h| h.wind_dms as i64).sum::<i64>() * 100 / 3,
        rain_um: w.rain_um, snow_um: w.snow_um,
        ground: Temperature(273_150 + ground_mc), ground_g: GROUND_G,
    }
}

/// A box of air over stone, `n` bricks square, with bare open land over it.
fn land(n: usize) -> Sim {
    let mut w = World::new(n * 8, n * 8, 8, 1, Temperature(275_000));
    for y in 0..n * 8 { for x in 0..n * 8 { w.set(x, y, 0, fv_core::cell::Cell::solid_of(STONE, 1_000, 0, Temperature(275_000), &w.subs.clone())) } }
    let mut s = Sim::new(w, Sky::afternoon());
    s.snow = Some(Box::new(Snow::over(&s.world)));
    s
}
fn sound(s: &Sim, what: &str) {
    assert_eq!((s.energy_gap(), s.mass_gap(), s.first_impossible()), (0, 0, None), "{what}");
}
fn step(s: &mut Sim, b: &Block) -> Moved { let mut l = s.snow.take().unwrap(); let m = l.step(b, &mut s.books); s.snow = Some(l); m }

/// The layer on through the station's 21 years, block by block: every joule and
/// microgram booked in each, and its snow at 09:00 against the depth read there.
#[test]
fn twenty_one_winters_at_lyneham() {
    let mut s = land(1);
    let (mut read, mut ours, mut both, mut deepest) = ([0; 2], [0; 2], [0; 2], [(0, 0); 2]);
    let mut table = String::new();
    let mut ground = Ground::before(0);
    let mut year = [[0i64; 3]; 2];
    let mut most_packs = 0;
    for day in 0..21 * 365u32 {
        for b in 0..8 {
            step(&mut s, &block(day, b, ground.temperature()));
            sound(&s, &format!("day {day}, block {b}"));
            let l = s.snow.as_ref().unwrap();
            most_packs = most_packs.max(l.packs().count());
            if b != 2 { continue }
            let (ours_mm, read_mm) = (l.at(0, 0).depth / 1_000, Lyneham::on(day).snow_lying_cm * 10);
            for (k, least) in [10, 100].into_iter().enumerate() {
                read[k] += (read_mm >= least) as i32;
                ours[k] += (ours_mm >= least) as i32;
                both[k] += (ours_mm >= least && read_mm >= least) as i32;
                year[0][k] += (read_mm >= least) as i64;
                year[1][k] += (ours_mm >= least) as i64;
            }
            for (k, mm) in [read_mm, ours_mm].into_iter().enumerate() {
                year[k][2] = year[k][2].max(mm);
                if mm > deepest[k].0 { deepest[k] = (mm, day) }
            }
        }
        ground.next(day);
        if day % 365 == 364 { table += &format!("{} | {:3} {:3} | {:3} {:3} | {:3} {:3}\n", 1962 + day / 365, year[0][0], year[1][0], year[0][1], year[1][1], year[0][2], year[1][2]); year = [[0; 3]; 2] }
    }
    println!("year | days of 1 cm or more: read, ours | of 10 cm: read, ours | deepest, mm: read, ours\n{table}");
    println!("1 cm or more: read {}, ours {}, the same day {}\n10 cm or more: read {}, ours {}, the same day {}\ndeepest: read {:?}, ours {:?} (mm, day)", read[0], ours[0], both[0], read[1], ours[1], both[1], deepest[0], deepest[1]);
    let m = s.snow.as_ref().unwrap().so_far;
    println!("water since 1962, mm: fell on or as snow {}, sublimated {}, drained {}; most packs {most_packs}", m.fell / 64 / 10_000_000, m.sublimated / 64 / 10_000_000, m.drained / 64 / 10_000_000);
    // The same on every machine: whole numbers, in a fixed order.
    let mut h = fv_core::rng::Hasher::new(0);
    s.snow.as_ref().unwrap().hash_into(&mut h);
    // (Pinned for 10 cm cells: a smaller face rounds otherwise.)
    if CELL_MM == 100 { assert_eq!(h.finish(), 0x91b9462193c452da, "the layer after 21 years: {:#x}", h.finish()); }
    assert_eq!((read[0], read[1], deepest[0].0), (229, 59, 350), "the record itself");
    // Bands set from the first run, nothing tuned: 235 days of 1 cm (125 of them
    // the same days), 37 of 10 cm (34), 190 mm at the deepest. The snow is too
    // shallow after the great falls: drifting isn't here, and a gauge
    // catches less of falling snow than of rain.
    assert!((183..=275).contains(&ours[0]) && both[0] >= 110, "days of 1 cm or more: {} ({} the same day)", ours[0], both[0]);
    assert!((30..=75).contains(&ours[1]) && both[1] >= 30, "days of 10 cm or more: {} ({})", ours[1], both[1]);
    assert!((150..=450).contains(&deepest[1].0), "deepest {} mm", deepest[1].0);
}

fn quiet(air_mc: i64) -> Block {
    let air = Temperature(273_150 + air_mc);
    // (An overcast sky, no wind, and air as damp as snow at its own temperature.)
    Block { ms: HOURS_3, air, vapour_ug_per_l: tables().saturated_over_ice_at(air), cloud_permille: 1_000, ground: air, ground_g: 0, ..Block::default() }
}

/// Melting holds snow at 0 °C and takes 334 J for every gram of ice.
#[test]
fn melting_holds_snow_at_0_c_and_takes_334_j_a_gram() {
    let mut s = land(1);
    step(&mut s, &Block { snow_um: 20_000, ms: 0, ..quiet(-5_000) });
    let warm = Block { ms: 1_800_000, sun_j: 1_800 * 600, ..quiet(4_000) };
    let look = |s: &Sim| *s.snow.as_ref().unwrap().at(0, 0);
    let energy = |p: &Pack| p.heat as i128 + ice_chemical(Mass(p.ice)).0 as i128;
    assert_eq!((look(&s).ice, look(&s).temperature().0), (20_000 * FACE_MM2, 268_150));
    while look(&s).water == 0 { step(&mut s, &warm); sound(&s, "warming") }
    let faces = 64;
    let (from, given) = (look(&s), s.books.climate_thermal);
    let mut drained = 0;
    let mut n = 0;
    loop {
        let m = step(&mut s, &warm);
        sound(&s, "melting");
        let p = look(&s);
        if !p.lies() { break }
        n += 1;
        assert_eq!(p.temperature(), MELT);
        drained += m.drained / faces;
        assert_eq!(m.sublimated, 0, "no wind carries vapour");
        // What the climate gave, and what it took back with the water that ran.
        let took_back = (Mass(drained as i64) * WATER_SPECIFIC_HEAT * MELT).0 as i128;
        let q = (given - s.books.climate_thermal) / faces + took_back;
        assert_eq!(q - took_back, energy(&p) - energy(&from), "booked");
        let melted = from.ice - p.ice;
        let paid = q as f64 / melted as f64;
        assert!((paid - 334.0).abs() < 0.001, "{paid} J/g over {melted} µg");
    }
    assert!(n > 3, "{n}");
    assert_eq!(s.snow.as_ref().unwrap().so_far.fell, s.snow.as_ref().unwrap().so_far.drained);
}

/// Cold snow settles from 100 toward 300 kg/m³ in 200 hours, wet toward 500,
/// the same in one long step as in many (E15, equation 19).
#[test]
fn snow_settles_as_published() {
    let lay = || { let mut s = land(1); step(&mut s, &Block { snow_um: 30_000, ms: 0, ..quiet(-10_000) }); s };
    let (mut a, mut b) = (lay(), lay());
    assert_eq!(a.snow.as_ref().unwrap().at(0, 0).density(), 100);
    for _ in 0..40 { step(&mut a, &Block { ms: 5 * 3_600_000, ..quiet(-10_000) }); }
    step(&mut b, &Block { ms: 200 * 3_600_000, ..quiet(-10_000) });
    let want = 300.0 - 200.0 * (-1.0f64).exp();
    for s in [&a, &b] { sound(s, "settled"); let d = s.snow.as_ref().unwrap().at(0, 0).density() as f64; assert!((d - want).abs() < 1.5, "{d} kg/m³, not {want}") }
}

/// Rain on cold snow freezes in it and leaves a crust; new snow hides it. Footprints
/// last until new snow fills them.
#[test]
fn crusts_and_footprints_come_and_go() {
    let mut s = land(2);
    step(&mut s, &Block { snow_um: 10_000, ..quiet(-8_000) });
    assert!(!s.snow.as_ref().unwrap().at(0, 0).crust);
    step(&mut s, &Block { rain_um: 200, ..quiet(500) });
    step(&mut s, &quiet(-8_000));
    let p = *s.snow.as_ref().unwrap().at(0, 0);
    assert!(p.crust && p.water == 0, "{p:?}");
    let before = s.totals();
    let l = s.snow.as_mut().unwrap();
    assert!(l.tread(9, 3, 40_000));
    assert_eq!((l.at(8, 0).trodden, l.at(0, 0).trodden, l.at(8, 8).trodden), (40_000, 0, 0));
    assert!(l.tread(0, 0, 1 << 40) && l.at(0, 0).trodden == p.depth / 1_000 * 1_000, "no deeper than the snow");
    assert_eq!(l.packs().count(), 3);
    assert_eq!(s.totals(), before, "a footprint moves no mass or heat");
    sound(&s, "trodden");
    step(&mut s, &Block { snow_um: 2_500, ..quiet(-8_000) });
    let l = s.snow.as_ref().unwrap();
    assert!(!l.at(0, 0).crust, "2.5 cm hides the crust");
    assert!(l.at(8, 0).trodden > 0 && l.at(8, 0).trodden < 40_000, "{}", l.at(8, 0).trodden);
    for _ in 0..3 { step(&mut s, &Block { snow_um: 5_000, ..quiet(-8_000) }); }
    let l = s.snow.as_ref().unwrap();
    assert_eq!((l.at(0, 0).trodden, l.packs().count()), (0, 1), "filled in, and all the same again");
    sound(&s, "filled");
}

/// Snow lies on the ground and through plants, not on open water or a roof, and what
/// lay on a face that closes goes back to the climate.
#[test]
fn snow_lies_on_open_ground() {
    let mut w = World::new(8, 8, 24, 1, Temperature(270_000));
    let subs = w.subs.clone();
    let t = Temperature(275_000);
    for y in 0..8 { for x in 0..8 { w.set(x, y, 0, fv_core::cell::Cell::solid_of(STONE, 1_000, 0, t, &subs)) } }
    w.set(1, 0, 1, fv_core::cell::Cell::solid_of(GRASS, 1_000, 0, t, &subs));
    w.set(2, 0, 8, fv_core::cell::Cell::solid_of(LEAVES, 1_000, 0, t, &subs));
    let mut wet = *w.get(3, 0, 1);
    wet.water = Mass(WATER_PER_CELL.0 * 3 / 10);
    wet.set_temperature(t, &subs);
    w.set(3, 0, 1, wet);
    w.set(4, 0, 12, fv_core::cell::Cell::solid_of(BRICK, 1_000, 0, t, &subs));
    w.set(5, 0, 1, fv_core::cell::Cell::solid_of(BRICK, 1_000, 0, t, &subs));
    let open: Vec<bool> = (0..8).map(|x| lies_open(&w, x, 0)).collect();
    assert_eq!(open, [true, true, true, false, false, true, true, true]);
    assert_eq!(Snow::over(&w).open_faces(), (0..64).filter(|k| lies_open(&w, k % 8, k / 8)).count() as i64);
    let mut s = Sim::new(w, Sky::afternoon());
    s.snow = Some(Box::new(Snow::over(&s.world)));
    assert_eq!(s.snow.as_ref().unwrap().open_faces(), 62);
    step(&mut s, &Block { snow_um: 4_000, ..quiet(-3_000) });
    sound(&s, "snow");
    let mut l = s.snow.take().unwrap();
    for n in [40, 0, 62] { l.set_open(0, 0, n, &mut s.books); s.snow = Some(l); sound(&s, "opened and closed"); l = s.snow.take().unwrap() }
}

/// Off, the layer changes nothing: not the totals, the hash or a save's bytes. On, a
/// save keeps it whole.
#[test]
fn off_is_as_before_and_saves_keep_it() {
    let mut s = land(3);
    let l = s.snow.take().unwrap();
    let (hash, save, totals) = (s.hash(), checkpoint::export(&s), s.totals());
    assert!(!save.windows(4).any(|w| w == b"SNO1"));
    s.snow = Some(l);
    assert_ne!(s.hash(), hash);
    assert_eq!(s.totals(), totals);
    let mut ground = Ground::before(330);
    for day in 330..400 { for b in 0..8 {
        step(&mut s, &block(day, b, ground.temperature()));
        if b == 3 { s.snow.as_mut().unwrap().tread((day as usize * 7) % 24, (day as usize * 11) % 24, 30_000); }
    } ground.next(day) }
    assert!(s.snow.as_ref().unwrap().packs().filter(|(p, _)| p.lies()).count() > 1);
    let bytes = checkpoint::export(&s);
    let mut t = checkpoint::try_import(&bytes).unwrap();
    assert_eq!((t.hash(), checkpoint::export(&t) == bytes), (s.hash(), true));
    for b in 0..8 { let w = block(400, b, ground.temperature()); step(&mut s, &w); step(&mut t, &w); }
    s.step(); t.step();
    assert_eq!(t.hash(), s.hash());
    sound(&t, "carried on");
}

/// Any weather at all, over any length of step, books every joule and
/// microgram and leaves nothing impossible.
#[test]
fn any_weather_leaves_the_books_exact() {
    let mut r = 0x9e37_79b9_7f4a_7c15u64;
    let mut below = |n: i64| { r ^= r << 13; r ^= r >> 7; r ^= r << 17; (r % n as u64) as i64 };
    let mut s = land(2);
    let mut lay = 0;
    for k in 0..200_000 {
        let air = Temperature(273_150 + if below(3) == 0 { below(4_000) - 2_000 } else { below(100_000) - 60_000 });
        let fall = [0, 0, 1, below(100), below(20_000), below(500_000)][below(6) as usize];
        let snow = air.0 < 274_150 && below(8) != 0;
        let b = Block {
            ms: [0, 1, 1_000, HOURS_3, HOURS_3, 86_400_000][below(6) as usize], air,
            vapour_ug_per_l: tables().saturated_at(air) * below(1_001) / 1_000,
            sun_j: [0, below(4_000_000)][below(2) as usize], cloud_permille: below(1_001), wind_mm_s: [0, below(5_000), below(60_000)][below(3) as usize],
            rain_um: if snow { 0 } else { fall }, snow_um: if snow { fall } else { 0 },
            ground: Temperature(233_150 + below(80_000)), ground_g: below(50_000),
        };
        if below(4) == 0 { s.snow.as_mut().unwrap().tread(below(16) as usize, below(16) as usize, below(200_000)); }
        let was: Vec<Pack> = s.snow.as_ref().unwrap().packs().map(|p| *p.0).collect();
        step(&mut s, &b);
        assert!(s.energy_gap() == 0 && s.mass_gap() == 0 && s.first_impossible().is_none(), "step {k}: {b:?} on {was:?} left {:?}, gaps {} {}", s.first_impossible(), s.energy_gap(), s.mass_gap());
        for (p, _) in s.snow.as_ref().unwrap().packs() {
            lay += p.lies() as i32;
            assert!(!p.lies() || (150_000 - 50..=273_150).contains(&p.temperature().0), "step {k}: {b:?} on {was:?} left {p:?} at {:?}", p.temperature());
            assert!(p.density() <= 1_000, "step {k}: {p:?} is {} kg/m³", p.density());
        }
    }
    assert!(lay > 50_000, "{lay}");
}

/// A whole winter over a valley 256 m across (320 × 320 brick columns), with 1 000
/// columns trodden: how long it takes, and that it fits in a megabyte.
#[test]
fn a_winter_over_a_valley_is_cheap() {
    let mut l = Snow::new(320, 320, vec![FACES; 320 * 320]);
    let mut books = fv_core::ledger::Books::default();
    let mut ground = Ground::before(334);
    let t = std::time::Instant::now();
    for day in 334..334 + 90 {
        for b in 0..8 { l.step(&block(day, b, ground.temperature()), &mut books); }
        for k in 0..1_000 { l.tread(k * 37 % 2_560, k * 91 % 2_560, 10_000 + 20 * k as i64); }
        ground.next(day);
    }
    println!("90 days over 320 × 320 brick columns: {:.1} ms, {} packs, {} bytes", t.elapsed().as_secs_f64() * 1e3, l.packs().count(), l.bytes());
    assert!(l.bytes() < 1_000_000, "{} bytes", l.bytes());
}

/// A column whose faces all close goes on having the weather, so one that opens in July
/// has no January snow on it.
#[test]
fn a_column_closed_in_winter_opens_bare_in_summer() {
    let mut s = land(2);
    step(&mut s, &Block { snow_um: 30_000, ..quiet(-5_000) });
    let shut = |s: &mut Sim, n: u8| { let mut l = s.snow.take().unwrap(); l.set_open(0, 0, n, &mut s.books); s.snow = Some(l); sound(s, "shut or opened") };
    assert!(s.snow.as_mut().unwrap().tread(0, 0, 50_000));
    shut(&mut s, 0);
    for _ in 0..200 { step(&mut s, &Block { sun_j: 3_000_000, wind_mm_s: 3_000, ..quiet(20_000) }); }
    shut(&mut s, 64);
    assert!(!s.snow.as_ref().unwrap().at(0, 0).lies());
}

/// The fullest pack takes no more, snow, rain or frost, and still saves.
#[test]
fn the_fullest_pack_takes_no_more_and_saves() {
    let mut s = land(1);
    step(&mut s, &Block { snow_um: 200_000_000, ..quiet(-5_000) });
    let air = Temperature(272_000);
    for _ in 0..8 { step(&mut s, &Block { wind_mm_s: 10_000, vapour_ug_per_l: tables().saturated_at(air), air, cloud_permille: 0, snow_um: 1_000, ..quiet(0) }); }
    sound(&s, "full");
    assert!(checkpoint::try_import(&checkpoint::export(&s)).is_ok());
}

/// Deep new snow on wet snow hides its crust, though the cold of it freezes some of the water.
#[test]
fn deep_new_snow_hides_the_crust_on_wet_snow() {
    let mut s = land(1);
    step(&mut s, &Block { snow_um: 20_000, ..quiet(-1_000) });
    step(&mut s, &Block { rain_um: 2_000, ms: 1_000, ..quiet(3_000) });
    assert!(s.snow.as_ref().unwrap().at(0, 0).water > 0);
    step(&mut s, &Block { snow_um: 5_000, ..quiet(-2_000) });
    assert!(!s.snow.as_ref().unwrap().at(0, 0).crust);
}
