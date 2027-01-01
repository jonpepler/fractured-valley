//! A roe lives by her own mind in the generated valley: she goes to grass and eats it,
//! the books stay exact, and the same life comes out every time.

use fv_body::body::{Body, Build};
use fv_body::units::CELL;
use fv_body::Bodies;
use fv_core::gen::{Edits, Generator, Params};
use fv_core::rad::Sky;
use fv_core::sim::Sim;
use fv_core::substance::STONE;
use fv_core::world::World;
use fv_lives::roe::Roe;
use fv_lives::way::{Walk, Way};
use fv_lives::{save, Date, Lives};
use fv_mind_lab::mind::Action;

/// The page's valley, `n` bricks across (as `fv_wasm::valley::build`).
fn valley(n: i32) -> Sim {
    let g = Generator::new(1, Params::default());
    let b = fv_core::world::B as i32;
    let (cx, cy) = (g.params().valley_x as i32 / b, 160 / b);
    let (x0, y0) = (cx - n / 2, cy - n / 2);
    let spans: Vec<_> = (y0..y0 + n).flat_map(|y| (x0..x0 + n).map(move |x| (x, y))).map(|(x, y)| g.column_span(x, y)).collect();
    let (lo, hi) = (spans.iter().map(|s| s.0).min().unwrap(), spans.iter().map(|s| s.1).max().unwrap());
    let w = g.pool(Edits::new(), [x0, y0, lo], [n as usize, n as usize, (hi - lo + 3) as usize], g.params().floor_z as i32 / b);
    let mut sim = Sim::new(w, Sky::afternoon());
    sim.enable_levels_gen(fv_core::levels::Params::default(), &[]);
    sim
}

type All = (Sim, Bodies, Lives);

fn place() -> All {
    let sim = valley(40);
    let mut bodies = Bodies::default();
    let (x, y) = (sim.world.nx as i64 / 4, sim.world.ny as i64 / 2);
    let id = bodies.place(x, y, sim.world.nz as i64 - 2, Build::DEER, &sim.world);
    let mut lives = Lives::new(&sim.world, Date { day_of_year: 170, second_of_day: 16 * 3600 });
    let roe = Roe::new(id, 1, &lives.grass);
    lives.list.push(roe);
    (sim, bodies, lives)
}

fn run((sim, bodies, lives): &mut All, ticks: u64) {
    for _ in 0..ticks {
        bodies.write_loads(&mut sim.world);
        sim.step();
        let done = bodies.step(sim);
        lives.step(sim, bodies, &done);
    }
}

fn live(ticks: u64) -> All {
    let mut a = place();
    run(&mut a, ticks);
    a
}

/// Hungry and with grass all about, she chooses to eat, and does; and once more, the same.
#[test]
fn she_goes_to_the_grass_and_eats() {
    let (a, b) = std::thread::scope(|s| { let h = s.spawn(|| live(1_500)); let a = live(1_500); (a, h.join().unwrap()) });
    let (sim, bodies, lives) = &a;
    let (r, body) = (&lives.list[0], &bodies.list[0]);
    assert!(matches!(r.chose, Action::Eat { .. }), "{:?}", r.chose);
    assert!(r.eaten > 500_000, "{} µg", r.eaten);
    // (It went down her throat, with its water: fv-body's own tests weigh it to the µg.)
    assert!(body.taken_mass > r.eaten && body.taken_mass < 4 * r.eaten, "{} µg down, {} counted", body.taken_mass, r.eaten);
    assert_eq!((sim.energy_gap(), sim.mass_gap(), body.gap()), (0, 0, (0, 0)));
    assert!(sim.first_impossible().is_none() && body.first_impossible().is_none());
    assert_eq!((sim.hash(), bodies.digest(), r.eaten, r.ticks), (b.0.hash(), b.1.digest(), b.2.list[0].eaten, b.2.list[0].ticks));
}

/// A wall across her way: round its end, if that is close by; stuck, if it isn't.
#[test]
fn the_body_finds_its_way_round_a_wall() {
    let wall = |long: usize| {
        let mut w = World::new(140, 140, 20, 1, fv_core::units::celsius(15));
        let subs = w.subs.clone();
        let stone = fv_core::cell::Cell::solid_of(STONE, 1000, 0, fv_core::units::celsius(15), &subs);
        for y in 0..140 { for x in 0..140 { for z in 0..3 { w.set(x, y, z, stone) } } }
        for y in 70 - long..70 + long { for z in 3..15 { w.set(70, y, z, stone) } }
        w
    };
    let go = |w: &World| {
        let mut b = Body::new(1, Build::DEER, Build::DEER.mass, [50 * CELL, 70 * CELL, 3 * CELL], Build::DEER.store_uj());
        let mut walk = Walk::to([90 * CELL, 70 * CELL], 0);
        for t in 0..200u64 {
            match walk.next(&b, w, t * 20) { Way::Go(p) => { b.pos[0] = p[0]; b.pos[1] = p[1] } end => return (end, b.pos[0] / CELL) }
        }
        panic!("still going")
    };
    assert_eq!(go(&wall(15)).0, Way::Arrived);
    let (end, x) = go(&wall(60));
    assert!(end == Way::Stuck && x < 70, "{end:?} at {x}");
}

/// Saved and loaded at odd moments (looking about, walking, in the middle of a mouthful), the
/// same life; and what is cut, changed or meant for another world is refused, never a crash.
#[test]
fn a_life_loaded_halfway_ends_the_same() {
    let mut a = place();
    a.2.follow_the_sun(&mut a.0);
    let mut b: Option<All> = None;
    let mut bytes = Vec::new();
    for (k, n) in [(0, 137), (1, 410), (2, 183), (3, 270), (4, 300)] {
        run(&mut a, n);
        if let Some(b) = &mut b {
            run(b, n);
            assert_eq!((a.0.hash(), a.1.digest()), (b.0.hash(), b.1.digest()), "leg {k}");
            assert!(save::encode(&a.2) == save::encode(&b.2), "leg {k}");
        }
        bytes = save::encode(&a.2);
        let sim = fv_core::checkpoint::import(&fv_core::checkpoint::export(&a.0));
        let bodies = fv_body::save::decode(&fv_body::save::encode(&a.1)).unwrap();
        let lives = save::decode(&bytes, &sim.world, &bodies).unwrap();
        assert!(save::encode(&lives) == bytes, "leg {k}: back to the same bytes");
        b = Some((sim, bodies, lives));
    }
    assert!(a.2.list[0].eaten > 0);
    let (sim, bodies, _) = &a;
    // (The first version had no sun to follow: read, and the sky stays as it is.)
    let mut old = bytes.clone();
    old[4] = 1;
    assert_eq!(old.remove(10), 2, "the sun, on");
    let l = save::decode(&old, &sim.world, bodies).unwrap();
    assert!(!l.sun && l.date == a.2.date && l.list[0].eaten == a.2.list[0].eaten);
    for n in (0..bytes.len()).step_by(bytes.len() / 300 + 1) { assert!(save::decode(&bytes[..n], &sim.world, bodies).is_err(), "cut to {n}") }
    for t in [0, 7, 40_000_000_000] { assert_eq!(Date::told(t, 364, 86_399).at(t), (364, 86_399)) }
    assert!(save::decode(&bytes, &sim.world, &Bodies::default()).is_err(), "nobody's");
    assert!(save::decode(&bytes, &World::new(100, 100, 20, 1, fv_core::units::celsius(15)), bodies).is_err(), "another world's");
    // (Any byte changed: refused, or a life that can go on.)
    let (mut refused, mut read) = (0, Vec::new());
    for i in (0..bytes.len()).step_by(bytes.len() / 600 + 1) {
        for bit in [1u8, 0x40, 0xff] {
            let mut x = bytes.clone();
            x[i] ^= bit;
            match save::decode(&x, &sim.world, bodies) { Ok(l) => read.push(l), Err(_) => refused += 1 }
        }
    }
    eprintln!("{} bytes; {refused} changes refused, {} read", bytes.len(), read.len());
    assert!(refused > 100);
    for l in read.into_iter().take(12) {
        let sim = fv_core::checkpoint::import(&fv_core::checkpoint::export(sim));
        let bodies = fv_body::save::decode(&fv_body::save::encode(bodies)).unwrap();
        run(&mut (sim, bodies, l), 40);
    }
}

/// The sky stays as it was made unless the lives follow the sun; then it moves with the
/// date, a little each minute, and the books stay exact as it does.
#[test]
fn the_sun_moves_only_when_asked() {
    let mut a = place();
    let was = a.0.sky;
    run(&mut a, 1_300);
    assert_eq!(a.0.sky, was);
    a.2.follow_the_sun(&mut a.0);
    let first = a.0.sky;
    assert_ne!(first, was);
    run(&mut a, 2_400);
    let now = a.0.sky;
    assert!(now.sun_dir != first.sun_dir && now.sun_w_m2 <= first.sun_w_m2 && first.sun_w_m2 - now.sun_w_m2 < 20, "{first:?} {now:?}");
    assert_eq!((a.0.energy_gap(), a.0.mass_gap()), (0, 0));
}
