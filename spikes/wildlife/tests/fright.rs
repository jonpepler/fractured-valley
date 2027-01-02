//! Roe and hares take fright by their own weighing (the trial `fright`, `fv_mind_lab::fright`): a field, one animal feeding, and a strange shape the size
//! of a grown person that walks. It is no villager and no fox to them: a kind they have never met.
use fv_wildlife::{body::{Animal, Intent}, brain::MindBrain, sim::{Brain, Sim, EPOCH}, species::*};

fn dist_cm(a: (i32, i32), b: (i32, i32)) -> i64 { let (x, y) = ((a.0 - b.0) as i64, (a.1 - b.1) as i64); fv_wildlife::units::isqrt(x * x + y * y) }
fn at(s: &Sim, id: u32) -> Option<&Animal> { s.index_of(id).map(|i| &s.animals[i]) }

/// The walker goes where it is told; everyone else has a mind.
/// `went`: who went from it within a tick, how near it was, and where that was.
struct Field { minds: MindBrain, walker: u32, to: Option<(i32, i32)>, went: Option<(i64, (i32, i32))> }
impl Brain for Field {
    fn decide(&mut self, s: &Sim, i: usize) -> Intent {
        if s.animals[i].id != self.walker { return self.minds.decide(s, i); }
        // (At 1 m a second: 15 m of the way, whatever the body could do.)
        self.to.map_or(Intent::Rest, |(x, y)| {
            let (a, d) = (&s.animals[i], dist_cm((s.animals[i].x, s.animals[i].y), (x, y)).max(1));
            let step = d.min(1_500);
            Intent::Walk { x: a.x + ((x - a.x) as i64 * step / d) as i32, y: a.y + ((y - a.y) as i64 * step / d) as i32 }
        })
    }
    fn born(&mut self, s: &Sim, id: u32) { self.minds.born(s, id); }
    fn died(&mut self, id: u32, c: fv_wildlife::sim::Cause) { self.minds.died(id, c); }
    fn watches(&self, s: &Sim, i: usize) -> Vec<u32> { self.minds.watches(s, i) }
    fn comes(&mut self, s: &Sim, me: (usize, (i32, i32)), it: (usize, (i32, i32)), step: (i32, i32)) -> Option<bool> {
        let go = self.minds.comes(s, me, it, step);
        if go == Some(true) { self.went = Some((dist_cm(me.1, it.1), me.1)); }
        go
    }
}
#[derive(Clone, Copy, PartialEq)]
enum How { On, Passes(i32), Stands(i32), Follows }
/// What came of one approach: whether it had stopped feeding in the tick before it went, to look (`looked`); how near the walker was when it went, if it did; how far it was from there when it next wasn't running; and how many ticks until it fed.
#[derive(Debug)]
struct Went { seen: Option<i64>, near: Option<i64>, when: u32, ran: i64, fed: Option<u32>, hunger: i64, looked: bool }

fn approach(seed: u64, sp: u8, how: How, setup: &dyn Fn(&mut Sim, &mut Field, u32)) -> Option<Went> {
    let mut s = Sim::new(seed, 200, 200);
    let id = s.place(sp, false, 700, 80_000, 80_000);
    let mut b = Field { minds: MindBrain::new().trial("fright"), walker: u32::MAX, to: None, went: None };
    // (Half a day to settle, then the first time it is feeding.)
    for _ in 0..2_880 + seed as u32 % 7 { s.step(&mut b); }
    setup(&mut s, &mut b, id);
    let feeding = |s: &Sim| at(s, id).is_some_and(|a| matches!(a.intent, Intent::Forage { .. }));
    for _ in 0..5_760 { if feeding(&s) { break; } s.step(&mut b); }
    if !feeding(&s) { return None; }
    let a = (at(&s, id)?.x, at(&s, id)?.y);
    // (From one of eight sides, the one that fits in the valley; and not always a whole number of steps off.)
    let off = 20_000 + (seed * 377 % 1_500) as i32;
    let sides = [(1, 0), (0, 1), (-1, 0), (0, -1)];
    let fits = |p: (i32, i32)| (2_000..158_000).contains(&p.0) && (2_000..158_000).contains(&p.1);
    let (ux, uy) = (0..4).map(|k| sides[((seed + k) % 4) as usize]).find(|u| fits((a.0 + u.0 * off, a.1 + u.1 * off)))?;
    let side = if let How::Passes(m) = how { m } else { 0 };
    let from = if let How::Stands(m) = how { (a.0 + ux * m, a.1 + uy * m) } else { (a.0 + ux * off + uy * side, a.1 + uy * off + ux * side) };
    let w = s.place(FOX_I, false, 700, from.0, from.1);
    { let i = s.index_of(w).unwrap(); s.animals[i].lean = 70_000_000; }
    b.walker = w;
    let hunger = 1000 - at(&s, id)?.condition();
    let (mut near, mut when, mut start, mut ran, mut stopped, mut seen) = (None, 0, a, 0, None, None);
    let (mut ate, mut looked) = (true, false);
    for k in 0..240u32 {
        let (me, it) = ((at(&s, id)?.x, at(&s, id)?.y), (at(&s, w)?.x, at(&s, w)?.y));
        b.to = match how {
            How::Stands(_) => None,
            How::Passes(_) => Some((it.0 - ux * 5_000, it.1 - uy * 5_000)),
            // (To where the animal was when it went; `Follows`: after it.)
            How::On if near.is_some() => Some(start),
            _ => Some(me),
        };
        b.went = None;
        s.step(&mut b);
        let a = at(&s, id)?;
        // (How near it was when it was first noticed.)
        if seen.is_none() { seen = b.minds.minds.iter().find(|m| m.id == id).and_then(|m| m.last_seen.iter().find(|x| x.0 == w)).map(|x| x.1 as i64); }
        let flees = matches!(a.intent, Intent::Flee { .. });
        if near.is_none() && flees { let (d, p) = b.went.unwrap_or((dist_cm(me, it), me)); near = Some(d); start = p; when = k; looked = !ate; }
        ate = matches!(a.intent, Intent::Forage { .. });
        if near.is_some() && !flees && stopped.is_none() { stopped = Some(k); ran = dist_cm(start, (a.x, a.y)); }
        if stopped.is_some() && matches!(a.intent, Intent::Forage { .. }) { return Some(Went { seen, near, when, ran, fed: Some(k - stopped.unwrap()), hunger, looked }); }
    }
    Some(Went { seen, near, when, ran, fed: None, hunger, looked })
}
fn many(n: u64, sp: u8, how: How, setup: &dyn Fn(&mut Sim, &mut Field, u32)) -> Vec<Went> { (0..n).filter_map(|k| approach(1_000 + k, sp, how, setup)).collect() }
fn mean(v: impl Iterator<Item = i64>) -> i64 { let (mut n, mut t) = (0, 0); for x in v { n += 1; t += x; } if n == 0 { 0 } else { t / n } }
fn nothing(_: &mut Sim, _: &mut Field, _: u32) {}
/// How near it let them come, those it never went from as nought.
fn let_come(v: &[Went]) -> i64 { mean(v.iter().map(|w| w.near.unwrap_or(0))) }

/// Bars 1 to 4, all of them printed: 200 approaches each are what they are judged on (`N=200`, minutes), and eight by default. Held here: the distance fitted.
#[test]
fn the_made_field() {
    let _ = EPOCH;
    let n = std::env::var("N").ok().and_then(|x| x.parse().ok()).unwrap_or(8);
    for (sp, name) in [(ROE_I, "roe"), (HARE_I, "hare")] {
        for (how, what) in [(How::On, "straight on"), (How::Passes(3_000), "passes at 30 m"), (How::Passes(2_000), "passes at 20 m"), (How::Passes(1_000), "passes at 10 m"), (How::Stands(3_000), "stands at 30 m"), (How::Stands(2_000), "stands at 20 m"), (How::Stands(1_000), "stands at 10 m"), (How::Follows, "follows")] {
            let v = many(n, sp, how, &nothing);
            if how == How::On { let want = if sp == ROE_I { 5_200 } else { 7_000 }; assert!((let_come(&v) - want).abs() * 5 <= want, "{name}: lets a walker come to {} cm, fitted to {want}", let_come(&v)); }
            let gone: Vec<&Went> = v.iter().filter(|w| w.near.is_some()).collect();
            let mut ran: Vec<i64> = gone.iter().map(|w| w.ran / 100).collect(); ran.sort_unstable();
            let mut fed: Vec<u32> = gone.iter().filter_map(|w| w.fed).collect(); fed.sort_unstable();
            let q = |k: usize| ran.get(ran.len() * k / 4).copied().unwrap_or(0);
            let mut when: Vec<u32> = gone.iter().map(|w| w.when).collect(); when.sort_unstable();
            print!("(went after {:?} ticks, middle) ", when.get(when.len() / 2));
            println!("{name}, {what}: {} tried, {} went, at {} cm on average (never = 0: {}); ran {} / {} / {} m (quarters); fed again after {:?} ticks (middle), {} within five; hunger {}",
                v.len(), gone.len(), mean(gone.iter().map(|w| w.near.unwrap())), let_come(&v), q(1), q(2), q(3), fed.get(fed.len() / 2), fed.iter().filter(|&&k| k <= 5).count(), mean(v.iter().map(|w| w.hunger)));
        }
        let starve = |s: &mut Sim, _: &mut Field, id: u32| { let i = s.index_of(id).unwrap(); let a = &mut s.animals[i]; a.fat /= 8; a.gut = Default::default(); s.close_books(); };
        let used = |s: &mut Sim, b: &mut Field, id: u32| { let _ = s; let w = b.minds.minds.iter_mut().find(|w| w.id == id).unwrap(); for _ in 0..30 { w.mind.memo_unharmed(FOX_I.into(), s.tick * 15); } };
        let scared = |s: &mut Sim, b: &mut Field, id: u32| { let _ = s; let w = b.minds.minds.iter_mut().find(|w| w.id == id).unwrap(); w.mind.memo_harm(u32::MAX, FOX_I.into(), 1000, s.tick * 15); };
        let v = many(n, sp, How::Stands(1_000), &used);
        println!("{name}, used to walkers, one stands at 10 m: {} tried, {} went", v.len(), v.iter().filter(|w| w.near.is_some()).count());
        for (setup, what) in [(&starve as &dyn Fn(&mut Sim, &mut Field, u32), "thin and empty"), (&used, "used to walkers"), (&scared, "hurt by one")] {
            let v = many(n, sp, How::On, setup);
            println!("{name}, straight on, {what}: {} tried, let come to {} cm; hunger {}", v.len(), let_come(&v), mean(v.iter().map(|w| w.hunger)));
        }
    }
}

/// Four things measured in the wild that nobody fitted to (store `research/flight-distances/README.md`): printed, and no bar. Eight approaches each by default, `N=200` for the figures.
#[test]
fn four_checks_nobody_fitted_to() {
    let n = std::env::var("N").ok().and_then(|x| x.parse().ok()).unwrap_or(8);
    for (sp, name) in [(ROE_I, "roe"), (HARE_I, "hare")] {
        let say = |what: &str, setup: &dyn Fn(&mut Sim, &mut Field, u32)| { let v = many(n, sp, How::On, setup); println!("{name}, {what}: {} tried, {} went, let come to {} cm; first noticed at {} cm", v.len(), v.iter().filter(|w| w.near.is_some()).count(), let_come(&v), mean(v.iter().filter_map(|w| w.seen))); };
        say("as it is born", &nothing);
        for (h, where_) in [(fv_wildlife::world::Habitat::Open, "all in the open"), (fv_wildlife::world::Habitat::Scrub, "all in scrub"), (fv_wildlife::world::Habitat::Wood, "all in woods")] {
            say(where_, &|s: &mut Sim, _: &mut Field, _| for t in &mut s.valley.tiles { t.hab = h; });
        }
        // (A season of it: once in nine days, the last today; or a walker who does no harm, each day for ninety.)
        let past = |s: &Sim, days: u32| (s.tick * 15).saturating_sub(days * 86_400);
        for k in [1u32, 3, 10] {
            say(&format!("hurt {k} times, nine days apart"), &|s, b, id| { let w = b.minds.minds.iter_mut().find(|w| w.id == id).unwrap(); for j in (0..k).rev() { w.mind.memo_harm(u32::MAX, FOX_I.into(), 1000, past(s, j * 9)); } });
        }
        say("a harmless walker each day for ninety", &|s, b, id| { let w = b.minds.minds.iter_mut().find(|w| w.id == id).unwrap(); for j in (0..90).rev() { w.mind.memo_unharmed(FOX_I.into(), past(s, j)); } });
    }
}

/// Under cover real roe let a walker come about twice as near as in the open (de Boer and others 2004, figure 1: 28 m against 52, and 53 against 103).
#[test]
#[should_panic(expected = "cover makes no difference")] // fv-soak/known-gaps/mind-lab.tsv
fn roe_let_a_walker_come_nearer_under_cover() {
    let all = |h: fv_wildlife::world::Habitat| let_come(&many(16, ROE_I, How::On, &|s: &mut Sim, _: &mut Field, _| for t in &mut s.valley.tiles { t.hab = h; }));
    let (open, scrub) = (all(fv_wildlife::world::Habitat::Open), all(fv_wildlife::world::Habitat::Scrub));
    println!("in the open {open} cm, in scrub {scrub}");
    assert!(open > 3_000, "the field is broken: {open} cm in the open");
    assert!(scrub * 4 <= open * 3, "cover makes no difference: {open} cm in the open, {scrub} in scrub");
}
/// Both look up before they run, at some 1.2 times the distance they run at (Bonnot and others 2017; Mayer and others 2025).
#[test]
#[should_panic(expected = "they run without looking up first")] // fv-soak/known-gaps/mind-lab.tsv
fn deer_and_hares_look_up_before_they_run() {
    let v: Vec<Went> = [ROE_I, HARE_I].iter().flat_map(|&sp| many(16, sp, How::On, &nothing)).collect();
    let (went, looked) = (v.iter().filter(|w| w.near.is_some()).count(), v.iter().filter(|w| w.looked).count());
    println!("{went} went, {looked} of them had stopped feeding first");
    assert!(went >= 24, "the field is broken: {went} went");
    assert!(looked * 2 > went, "they run without looking up first: {looked} of {went} did");
}

/// Real leverets are "usually alone" once they have left the place they were born (Voigt and Siebert 2019, 122 tagged). Ours lie on one spot until they
/// are weaned, so a fox that finds one takes the litter: in the trial of `fright` 839 died in at most 438 finds.
#[test]
#[should_panic(expected = "litter-mates lie on one spot")] // fv-soak/known-gaps/mind-lab.tsv
fn litter_mates_lie_apart() {
    let (mut all, mut near) = (0, 0);
    for seed in 0..6 {
        let mut s = Sim::new(7_000 + seed, 200, 200);
        let doe = s.place(HARE_I, true, 700, 80_000, 80_000);
        let young: Vec<u32> = (0..3).map(|k| { let y = s.place(HARE_I, k % 2 == 0, 2, 80_000, 80_000); let i = s.index_of(y).unwrap(); s.animals[i].mother = Some(doe); y }).collect();
        s.close_books();
        let mut b = MindBrain::new().trial("fright");
        for _ in 0..6 * 5_760 { s.step(&mut b); }
        let at: Vec<(i32, i32)> = young.iter().filter_map(|&y| at(&s, y)).map(|a| (a.x, a.y)).collect();
        for i in 0..at.len() { for j in 0..i { all += 1; near += (dist_cm(at[i], at[j]) <= 500) as u32; } }
    }
    println!("{all} pairs at eight days, {near} within 5 m");
    assert!(all >= 9, "the field is broken: {all} pairs alive");
    assert!(near * 4 <= all, "litter-mates lie on one spot: {near} of {all} pairs within 5 m");
}

/// A leveret lying still in scrub shows nothing above the plants around it, and a fox sees it from 60 m. What is seen knows cover and movement, not how
/// big a thing is, how low it lies or how high the plants are (130 m in a meadow, and the same for a grown hare or roe). Real hares in their forms let a
/// person come to 9 m (Neumann and others 2011, 35 hares). So foxes find far too many of them, and the share of leverets they kill proves nothing.
#[test]
#[should_panic(expected = "seen by a fox 30 m off")] // fv-soak/known-gaps/mind-lab.tsv
fn a_leveret_lying_in_scrub_is_hidden_from_a_fox() {
    let (mut tried, mut seen) = (0, 0);
    for seed in 0..6 {
        let mut s = Sim::new(7_100 + seed, 200, 200);
        for t in &mut s.valley.tiles { t.hab = fv_wildlife::world::Habitat::Scrub; }
        let doe = s.place(HARE_I, true, 700, 80_000, 80_000);
        let id = s.place(HARE_I, false, 2, 80_000, 80_000); let i = s.index_of(id).unwrap(); s.animals[i].mother = Some(doe);
        s.close_books();
        let mut b = MindBrain::new().trial("fright");
        let lying = |s: &Sim| at(s, id).is_some_and(|a| a.moved == 0 && matches!(a.intent, Intent::Rest | Intent::Sleep));
        for _ in 0..5_760 { s.step(&mut b); if s.tick % 5_760 > 2_000 && lying(&s) { break; } }
        let Some((x, y)) = at(&s, id).filter(|_| lying(&s)).map(|a| (a.x, a.y)) else { continue };
        let fox = s.place(FOX_I, false, 700, x - 3_000, y);
        s.step(&mut b);
        tried += 1;
        seen += b.minds.iter().find(|w| w.id == fox).unwrap().last_seen.iter().any(|l| l.0 == id) as u32;
    }
    assert!(tried >= 4, "the field is broken: {tried} leverets lay still");
    assert!(seen == 0, "{seen} of {tried} leverets lying in scrub were seen by a fox 30 m off");
}

/// A fox that runs at the animal once, from `near` cm, and then stands.
struct Fox { minds: MindBrain, fox: u32, prey: u32, rushed: Option<u32> }
impl Brain for Fox {
    fn decide(&mut self, s: &Sim, i: usize) -> Intent {
        if s.animals[i].id != self.fox { return self.minds.decide(s, i); }
        if self.rushed.is_none() { self.rushed = Some(s.tick); Intent::Chase { target: self.prey } } else { Intent::Rest }
    }
    fn born(&mut self, s: &Sim, id: u32) { self.minds.born(s, id); }
    fn died(&mut self, id: u32, c: fv_wildlife::sim::Cause) { self.minds.died(id, c); }
    fn watches(&self, s: &Sim, i: usize) -> Vec<u32> { self.minds.watches(s, i) }
    fn comes(&mut self, s: &Sim, prey: (usize, (i32, i32)), hunter: (usize, (i32, i32)), step: (i32, i32)) -> Option<bool> { self.minds.comes(s, prey, hunter, step) }
}
/// (rushed, killed, of the living: feeding within five ticks, ran) for hares of `age` days run at by a fox from 60 m while they feed (or, a young one, lie).
fn rushed(n: u64, age: u32, minds: fn() -> MindBrain) -> (u32, u32, u32, u32) {
    let mut out = (0, 0, 0, 0);
    for seed in 0..n {
        let mut s = Sim::new(3_000 + seed, 200, 200);
        let doe = s.place(HARE_I, true, 700, 80_000, 80_000);
        let id = if age < 30 { let y = s.place(HARE_I, false, age, 80_000, 80_000); let i = s.index_of(y).unwrap(); s.animals[i].mother = Some(doe); y } else { doe };
        let mut b = Fox { minds: minds(), fox: u32::MAX, prey: id, rushed: None };
        for _ in 0..1_000 { s.step(&mut b); }
        let ready = |s: &Sim| at(s, id).is_some_and(|a| if age < 30 { matches!(a.intent, Intent::Rest | Intent::Sleep) } else { matches!(a.intent, Intent::Forage { .. }) });
        for _ in 0..5_760 { if ready(&s) { break; } s.step(&mut b); }
        if !ready(&s) { continue; }
        let p = (at(&s, id).unwrap().x, at(&s, id).unwrap().y);
        b.fox = s.place(FOX_I, false, 700, p.0 + if p.0 < 80_000 { 6_000 } else { -6_000 }, p.1);
        s.step(&mut b);
        out.0 += 1;
        let Some(a) = at(&s, id) else { out.1 += 1; continue };
        if dist_cm(p, (a.x, a.y)) > 1_000 { out.3 += 1; }
        if (0..5).any(|_| { s.step(&mut b); at(&s, id).is_some_and(|a| matches!(a.intent, Intent::Forage { .. })) }) { out.2 += 1; }
        assert!(s.first_impossible().is_none());
    }
    out
}
/// A hare lying in an open field, walked up to until it goes; the one who walked then stands still. How far it is from where it lay when it first stops
/// (cm), and the seconds it runs in the hour after that.
fn flushed(seed: u64) -> Option<(i64, u32)> {
    let mut s = Sim::new(seed, 200, 200);
    for t in &mut s.valley.tiles { t.hab = fv_wildlife::world::Habitat::Open; }
    let id = s.place(HARE_I, seed % 2 == 0, 700, 80_000, 80_000);
    let mut b = Field { minds: MindBrain::new().trial("fright"), walker: u32::MAX, to: None, went: None };
    for _ in 0..1_500 + seed as u32 % 900 { s.step(&mut b); }
    for _ in 0..5_760 { if at(&s, id)?.moved == 0 && matches!(at(&s, id)?.intent, Intent::Rest | Intent::Sleep) { break; } s.step(&mut b); }
    let lay = (at(&s, id)?.x, at(&s, id)?.y);
    let w = s.place(FOX_I, false, 700, lay.0 + if seed % 4 < 2 { 15_000 } else { -15_000 }, lay.1);
    { let i = s.index_of(w).unwrap(); s.animals[i].lean = 70_000_000; }
    b.walker = w; b.to = Some(lay);
    let runs = |s: &Sim| at(s, id).is_some_and(|a| matches!(a.intent, Intent::Flee { .. }));
    for _ in 0..60 { s.step(&mut b); if runs(&s) { break; } }
    if !runs(&s) { return None; }
    b.to = None;
    for _ in 0..240 { s.step(&mut b); if !runs(&s) { break; } }
    let far = dist_cm(lay, (at(&s, id)?.x, at(&s, id)?.y));
    let again = (0..240).filter(|_| { s.step(&mut b); runs(&s) }).count() as u32 * 15;
    Some((far, again))
}
/// Two people homed in on hares until they fled: they went 399 m on average (sd 221, 69 to 802), and in the next hour generally didn't move (Mayer and
/// others 2021, "Scared as a hare", *Wildlife Biology* wlb.00840 [S], collared hares in Denmark, late morning). Nothing is fitted to it.
#[test]
fn a_flushed_hare_goes_as_far_as_real_ones_and_then_keeps_still() {
    let (d, again) = forty_flushed();
    let mean = d.iter().sum::<i64>() / d.len() as i64;
    println!("{} went: {mean} m on average, quarters {} {} {}, least {} most {}; {again} ran again within the hour", d.len(), d[d.len() / 4], d[d.len() / 2], d[d.len() * 3 / 4], d[0], d[d.len() - 1]);
    assert!(d.len() >= 30 && (178..=620).contains(&mean) && d[0] >= 69 && d[d.len() - 1] <= 802 && again == 0, "{d:?}, {again} ran again");
}
/// (How far each of forty went, m, in order; how many ran again within the hour.)
fn forty_flushed() -> (Vec<i64>, usize) {
    let v: Vec<(i64, u32)> = (0..40).filter_map(|k| flushed(8_000 + k)).collect();
    let mut d: Vec<i64> = v.iter().map(|x| x.0 / 100).collect();
    d.sort_unstable();
    (d, v.iter().filter(|x| x.1 > 0).count())
}
/// Known gap: ours all go 180 m. Real ones go 399 m, give or take 44 (their standard error), and some go ten times as far as others. Cover, ground and how
/// the walker comes are to bring it, not chance.
#[test]
#[should_panic(expected = "too short and all alike")] // fv-soak/known-gaps/mind-lab.tsv
fn flushed_hares_go_as_far_and_as_unlike_as_real_ones() {
    let (d, _) = forty_flushed();
    let (mean, spread) = (d.iter().sum::<i64>() / d.len() as i64, d[d.len() * 3 / 4] - d[d.len() / 4]);
    assert!((311..=487).contains(&mean) && spread >= 100, "too short and all alike: {mean} m on average, {spread} m between the quarters");
}
/// How far off a hare goes from a fox that runs at it from 230 m (cm), having lain three days with that fox resting 40 m off (`used`), or never having seen
/// one. None: it was caught, or wasn't there.
fn rushed_after_rest(seed: u64, used: bool) -> Option<i64> {
    struct Lie { b: MindBrain, fox: u32, goes: Option<u32>, at: Option<i64> }
    impl Brain for Lie {
        fn decide(&mut self, s: &Sim, i: usize) -> Intent { if s.animals[i].id != self.fox { return self.b.decide(s, i); } self.goes.map_or(Intent::Rest, |target| Intent::Chase { target }) }
        fn watches(&self, s: &Sim, i: usize) -> Vec<u32> { self.b.watches(s, i) }
        fn comes(&mut self, s: &Sim, me: (usize, (i32, i32)), it: (usize, (i32, i32)), step: (i32, i32)) -> Option<bool> {
            let go = self.b.comes(s, me, it, step);
            if go == Some(true) && self.at.is_none() && self.goes.is_some() { self.at = Some(dist_cm(me.1, it.1)); }
            go
        }
        fn born(&mut self, s: &Sim, id: u32) { self.b.born(s, id); }
        fn died(&mut self, id: u32, c: fv_wildlife::sim::Cause) { self.b.died(id, c); }
    }
    let mut s = Sim::new(seed, 60, 60);
    let id = s.place(HARE_I, true, 700, 24_000, 24_000);
    let mut b = Lie { b: MindBrain::new().trial("fright"), fox: u32::MAX, goes: None, at: None };
    if used { b.fox = s.place(FOX_I, false, 700, 28_000, 24_000); }
    for _ in 0..3 * 5_760 + seed as u32 % 900 { s.step(&mut b); if let Some(i) = s.index_of(b.fox) { s.animals[i].fat = 600_000; } }
    for _ in 0..5_760 { if matches!(at(&s, id)?.intent, Intent::Forage { .. }) && at(&s, id)?.moved < 500 { break; } s.step(&mut b); }
    let p = (at(&s, id)?.x, at(&s, id)?.y); let x = p.0 + if p.0 < 24_000 { 23_000 } else { -23_000 };
    if used { let i = s.index_of(b.fox)?; (s.animals[i].x, s.animals[i].y) = (x, p.1); } else { b.fox = s.place(FOX_I, false, 700, x, p.1); }
    b.goes = Some(id);
    for _ in 0..12 {
        let was = dist_cm((at(&s, id)?.x, at(&s, id)?.y), (at(&s, b.fox)?.x, at(&s, b.fox)?.y));
        s.step(&mut b);
        if at(&s, id).is_none() { return Some(0); }
        if b.at.is_some() { break; }
        if matches!(at(&s, id)?.intent, Intent::Flee { .. }) { return Some(was); }
    }
    Some(b.at.unwrap_or(0))
}
/// A hare that has lain three days in sight of a resting fox goes, when it comes, from at least half as far as one that never saw a fox.
#[test]
fn a_hare_used_to_a_resting_fox_still_runs_when_it_comes() {
    let [used, new] = [true, false].map(|u| (0..30).filter_map(|k| rushed_after_rest(8_500 + k, u)).collect::<Vec<i64>>());
    let (a, b) = (mean(used.iter().copied()), mean(new.iter().copied()));
    println!("goes from a rush at {a} cm, used to it ({} tried); {b} cm, never seen one ({})", used.len(), new.len());
    assert!(used.len() >= 20 && new.len() >= 20 && b > 500 && a * 2 >= b, "{a} against {b}");
}
/// Roe and hares on a field as small as a player's world: nobody runs themselves to death. (By the first sum hares shuttled between two roe for hours,
/// 270 m each way, and starved: the run was a whole tick long, went from one roe only, never grew dearer, and a roe that stood there never grew familiar.)
#[test]
fn hares_live_among_roe_on_a_small_field() {
    for (size, roe, hares, seed) in [(40, 14u32, 20u32, 2u64), (40, 14, 20, 979_719), (40, 4, 8, 1), (40, 4, 8, 2), (40, 2, 6, 1), (80, 8, 20, 2)] {
        let mut s = Sim::new(seed, size, size);
        let (w, h) = (s.valley.width_cm(), s.valley.height_cm());
        let mut k = 0u64;
        for (sp, n) in [(ROE_I, roe), (HARE_I, hares)] { for j in 0..n {
            k += 1;
            let at = |salt: u64, side: i32| (fv_mind_lab::rng::hash(seed, k, salt, 0xf0) % side as u64) as i32;
            s.place(sp, j % 2 == 0, ALL[sp as usize].family.mature_d + 100, at(1, w), at(2, h));
        } }
        s.close_books();
        let mut b = MindBrain::new().trial("fright");
        b.adopt(&s);
        let (mut runs, mut longest) = (std::collections::HashMap::<u32, u32>::new(), 0);
        for _ in 0..5 * 5_760 {
            s.step(&mut b);
            for a in &s.animals { let r = runs.entry(a.id).or_default(); *r = if matches!(a.intent, Intent::Flee { .. }) { *r + 1 } else { 0 }; longest = longest.max(*r); }
        }
        let left = s.animals.iter().filter(|a| a.sp == HARE_I).count() as u32;
        println!("{roe} roe, {hares} hares, {size} tiles a side: {left} hares after five days, the longest run {} s", longest * 15);
        // (The farthest of the real ones went 802 m: 45 s at a hare's best. Ours may take four times that.)
        assert!(left + 1 >= hares && longest <= 12, "{roe} roe, {hares} hares, seed {seed}: {left} left, the longest run {} s", longest * 15);
        assert!(s.first_impossible().is_none());
    }
}
/// Bar 5, bug 150: a hare that a fox has run at doesn't go straight back to feeding. With the old rule most do.
#[test]
fn a_hare_run_at_by_a_fox_looks_about_before_it_feeds_again() {
    let (n, killed, fed, ran) = rushed(40, 700, || MindBrain::new().trial("fright"));
    let old = rushed(40, 700, MindBrain::new);
    println!("fright: {n} rushed, {killed} killed, {ran} ran, {fed} feeding within five ticks; the old rule: {old:?}");
    assert!(n >= 30 && ran + killed >= n * 9 / 10 && fed * 10 <= n - killed);
}
/// Case 7: a leveret lying still lets the fox come close, as it did by the old rule: it isn't saved by the new one.
#[test]
fn a_leveret_lying_still_sits_until_the_last() {
    let (n, killed, _, _) = rushed(40, 12, || MindBrain::new().trial("fright"));
    let old = rushed(40, 12, MindBrain::new);
    println!("fright: {n} rushed, {killed} killed; the old rule: {old:?}");
    assert!(n >= 30 && killed * 2 >= old.1 && killed <= old.1 * 2);
}
/// Bar 2, short: a walker straight on, one passing at 30 m and one standing there are three answers from one sum, in that order. (The bar itself, a
/// third between each, is judged on 200 approaches: `the_made_field`.)
#[test]
fn straight_on_passing_and_standing_are_three_answers() {
    for sp in [ROE_I, HARE_I] {
        let [on, passes, stands] = [How::On, How::Passes(3_000), How::Stands(3_000)].map(|h| let_come(&many(16, sp, h, &nothing)));
        assert!(on > 3_000 && passes * 5 <= on * 4 && stands * 3 <= passes * 2, "kind {sp}: straight on {on} cm, passing {passes}, standing {stands}");
    }
}
/// Going partway through a tick is paid for like any run: the books stay exact, and some do go so.
#[test]
fn going_within_a_tick_keeps_the_books() {
    let mut s = Sim::new(41, 100, 100);
    for k in 0..12 { s.place(HARE_I, k % 2 == 0, 700, 20_000 + k % 6 * 8_000, 40_000 + k / 6 * 20_000); }
    for k in 0..6 { s.place(ROE_I, k % 2 == 0, 900, 30_000 + k % 3 * 9_000, 30_000 + k / 3 * 20_000); }
    for k in 0..4 { s.place(FOX_I, k % 2 == 0, 700, 40_000 + k / 2 * 15_000, 20_000 + k % 2 * 30_000); }
    s.close_books();
    struct Count(MindBrain, u32);
    impl Brain for Count {
        fn decide(&mut self, s: &Sim, i: usize) -> Intent { self.0.decide(s, i) }
        fn born(&mut self, s: &Sim, id: u32) { self.0.born(s, id); }
        fn died(&mut self, id: u32, c: fv_wildlife::sim::Cause) { self.0.died(id, c); }
        fn watches(&self, s: &Sim, i: usize) -> Vec<u32> { self.0.watches(s, i) }
        fn comes(&mut self, s: &Sim, me: (usize, (i32, i32)), it: (usize, (i32, i32)), step: (i32, i32)) -> Option<bool> { let go = self.0.comes(s, me, it, step); self.1 += (go == Some(true)) as u32; go }
    }
    let mut b = Count(MindBrain::new().trial("fright"), 0);
    for _ in 0..20 * 5_760 { s.step(&mut b); assert!(s.first_impossible().is_none()); }
    assert_eq!((s.mass_gap(), s.energy_gap()), (0, 0));
    println!("{} went within a tick in twenty days", b.1);
    assert!(b.1 >= 5);
}
