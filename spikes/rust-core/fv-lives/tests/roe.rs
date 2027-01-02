//! A roe lives by her own mind in the generated valley: she goes to grass and eats it,
//! the books stay exact, and the same life comes out every time.

use fv_body::body::{Body, Build, Mode};
use fv_body::wild::Posture;
use fv_body::units::CELL;
use fv_body::Bodies;
use fv_core::substance::STONE;
use fv_core::world::World;
use fv_game::save::From;
use fv_game::Game;
use fv_lives::roe::{Doing, Roe, BEAT};
use fv_lives::way::{Walk, Way};
use fv_lives::{save, Date};
use fv_mind_lab::mind::Action;

fn place() -> Game { place_in(32) }

/// A doe in the page's valley, `metres` across, at four in the afternoon on the 20th of June.
fn place_in(metres: u32) -> Game {
    let mut g = Game::valley(metres, 1, 1_000);
    let w = &g.sim().world;
    let (x, y, z) = (w.nx as i32 / 4, w.ny as i32 / 2, w.nz as i32 - 2);
    g.place_roe(x, y, z, 1, 170, 16 * 3_600);
    g
}

fn run(g: &mut Game, ticks: u64) { for _ in 0..ticks { g.tick(); } }

fn live(ticks: u64) -> Game {
    let mut g = place();
    run(&mut g, ticks);
    g
}

fn body(g: &Game) -> &Body { &g.bodies().unwrap().list[0] }
fn roe(g: &Game) -> &Roe { &g.lives().unwrap().list[0] }
fn roe_mut(g: &mut Game) -> &mut Roe { &mut g.for_tests().lives.as_mut().unwrap().list[0] }
fn lives(g: &Game) -> Vec<u8> { save::encode(g.lives().unwrap()) }
fn bodies(g: &Game) -> u64 { g.bodies().unwrap().digest() }
/// The same game, saved and opened again.
fn again(g: &mut Game) -> Game { Game::load(&g.save().unwrap(), From::Own).unwrap() }

/// An order her body refuses when it is given isn't lost. Sleep, or the wish to look about her,
/// comes with her mouth in the grass: she finishes the tuft, and then lies down, or looks up.
/// (She used to stand there asleep for as long as she slept: five hours, by day.) And lying, with
/// the order to get up gone by unheard, she gets up.
#[test]
fn an_order_her_body_refuses_is_given_again() {
    for (chose, doing, pose) in [(Action::Sleep, Doing::Lie, Posture::Bedded), (Action::Freeze, Doing::Stand, Posture::Alert)] {
        let mut a = live(900);
        // (Just after she has thought, so that nothing she thinks next changes it.)
        let ready = |a: &Game| (a.sim().world.tick + roe(&a).id * 37) % BEAT == 1 && matches!(body(&a).mode, Mode::Graze(_));
        for _ in 0..20 * BEAT { if ready(&a) { break } run(&mut a, 1) }
        assert!(ready(&a), "she grazes: {:?}", body(&a).mode);
        let grazes = roe(&a).doing.clone();
        { let r = roe_mut(&mut a); (r.chose, r.doing) = (chose, doing); }
        let is = |a: &Game| matches!(&body(&a).mode, Mode::Posture(p) if p.posture == pose);
        for _ in 0..BEAT - 3 { if is(&a) { break } run(&mut a, 1) }
        assert!(is(&a), "{pose:?}: {:?}", body(&a).mode);
        roe_mut(&mut a).doing = grazes;
        run(&mut a, 1);
        assert!(!matches!(body(&a).mode, Mode::Posture(_)), "she gets up: {:?}", body(&a).mode);
    }
}

/// Between her meals she rests, and lies down for it: whenever her mind has said for a while that
/// she stays, she lies. (She used to stand with her head up for it, seven hours a day.)
#[test]
fn she_lies_down_to_rest() {
    let mut a = place();
    // (Put down with a full belly: an empty one keeps her eating for three hours first.)
    let b = &mut a.for_tests().bodies.as_mut().unwrap().list[0];
    b.stomach_mass = fv_body::drink::stomach_max(b);
    let (mut since, mut rested) = (0, 0);
    for _ in 0..60 {
        run(&mut a, BEAT);
        let stays = roe(&a).chose == Action::Stay;
        since = if stays { since + 1 } else { 0 };
        if since < 3 { continue }
        assert!(matches!(&body(&a).mode, Mode::Posture(p) if p.posture == Posture::Bedded), "she rests: {:?}", body(&a).mode);
        rested += 1;
        if rested == 20 { return }
    }
    panic!("she never rested in a quarter of an hour");
}

/// Hungry and with grass all about, she chooses to eat, and does; and once more, the same.
#[test]
fn she_goes_to_the_grass_and_eats() {
    let (a, b) = std::thread::scope(|s| { let h = s.spawn(|| live(1_500)); let a = live(1_500); (a, h.join().unwrap()) });
    let (sim, r, body) = (a.sim(), roe(&a), body(&a));
    assert!(matches!(r.chose, Action::Eat { .. }), "{:?}", r.chose);
    assert!(r.eaten > 500_000, "{} µg", r.eaten);
    // (It went down her throat, with its water: fv-body's own tests weigh it to the µg.)
    assert!(body.taken_mass > r.eaten && body.taken_mass < 4 * r.eaten, "{} µg down, {} counted", body.taken_mass, r.eaten);
    assert_eq!((sim.energy_gap(), sim.mass_gap(), body.gap()), (0, 0, (0, 0)));
    assert!(sim.first_impossible().is_none() && body.first_impossible().is_none());
    assert_eq!((sim.hash(), bodies(&a), r.eaten, r.ticks), (b.sim().hash(), bodies(&b), roe(&b).eaten, roe(&b).ticks));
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
    { let p = a.for_tests(); p.lives.as_mut().unwrap().follow_the_sun(p.sim); }
    let mut b: Option<Game> = None;
    let mut bytes = Vec::new();
    for (k, n) in [(0, 137), (1, 410), (2, 183), (3, 270), (4, 300)] {
        run(&mut a, n);
        if let Some(b) = &mut b {
            run(b, n);
            assert_eq!((a.sim().hash(), bodies(&a)), (b.sim().hash(), bodies(b)), "leg {k}");
            assert!(lives(&a) == lives(b), "leg {k}");
        }
        bytes = lives(&a);
        let l = again(&mut a);
        assert!(lives(&l) == bytes, "leg {k}: back to the same bytes");
        b = Some(l);
    }
    assert!(roe(&a).eaten > 0);
    let mut spare: Vec<Game> = (0..12).map(|_| again(&mut a)).collect();
    let (w, them) = (&a.sim().world, a.bodies().unwrap());
    // (The first version had no sun to follow: read, and the sky stays as it is.)
    let mut old = bytes.clone();
    old[4] = 1;
    assert_eq!(old.remove(10), 2, "the sun, on");
    let l = save::decode(&old, w, them).unwrap();
    assert!(!l.sun && l.date == a.lives().unwrap().date && l.list[0].eaten == roe(&a).eaten);
    for n in (0..bytes.len()).step_by(bytes.len() / 300 + 1) { assert!(save::decode(&bytes[..n], w, them).is_err(), "cut to {n}") }
    for t in [0, 7, 40_000_000_000] { assert_eq!(Date::told(t, 364, 86_399).at(t), (364, 86_399)) }
    assert!(save::decode(&bytes, w, &Bodies::default()).is_err(), "nobody's");
    assert!(save::decode(&bytes, &World::new(100, 100, 20, 1, fv_core::units::celsius(15)), them).is_err(), "another world's");
    // (Any byte changed: refused, or a life that can go on.)
    let (mut refused, mut read) = (0, Vec::new());
    for i in (0..bytes.len()).step_by(bytes.len() / 600 + 1) {
        for bit in [1u8, 0x40, 0xff] {
            let mut x = bytes.clone();
            x[i] ^= bit;
            match save::decode(&x, w, them) { Ok(l) => read.push(l), Err(_) => refused += 1 }
        }
    }
    eprintln!("{} bytes; {refused} changes refused, {} read", bytes.len(), read.len());
    assert!(refused > 100);
    for (g, l) in spare.iter_mut().zip(read) {
        *g.for_tests().lives = Some(l);
        run(g, 40);
    }
}

/// In 200 m of meadow, which takes her far longer to look all round than a small field does, the
/// grass she has set out for stays in sight: she gets there and eats. (It dropped out of sight
/// after 2.5 minutes, so she turned back half way, over and over: 20 km in a day.)
#[test]
fn she_gets_to_the_grass_she_sets_out_for_in_a_big_field() {
    let mut a = place_in(200);
    let (mut walked, mut last) = (0, body(&a).pos);
    for _ in 0..900 {
        run(&mut a, 20);
        let p = body(&a).pos;
        walked += fv_lives::way::far([last[0], last[1]], [p[0], p[1]]);
        last = p;
    }
    let walked = walked / 1_000_000;
    let ate = roe(&a).eaten / 1_000_000;
    eprintln!("walked {walked} m and ate {ate} g in a quarter of an hour");
    assert!(walked < 130 && ate > 27, "walked {walked} m and ate {ate} g in a quarter of an hour");
}

/// Saved in the middle of looking for a way round, she finds the same one.
#[test]
fn a_search_loaded_halfway_finds_the_same_way() {
    let mut a = place();
    run(&mut a, 1);
    while !matches!(body(&a).mode, Mode::Posture(_)) { run(&mut a, 1); assert!(a.sim().world.tick < 100) }
    // (She stands looking about her; on her feet and free, for the walk she is given here.)
    let id = roe(&a).id;
    a.act(id, fv_body::Act::Stand);
    let b = &body(&a);
    let (at, z) = ([b.pos[0], b.pos[1]], b.feet_cell()[2] - 1);
    let mut walk = Walk::to([at[0] + 3_000_000, at[1]], a.sim().world.tick);
    walk.search = Some(fv_lives::way::Search { at, spots: vec![[0, 0, z, 0]], next: 0 });
    roe_mut(&mut a).doing = Doing::Walk(walk);
    let looking = |a: &Game| matches!(&roe(&a).doing, Doing::Walk(w) if w.search.as_ref().is_some_and(|s| s.spots.len() > 1));
    run(&mut a, 1);
    assert!(looking(&a), "still looking after a tick");
    let mut b = again(&mut a);
    assert!(lives(&a) == lives(&b));
    let mut ticks = 0;
    while looking(&a) {
        (run(&mut a, 1), run(&mut b, 1));
        assert!(lives(&a) == lives(&b));
        ticks += 1;
        assert!(ticks < 40, "under two seconds");
    }
    (run(&mut a, 60), run(&mut b, 60));
    assert!((a.sim().hash(), bodies(&a)) == (b.sim().hash(), bodies(&b)) && body(&a).pos[0] > at[0], "on her way");
}

/// The sky stays as it was made unless the lives follow the sun; then it moves with the
/// date, a little each minute, and the books stay exact as it does.
#[test]
fn the_sun_moves_only_when_asked() {
    let mut a = place();
    let was = a.sim().sky;
    run(&mut a, 1_300);
    assert_eq!(a.sim().sky, was);
    { let p = a.for_tests(); p.lives.as_mut().unwrap().follow_the_sun(p.sim); }
    let first = a.sim().sky;
    assert_ne!(first, was);
    run(&mut a, 2_400);
    let now = a.sim().sky;
    assert!(now.sun_dir != first.sun_dir && now.sun_w_m2 <= first.sun_w_m2 && first.sun_w_m2 - now.sun_w_m2 < 20, "{first:?} {now:?}");
    assert_eq!((a.sim().energy_gap(), a.sim().mass_gap()), (0, 0));
}
