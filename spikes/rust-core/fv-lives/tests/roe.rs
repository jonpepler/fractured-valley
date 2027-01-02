//! A roe lives by her own mind in the generated valley: she goes to grass and eats it,
//! the books stay exact, and the same life comes out every time.

use fv_body::body::{Body, Build, Mode};
use fv_body::wild::Posture;
use fv_body::units::CELL;
use fv_body::Bodies;
use fv_core::gen::{Edits, Generator, Params};
use fv_core::rad::Sky;
use fv_core::sim::Sim;
use fv_core::substance::STONE;
use fv_core::world::World;
use fv_lives::roe::{Doing, Roe, BEAT};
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

fn place() -> All { place_in(40) }

fn place_in(n: i32) -> All {
    let sim = valley(n);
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

/// An order her body refuses when it is given isn't lost. Sleep, or the wish to look about her,
/// comes with her mouth in the grass: she finishes the tuft, and then lies down, or looks up.
/// (She used to stand there asleep for as long as she slept: five hours, by day.) And lying, with
/// the order to get up gone by unheard, she gets up.
#[test]
fn an_order_her_body_refuses_is_given_again() {
    for (chose, doing, pose) in [(Action::Sleep, Doing::Lie, Posture::Bedded), (Action::Freeze, Doing::Stand, Posture::Alert)] {
        let mut a = live(900);
        // (Just after she has thought, so that nothing she thinks next changes it.)
        let ready = |a: &All| (a.0.world.tick + a.2.list[0].id * 37) % BEAT == 1 && matches!(a.1.list[0].mode, Mode::Graze(_));
        for _ in 0..20 * BEAT { if ready(&a) { break } run(&mut a, 1) }
        assert!(ready(&a), "she grazes: {:?}", a.1.list[0].mode);
        let grazes = a.2.list[0].doing.clone();
        (a.2.list[0].chose, a.2.list[0].doing) = (chose, doing);
        let is = |a: &All| matches!(&a.1.list[0].mode, Mode::Posture(p) if p.posture == pose);
        for _ in 0..BEAT - 3 { if is(&a) { break } run(&mut a, 1) }
        assert!(is(&a), "{pose:?}: {:?}", a.1.list[0].mode);
        a.2.list[0].doing = grazes;
        run(&mut a, 1);
        assert!(!matches!(a.1.list[0].mode, Mode::Posture(_)), "she gets up: {:?}", a.1.list[0].mode);
    }
}

/// Between her meals she rests, and lies down for it: whenever her mind has said for a while that
/// she stays, she lies. (She used to stand with her head up for it, seven hours a day.)
#[test]
fn she_lies_down_to_rest() {
    let mut a = place();
    // (Put down with a full belly: an empty one keeps her eating for three hours first.)
    a.1.list[0].stomach_mass = fv_body::drink::stomach_max(&a.1.list[0]);
    let (mut since, mut rested) = (0, 0);
    for _ in 0..60 {
        run(&mut a, BEAT);
        let stays = a.2.list[0].chose == Action::Stay;
        since = if stays { since + 1 } else { 0 };
        if since < 3 { continue }
        assert!(matches!(&a.1.list[0].mode, Mode::Posture(p) if p.posture == Posture::Bedded), "she rests: {:?}", a.1.list[0].mode);
        rested += 1;
        if rested == 20 { return }
    }
    panic!("she never rested in a quarter of an hour");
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
        let mut t = 0;
        while t < 4_000 {
            match walk.next(&b, w, t) { Way::Looking => t += 1, Way::Go(p) => { b.pos[0] = p[0]; b.pos[1] = p[1]; t += 20 } end => return (end, b.pos[0] / CELL) }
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

/// In 200 m of meadow, which takes her far longer to look all round than a small field does, the
/// grass she has set out for stays in sight: she gets there and eats. (It dropped out of sight
/// after 2.5 minutes, so she turned back half way, over and over: 20 km in a day.)
#[test]
fn she_gets_to_the_grass_she_sets_out_for_in_a_big_field() {
    let mut a = place_in(250);
    let (mut walked, mut last) = (0, a.1.list[0].pos);
    for _ in 0..900 {
        run(&mut a, 20);
        let p = a.1.list[0].pos;
        walked += fv_lives::way::far([last[0], last[1]], [p[0], p[1]]);
        last = p;
    }
    let walked = walked / 1_000_000;
    let ate = a.2.list[0].eaten / 1_000_000;
    eprintln!("walked {walked} m and ate {ate} g in a quarter of an hour");
    assert!(walked < 130 && ate > 27, "walked {walked} m and ate {ate} g in a quarter of an hour");
}

/// Saved in the middle of looking for a way round, she finds the same one.
#[test]
fn a_search_loaded_halfway_finds_the_same_way() {
    let mut a = place();
    run(&mut a, 1);
    while !matches!(a.1.list[0].mode, Mode::Posture(_)) { run(&mut a, 1); assert!(a.0.world.tick < 100) }
    // (She stands looking about her; on her feet and free, for the walk she is given here.)
    a.1.act(a.2.list[0].id, fv_body::Act::Stand, &mut a.0);
    let b = &a.1.list[0];
    let (at, z) = ([b.pos[0], b.pos[1]], b.feet_cell()[2] - 1);
    let mut walk = Walk::to([at[0] + 3_000_000, at[1]], a.0.world.tick);
    walk.search = Some(fv_lives::way::Search { at, spots: vec![[0, 0, z, 0]], next: 0 });
    a.2.list[0].doing = fv_lives::roe::Doing::Walk(walk);
    let looking = |a: &All| matches!(&a.2.list[0].doing, fv_lives::roe::Doing::Walk(w) if w.search.as_ref().is_some_and(|s| s.spots.len() > 1));
    run(&mut a, 1);
    assert!(looking(&a), "still looking after a tick");
    let bytes = save::encode(&a.2);
    let sim = fv_core::checkpoint::import(&fv_core::checkpoint::export(&a.0));
    let bodies = fv_body::save::decode(&fv_body::save::encode(&a.1)).unwrap();
    let lives = save::decode(&bytes, &sim.world, &bodies).unwrap();
    assert!(save::encode(&lives) == bytes);
    let mut b = (sim, bodies, lives);
    let mut ticks = 0;
    while looking(&a) {
        (run(&mut a, 1), run(&mut b, 1));
        assert!(save::encode(&a.2) == save::encode(&b.2));
        ticks += 1;
        assert!(ticks < 40, "under two seconds");
    }
    (run(&mut a, 60), run(&mut b, 60));
    assert!((a.0.hash(), a.1.digest()) == (b.0.hash(), b.1.digest()) && a.1.list[0].pos[0] > at[0], "on her way");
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
