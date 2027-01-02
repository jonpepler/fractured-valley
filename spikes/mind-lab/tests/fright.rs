//! Fright as the mind's own choice (`Config::fright`, `fv_mind_lab::fright`), in a bare test layer: a roe-sized mind in an open field, and a strange
//! shape its own size that walks, stands or runs. What each does is judged by the one sum; nothing says what the shape is.

use fv_mind_lab::fox::sim::Sim;
use fv_mind_lab::fox::world::Kind;
use fv_mind_lab::fright::{come, fright_ck, near, Calm, Fright, Held, Looks, Meeting, Near, CALM, HELD};
use fv_mind_lab::memo::{MemoCfg, Priors, NO_KIND};
use fv_mind_lab::long::ck::Cx;
use fv_mind_lab::mind::{Action, Seen, Sense};

/// The wild roe's (`fv_wildlife::brain::fright_of`).
const ROE: Fright = Fright { half: 3_240, strange: 600, run: 80 };
const ME: (i32, i32) = (0, 0);

fn sim(hunger: i32) -> Sim {
    let mut s = Sim::new(5);
    s.m.cfg.fright = Some(ROE);
    s.w.foxes[0].x = 30; s.w.foxes[0].y = 30; s.w.foxes[0].hunger = hunger;
    for e in s.w.entities.iter_mut().filter(|e| e.kind == Kind::Berry) { e.servings = 0; }
    s
}
/// It is at a meal: one berry, in reach and never ending.
fn sense(s: &mut Sim, hunger: i32) -> Sense {
    s.w.foxes[0].hunger = hunger;
    s.w.pre_step();
    let mut e = s.w.sense(0);
    let kind = s.m.kinds.iter().position(|k| k.edible).unwrap() as fv_mind_lab::mind::KindIx;
    e.seen = vec![Seen { id: 1, kind, x: e.body.x, y: e.body.y, approaching: false, available: true }];
    e.cues.clear(); e.alarms.clear();
    e
}
/// Walks the shape along `path` (its place at `ms`), a look every `every` ms: how near it was when the mind went, if it did.
fn went(s: &mut Sim, hunger: i32, size: i32, unseen: bool, every: u64, until: u64, path: impl Fn(u64) -> (i32, i32)) -> Option<i32> {
    let mut looks = Looks::default();
    let mut ms = 0;
    while ms <= until {
        let p = path(ms);
        let n = near(900, size, ME, p, looks.see(900, p.0, p.1, ms));
        let e = sense(s, hunger);
        if matches!(s.m.live_near(&e, &[n], unseen, (ms / 1000) as u32), Action::Flee { .. }) { return Some(n.d); }
        ms += every;
    }
    None
}
/// Straight at it from 200 m at `v` cm a second.
fn on(v: i32) -> impl Fn(u64) -> (i32, i32) { move |ms| ((20_000 - (v as i64 * ms as i64 / 1000)).max(0) as i32, 0) }

/// Case 2: a walker standing, one passing and one coming straight on give three answers.
#[test]
fn standing_passing_and_straight_on_are_three_answers() {
    let straight = went(&mut sim(300), 300, 1000, false, 1_000, 200_000, on(100)).expect("goes from one coming straight on");
    // Passing: the nearest line it can take without the animal going.
    let passes = |off: i32| went(&mut sim(300), 300, 1000, false, 1_000, 400_000, move |ms| (20_000 - ms as i32 / 10, off)).is_some();
    let pass = (1..60).map(|k| k * 100).rev().find(|&o| passes(o)).unwrap_or(0);
    // Standing: put down there, and looked at.
    let stands = |d: i32| went(&mut sim(300), 300, 1000, false, 1_000, 60_000, move |_| (d, 0)).is_some();
    let stand = (1..60).map(|k| k * 100).rev().find(|&o| stands(o)).unwrap_or(0);
    println!("straight {straight} cm, passing {pass}, standing {stand}");
    assert!((3_000..6_500).contains(&straight), "straight on: {straight} cm");
    assert!(pass * 3 <= straight * 2, "passing {pass} against straight on {straight}");
    assert!(stand * 3 <= pass * 2, "standing {stand} against passing {pass}");
}
/// Case 2, the last of it: a rush is gone from further off than a walk.
#[test]
fn a_rush_is_gone_from_sooner_than_a_walk() {
    let walk = went(&mut sim(300), 300, 1000, false, 1_000, 200_000, on(100)).unwrap();
    let run = went(&mut sim(300), 300, 1000, false, 1_000, 200_000, on(400)).unwrap();
    assert!(run > walk * 5 / 4, "a run {run} cm, a walk {walk}");
}
/// Case 4, the made case of 31 December: hungry or full, frightened or not, it goes at different distances. Else it is a trigger and not a mind.
#[test]
fn hunger_and_an_earlier_fright_move_the_distance() {
    let full = went(&mut sim(200), 200, 1000, false, 1_000, 200_000, on(100)).unwrap();
    let starving = went(&mut sim(900), 900, 1000, false, 1_000, 200_000, on(100)).unwrap_or(0);
    let mut s = sim(200); s.m.fear.wary = 800;
    // (Met at 120 m, further than it lets a stranger come, and near enough that it is still wary then.)
    let wary = went(&mut s, 200, 1000, false, 1_000, 120_000, |ms| ((12_000 - ms as i32 / 10).max(0), 0)).unwrap();
    println!("full {full} cm, starving {starving}, just frightened {wary}");
    assert!(starving * 5 <= full * 4 && wary * 4 >= full * 5, "full {full}, starving {starving}, just frightened {wary}");
}
/// Case 7: one that lies hidden sits until the last; and one that isn't in the senses is never gone from.
#[test]
fn one_lying_hidden_sits_until_the_last() {
    let sat = went(&mut sim(200), 200, 1000, true, 1_000, 200_000, on(100)).unwrap_or(0);
    let rush = went(&mut sim(200), 200, 1000, true, 100, 60_000, on(1_000)).expect("goes at the very last");
    println!("hidden: walker {sat} cm, rush {rush}");
    assert!(sat <= 200 && rush < 1_500);
    let mut s = sim(200);
    for k in 0..200 { let e = sense(&mut s, 200); assert!(!matches!(s.m.live_near(&e, &[], false, k * 15), Action::Flee { .. })); }
}
/// Case 11, the game's own: seen every 50 ms or every 15 s, a walker gets the same answer, to within the step it makes between two looks.
#[test]
fn looks_fifty_ms_apart_give_the_same_answer() {
    let fine = went(&mut sim(300), 300, 1000, false, 50, 200_000, on(100)).unwrap();
    let coarse = went(&mut sim(300), 300, 1000, false, 15_000, 200_000, on(100)).unwrap();
    println!("every 50 ms {fine} cm, every 15 s {coarse}");
    assert!((0..=1_500).contains(&(fine - coarse)), "every 50 ms {fine}, every 15 s {coarse}");
    // And a walker that sways a hand's breadth from side to side doesn't make it jitter.
    let sway = went(&mut sim(300), 300, 1000, false, 50, 200_000, |ms| (on(100)(ms).0, if ms / 300 % 2 == 0 { 10 } else { -10 })).unwrap();
    assert!((sway - fine).abs() <= 100, "swaying {sway}, straight {fine}");
}
/// Case 3: how far it goes is the same sum: on from one who follows, and no further than it must from one who stops.
#[test]
fn it_runs_on_from_a_follower_and_stops_for_one_who_stops() {
    let run = |follow: bool| {
        let (mut s, mut looks) = (sim(300), Looks::default());
        let (mut me, mut it, mut ms, mut ran) = (0i32, 4_000i32, 0u64, 0i32);
        for _ in 0..600 {
            let n = near(900, 1000, (me, 0), (it, 0), looks.see(900, it, 0, ms));
            let e = sense(&mut s, 300);
            let flees = matches!(s.m.live_near(&e, &[n], false, (ms / 1000) as u32), Action::Flee { .. });
            if flees { me -= 800; ran += 800; } else if ran > 0 { break; }
            if follow || ran == 0 { it -= 100; }
            ms += 1_000;
        }
        ran
    };
    let (stops, follows) = (run(false), run(true));
    println!("ran {stops} cm from one who stops, {follows} from one who follows");
    assert!(stops > 0 && follows > stops * 3 / 2 && (12_500..50_000).contains(&follows));
}
/// Bug 150: after a start it stands and looks before it feeds again, and a hungrier one feeds sooner.
#[test]
fn it_is_wary_before_it_feeds_again() {
    let back = |hunger: i32| {
        let mut s = sim(hunger);
        let rush = Near { kind: NO_KIND, id: 900, size: 1000, d: 800, straight: 1000, speed: 1_300, calm: 0, used: 0 };
        let e = sense(&mut s, hunger); s.m.live_near(&e, &[rush], false, 0);
        let e = sense(&mut s, hunger); assert!(matches!(s.m.live_near(&e, &[rush], false, 0), Action::Flee { .. }));
        (1..200).position(|k| { let e = sense(&mut s, hunger); matches!(s.m.live_near(&e, &[], false, k * 15), Action::Eat { .. }) }).expect("it feeds again")
    };
    let (full, hungry) = (back(250), back(700));
    println!("feeds again after {full} ticks at a light hunger, {hungry} at a strong one");
    assert!(full > 5 && hungry < full);
}
/// The scene is what it says: left alone, it eats.
#[test]
fn left_alone_it_feeds() {
    for hunger in [200, 300, 700, 900] {
        let mut s = sim(hunger);
        let ate = (0..100u32).filter(|&k| { let e = sense(&mut s, hunger); matches!(s.m.live_near(&e, &[], false, k * 15), Action::Eat { .. }) }).count();
        assert!(ate >= 80, "hunger {hunger}: ate {ate} ticks of 100");
    }
}
/// Case 5: thirty walkers who came by and did nothing let the next come nearer; a quiet month and a year bring some and then all of it back; and one that
/// ran at it undoes them.
#[test]
fn it_gets_used_to_walkers_and_unlearns_it() {
    const DAY: u32 = 86_400;
    let mut s = sim(300);
    let kind = 1;
    s.m.cfg.memo = Some(MemoCfg { alpha_unharmed: Some(20), kind_fades_to_prior: true, ..MemoCfg::PEOPLE });
    s.m.memo_priors = std::sync::Arc::new(Priors { d0: vec![(kind, ROE.strange as i16)], s0: vec![] });
    // One comes from 200 m at `v`, to where it goes or to 2 m, and is gone: how near it was when the animal went.
    let mut comes = |t0: u32, v: i32, id: u32| {
        let (mut looks, mut gone) = (Looks::default(), None);
        for k in 0..200u32 {
            let p = on(v)(k as u64 * 1_000);
            let n = Near { kind, ..near(id, 1000, ME, p, looks.see(id, p.0, p.1, k as u64 * 1_000)) };
            let e = sense(&mut s, 300);
            if matches!(s.m.live_near(&e, &[n], false, t0 + k), Action::Flee { .. }) { gone = Some(n.d); break; }
            if n.d <= 200 { break; }
        }
        for k in 1..40 { let e = sense(&mut s, 300); s.m.live_near(&e, &[], false, t0 + 200 + k * 15); }
        gone.unwrap_or(0)
    };
    let new = comes(0, 100, 1);
    for i in 1..30 { comes(i * 3_600, 100, 1 + i); }
    let used = comes(30 * 3_600, 100, 50);
    let month = comes(32 * DAY, 100, 51);
    let year = comes(800 * DAY, 100, 52);
    for i in 0..3 { comes(800 * DAY + (1 + i) * 3_600, 500, 60 + i); }
    let hunted = comes(800 * DAY + 5 * 3_600, 100, 70);
    println!("new {new} cm, after thirty {used}, a month later {month}, two years later {year}, after three that ran at it {hunted}");
    assert!(used * 5 <= new * 4 && used > 0, "new {new}, used {used}");
    assert!(month > used && month < new && year * 10 >= new * 9, "month {month}, year {year}");
    assert!(hunted >= year, "ran at it: {hunted}, before {year}");
}
/// Used to foxes that lie about 40 m off, it lets them lie there, but goes when one strolls up. (It learnt that the kind does nothing, at whatever
/// distance: fat hares fed on while a fox of the family next door walked up and took them, 19 in four valleys where 4 had been.)
#[test]
fn used_to_one_lying_far_off_it_still_goes_when_it_strolls_up() {
    // (`calm`: as used to them as those hares were. First it lies there three days, or not at all.)
    let strolls_up = |calm: Option<Calm>, days: u32| {
        let mut s = sim(300);
        let kind = 1;
        s.m.cfg.memo = Some(MemoCfg { alpha_unharmed: Some(20), kind_fades_to_prior: true, ..MemoCfg::PEOPLE });
        s.m.memo_priors = std::sync::Arc::new(Priors { d0: vec![(kind, ROE.strange as i16)], s0: vec![] });
        s.m.fear.calm.extend(calm);
        let mut looks = Looks::default();
        let mut live = |t: u32, d: i32| {
            let n = Near { kind, ..near(7, 1000, ME, (d, 0), looks.see(7, d, 0, t as u64 * 1_000)) };
            let e = sense(&mut s, 300);
            matches!(s.m.live_near(&e, &[n], false, t), Action::Flee { .. })
        };
        let lay = days * 86_400;
        let ran = (0..lay / 15).filter(|&k| live(k * 15, 4_000)).count();
        let went = (0..100u32).map(|k| (k, 4_000 - k as i32 * 40)).find(|&(k, d)| live(lay + k, d)).map_or(0, |x| x.1);
        (went, ran, s.m.fear.calm.first().copied())
    };
    let (strange, _, _) = strolls_up(None, 0);
    let (_, ran, learnt) = strolls_up(None, 3);
    let learnt = learnt.expect("it gets used to one that lies there");
    let (far, _, _) = strolls_up(Some(Calm { kind: 1, v: 600, at: 0, d: 4_000 }), 0);
    let (close, _, _) = strolls_up(Some(Calm { kind: 1, v: 600, at: 0, d: 500 }), 0);
    println!("one strolls up at 40 cm a second. A strange one: it goes at {strange} cm. Used to them at 40 m: {far}; at 5 m: {close}. Three days of one lying at 40 m: ran {ran} times, and {learnt:?}");
    assert!(ran == 0 && learnt.v > 200 && learnt.d == 4_000, "it lets it lie, and learns how far off: ran {ran} times, {learnt:?}");
    assert!(far > 1_000 && far < strange, "used to them at 40 m, it lets one come to {far} cm, and a strange one to {strange}");
    assert!(close * 2 <= far, "used to them at 5 m, it lets one come nearer: {close} cm against {far}");
}
/// Case 8: of two it goes from the worse, and no more are held ready than it can watch.
#[test]
fn it_goes_from_the_worse_of_two() {
    let mut s = sim(200);
    let stands = Near { kind: NO_KIND, id: 1, size: 1000, d: 3_000, straight: 0, speed: 0, calm: 0, used: 0 };
    let runs = Near { kind: NO_KIND, id: 2, size: 1000, d: 5_000, straight: 1000, speed: 600, calm: 0, used: 0 };
    let e = sense(&mut s, 200);
    s.m.live_near(&e, &[stands, runs], false, 0);
    assert_eq!(s.m.fear.flight, Some(2));
    let mut s = sim(200);
    let many: Vec<Near> = (0..20).map(|i| Near { kind: NO_KIND, id: i, size: 1000, d: 9_000 + i as i32, straight: 0, speed: 0, calm: 0, used: 0 }).collect();
    let e = sense(&mut s, 200);
    s.m.live_near(&e, &many, false, 0);
    assert!(s.m.fear.held.len() == HELD && s.m.fear.flight.is_none());
}
/// Further is never worse, and nothing overflows at any figure a sense could give.
#[test]
fn the_sum_is_sane_at_every_figure() {
    for size in [0, 1, 500, i32::MAX] { for straight in [i32::MIN, -1000, 0, 700, i32::MAX] { for speed in [i32::MIN, 0, 1, 99, 100, 5_000, i32::MAX] {
        let n = |d| Near { kind: NO_KIND, id: 0, size, d, straight, speed, calm: 0, used: 0 };
        assert!((0..=3_000).contains(&come(&n(0), 1_500)));
        let all: Vec<i64> = [i32::MIN, 0, 1, 100, 10_000, i32::MAX].iter().map(|&d| ROE.danger(&n(d), 500)).collect();
        assert!(all.windows(2).all(|w| w[0] >= w[1]) && all.iter().all(|&x| x >= 0), "{all:?}");
    } } }
    let far = near(0, 1000, (i32::MIN, i32::MIN), (i32::MAX, i32::MAX), Some((i32::MAX, i32::MIN, 1)));
    assert!(far.d == i32::MAX && (-1000..=1000).contains(&far.straight));
}
/// Case 10: saved in the middle of a flight, it goes on the same; and a file with more than a mind could hold is refused.
#[test]
fn a_fear_is_saved_and_a_false_one_refused() {
    let mut a = sim(300);
    let n = Near { kind: NO_KIND, id: 7, size: 1000, d: 1_000, straight: 1000, speed: 300, calm: 0, used: 0 };
    let e = sense(&mut a, 300); a.m.live_near(&e, &[n], false, 0);
    a.m.fear.met = vec![Meeting { id: 7, kind: 1, at: 3, harm: 500, since: 2, d: 900 }];
    (a.m.fear.ran, a.m.fear.ran_at, a.m.fear.calm) = (40, 8, vec![Calm { kind: 1, v: 300, at: 4, d: 900 }]);
    assert!(a.m.fear.flight == Some(7) && !a.m.fear.held.is_empty());
    let write = |s: &mut Sim| { let mut c = Cx::writer(); fright_ck(&mut s.m, &mut c, 9); c.buf };
    let bytes = write(&mut a);
    let mut b = sim(300);
    let mut c = Cx::reader(bytes.clone()); fright_ck(&mut b.m, &mut c, 9);
    assert!(!c.bad() && b.m.fear == a.m.fear);
    for bad in [|s: &mut Sim| s.m.fear.held = vec![Held { stay: 1, ..Held::default() }; HELD + 1], |s: &mut Sim| s.m.fear.wary = 1_001, |s: &mut Sim| s.m.fear.held[0].stay = 0, |s: &mut Sim| s.m.fear.held[0].at = -1,
        |s: &mut Sim| s.m.fear.met = vec![Meeting::default(); HELD + 1], |s: &mut Sim| s.m.fear.met[0].kind = 60_000, |s: &mut Sim| s.m.fear.met[0].harm = -1,
        |s: &mut Sim| s.m.fear.wary_at = 10, |s: &mut Sim| s.m.fear.met[0].at = 10, |s: &mut Sim| s.m.fear.met[0].since = 10,
        |s: &mut Sim| s.m.fear.ran = -1, |s: &mut Sim| s.m.fear.ran = 3_601, |s: &mut Sim| s.m.fear.ran_at = 10, |s: &mut Sim| s.m.fear.calm = vec![Calm::default(); CALM + 1],
        |s: &mut Sim| s.m.fear.calm[0].kind = 60_000, |s: &mut Sim| s.m.fear.calm[0].v = 1_001, |s: &mut Sim| s.m.fear.calm[0].at = 10, |s: &mut Sim| s.m.fear.calm[0].d = -1] {
        let mut x = sim(300); x.m.fear = a.m.fear.clone(); bad(&mut x);
        let bytes = write(&mut x);
        let mut c = Cx::reader(bytes.clone()); fright_ck(&mut b.m, &mut c, 9);
        assert!(c.bad(), "a false fear was read");
    }
    for k in 0..bytes.len() { let mut c = Cx::reader(bytes[..k].to_vec()); fright_ck(&mut b.m, &mut c, 9); assert!(c.bad(), "cut at {k}"); }
}
/// Saves come from other players: what a mind fears, has learnt and last saw, with bytes changed, put in or cut out in 30,000 ways, is refused with a reason
/// or is a mind that goes on living. Never a panic, and never more than it may hold.
#[test]
fn a_damaged_fear_is_refused_or_lived_with() {
    use fv_mind_lab::{fright::looks_ck, memo::memo_ck, rng::hash};
    let cfg = MemoCfg { places: 4, kinds: 8, alpha_unharmed: Some(20), kind_fades_to_prior: true, ..MemoCfg::PEOPLE };
    let now = 900u32;
    let fresh = || { let mut s = sim(300); s.m.cfg.memo = Some(cfg); s.m.memo_priors = std::sync::Arc::new(Priors { d0: (0..3).map(|k| (k, ROE.strange as i16)).collect(), s0: vec![] }); s };
    let all = |s: &mut Sim, l: &mut Looks, c: &mut Cx| { fright_ck(&mut s.m, c, now); memo_ck(&mut s.m, c, now); looks_ck(l, c, now); };
    // One that has met a few, been hurt, and is in flight.
    let (mut a, mut looks) = (fresh(), Looks::default());
    let nk = a.m.kinds.len() as u16;
    let scene = |looks: &mut Looks, t: u32| -> Vec<Near> { (0..3).map(|k| { let (x, y) = (9_000 - t as i32 * 9, k * 2_000); Near { kind: k as u16 % nk, ..near(k as u32 + 7, 900, ME, (x, y), looks.see(k as u32 + 7, x, y, t as u64 * 1000)) } }).collect() };
    for t in (0..=now).step_by(15) { let v = scene(&mut looks, t); let e = sense(&mut a, 300); a.m.live_near(&e, &v, false, t); if t % 300 == 0 { for k in 0..3u16 { a.m.memo_unharmed(k % nk, t); } } }
    for k in 0..nk.min(3) { if a.m.fear.calm.iter().all(|c| c.kind != k) { a.m.fear.calm.push(Calm { kind: k, v: 300, at: now - 60, d: 900 }); } }
    let mut c = Cx::writer(); all(&mut a, &mut looks, &mut c);
    let good = c.buf;
    assert!(!a.m.fear.met.is_empty() && good.len() > 60, "a full fear to damage: {:?}, {} bytes", a.m.fear, good.len());
    let (mut read, mut refused) = (0, 0);
    for k in 0..30_000u64 {
        let r = |j: u64| hash(77, k, j, 0xf7);
        let mut x = good.clone();
        for j in 0..1 + r(0) % 4 {
            let at = (r(10 + j) % x.len() as u64) as usize;
            let b = [r(20 + j) as u8, 0xff, 0x80, 0x7f][(r(30 + j) % 4) as usize];
            match r(40 + j) % 4 { 0 => x.insert(at, b), 1 if x.len() > 1 => { x.remove(at); } _ => x[at] = b }
        }
        let (mut s, mut l) = (fresh(), Looks::default());
        let mut c = Cx::reader(x); all(&mut s, &mut l, &mut c);
        if c.bad() { refused += 1; continue; }
        read += 1;
        assert!(s.m.fear.held.len() <= HELD && s.m.fear.met.len() <= HELD && s.m.fear.calm.len() <= CALM && s.m.memo.d_kind.len() <= 8 && s.m.memo.d_place.len() <= 4);
        for t in (now..now + 60).step_by(15) { let v = scene(&mut l, t); let e = sense(&mut s, 300); s.m.live_near(&e, &v, false, t); for n in &v { s.m.comes(n, t); } let v: Vec<(Near, (i32, i32))> = v.iter().map(|n| (*n, (n.d, 0))).collect(); s.m.way(&e, &v, 1_200, 15, t, &|_, _| true); for k in 0..3u16 { s.m.memo_unharmed(k % nk, t); } }
        assert!((0..=1000).contains(&s.m.fear.wary) && (0..=3_600).contains(&s.m.fear.ran));
    }
    println!("{refused} refused, {read} lived with, of {} bytes", good.len());
    assert!(refused > 1_000 && read > 1_000);
}
/// The three answers with looks 50 ms apart, as in the game's own blocks (the valley's are 15 s apart, and a walker comes 15 m between two): a report.
/// Over the hunger seen in the valley's made field, from 200 m, as `fv_wildlife`'s `the_made_field`.
#[test]
fn three_answers_in_fine_looks() {
    for (name, half, hungers) in [("roe", 3_240, 180..=380), ("hare", 5_600, 270..=470)] {
        let all: Vec<i32> = hungers.step_by(20).collect();
        let row = |path: &dyn Fn(u64) -> (i32, i32), until: u64| {
            let v: Vec<i32> = all.iter().map(|&h| { let mut s = sim(h); s.m.cfg.fright = Some(Fright { half, ..ROE }); went(&mut s, h, 1000, false, 50, until, path).unwrap_or(0) }).collect();
            (v.iter().sum::<i32>() / v.len() as i32, v.iter().filter(|&&x| x > 0).count())
        };
        let (on_, n) = row(&on(100), 200_000);
        println!("{name}: straight on, let come to {on_} cm, {n} of {} went", all.len());
        for m in [1_000, 2_000, 3_000] {
            let (p, n) = row(&|ms| (20_000 - ms as i32 / 10, m), 400_000);
            println!("{name}: passes at {} m: {p} cm ({} % less), {n} went", m / 100, (on_ - p) * 100 / on_);
        }
        for d in [1_000, 2_000, 3_000] { let (p, n) = row(&|_| (d, 0), 60_000); println!("{name}: stands at {} m: {p} cm, {n} went", d / 100); }
    }
}
