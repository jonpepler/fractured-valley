//! Lying snow in the sandbox (`fv_wasm::snow`): off until asked for; then it takes
//! the plants' weather, once each day whoever skips it, and what melts waters
//! the plants and what rots.
#![cfg(all(feature = "plants", feature = "rot"))]

use fv_wasm::sandbox::Sandbox;
use fv_wasm::snow::TICKS_PER_BLOCK;

const DAY: f64 = 86_400.0;
/// The plants' calendar begins on 11 April 1962: its day for 1 December.
const DECEMBER: u32 = 334 - 100;

fn check(s: &Sandbox, what: &str) {
    assert_eq!((s.sim().energy_gap(), s.sim().mass_gap()), (0, 0), "{what}: books at tick {}", s.sim().world.tick);
    assert!(s.sim().first_impossible().is_none(), "{what}: impossible: {:?}", s.sim().first_impossible());
    if let Some(r) = s.rot() { r.check(s.sim()).unwrap_or_else(|e| panic!("{what}: rot's own books: {e}")) }
}

/// A meadow on 1 December 1962, the snow lying or not from then on.
fn december(snow: bool) -> Sandbox {
    let mut s = Sandbox::new("ground", 16, 16, 16, 2).unwrap();
    s.step(2);
    s.grow_days(1);
    s.flora_mut().unwrap().day = DECEMBER as u64;
    if snow { assert!(s.lie_snow(true)); assert!(!s.lie_snow(true)); }
    check(&s, "1 December");
    s
}

/// What fell on the land = what lies there + what went as vapour + what ran out.
fn balance(s: &Sandbox) -> [i128; 4] {
    let l = s.lying_snow().unwrap();
    let lying: i128 = l.packs().map(|(p, n)| (p.ice + p.water) as i128 * n as i128).sum();
    assert_eq!(l.so_far.fell, lying + l.so_far.sublimated + l.so_far.drained);
    [l.so_far.fell, lying, l.so_far.sublimated, l.so_far.drained]
}

#[test]
fn the_winter_of_1962_lies_melts_and_waters_the_meadow() {
    let (mut s, mut bare) = (december(true), december(false));
    let (mut deepest, mut snowy) = (0.0f64, 0);
    for day in 0..120 {
        assert!(s.advance_rot(DAY) && s.grow_days(1));
        assert!(bare.advance_rot(DAY) && bare.grow_days(1));
        if day % 10 == 0 { check(&s, &format!("day {day}")) }
        deepest = deepest.max(s.snow_lying_mm());
        snowy += (s.snow_lying_mm() >= 10.0) as i32;
        balance(&s);
    }
    check(&s, "the end of March");
    let [fell, lying, vapour, drained] = balance(&s);
    println!("{snowy} days of 1 cm or more, deepest {deepest:.0} mm; mm of water: fell {}, sublimated {}, drained {}", fell / 2_560_000_000, vapour / 2_560_000_000, drained / 2_560_000_000);
    assert!(snowy > 30 && deepest > 100.0, "{snowy} days, {deepest} mm");
    assert!(lying == 0 && drained > 0, "all melted by the end of March");
    // The soil has had what the bare meadow's had, near enough: the same water, less
    // what went as vapour, later.
    let water = |s: &Sandbox| s.sim().totals().water_mass / 2_560_000_000;
    println!("water in the ground, mm: with lying snow {}, without {}", water(&s), water(&bare));
    // Taking it away leaves nothing behind.
    let mut off = s;
    assert!(off.lie_snow(false) && off.lying_snow().is_none());
    check(&off, "off again");
}

/// Rot first or plants first, a day at a time or all at once, the same snow lies and
/// the same water runs from it: each day is taken once.
#[test]
fn whoever_skips_first_the_same_snow_lies() {
    // (Plants that go first are a day ahead of rot, which then starts from theirs: so
    // all are taken to the same evening to compare.)
    const DAYS: u32 = 45;
    let snow = |s: &mut Sandbox| {
        check(s, "skipped");
        s.lie_through((DECEMBER + DAYS) as u64);
        (balance(s), s.sim().snow.clone(), s.snow_water_waiting())
    };
    let mut a = december(true);
    for _ in 0..DAYS { a.advance_rot(DAY); a.grow_days(1); }
    let mut b = december(true);
    for _ in 0..DAYS { b.grow_days(1); b.advance_rot(DAY); }
    let mut c = december(true);
    c.advance_rot(DAYS as f64 * DAY);
    assert_eq!(c.snow_water_waiting().0, DAYS as usize, "kept for the plants");
    c.grow_days(DAYS);
    let mut d = december(true);
    d.grow_days(DAYS);
    let want = snow(&mut a);
    assert!(want.0[1] > 0 && want.0[3] > 0, "snow lies, and some has melted: {:?}", want.0);
    assert_eq!(want, snow(&mut b));
    assert_eq!(want, snow(&mut c));
    assert_eq!(want, snow(&mut d));
}

/// With no snow about, the layer changes nothing for the plants or rot: the rain is the
/// day's rain, to the µm.
#[test]
fn in_summer_the_layer_changes_nothing() {
    let run = |snow: bool| {
        let mut s = Sandbox::new("ground", 16, 16, 16, 2).unwrap();
        s.step(2);
        if snow { s.lie_snow(true); } else { s.grow_days(0); }
        for _ in 0..3 { s.advance_rot(20.0 * DAY); s.grow_days(20); }
        check(&s, "July");
        if snow { assert_eq!(balance(&s)[1], 0); assert!(s.lie_snow(false)); }
        s.hash()
    };
    assert_eq!(run(true), run(false));
}

/// In play the layer takes a block every three hours of ticks; a friend who joins in the
/// middle of the snow sees it fall on as the host does.
#[test]
fn a_friend_joining_in_the_snow_matches() {
    let mut a = december(true);
    // To the first snow.
    while a.snow_lying_mm() < 20.0 { a.advance_rot(DAY); a.grow_days(1); }
    let mut b = Sandbox::load_bytes(&a.save_bytes().unwrap()).unwrap();
    assert_eq!(a.digest(), b.digest());
    let was = a.sim().hash();
    let mut moved = 0;
    for k in 1..=9u64 {
        // (Played ticks to each block's: the world held still between.)
        for s in [&mut a, &mut b] { s.sim_mut().world.tick = k * TICKS_PER_BLOCK - 2; }
        let before = a.sim().snow.clone();
        for _ in 0..3 {
            a.step(1); b.step(1);
            assert_eq!(a.digest(), b.digest(), "block {k}, tick {}", a.sim().world.tick);
        }
        moved += (a.sim().snow != before) as i32;
        check(&a, "playing");
        if k == 5 { b = Sandbox::load_bytes(&a.save_bytes().unwrap()).unwrap(); }
    }
    assert_eq!(moved, 9);
    assert_ne!(a.sim().hash(), was);
    // The day begun in play goes on from there when days are skipped.
    for s in [&mut a, &mut b] { s.advance_rot(3.0 * DAY); s.grow_days(3); }
    check(&a, "skipped on");
    assert_eq!(a.digest(), b.digest());
}

/// The valley: far land the generator hasn't made any cells for has snow on it, the river
/// none, and none of it wakes.
#[test]
fn snow_lies_over_a_whole_valley() {
    let mut s = Sandbox::generated(50, 7).unwrap();
    s.step(2);
    let held = s.sim().world.cells.len();
    let t = std::time::Instant::now();
    assert!(s.lie_snow(true));
    let laid = t.elapsed();
    let faces = s.sim().world.nx * s.sim().world.ny;
    let open = s.lying_snow().unwrap().open_faces() as usize;
    assert!(open < faces && open > faces / 2, "{open} of {faces} faces open");
    let t = std::time::Instant::now();
    s.lie_through(DECEMBER as u64 + 40);
    let again = std::time::Instant::now();
    s.lie_through(DECEMBER as u64 + 41);
    println!("one more day, looking at the ground again: {:?}", again.elapsed());
    println!("{faces} columns, {open} open: found in {laid:?}; to 9 January in {:?}: {:.0} mm lie, {} bytes", t.elapsed(), s.snow_lying_mm(), s.lying_snow().unwrap().bytes());
    assert!(s.snow_lying_mm() > 50.0, "{}", s.snow_lying_mm());
    assert_eq!(s.sim().world.cells.len(), held, "no cells made for it");
    check(&s, "January");
    for _ in 0..3 { s.step(1) ; }
    check(&s, "ticks after");
    let mut b = Sandbox::load_bytes(&s.save_bytes().unwrap()).unwrap();
    s.step(1); b.step(1);
    assert_eq!(s.digest(), b.digest());
}

/// A save's snow clock cut or flipped anywhere is refused or read, never a panic; one
/// without its snow, or snow without it, is refused.
#[test]
fn a_damaged_snow_clock_never_panics() {
    let mut s = december(true);
    s.advance_rot(6.0 * DAY);
    let b = s.snow_clock_bytes();
    assert_eq!(b.len(), 21 + 6 * 16);
    for n in 0..b.len() { assert!(fv_wasm::snow::clock_reads(&b[..n]).is_err(), "cut at {n}") }
    let mut read = 0;
    for i in 0..b.len() * 8 {
        let mut c = b.clone();
        c[i / 8] ^= 1 << (i % 8);
        read += fv_wasm::snow::clock_reads(&c).is_ok() as i32;
    }
    assert!(read > 0 && fv_wasm::snow::clock_reads(&b).is_ok());
}

/// Plays to the end of the next three hours.
fn play(s: &mut Sandbox) { s.sim_mut().world.tick = TICKS_PER_BLOCK - 1; s.step(1); }

/// A roof over all but the first `left` columns, or off again.
fn roof(s: &mut Sandbox, on: bool, left: usize) {
    use fv_core::{cell::Cell, substance::BRICK, units::Temperature};
    let w = &mut s.sim_mut().world;
    let (subs, z) = (w.subs.clone(), w.nz - 1);
    for k in left..w.nx * w.ny {
        let (x, y) = (k % w.nx, k / w.nx);
        let c = if on { Cell::solid_of(BRICK, 1_000, 0, Temperature(275_000), &subs) } else { *w.get(x, y, z - 1) };
        w.set(x, y, z, c);
    }
}

/// A wet summer day on ground that is all roofed, or nearly all, before it ends: the plants
/// are given that day's rain, once, and no more.
#[test]
fn a_day_on_shrinking_ground_waters_once() {
    for left in [0, 1] {
        let mut s = Sandbox::new("ground", 64, 64, 16, 2).unwrap();
        s.step(2);
        s.grow_days(1);
        let f = s.flora_mut().unwrap();
        let fall = |f: &fv_plants::flora::Flora, d: u64| fv_wasm::snow::weather(f, d).map(|b| b.rain_um + b.snow_um);
        let day = (60..200u64).find(|&d| fall(f, d)[7] == 0 && fall(f, d).iter().sum::<i64>() > 3_000).unwrap();
        let (rain, next) = (fall(f, day).iter().sum::<i64>(), fall(f, day + 1).iter().sum::<i64>());
        f.day = day;
        assert!(s.lie_snow(true));
        for _ in 0..7 { play(&mut s); }
        roof(&mut s, true, left);
        play(&mut s);
        assert_eq!(s.snow_water_waiting(), (1, rain, (day + 1) * 8), "{left} left");
        assert!(fv_wasm::snow::clock_reads(&s.snow_clock_bytes()).is_ok());
        roof(&mut s, false, left);
        s.grow_days(1);
        s.lie_through(day + 1);
        assert_eq!(s.snow_water_waiting().1, next, "{left} left");
        assert_eq!(s.lying_snow().unwrap().first_impossible(), None);
    }
}

/// A save whose plants or rot are days past its snow, which the snow would have to be
/// taken through (for ever, for a crafted one), is refused.
#[test]
fn a_save_with_its_snow_left_behind_is_refused() {
    let mut s = december(true);
    s.advance_rot(2.0 * DAY);
    assert!(Sandbox::load_bytes(&s.save_bytes().unwrap()).is_ok());
    s.flora_mut().unwrap().day = 9_000_000;
    let why = Sandbox::load_bytes(&s.save_bytes().unwrap()).err().expect("refused");
    assert!(why.contains("behind its plants"), "{why}");
}

/// The station's winters by the weather the sandbox has (one wind for every day, cloud from the
/// day's light: `fv_wasm::snow`), against the depths read there from April 1962 to
/// December 1982. fv-core's `tests/snow.rs` has the same with the station's own wind and cloud.
#[test]
fn the_sandboxs_weather_lays_much_the_same_snow() {
    use fv_plants::planet::Lyneham;
    let mut s = Sandbox::new("ground", 8, 8, 8, 2).unwrap();
    assert!(s.lie_snow(true));
    let f = s.flora_mut().unwrap().clone();
    let mut l = s.lying_snow().unwrap().clone();
    let mut books = fv_core::ledger::Books::default();
    let (mut read, mut ours, mut both, mut deepest) = ([0; 2], [0; 2], [0; 2], [0i64; 2]);
    for day in 0..21 * 365 - f.start_doy as u64 {
        for (k, b) in fv_wasm::snow::weather(&f, day).iter().enumerate() {
            l.step(b, &mut books);
            // (Read at 09:00.)
            if k != 2 { continue }
            let mm = [Lyneham::on(f.start_doy + day as u32).snow_lying_cm * 10, l.at(0, 0).depth / 1_000];
            for (i, least) in [10, 100].into_iter().enumerate() {
                read[i] += (mm[0] >= least) as i32;
                ours[i] += (mm[1] >= least) as i32;
                both[i] += (mm[0] >= least && mm[1] >= least) as i32;
            }
            for i in 0..2 { deepest[i] = deepest[i].max(mm[i]) }
        }
    }
    println!("days of 1 cm or more, of 10 cm or more: read {read:?}, ours {ours:?}, the same days {both:?}; deepest, mm: read {}, ours {}", deepest[0], deepest[1]);
    assert!(ours[0] * 2 > read[0] && ours[0] < read[0] * 2 && both[0] * 5 > read[0] * 2, "{ours:?}, {both:?}, read {read:?}");
}
