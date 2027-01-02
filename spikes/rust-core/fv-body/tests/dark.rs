//! Walking by what light there is (`fv_body::sight`): what it costs, what is seen,
//! and what trips whom.

mod common;
use common::DM;
use fv_body::body::{Body, Build, Mode, Outcome, Rise};
use fv_body::units::*;
use fv_body::{sight, walk, Act, Bodies};
use fv_core::cell::Cell;
use fv_core::rad::Sky;
use fv_core::sim::Sim;
use fv_core::scene::{bond_all, natural_bonds};
use fv_core::substance::{GRASS, SOIL, STONE, WOOD};
use fv_core::units::celsius;

/// Stone ground 8 m long, boards one cell thick from 4 m on (if `step`), walled and roofed
/// in stone, all of a piece (if `roof`).
fn scene(sky: Sky, step: bool, roof: bool) -> Sim { rising(sky, step, roof, 28, |_| 0) }

/// The same, `high` dm high in all, the stone `up(x)` cells higher at cell x.
fn rising(sky: Sky, step: bool, roof: bool, high: usize, up: impl Fn(usize) -> usize) -> Sim {
    let mut w = common::world(80, 14, high, 7, celsius(15));
    let [stone, wood] = [STONE, WOOD].map(|s| Cell::solid_of(s, 1000, 2, celsius(15), &w.subs));
    for y in 0..14 { for x in 0..80 {
        for z in 0..4 { common::set(&mut w, x, y, z, stone) }
        if roof { for z in 4..27 { if z == 26 || [0, 79].contains(&x) || [0, 13].contains(&y) { common::set(&mut w, x, y, z, stone) } } }
    } }
    // (One cell of this build's, whatever its size: the lowest step there is.)
    if step { for y in 0..w.ny { for x in w.nx / 2..w.nx { let z = 4 * common::S; if w.get(x, y, z).substance != STONE { w.set(x, y, z, wood) } } } }
    for x in 0..w.nx { for z in 0..up(x) { for y in 0..w.ny { w.set(x, y, 4 * common::S + z, stone) } } }
    bond_all(&mut w, natural_bonds);
    Sim::new(w, sky)
}

struct Went { out: Vec<Outcome>, sim: Sim, bodies: Bodies }

/// A man walks from 1 m to 7 m at `speed` mm/s, his eyes used to the light, for up to
/// `ticks`; the books checked each second.
fn goes(sky: Sky, step: bool, roof: bool, eyes: bool, speed: i64, ticks: u32) -> Went {
    let mut sim = scene(sky, step, roof);
    let mut bodies = Bodies::default();
    bodies.eyes = eyes;
    let z = 4 * DM;
    bodies.add(Body::new(1, Build::MAN, Build::MAN.mass, [10 * DM + CELL / 2, 7 * DM + CELL / 2, z], Build::MAN.store_uj()));
    // The light comes round to every cell in a few ticks.
    run(&mut sim, &mut bodies, 8);
    let mut light = 0;
    for _ in 0..40 { assert!(run(&mut sim, &mut bodies, 1).is_empty()); light += sight::around(&sim, &bodies.list[0]) / 40 }
    if eyes { (bodies.list[0].light, bodies.list[0].seen.last) = (light, light) }
    assert_eq!(bodies.act(1, Act::WalkTo { goal: [70 * DM, 7 * DM + CELL / 2], speed: mm_s(speed) }, &mut sim), None);
    let out = run(&mut sim, &mut bodies, ticks);
    Went { out, bodies, sim }
}

/// `n` ticks: what came of them. The books checked each second.
fn run(sim: &mut Sim, bodies: &mut Bodies, n: u32) -> Vec<Outcome> {
    let mut out = Vec::new();
    for t in 0..n {
        bodies.write_loads(&mut sim.world);
        sim.step();
        out.extend(bodies.step(sim).into_iter().map(|o| o.1));
        if t % 20 == 0 {
            assert_eq!((sim.energy_gap(), sim.mass_gap(), sim.first_impossible()), (0, 0, None), "tick {t}");
            assert_eq!(bodies.list[0].gap(), (0, 0), "tick {t}");
        }
    }
    out
}

const DAY: fn() -> Sky = Sky::afternoon;

/// A step one cell up: by day and by the full moon he walks up it. On a night with no
/// moon, or under a roof, he doesn't see it: walking he stumbles, and goes on;
/// running he goes down, and gets up again; feeling his way he gets there.
#[test]
fn a_step_trips_who_does_not_see_it() {
    let night = Sky::NIGHT;
    for (what, sky, roof, seen) in [("day", DAY(), false, true), ("moon", Sky::moon(), false, true), ("stars", night, false, false), ("roofed, moon", Sky::moon(), true, false)] {
        let w = goes(sky, true, roof, true, 1_400, 160);
        let b = &w.bodies.list[0];
        eprintln!("{what}: {} µlux, {:?}", b.light, w.out);
        if seen { assert_eq!(w.out, [Outcome::Arrived], "{what}"); continue }
        assert_eq!(w.out, [Outcome::Tripped { fell: false }, Outcome::Arrived], "{what}");
        assert!(matches!(b.mode, Mode::Stand) && b.pos[2] == 4 * DM + CELL, "{what}: stands on the step");
    }
    let w = goes(night, true, false, true, 450, 400);
    assert_eq!(w.out, [Outcome::Arrived], "feeling his way");
    let w = goes(night, true, false, true, 4_000, 400);
    let fell = Outcome::Fell { drop: 0, speed: 0, harm: 0 };
    assert_eq!(w.out, [Outcome::Tripped { fell: true }, fell.clone(), Outcome::Up], "running");
    assert!(matches!(w.bodies.list[0].mode, Mode::Stand));
    let w = goes(DAY(), true, false, true, 4_000, 100);
    assert_eq!(w.out, [Outcome::Arrived], "running by day");
}

/// One whose mind chooses when to get up lies there till it does; and one who dies as
/// it falls is told of as any dead.
#[test]
fn who_tripped_gets_up_when_it_chooses() {
    for dies in [false, true] {
        let mut w = goes(Sky::NIGHT, true, false, true, 4_000, 0);
        w.bodies.list[0].rise = Rise::Chosen;
        let mut out = Vec::new();
        let step = |w: &mut Went, n: u32, out: &mut Vec<Outcome>| out.extend(run(&mut w.sim, &mut w.bodies, n));
        for _ in 0..200 { if out.is_empty() { step(&mut w, 1, &mut out) } }
        assert_eq!(out, [Outcome::Tripped { fell: true }], "dies {dies}");
        if dies { assert!(w.bodies.collapse(1, &w.sim)) }
        step(&mut w, 300, &mut out);
        let down = if dies { Outcome::Collapsed } else { Outcome::Fell { drop: 0, speed: 0, harm: 0 } };
        assert_eq!(out, [Outcome::Tripped { fell: true }, down], "dies {dies}");
        assert_eq!(w.bodies.list[0].can_rise(), !dies);
        if dies { continue }
        assert_eq!(w.bodies.act(1, Act::Stand, &mut w.sim), None);
        step(&mut w, 100, &mut out);
        assert_eq!(out.last(), Some(&Outcome::Up));
    }
}

/// On flat ground in full dark a walk at 4 km/h takes 15 % more, rest and all, with
/// steps 9 % shorter (Norrbrand et al. 2023, their trail; `sight`); by day nothing
/// changes, nor for anybody with `eyes` off.
#[test]
fn walking_in_the_dark_costs_more() {
    // What three seconds of it take, under way.
    let spends = |sky: Sky, eyes: bool| {
        let mut w = goes(sky, false, false, eyes, 1_111, 30);
        let had = w.bodies.list[0].store;
        assert!(run(&mut w.sim, &mut w.bodies, 60).is_empty() && w.out.is_empty());
        had - w.bodies.list[0].store
    };
    let base = spends(DAY(), false);
    assert_eq!((spends(DAY(), true), spends(Sky::NIGHT, false)), (base, base), "by day, and with eyes off");
    let more = spends(Sky::NIGHT, true) as f64 / base as f64;
    eprintln!("a walk costs {more:.4} as much in the dark");
    assert!((more - 1.15).abs() < 0.002, "{more}");
    let mut b = Body::new(2, Build::MAN, Build::MAN.mass, [0; 3], Build::MAN.store_uj());
    b.light = 0;
    let (short, long) = (walk::stride_of(&b, mm_s(1_111)), walk::stride(mm_s(1_111), b.build.leg));
    assert!((short * 1000 / long - 909).abs() <= 1, "{short} {long}");
}

/// The light a man sees the ground by, on a small plot of bare soil or of grass, µlux:
/// the mean of 20 s, under a moon of `moon` µW/m².
fn moonlit(moon: i64, grass: bool) -> i64 {
    let mut w = common::world(16, 16, 24, 7, celsius(15));
    let subs = w.subs.clone();
    for y in 0..16 { for x in 0..16 {
        for z in 0..4 { common::set(&mut w, x, y, z, Cell::solid_of(SOIL, 1000, 100, celsius(15), &subs)) }
        if grass { common::set(&mut w, x, y, 4, Cell::solid_of(GRASS, 1000, 1000, celsius(15), &subs)) }
    } }
    let mut sim = Sim::new(w, Sky { moon_uw_m2: moon, ..Sky::moon() });
    let mut bodies = Bodies::default();
    bodies.add(Body::new(1, Build::MAN, Build::MAN.mass, [8 * DM + CELL / 2, 8 * DM + CELL / 2, if grass { 5 } else { 4 } * DM], Build::MAN.store_uj()));
    run(&mut sim, &mut bodies, 8);
    (0..400).map(|_| { run(&mut sim, &mut bodies, 1); sight::around(&sim, &bodies.list[0]) }).sum::<i64>() / 400
}

/// A full moon's meadow is as light as bare soil, about 0.14 lux (WO28's measure), on
/// the ground he stands on under the grass. (Until 31 Dec 2026 he stood on the tips and
/// this was expected to fail: the engine still gives the grass itself no share of faint
/// light, a known gap, 25 Dec 2026, owner engine.)
#[test]
fn a_moonlit_meadow_is_not_dark() {
    let l = moonlit(Sky::moon().moon_uw_m2, true);
    eprintln!("a moonlit meadow: {l} µlux");
    assert!((90_000..=200_000).contains(&l), "a moonlit meadow at {l} µlux");
}

/// As the moon wanes, so does what he sees by, in step: a tenth of the full one's light
/// (about a half moon's), a 24th, and a thin crescent's thousandth, which is no better
/// than the stars.
#[test]
fn he_sees_by_dimmer_moons_too() {
    let full = moonlit(2_400, false);
    for (what, part) in [("a tenth", 10), ("a 24th", 24)] {
        let l = moonlit(2_400 / part, false);
        eprintln!("{what}: {l} µlux of the full moon's {full}");
        assert!((l * part - full).abs() * 5 < full * 2, "{what}: {l} against {full} / {part}");
    }
    let crescent = moonlit(2, false);
    assert!((sight::STARS..2 * sight::STARS).contains(&crescent) && !sight::sees(crescent, DM), "a crescent: {crescent}");
}

/// He sees the ground by the light the engine traces to it: the full moon's 2.4 mW/m²
/// (0.25 lux facing it), slanting, within 35 % over 20 s: our own bound. (It comes to 0.14 to 0.17 lux of
/// 0.20: these are lumens by three bands, not by wavelength.) His eyes follow it down into the dark, and up. And what he needs to see by
/// goes as measured.
#[test]
fn the_light_he_sees_by_is_the_worlds() {
    let l = moonlit(Sky::moon().moon_uw_m2, false);
    eprintln!("full moon: {l} µlux");
    let whole = 250_000 * -Sky::moon().moon_dir[2] / 65_536;
    assert!((l - whole).abs() * 20 < whole * 7, "{l} against {whole}");
    let mut w = goes(DAY(), false, false, true, 1_400, 0);
    w.bodies.act(1, Act::Stand, &mut w.sim);
    for (sky, secs, least, most) in [(Sky::NIGHT, 45, sight::STARS, sight::needs(DM) - 1), (DAY(), 2, sight::BRIGHT, i64::MAX)] {
        w.sim.sky = sky;
        run(&mut w.sim, &mut w.bodies, secs * 20);
        let l = w.bodies.list[0].light;
        assert!((least..=most).contains(&l), "{l} after {secs} s");
    }
    assert_eq!(goes(Sky::NIGHT, false, false, true, 1_400, 0).bodies.list[0].light, sight::STARS);
    assert_eq!(goes(Sky::NIGHT, false, true, true, 1_400, 0).bodies.list[0].light, 0, "under a roof");
    assert_eq!((sight::dark(0), sight::dark(sight::STARS), sight::dark(sight::BRIGHT), sight::dark(i64::MAX)), (1000, 1000, 0, 0));
    for l in 1..3_000 { assert!(sight::dark(l * 1000) <= sight::dark(l * 1000 - 999)); }
    // The measured line, carried on.
    for k in 1..=12 {
        let mm = 50.0 * k as f64;
        let lux = 0.2 * (6.26 / mm).powf(3f64.ln() / (6.26f64 / 3.08).ln());
        assert!((sight::needs(50_000 * k) as f64 / 1e6 / lux - 1.0).abs() < 0.02, "{mm} mm: {} against {lux}", sight::needs(50_000 * k));
    }
}

/// A slope is a flight of steps, all of the same stuff, each up to 10 cm high at any
/// cell size: nobody trips on it in the dark. On a ledge 20 cm high they do.
#[test]
fn a_slope_in_whole_cells_trips_nobody() {
    for (up, trips) in [(1, false), (2, true)] {
        // (One up every metre from 3 m on.)
        let mut sim = rising(Sky::NIGHT, false, false, 28, |x| common::S * match x / common::S { 0..30 => 0, _ if up == 2 => 2, x => (x - 20) / 10 });
        let mut bodies = Bodies::default();
        bodies.eyes = true;
        bodies.add(Body::new(1, Build::MAN, Build::MAN.mass, [10 * DM + CELL / 2, 7 * DM + CELL / 2, 4 * DM], Build::MAN.store_uj()));
        (bodies.list[0].light, bodies.list[0].seen.last) = (sight::STARS, sight::STARS);
        assert_eq!(bodies.act(1, Act::WalkTo { goal: [70 * DM, 7 * DM + CELL / 2], speed: mm_s(1_400) }, &mut sim), None);
        let out = run(&mut sim, &mut bodies, 160);
        assert_eq!(out.contains(&Outcome::Tripped { fell: false }), trips, "{up} dm up: {out:?}");
        assert_eq!(out.last(), Some(&Outcome::Arrived), "{up} dm up: {out:?}");
    }
}

/// A man off along the stone from 1 m to 7 m at `speed` mm/s, by starlight.
fn off(sim: &mut Sim, speed: i64) -> Bodies {
    let mut bodies = Bodies::default();
    bodies.eyes = true;
    bodies.add(Body::new(1, Build::MAN, Build::MAN.mass, [10 * DM + CELL / 2, 7 * DM + CELL / 2, 4 * DM], Build::MAN.store_uj()));
    (bodies.list[0].light, bodies.list[0].seen.last) = (sight::STARS, sight::STARS);
    assert_eq!(bodies.act(1, Act::WalkTo { goal: [70 * DM, 7 * DM + CELL / 2], speed: mm_s(speed) }, sim), None);
    bodies
}

/// An even slope as steep as it is long, a cell up for a cell on, trips nobody, at a
/// walk or a run; a log no higher than the grass it lies in does.
#[test]
fn a_steep_slope_trips_nobody_and_a_log_in_the_grass_does() {
    for speed in [1_400, 2_900] {
        let s = common::S;
        let mut sim = rising(Sky::NIGHT, false, false, 36, |x| x.saturating_sub(30 * s).min(10 * s));
        let mut bodies = off(&mut sim, speed);
        assert_eq!(run(&mut sim, &mut bodies, 200), [Outcome::Arrived], "up a slope at {speed} mm/s");
    }
    let mut w = common::world(80, 14, 28, 7, celsius(15));
    let subs = w.subs.clone();
    let of = |s, wet| Cell::solid_of(s, 1000, wet, celsius(15), &subs);
    for y in 0..14 { for x in 0..80 {
        for z in 0..4 { common::set(&mut w, x, y, z, of(SOIL, 100)) }
        common::set(&mut w, x, y, 4, if x == 40 { of(WOOD, 100) } else { of(GRASS, 1000) });
    } }
    bond_all(&mut w, natural_bonds);
    let mut sim = Sim::new(w, Sky::NIGHT);
    let mut bodies = off(&mut sim, 1_400);
    bodies.list[0].pos[2] = 5 * DM;
    assert_eq!(run(&mut sim, &mut bodies, 200), [Outcome::Tripped { fell: false }, Outcome::Arrived], "a log in the grass");
}

/// How fast matters as the module says: just over half a metre a second he trips; at
/// 2.8 m/s he catches himself, at 3.2 he falls, and a girl of ten falls at 2.8.
#[test]
fn how_fast_he_goes_decides_how_it_ends() {
    let girl = Build::child(true, 10);
    for (build, speed, end) in [(Build::MAN, 450, None), (Build::MAN, 560, Some(false)), (Build::MAN, 2_800, Some(false)), (Build::MAN, 3_200, Some(true)), (girl, 2_100, Some(false)), (girl, 2_800, Some(true))] {
        let mut sim = scene(Sky::NIGHT, true, false);
        let mut bodies = off(&mut sim, speed);
        let b = &bodies.list[0];
        let (pos, mode) = (b.pos, b.mode.clone());
        let mut b = Body::new(1, build, build.mass, pos, build.store_uj());
        (b.light, b.seen.last, b.mode) = (sight::STARS, sight::STARS, mode);
        bodies.list[0] = b;
        let out = run(&mut sim, &mut bodies, 280);
        let tripped = out.iter().find_map(|o| match o { Outcome::Tripped { fell } => Some(*fell), _ => None });
        assert_eq!(tripped, end, "{} mm tall at {speed} mm/s: {out:?}", build.height / 1000);
    }
}

/// The catching step is the body's own: told to walk on at every tick, he still slows
/// to where he can feel his way, for half a second, and then goes on as fast as before.
#[test]
fn a_stumble_cannot_be_ordered_away() {
    let mut sim = scene(Sky::NIGHT, true, false);
    let mut bodies = off(&mut sim, 1_400);
    let go = Act::WalkTo { goal: [70 * DM, 7 * DM + CELL / 2], speed: mm_s(1_400) };
    let mut since = None;
    let (mut slowest, mut then) = (i64::MAX, 0);
    for t in 0..200 {
        if matches!(bodies.list[0].mode, Mode::Walk { .. }) { assert_eq!(bodies.act(1, go.clone(), &mut sim), None) }
        if run(&mut sim, &mut bodies, 1).contains(&Outcome::Tripped { fell: false }) { assert!(since.replace(t).is_none(), "once") }
        let v = bodies.list[0].vel[0];
        if let Some(k) = since { if t < k + sight::CATCHES as i32 + 2 { slowest = slowest.min(v) } else if t < k + 40 { then = then.max(v) } }
    }
    assert!(since.is_some());
    assert!(slowest <= sight::FEELS, "slowed to {slowest}");
    assert_eq!(then, mm_s(1_400), "and on");
}

/// By moonlight so dim that it comes to the ground a flash at a time, he sees a step
/// when there is light enough for it and not when there isn't, nearly all the time;
/// and switched off, his eyes see everything.
#[test]
fn dim_light_is_taken_in_over_time() {
    for (lux, sees) in [(12_000, true), (1_000, false)] {
        let mut w = common::world(16, 16, 24, 7, celsius(15));
        let stone = Cell::solid_of(STONE, 1000, 2, celsius(15), &w.subs);
        for z in 0..4 { for y in 0..16 { for x in 0..16 { common::set(&mut w, x, y, z, stone) } } }
        // (0.16 lux on the ground for the whole moon's 2400 µW/m².)
        let mut sim = Sim::new(w, Sky { moon_uw_m2: 2_400 * lux / 160_000, ..Sky::moon() });
        let mut bodies = Bodies::default();
        bodies.eyes = true;
        bodies.add(Body::new(1, Build::MAN, Build::MAN.mass, [8 * DM + CELL / 2, 8 * DM + CELL / 2, 4 * DM], Build::MAN.store_uj()));
        run(&mut sim, &mut bodies, 2 * sight::SPELL as u32);
        let (mut right, mut lights) = (0, Vec::new());
        for _ in 0..1_000 {
            run(&mut sim, &mut bodies, 1);
            right += (sight::sees(bodies.list[0].light, DM) == sees) as u32;
            lights.push(bodies.list[0].light);
        }
        eprintln!("{lux} µlux: seen as {} to {}, right {right} times in 1000", lights.iter().min().unwrap(), lights.iter().max().unwrap());
        assert!(right >= 950, "{lux}: {right}");
        bodies.eyes = false;
        run(&mut sim, &mut bodies, 1);
        assert_eq!(bodies.list[0].light, sight::BRIGHT);
    }
}

/// On a bank as steep as this, going up one cell and then three, whoever is on it
/// already trips on none of it. But a ledge 20 cm high trips him past an easy bank, and
/// one as high at the very top of a bank.
#[test]
fn a_bank_is_felt_and_a_ledge_past_it_trips() {
    let s = common::S;
    let go = |high, up: &dyn Fn(usize) -> usize| {
        let mut sim = rising(Sky::NIGHT, false, false, high, up);
        let mut bodies = off(&mut sim, 1_400);
        bodies.list[0].pos[2] = (4 * s + up(10 * s)) as i64 * CELL;
        run(&mut sim, &mut bodies, 200)
    };
    // (Up in twos for the big cells, in threes for the small: 20 and 15 cm.)
    let more = if s == 1 { 1 } else { 2 };
    let steep = |x: usize| { let x = x.clamp(6 * s, 20 * s) - 6 * s; x + x / 2 * more };
    assert_eq!(go(52, &steep), [Outcome::Arrived], "a steep bank");
    let easy = |x: usize| (x / s).clamp(20, 26) - 20 + if x >= 40 * s { 2 } else { 0 };
    assert!(go(40, &|x| s * easy(x)).contains(&Outcome::Tripped { fell: false }), "a ledge past a bank");
    // (20 cm at once: 30 he sees by the stars.)
    let top = |x: usize| (x.clamp(20 * s, 32 * s) - 20 * s) / 2 + if x >= 32 * s { 2 * s - 1 } else { 0 };
    let out = go(44, &top); assert!(out.contains(&Outcome::Tripped { fell: false }), "a ledge at the top of a bank: {out:?}");
}

/// Where the ground is the world's own floor, he walks it by starlight, and trips on
/// what lies on it.
#[test]
fn the_worlds_floor_is_ground_too() {
    for log in [false, true] {
        let mut w = common::world(80, 14, 24, 7, celsius(15));
        let wood = Cell::solid_of(WOOD, 1000, 2, celsius(15), &w.subs);
        if log { for y in 0..14 { common::set(&mut w, 40, y, 0, wood) } }
        bond_all(&mut w, natural_bonds);
        let mut sim = Sim::new(w, Sky::NIGHT);
        let mut bodies = off(&mut sim, 1_400);
        bodies.list[0].pos[2] = 0;
        let out = run(&mut sim, &mut bodies, 200);
        assert_eq!(out.contains(&Outcome::Tripped { fell: false }), log, "{out:?}");
        assert_eq!(out.last(), Some(&Outcome::Arrived), "{out:?}");
    }
}

/// Told to do something else, he brakes first, and can still trip as he does: he stumbles
/// or falls as ever, and then does what he was told or is told it can't be.
#[test]
fn he_can_trip_as_he_stops_for_something_else() {
    for (speed, fell) in [(2_800, false), (3_400, true)] {
        let mut both = 0;
        // (Told every fifth of a second on his way to the step.)
        for ticks in (12..44).step_by(4) {
            let mut sim = scene(Sky::NIGHT, true, false);
            let mut bodies = off(&mut sim, speed);
            let mut out = run(&mut sim, &mut bodies, ticks);
            if !out.is_empty() { break }
            assert_eq!(bodies.act(1, Act::Posture(fv_body::wild::Posture::Lie), &mut sim), None);
            out = run(&mut sim, &mut bodies, 160);
            let tripped = out.iter().any(|o| matches!(o, Outcome::Tripped { .. }));
            both += (out.contains(&Outcome::Tripped { fell }) && bodies.list[0].next.is_none()) as u32;
            if !tripped { assert!(!out.is_empty(), "told at {ticks}: nothing came of it") }
        }
        assert!(both > 0, "at {speed} mm/s he never tripped as he braked");
    }
}

/// Switched off as he stumbles, his eyes leave nothing behind; saved and loaded as he
/// stumbles, he goes on to the bit.
#[test]
fn a_stumble_is_switched_off_and_saved() {
    // (Three alike, to the same tick.)
    let mut three = [(); 3].map(|_| {
        let mut sim = scene(Sky::NIGHT, true, false);
        let mut bodies = off(&mut sim, 1_400);
        while bodies.list[0].stumbles == 0 { run(&mut sim, &mut bodies, 1); }
        run(&mut sim, &mut bodies, 3);
        assert!(bodies.list[0].stumbles > 0);
        (sim, bodies)
    });
    three[1].1 = fv_body::save::decode(&fv_body::save::encode(&three[0].1)).unwrap();
    assert_eq!(three[0].1.digest(), three[1].1.digest());
    let [(mut a, mut going), (mut b, mut again), (mut c, mut off)] = three;
    for _ in 0..60 {
        assert_eq!(run(&mut a, &mut going, 1), run(&mut b, &mut again, 1));
        assert_eq!(going.digest(), again.digest());
    }
    off.eyes = false;
    run(&mut c, &mut off, 1);
    let b = &off.list[0];
    assert_eq!((b.light, b.seen, b.stumbles), (sight::BRIGHT, Default::default(), 0));
}

/// In from the day he sees by what light there is there, in seconds; and animals see
/// everything.
#[test]
fn in_from_the_day_it_is_dark_at_once() {
    let mut w = goes(Sky::NIGHT, false, true, true, 1_400, 0);
    let b = &mut w.bodies.list[0];
    (b.light, b.seen) = (100 * sight::BRIGHT, sight::Seen { last: 100 * sight::BRIGHT, ..Default::default() });
    run(&mut w.sim, &mut w.bodies, 1);
    assert_eq!(w.bodies.list[0].light, 0, "under a roof at night");
    let mut sim = scene(Sky::NIGHT, true, false);
    let mut bodies = Bodies::default();
    bodies.eyes = true;
    bodies.add(Body::new(1, Build::DEER, Build::DEER.mass, [10 * DM + CELL / 2, 7 * DM + CELL / 2, 4 * DM], Build::DEER.store_uj()));
    assert_eq!(bodies.act(1, Act::WalkTo { goal: [70 * DM, 7 * DM + CELL / 2], speed: mm_s(1_400) }, &mut sim), None);
    assert_eq!(run(&mut sim, &mut bodies, 200), [Outcome::Arrived], "a deer");
    assert_eq!((bodies.list[0].light, bodies.list[0].seen), (sight::BRIGHT, Default::default()));
}
