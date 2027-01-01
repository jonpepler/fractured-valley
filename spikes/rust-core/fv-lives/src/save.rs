//! Lives to bytes and back: a world loaded halfway ends as one that never stopped.
//!
//! `"FVLV"`, a version byte, then whole numbers as the mind lab writes them
//! (`fv_mind_lab::long::ck`), one description for both ways. A mind is saved as the animals' valley
//! saves it (`fv_wildlife::save`), with the small valley it was founded in, so its
//! format and its checks are theirs.
//!
//! What is read is checked before it is used: an address outside the box, a list of the wrong
//! length or a body nobody has is refused, saying which. Not saved: what can be worked
//! out again (the order she looks round in) and what is only for showing (`Roe::sense`).

use crate::grass::{Grass, Half, TILE};
use crate::roe::{founding, Doing, Roe, PATCH};
use crate::way::{Search, Walk};
use crate::{Date, Lives, Look};
use fv_body::units::CELL;
use fv_body::Bodies;
use fv_core::world::World;
use fv_mind_lab::long::ck::{Ck, Cx};
use fv_mind_lab::mind::{Action, Seen};
use fv_wildlife::save::{load_run, save_run};

pub const MAGIC: &[u8; 4] = b"FVLV";
/// 3: a search for a way round, part done (until then it took no time). 2: whether the sky
/// follows the date (1 had none that did).
pub const VERSION: u8 = 3;

pub fn encode(l: &Lives) -> Vec<u8> {
    let mut c = Cx::writer();
    let mut d = l.date;
    date(&mut d, &mut c);
    let mut sun = l.sun;
    sun.ck(&mut c);
    let mut g = l.grass.clone();
    grass(&mut g, &mut c);
    c.v(l.list.len() as i64);
    for r in &l.list {
        c.v(r.id as i64);
        c.v(r.seed as i64);
        let (mut s, mut b) = founding(r.seed, &l.grass);
        // (Its clock at hers: a memory from after its valley's time is refused.)
        s.tick = r.time();
        b.minds[0].mind = r.mind.map_store(r.mind.store.clone());
        c.bytes(&mut save_run(&s, &b));
        rest(&mut Rest::of(r), &mut c, VERSION);
    }
    [&MAGIC[..], &[VERSION], &c.buf].concat()
}

/// Reads what [`encode`] wrote, for this world and these bodies.
pub fn decode(bytes: &[u8], w: &World, bodies: &Bodies) -> Result<Lives, String> {
    let bad = |c: &Cx| c.error().map_or(Ok(()), |e| Err(format!("lives: {e}")));
    if bytes.len() < 5 || &bytes[..4] != MAGIC { return Err("lives: not a save of lives".into()) }
    if !(1..=VERSION).contains(&bytes[4]) { return Err(format!("lives: version {}, and this build reads 1 to {VERSION}", bytes[4])) }
    let mut c = Cx::reader(bytes[5..].to_vec());
    let mut l = Lives::new(w, Date { day_of_year: 0, second_of_day: 0 });
    date(&mut l.date, &mut c);
    if bytes[4] >= 2 { l.sun.ck(&mut c) }
    let want = l.grass.tiles.len();
    grass(&mut l.grass, &mut c);
    bad(&c)?;
    if l.date.day_of_year >= 365 || l.date.second_of_day >= 86_400 { return Err("lives: no such date".into()) }
    let g = &l.grass;
    if g.tiles.len() != want || (g.nx, g.ny) != (Grass::new(w).nx, Grass::new(w).ny) { return Err("lives: its grass is another world's".into()) }
    let n = [w.nx as i64, w.ny as i64, w.nz as i64];
    let cell = |c: &[i64; 3]| (0..3).all(|k| (0..n[k]).contains(&c[k]));
    let most = 1i64 << 40;
    if g.tiles.iter().any(|t| !cell(&t.best) || !(0..most).contains(&t.grass) || t.at.is_some_and(|a| a > w.tick)) { return Err("lives: grass outside the world".into()) }
    if g.asked.iter().any(|t| !g.inside(*t)) || (1..g.asked.len()).any(|i| g.asked.iter().take(i).any(|t| *t == g.asked[i])) { return Err("lives: a tile to read that isn't there".into()) }
    let h = &g.half;
    if !(0..TILE * TILE).contains(&h.next) || !(0..n[2]).contains(&h.near) || !(0..most).contains(&h.sum) || h.best.is_some_and(|b| !cell(&b.1)) || (h.next > 0) != h.best.is_some() || (h.next > 0 && g.asked.is_empty()) { return Err("lives: a tile half read that can't be".into()) }
    let many = c.len(0);
    bad(&c)?;
    for _ in 0..many {
        let (id, seed) = (c.v(0) as u64, c.v(0) as u64);
        let mut mind = Vec::new();
        c.bytes(&mut mind);
        bad(&c)?;
        if l.list.last().is_some_and(|r| r.id >= id) { return Err("lives: out of order".into()) }
        let b = bodies.list.iter().find(|b| b.id == id).ok_or_else(|| format!("lives: {id} has no body"))?;
        if b.build.quad().is_none() { return Err(format!("lives: {id} hasn't a roe's body")) }
        let (s, mut brain) = load_run(&mind).map_err(|e| format!("lives: the mind of {id}: {e}"))?;
        // (Only what `founding` makes: nothing else is ever read from it.)
        let (mut made, _) = founding(seed, &l.grass);
        made.tick = s.tick;
        if s.state_hash() != made.state_hash() || brain.minds.len() != 1 { return Err(format!("lives: the mind of {id} comes from elsewhere")) }
        let mut r = Roe::new(id, seed, &l.grass);
        r.mind = brain.minds.pop().unwrap().mind;
        let mut x = Rest::of(&r);
        rest(&mut x, &mut c, bytes[4]);
        bad(&c)?;
        x.check(w, &l.grass).map_err(|e| format!("lives: {id}: {e}"))?;
        x.put(&mut r);
        if r.time() != s.tick { return Err(format!("lives: {id}'s mind is of another time than its life")) }
        l.list.push(r);
    }
    if !c.at_end() { return Err("lives: bytes left over".into()) }
    Ok(l)
}

fn date(d: &mut Date, c: &mut Cx) { d.day_of_year.ck(c); d.second_of_day.ck(c) }

/// `x` cells or µm, as many as it has.
fn at<const N: usize>(x: &mut [i64; N], c: &mut Cx) { for v in x { v.ck(c) } }

fn list<T: Clone>(v: &mut Vec<T>, blank: T, c: &mut Cx, mut f: impl FnMut(&mut T, &mut Cx)) {
    let n = c.len(v.len());
    if c.reading { *v = vec![blank; n] }
    for x in v.iter_mut() { if c.bad() { return } f(x, c) }
}

fn maybe<T>(v: &mut Option<T>, blank: T, c: &mut Cx, f: impl FnOnce(&mut T, &mut Cx)) {
    let mut has = v.is_some();
    has.ck(c);
    if c.reading { *v = has.then_some(blank) }
    if let Some(x) = v { f(x, c) }
}

fn grass(g: &mut Grass, c: &mut Cx) {
    g.nx.ck(c);
    g.ny.ck(c);
    list(&mut g.tiles, Default::default(), c, |t, c| { t.at.ck(c); t.grass.ck(c); at(&mut t.best, c) });
    let mut asked: Vec<[i64; 2]> = g.asked.iter().copied().collect();
    list(&mut asked, [0; 2], c, at);
    g.asked = asked.into();
    let Half { next, near, sum, best } = &mut g.half;
    next.ck(c);
    near.ck(c);
    sum.ck(c);
    maybe(best, (0, [0; 3]), c, |b, c| { b.0.ck(c); at(&mut b.1, c) });
}

fn walk(w: &mut Walk, c: &mut Cx) {
    // (`search`: at the end of a life, [`rest`].)
    let Walk { goal, round, nearest, search: _ } = w;
    at(goal, c);
    list(round, [0; 2], c, at);
    nearest.0.ck(c);
    nearest.1.ck(c);
}

/// All of a roe but her body, her mind and what isn't saved.
struct Rest { doing: Doing, chose: Action, ticks: u32, thinks: u32, saw: Vec<Option<u64>>, look: usize, looking: Option<(usize, Look)>, got: i64, meal: i64, eaten: i64, eating: Option<Seen>, sated: bool, awake: u32, slept_from: Option<u32> }

impl Rest {
    fn of(r: &Roe) -> Rest {
        // (Every field named, so one added later can't be forgotten here.)
        let Roe { id: _, seed: _, mind: _, rings: _, sense: _, doing, chose, ticks, thinks, saw, look, looking, got, meal, eaten, eating, sated, awake, slept_from } = r;
        Rest { doing: doing.clone(), chose: *chose, ticks: *ticks, thinks: *thinks, saw: saw.clone(), look: *look, looking: *looking, got: *got, meal: *meal, eaten: *eaten, eating: *eating, sated: *sated, awake: *awake, slept_from: *slept_from }
    }
    fn put(self, r: &mut Roe) {
        let Rest { doing, chose, ticks, thinks, saw, look, looking, got, meal, eaten, eating, sated, awake, slept_from } = self;
        (r.doing, r.chose, r.ticks, r.thinks, r.saw, r.look, r.looking) = (doing, chose, ticks, thinks, saw, look, looking);
        (r.got, r.meal, r.eaten, r.eating, r.sated, r.awake, r.slept_from) = (got, meal, eaten, eating, sated, awake, slept_from);
    }
    fn check(&self, w: &World, g: &Grass) -> Result<(), String> {
        let n = [w.nx as i64, w.ny as i64, w.nz as i64];
        let place = |p: &[i64; 2]| (0..2).all(|k| (0..n[k] * CELL).contains(&p[k]));
        let cell = |c: &[i64; 3]| (0..3).all(|k| (0..n[k]).contains(&c[k]));
        // (A look may start a little above the box.)
        let near = |c: &[i64; 3]| (0..3).all(|k| (-100..n[k] + 100).contains(&c[k]));
        let going = |k: &Walk| place(&k.goal) && k.round.len() <= 1_000 && k.round.iter().all(place) && k.nearest.0 >= 0 && k.nearest.1 <= w.tick && k.search.as_ref().is_none_or(|s| place(&s.at) && s.sound(n[2]));
        let patches = [g.nx, g.ny].map(|v| (v + PATCH - 1) / PATCH);
        if self.saw.len() != g.tiles.len() || self.saw.iter().flatten().any(|&t| t > w.tick) || self.look >= ((2 * g.nx.max(g.ny) + 1) as usize).pow(2) { return Err("what it has seen doesn't fit the world".into()) }
        if self.looking.as_ref().is_some_and(|(i, l)| *i >= g.tiles.len() || !near(&l.from) || !near(&l.to) || !(0..1 << 20).contains(&l.done)) { return Err("a look out of the world".into()) }
        match &self.doing {
            Doing::Walk(k) if !going(k) => return Err("a walk out of the world".into()),
            Doing::Graze { to, patch, next, .. } if to.as_ref().is_some_and(|k| !going(k)) || next.as_ref().is_some_and(|c| !cell(c)) || (0..2).any(|k| !(0..patches[k]).contains(&patch[k])) => return Err("a meal out of the world".into()),
            _ => {}
        }
        match self.chose {
            Action::WalkTo { x, y } if !(0..patches[0]).contains(&(x as i64)) || !(0..patches[1]).contains(&(y as i64)) => return Err("a wish to be out of the world".into()),
            Action::Eat { entity } if entity < fv_wildlife::brain::PATCH_BASE || ((entity - fv_wildlife::brain::PATCH_BASE) / fv_wildlife::brain::PATCH_STRIDE) as i64 >= patches[0] * patches[1] => return Err("a wish to eat what isn't there".into()),
            _ => {}
        }
        let most = 1i64 << 50;
        if [self.got, self.meal, self.eaten].iter().any(|v| !(0..most).contains(v)) || self.ticks > 1 << 30 || self.awake > 1_000_000 || self.slept_from.is_some_and(|t| t > self.ticks + fv_wildlife::sim::EPOCH) { return Err("a count that can't be".into()) }
        Ok(())
    }
}

fn rest(r: &mut Rest, c: &mut Cx, version: u8) {
    let Rest { doing, chose, ticks, thinks, saw, look, looking, got, meal, eaten, eating, sated, awake, slept_from } = r;
    let nowhere = Walk { goal: [0; 2], round: Vec::new(), nearest: (0, 0), search: None };
    let tag = c.v(match doing { Doing::Stand => 0, Doing::Lie => 1, Doing::Walk(_) => 2, Doing::Graze { .. } => 3 });
    if c.reading {
        *doing = match tag {
            0 => Doing::Stand,
            1 => Doing::Lie,
            2 => Doing::Walk(nowhere.clone()),
            3 => Doing::Graze { to: None, patch: [0; 2], tufts: 0, next: None },
            _ => { c.fail("something to do that nobody does"); return }
        }
    }
    match doing {
        Doing::Walk(w) => walk(w, c),
        Doing::Graze { to, patch, tufts, next } => {
            maybe(to, nowhere, c, walk);
            at(patch, c);
            tufts.ck(c);
            maybe(next, [0; 3], c, at);
        }
        _ => {}
    }
    chose.ck(c);
    ticks.ck(c);
    thinks.ck(c);
    saw.ck(c);
    look.ck(c);
    maybe(looking, (0, Look { from: [0; 3], to: [0; 3], done: 0 }), c, |l, c| { l.0.ck(c); at(&mut l.1.from, c); at(&mut l.1.to, c); l.1.done.ck(c) });
    got.ck(c);
    meal.ck(c);
    eaten.ck(c);
    eating.ck(c);
    sated.ck(c);
    awake.ck(c);
    slept_from.ck(c);
    if version < 3 { return }
    if let Doing::Walk(w) | Doing::Graze { to: Some(w), .. } = doing {
        maybe(&mut w.search, Search { at: [0; 2], spots: Vec::new(), next: 0 }, c, |s, c| { at(&mut s.at, c); list(&mut s.spots, [0; 4], c, at); s.next.ck(c) });
    }
}
