//! Where to look for food as the mind's own choice (`Config::new_ground`, `fv_mind_lab::ground`), in a bare test layer: a hungry
//! fox-mind on an empty plain, told only what walking costs. And its part of a save.

use fv_mind_lab::fox::sim::Sim;
use fv_mind_lab::fox::world::Kind;
use fv_mind_lab::ground::{Fade, Grounds, NewGround, Trip, GROUNDS_MAX};
use fv_mind_lab::long::ck::{ground_ck, Cx};
use fv_mind_lab::mind::{Action, Forage, Sense, Worth};
use fv_mind_lab::rng::hash;

const G: NewGround = NewGround { stay: 100, sight: 4, fade: Fade::Half(2_000), hope: 1_000, again: 300 };
const T: Trip = Trip { cost: 100, time: 1_000, home: None, sight: 4, size: (64, 64), fleeting: None };

fn sim() -> Sim {
    let mut s = Sim::new(5);
    s.m.cfg.sight_options = true;
    s.m.cfg.forage = Some(Forage { span: 200, floor: 40, harm_settles: true });
    s.m.cfg.new_ground = Some(G);
    s.w.foxes[0].x = 30; s.w.foxes[0].y = 30;
    s
}
/// What it senses at (`x`, `y`): nothing, hungry.
fn at(s: &mut Sim, x: i32, y: i32, t: Trip) -> Sense {
    s.w.foxes[0].x = x; s.w.foxes[0].y = y; s.w.foxes[0].hunger = 500;
    for e in s.w.entities.iter_mut().filter(|e| e.kind == Kind::Berry) { e.servings = 0; }
    s.w.pre_step();
    let mut e = s.w.sense(0);
    e.seen.clear(); e.cues.clear(); e.alarms.clear();
    e.worth = Some(Worth { of: vec![], got: None, trip: Some(t) });
    e
}
/// Walks it about for `n` ticks, a cell a tick: the aims it had, one after another.
fn walk(s: &mut Sim, n: usize, t: Trip) -> Vec<(i32, i32)> {
    let (mut x, mut y) = (30, 30);
    let mut aims: Vec<(i32, i32)> = vec![];
    for _ in 0..n {
        let e = at(s, x, y, t);
        let a = s.m.live(&e);
        if let Some(g) = s.m.ground.trip {
            if aims.last() != Some(&g) { aims.push(g); }
            assert_eq!(a, Action::WalkTo { x: g.0, y: g.1 }, "{}", s.m.last.why);
            x += (g.0 - x).signum(); y += (g.1 - y).signum();
        }
        s.w.post_step(&[a]);
    }
    aims
}

/// A walk is kept to until the ground ahead is seen to be empty: it is never turned round halfway, and ground just looked over is not made for
/// again while there is any it hasn't seen.
#[test]
fn it_walks_on_over_new_ground_and_not_back() {
    let mut s = sim();
    let aims = walk(&mut s, 60, T);
    println!("aims: {aims:?}, looked over: {:?}", s.m.ground.looked);
    assert!(aims.len() >= 4, "it goes on looking");
    for (i, a) in aims.iter().enumerate() { assert!(!aims[..i].contains(a), "made for {a:?} twice: {aims:?}"); }
    assert!(s.m.ground.looked.len() > 5);
}

/// Finding nothing lowers its hope until no walk pays: then it stays. With time the hope it was born with comes back, and it looks again.
#[test]
fn it_gives_up_when_no_walk_pays_and_tries_again_later() {
    let mut s = sim();
    let dear = Trip { cost: 3_000, ..T };
    walk(&mut s, 150, dear);
    let h = s.m.hope(s.m.last_think.unwrap());
    println!("hope after 150 ticks of nothing: {h}; trip {:?}", s.m.ground.trip);
    assert!(s.m.ground.trip.is_none() && s.m.ground.net == 0, "it still walks at a hope of {h}");
    // (A bad winter doesn't teach it to hope for nothing for good: long after, hungry again in the same place, it sets out.)
    let mut e = at(&mut s, 30, 30, dear);
    e.tick = s.m.last_think.unwrap() + 20_000;
    assert_eq!(s.m.hope(e.tick), G.hope);
    s.m.live(&e);
    assert!(s.m.ground.trip.is_some(), "it never looks again: {}", s.m.last.why);
}

/// It goes to the ground that paid best, net of the walk, and with young waiting to one from which it can come back.
#[test]
fn it_goes_where_a_walk_pays_most() {
    let aim = |known: Vec<(i32, i32, i64, u32)>, t: Trip| {
        let mut s = sim();
        s.m.ground.known = known;
        let e = at(&mut s, 30, 30, t);
        s.m.live(&e);
        s.m.ground.trip
    };
    assert_eq!(aim(vec![(50, 30, 5_000, 0), (30, 40, 5_000, 0)], T), Some((30, 40)), "the nearer of two alike");
    assert_eq!(aim(vec![(50, 30, 9_000, 0), (30, 40, 5_000, 0)], T), Some((50, 30)), "the better one further off");
    assert_eq!(aim(vec![(50, 30, 9_000, 0), (30, 40, 5_000, 0)], Trip { home: Some((30, 30, 12)), ..T }), Some((30, 40)), "not further than it can go from its young");
    let dear = Trip { cost: 40_000, ..T };
    assert_eq!(aim(vec![(30, 40, 5_000, 0)], dear), Some((30, 40)), "it pays the way there");
    assert_eq!(aim(vec![(30, 40, 5_000, 0)], Trip { home: Some((30, 30, i32::MAX)), ..dear }), None, "but not the way there and back");
}

/// Equal chances have no favourite direction.
#[test]
fn no_direction_is_favoured() {
    let (mut dx, mut dy, mut n) = (0, 0, 0);
    for who in 0..400 {
        let mut s = sim();
        s.m.who = hash(who, 1, 2, 3);
        let e = at(&mut s, 30, 30, T);
        s.m.live(&e);
        let (x, y) = s.m.ground.trip.expect("a walk");
        dx += (x - 30).signum(); dy += (y - 30).signum(); n += 1;
    }
    println!("{n} walks, {dx} more east than west, {dy} more south than north");
    assert!(dx.abs() < 60 && dy.abs() < 60);
}

fn bytes(s: &mut Sim) -> Vec<u8> { let mut c = Cx::writer(); ground_ck(&mut s.m, &mut c); c.buf }
fn read(b: &[u8]) -> Option<Grounds> { let mut s = sim(); let mut c = Cx::reader(b.to_vec()); ground_ck(&mut s.m, &mut c); (!c.bad() && c.at_end()).then_some(s.m.ground) }

/// What it knows goes through a save unchanged; cut, changed or random bytes are refused or read as something a mind could hold, never a panic.
#[test]
fn saved_grounds_come_back_and_damaged_ones_do_no_harm() {
    let mut s = sim();
    walk(&mut s, 60, T);
    s.m.ground.known = (0..GROUNDS_MAX as i32).map(|k| (k, 2 * k, 1_000 * k as i64, k as u32)).collect();
    let b = bytes(&mut s);
    assert_eq!(read(&b).as_ref(), Some(&s.m.ground));
    for cut in 0..b.len() { assert!(read(&b[..cut]).is_none(), "cut at {cut}"); }
    let mut opened = 0;
    for k in 0..200_000u64 {
        let r = |i: u64| hash(k, i, 5, 0xf0dd);
        let mut x = b.clone();
        if k % 4 == 0 { x = (0..r(0) % 80).map(|i| r(i + 9) as u8 >> (r(1) % 8)).collect(); }
        else { for i in 0..1 + r(2) % 4 { let n = x.len() as u64; x[(r(i + 3) % n) as usize] = r(i + 7) as u8; } }
        let Some(g) = read(&x) else { continue };
        opened += 1;
        assert!(g.known.len() <= GROUNDS_MAX && g.looked.len() <= GROUNDS_MAX);
        // (And a mind that read it can think.)
        if opened % 50 == 0 { let mut s = sim(); s.m.ground = g; let e = at(&mut s, 30, 30, T); s.m.live(&e); }
    }
    println!("{opened} of 200,000 damaged records opened");
    assert!(opened > 1_000);
    let mut many = sim();
    many.m.ground.known = vec![(1, 1, 1, 1); GROUNDS_MAX + 1];
    assert!(read(&bytes(&mut many)).is_none(), "too many grounds");
}
