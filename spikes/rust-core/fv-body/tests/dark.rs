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
use fv_core::substance::{STONE, WOOD};
use fv_core::units::celsius;

/// Stone ground 8 m long, boards one cell thick from 4 m on (if `step`), walled and roofed
/// in stone, all of a piece (if `roof`).
fn scene(sky: Sky, step: bool, roof: bool) -> Sim { rising(sky, step, roof, |_| 0) }

/// The same, the stone `up(x)` cells higher at decimetre x.
fn rising(sky: Sky, step: bool, roof: bool, up: impl Fn(usize) -> usize) -> Sim {
    let mut w = common::world(80, 14, 28, 7, celsius(15));
    let [stone, wood] = [STONE, WOOD].map(|s| Cell::solid_of(s, 1000, 2, celsius(15), &w.subs));
    for y in 0..14 { for x in 0..80 {
        for z in 0..4 { common::set(&mut w, x, y, z, stone) }
        if roof { for z in 4..27 { if z == 26 || [0, 79].contains(&x) || [0, 13].contains(&y) { common::set(&mut w, x, y, z, stone) } } }
    } }
    // (One cell of this build's, whatever its size: the lowest step there is.)
    if step { for y in 0..w.ny { for x in w.nx / 2..w.nx { let z = 4 * common::S; if w.get(x, y, z).substance != STONE { w.set(x, y, z, wood) } } } }
    for x in 0..w.nx { for z in 0..up(x / common::S) { for y in 0..w.ny { w.set(x, y, 4 * common::S + z, stone) } } }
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
    if eyes { bodies.list[0].light = light }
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
/// moon, or under a roof, he doesn't see it: walking he stumbles and stops, on his
/// feet; running he goes down, and gets up again; feeling his way he gets there.
#[test]
fn a_step_trips_who_does_not_see_it() {
    let night = Sky::NIGHT;
    for (what, sky, roof, seen) in [("day", DAY(), false, true), ("moon", Sky::moon(), false, true), ("stars", night, false, false), ("roofed, moon", Sky::moon(), true, false)] {
        let w = goes(sky, true, roof, true, 1_400, 160);
        let b = &w.bodies.list[0];
        eprintln!("{what}: {} µlux, {:?}", b.light, w.out);
        if seen { assert_eq!(w.out, [Outcome::Arrived], "{what}"); continue }
        assert_eq!(w.out, [Outcome::Tripped { fell: false }, Outcome::Stopped], "{what}");
        assert!(matches!(b.mode, Mode::Stand) && b.pos[2] == 4 * DM + CELL, "{what}: stands on the step");
        assert!(b.pos[0] < 45 * DM, "{what}: it stopped soon after it");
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

/// On flat ground in full dark a walk at 4 km/h takes 11 % more, rest and all, with
/// steps 6.5 % shorter (Norrbrand et al. 2023, their road; `sight`); by day nothing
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
    assert!((more - 1.11).abs() < 0.002, "{more}");
    let mut b = Body::new(2, Build::MAN, Build::MAN.mass, [0; 3], Build::MAN.store_uj());
    b.light = 0;
    let (short, long) = (walk::stride_of(&b, mm_s(1_111)), walk::stride(mm_s(1_111), b.build.leg));
    assert!((short * 1000 / long - 935).abs() <= 1, "{short} {long}");
}

/// He sees the ground by the light the engine traces to it: the full moon's 2.4 mW/m²
/// (0.25 lux facing it), slanting, within 35 % over 20 s: our own bound. (It comes to 0.14 to 0.17 lux of
/// 0.20: these are lumens by three bands, not by wavelength.) His eyes follow it down into the dark, and up. And what he needs to see by
/// goes as measured.
#[test]
fn the_light_he_sees_by_is_the_worlds() {
    // (A small plot, for speed.)
    let mut w = common::world(16, 16, 24, 7, celsius(15));
    let stone = Cell::solid_of(STONE, 1000, 2, celsius(15), &w.subs);
    for z in 0..4 { for y in 0..16 { for x in 0..16 { common::set(&mut w, x, y, z, stone) } } }
    let mut sim = Sim::new(w, Sky::moon());
    let mut bodies = Bodies::default();
    bodies.add(Body::new(1, Build::MAN, Build::MAN.mass, [8 * DM + CELL / 2, 8 * DM + CELL / 2, 4 * DM], Build::MAN.store_uj()));
    run(&mut sim, &mut bodies, 8);
    let l = (0..400).map(|_| { run(&mut sim, &mut bodies, 1); sight::around(&sim, &bodies.list[0]) }).sum::<i64>() / 400;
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
        let mut sim = rising(Sky::NIGHT, false, false, |x| common::S * if x < 30 { 0 } else if up == 2 { 2 } else { (x - 20) / 10 });
        let mut bodies = Bodies::default();
        bodies.eyes = true;
        bodies.add(Body::new(1, Build::MAN, Build::MAN.mass, [10 * DM + CELL / 2, 7 * DM + CELL / 2, 4 * DM], Build::MAN.store_uj()));
        bodies.list[0].light = sight::STARS;
        assert_eq!(bodies.act(1, Act::WalkTo { goal: [70 * DM, 7 * DM + CELL / 2], speed: mm_s(1_400) }, &mut sim), None);
        let out = run(&mut sim, &mut bodies, 160);
        assert_eq!(out.contains(&Outcome::Tripped { fell: false }), trips, "{up} dm up: {out:?}");
        assert_eq!(out.contains(&Outcome::Arrived), !trips, "{up} dm up: {out:?}");
    }
}

/// How often a walker trips in 100 m of generated valley on a night with no moon.
#[test]
#[ignore = "a measurement"]
fn trips_in_a_hundred_metres_of_valley() {
    use fv_core::gen::{Edits, Generator, Params};
    use fv_core::world::B;
    for seed in [610_563, 1_023_932, 7, 8] {
        let g = Generator::new(seed, Params { dryness: 1_000, ..Params::default() });
        let n = ((32 * 1_000_000 / CELL as usize).div_ceil(B)) as i32;
        let (cx, cy) = ((g.params().valley_x / B as i64) as i32 + n, 160 / B as i32);
        let (x0, y0) = (cx - n / 2, cy - n / 2);
        let (mut lo, mut hi) = (i32::MAX, i32::MIN);
        for by in y0..y0 + n { for bx in x0..x0 + n { let (a, b) = g.column_span(bx, by); lo = lo.min(a); hi = hi.max(b) } }
        let w = g.pool(Edits::new(), [x0, y0, lo], [n as usize, n as usize, (hi - lo + 3) as usize], (g.params().floor_z / B as i64) as i32);
        let mut sim = Sim::new(w, Sky::NIGHT);
        sim.enable_levels_gen(fv_core::levels::Params::default(), &[]);
        let (nx, ny, nz) = (sim.world.nx as i64, sim.world.ny as i64, sim.world.nz as i64);
        let mut bodies = Bodies::default();
        bodies.eyes = true;
        let id = bodies.place(nx / 2, ny / 2, nz - 2, Build::MAN, &sim.world);
        let (mut trips, mut falls, mut far, mut rises, mut was) = (0, 0, 0f64, 0, [0i64; 3]);
        let mut k = 0u64;
        for t in 0..6_000u64 {
            let b = &mut bodies.list[0];
            b.light = sight::STARS;
            if matches!(b.mode, Mode::Stand) {
                k += 1;
                let r = fv_core::rng::hash(seed, 1, k, 0);
                let goal = [(nx / 8 + (r >> 8) as i64 % (nx * 3 / 4)) * CELL, (ny / 8 + (r >> 30) as i64 % (ny * 3 / 4)) * CELL];
                bodies.act(id, Act::WalkTo { goal, speed: mm_s(1_300) }, &mut sim);
            }
            // (The world's own physics is of no account here.)
            sim.world.tick += 1;
            for (_, o) in bodies.step(&mut sim) { match o { Outcome::Tripped { fell } => { trips += 1; falls += fell as u32 } _ => {} } }
            let p = bodies.list[0].pos;
            if t > 0 && matches!(bodies.list[0].mode, Mode::Walk { .. }) { far += (((p[0] - was[0]).pow(2) + (p[1] - was[1]).pow(2)) as f64).sqrt() / 1e6; rises += (p[2] > was[2]) as u32 }
            was = p;
        }
        eprintln!("seed {seed}: {far:.0} m, {rises} rises, {trips} trips ({falls} falls): {:.1} in 100 m", trips as f64 * 100.0 / far);
    }
}
