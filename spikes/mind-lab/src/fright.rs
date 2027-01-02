//! **Fright** (`Config::fright`, WO34; store `wip/wo34/fright-design.md`): when to go from what comes near, how far, and how long to stay wary.
//!
//! One sum, for each creature it has noticed:
//!
//! > `danger = badness x how it comes x half / (half + distance)`
//!
//! - **Badness**: inborn, how big the thing is against me (`Fright::strange` for one my size or more). Wariness adds to it.
//! - **How it comes** (`come`): standing, passing by, straight at me, a rush: from its own steps over the last two seconds (`Looks`), never from what it is.
//! - **Nearness**: half as bad at `Fright::half`.
//!
//! It goes when that beats what it is doing (`stay`: a base, more the stronger the need the act answers, more still for one that lies unseen), and
//! runs on while it beats the cost of running (`Fright::run_cost`), which grows with what it has just run, the faster the hungrier it is: so a walker
//! who stops is soon far enough, one who follows isn't, and among harmless neighbours a run ends. In quiet company it learns of a kind that it does
//! nothing **standing there**, as near as it stood (`Fear::calm`); how it comes is as bad as ever. What it is doing
//! is weighed at each think and held until the next, so that a start needs no think; `Held::at` is the distance that comes to, and why.
//! After a start it is **wary**: that stands against eating, walking and lying down, and dies away as alarm does. No timer.
//!
//! Nothing here names a fox or a person. Integers only. Lengths in cm, speeds in cm a second.

use crate::memo::{NO_KIND, NO_PLACE};
use crate::mind::{Action, Config, KindIx, Mind, Sense};
use crate::store::Store;

/// What a kind is born with for it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Fright {
    /// At what distance a thing is half as bad as on top of it (cm). The one figure fitted to a measured distance.
    pub half: i32,
    /// How bad a strange thing of its own size or bigger is (0..1000).
    pub strange: i32,
    /// What running costs, and so how little danger ends a flight.
    pub run: i32,
}
/// What staying is worth beside the running it saves, with no need felt [U].
const IDLE: i64 = 40;
/// How much of a need stands against going, per mille [U].
const NEED: i64 = 400;
/// What not having been seen is worth to one that lies hidden [U: so that it goes at the last moment].
const UNSEEN: i64 = 1550;
/// How it comes, per mille: standing, when it may yet come at any moment; straight on at a walk is 1000; and a rush at most [U].
const STAND: i64 = 600;
const RUSH: i64 = 3000;
/// A walk (cm a second): a thing coming twice as fast is worse by as much again.
const WALK: i64 = 100;
/// Wariness loses a tenth every so many seconds, however often the mind is lived.
const WARY_S: u32 = 15;
/// It has met a thing once the danger came to this share of what staying was worth, per mille; and the meeting is over when it has been less, or the thing
/// not seen, for so many seconds [U, both].
const MET: i64 = 500;
const OVER_S: u32 = 300;
/// Coming at me at more than a fast walk is a fright in itself, harm or none (`come`) [U].
const CHASE: i64 = 1500;
/// What hurts me is in reach (cm) [U].
const REACH: i32 = 400;
/// So many seconds of running make the next one cost as much again [U].
const SPENT_S: i64 = 30;
/// Of what it has run, a tenth is made good every so many seconds of not running [U].
const REST_S: u32 = 60;
/// It can't have run more than this (seconds): an hour and it costs what nothing outweighs.
const RAN_MAX: i32 = 3_600;
/// Sixteen ways to run, per mille.
const WAYS: [(i64, i64); 16] = [(1000, 0), (924, 383), (707, 707), (383, 924), (0, 1000), (-383, 924), (-707, 707), (-924, 383),
    (-1000, 0), (-924, -383), (-707, -707), (-383, -924), (0, -1000), (383, -924), (707, -707), (924, -383)];
/// Creatures held ready at most.
pub const HELD: usize = 4;
/// Over how long at least its steps are judged (ms) [U]: where looks are further apart, from one to the next.
pub const LOOK_MS: u64 = 2_000;

/// A creature noticed now, as the senses give it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Near {
    pub id: u32,
    /// What it looks like (`NO_KIND`: like nothing it knows).
    pub kind: KindIx,
    /// Its size against mine, per mille.
    pub size: i32,
    /// How far off (cm).
    pub d: i32,
    /// How straight at me its steps go: 1000 straight on, 0 past me, -1000 straight away.
    pub straight: i32,
    /// How fast it moves (cm a second).
    pub speed: i32,
    /// How used I am to its kind standing there, per mille (`Fear::calm`; filled in by the mind).
    pub calm: i32,
    /// And how near they stood when I got used to them (cm): nearer than that it counts for less.
    pub used: i32,
}
/// What is held ready between thinks, for one creature: what staying is worth, and the distance that comes to, with the reasons.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Held { pub id: u32, pub at: i32, pub bad: i32, pub come: i32, pub stay: i32 }

/// A meeting under way: with whom, since when it was last near, and the worst of it (0: nothing happened).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Meeting { pub id: u32, pub kind: KindIx, pub at: u32, pub harm: i32, /// Since when it has gone on, or last taught.
    pub since: u32, /// How far off it was when last near (cm).
    pub d: i32 }

/// How used it is to a kind standing there (0..1000), and when that was learnt (seconds).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Calm { pub kind: KindIx, pub v: i32, pub at: u32, /// How near they stood (cm).
    pub d: i32 }
/// Kinds it can be used to at most.
pub const CALM: usize = 8;

/// What a mind keeps for it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Fear {
    pub held: Vec<Held>,
    /// What it runs from.
    pub flight: Option<u32>,
    /// Left of its last start (0..1000).
    pub wary: i32,
    /// What staying was worth at its last think: what a thing that comes between thinks must beat (`Mind::comes`).
    pub stay: i32,
    /// When it last lost a tenth (seconds).
    pub wary_at: u32,
    pub met: Vec<Meeting>,
    /// What it has just run (seconds), less what it has made good since, and when that was last reckoned.
    pub ran: i32,
    pub ran_at: u32,
    /// What quiet company taught it, by kind.
    pub calm: Vec<Calm>,
}

/// Where creatures were at earlier looks, so that their steps are judged over two seconds and more: for a layer whose looks may be 50 ms apart or 15 s.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Looks { v: Vec<(u32, [(i32, i32, u64); 2])> }
impl Looks {
    /// Seen at (`x`, `y`) at `now` (ms): its move since the earlier look, and how long that took. None the first time.
    pub fn see(&mut self, id: u32, x: i32, y: i32, now: u64) -> Option<(i32, i32, u64)> {
        let Some(e) = self.v.iter_mut().find(|e| e.0 == id) else {
            if self.v.len() >= 2 * HELD { self.v.remove(0); }
            self.v.push((id, [(x, y, now); 2]));
            return None;
        };
        let [old, newer] = e.1;
        if now.saturating_sub(newer.2) >= LOOK_MS { e.1 = [newer, (x, y, now)]; }
        let from = if now.saturating_sub(newer.2) >= LOOK_MS { newer } else { old };
        let ms = now.saturating_sub(from.2);
        (ms > 0).then(|| (x.saturating_sub(from.0), y.saturating_sub(from.1), ms))
    }
    /// Forget those not seen for `ms`.
    pub fn forget(&mut self, now: u64, ms: u64) { self.v.retain(|e| now.saturating_sub(e.1[1].2) <= ms); }
}
/// What the eyes make of a creature at (`x`, `y`) from me at (`mx`, `my`), given its move (`Looks::see`).
pub fn near(id: u32, size: i32, (mx, my): (i32, i32), (x, y): (i32, i32), moved: Option<(i32, i32, u64)>) -> Near {
    let len = |a: i64, b: i64| isqrt(a, b);
    // (From where it was: a rush that has just arrived came straight.)
    let (dx, dy, ms) = moved.map_or((0, 0, 1), |m| (m.0 as i64, m.1 as i64, m.2.max(1) as i64));
    let (tx, ty) = (mx as i64 - (x as i64 - dx), my as i64 - (y as i64 - dy));
    let (step, to) = (len(dx, dy), len(tx, ty));
    let straight = if step == 0 || to == 0 { 0 } else { ((dx as i128 * tx as i128 + dy as i128 * ty as i128) * 1000 / (to as i128 * step as i128)).clamp(-1000, 1000) as i64 };
    Near { id, kind: NO_KIND, size, d: len(mx as i64 - x as i64, my as i64 - y as i64).min(i32::MAX as i64) as i32, straight: straight as i32, speed: (step * 1000 / ms).min(i32::MAX as i64) as i32, calm: 0, used: 0 }
}
fn isqrt(a: i64, b: i64) -> i64 { ((a as i128 * a as i128 + b as i128 * b as i128) as u128).isqrt() as i64 }

/// How it comes, per mille. One that will pass me by is less bad the further off it will pass, on the one curve of nearness (`half`).
pub fn come(n: &Near, half: i32) -> i64 {
    let (v, c) = (n.speed.max(0) as i64, n.straight.clamp(-1000, 1000) as i64);
    let w = v.min(WALK);
    // (Going away, or going by, counts as standing; going by, the more the nearer it will come.)
    // (How near it comes if it keeps on. More than 60 degrees off, it is going by.)
    let (d, h) = (n.d.max(0) as i64, half.max(1) as i64);
    let miss = d * (1_000_000 - c * c).isqrt() / 1000;
    let on = (c.max(0) * 2).min(1000) * h / (h + miss) * ((1000 - STAND) * w / WALK + 1000 * (v - WALK).max(0) / WALK) / 1000;
    // (Used to them lying at 40 m, it isn't used to one at 5.)
    let used = n.used.max(1) as i64;
    let calm = n.calm.clamp(0, 1000) as i64 * d.min(used) / used;
    (STAND * (1000 - calm) / 1000 + on).min(RUSH)
}
impl Fright {
    /// Badness before wariness. (A kind that did it harm may be worse than a strange one: `live_near` wears that as size over 1000.)
    fn born(&self, n: &Near) -> i64 { (self.strange.clamp(0, 1000) as i64 * n.size.max(0) as i64 / 1000).min(1000) }
    fn bad(&self, n: &Near, wary: i32) -> i64 {
        let b = self.born(n);
        b * (1000 + wary.clamp(0, 1000) as i64) / 1000
    }
    /// The danger of `n` where it is now.
    pub fn danger(&self, n: &Near, wary: i32) -> i64 {
        let h = self.half.max(1) as i64;
        self.bad(n, wary) * come(n, self.half) / 1000 * h / (h + n.d.max(0) as i64)
    }
    /// The distance at which danger beats `stay` for one that comes as `n` does (0: never).
    fn at(&self, n: &Near, wary: i32, stay: i64) -> i32 {
        let h = self.half.max(1) as i64;
        (h * (self.bad(n, wary) * come(n, self.half) / 1000) / stay.max(1) - h).clamp(0, i32::MAX as i64) as i32
    }
    /// What the next second of running costs, after `ran` seconds of it, for one as hungry as `hunger` (0..1000 and past it).
    pub fn run_cost(&self, ran: i32, hunger: i32) -> i64 {
        let run = self.run.max(1) as i64;
        run + run * ran.max(0) as i64 * (1000 + 2 * hunger.max(0) as i64) / 1000 / SPENT_S
    }
    /// What staying is worth, for a need of `need` (0..1000 and past it), when running costs `run`.
    pub fn stay(&self, run: i64, need: i32, unseen: bool) -> i64 { run + IDLE + need.max(0) as i64 * NEED / 1000 + if unseen { UNSEEN } else { 0 } }
}

impl<S: Store> Mind<S> {
    /// As `live`, with the creatures it has noticed (`Config::fright`). `unseen`: it lies hidden. `now`: the time in seconds. With `Config::memo` too, how
    /// bad a kind is is what was learnt of it (the layer gives the born figure, `Priors::d`: `Fright::strange` for every creature alike).
    pub fn live_near(&mut self, s: &Sense, near: &[Near], unseen: bool, now: u32) -> Action {
        let Some(f) = self.cfg.fright else { return self.live(s) };
        // (Bigger than me is no worse than my size. What was learnt is worn as size, which the badness is in proportion to.)
        let mut near: Vec<Near> = near.iter().map(|n| Near { size: n.size.clamp(0, 1000), ..*n }).collect();
        if self.cfg.memo.is_some() {
            for n in near.iter_mut() { self.known(&f, n, now); }
            self.meet(s, &f, &near, now);
        }
        // (What it ran since it was last lived, or what it made good.)
        let gone = now.saturating_sub(self.fear.ran_at);
        if self.fear.flight.is_some() { self.fear.ran = self.fear.ran.saturating_add(gone.min(3_600) as i32).min(RAN_MAX); self.fear.ran_at = now; }
        else {
            for _ in 0..(gone / REST_S).min(200) { self.fear.ran -= self.fear.ran / 10 + (self.fear.ran > 0) as i32; }
            self.fear.ran_at = now - now % REST_S;
        }
        let run = f.run_cost(self.fear.ran, self.hunger_drive(&s.body));
        if s.body.asleep { self.fear.held.clear(); self.fear.flight = None; return self.live(s); }
        for _ in 0..(now.saturating_sub(self.fear.wary_at) / WARY_S).min(200) { self.fear.wary -= self.fear.wary / 10 + (self.fear.wary > 0) as i32; }
        self.fear.wary_at = now - now % WARY_S;
        let worst = |wary: i32, over: &dyn Fn(&Near) -> i64| near.iter().filter(|n| f.danger(n, wary) > over(n)).max_by_key(|n| (f.danger(n, wary), std::cmp::Reverse(n.id))).copied();
        if self.fear.flight.is_some() {
            // (It runs on by the same sum, with no thought for anything else.)
            if let Some(n) = worst(self.fear.wary, &|_| run) { self.idle(s); return self.start(s, &f, n, now); }
            // (Far enough: it stands and looks, and thinks at its next tick.)
            self.fear.flight = None;
            self.idle(s);
            self.cont = None;
            return Action::Freeze;
        }
        let due = self.due(s);
        let a = self.live(s);
        if due {
            // (The need it is there for, whether or not its jaws move at this think.)
            let need = if a == Action::Sleep { self.mods.fatigue } else { self.hunger_drive(&s.body) };
            let stay = f.stay(run, need, unseen);
            let wary = self.fear.wary;
            self.fear.stay = stay as i32;
            let mut v: Vec<(i64, Held)> = near.iter().map(|n| (f.danger(n, wary), Held { id: n.id, at: f.at(n, wary, stay), bad: f.bad(n, wary) as i32, come: come(n, f.half) as i32, stay: stay as i32 })).collect();
            v.sort_by_key(|x| (std::cmp::Reverse(x.0), x.1.id));
            v.truncate(HELD);
            self.fear.held = v.into_iter().map(|x| x.1).collect();
        }
        let held = std::mem::take(&mut self.fear.held);
        let go = worst(self.fear.wary, &|n| held.iter().find(|h| h.id == n.id).map_or(i64::MAX, |h| h.stay as i64));
        self.fear.held = held;
        if let Some(n) = go { return self.start(s, &f, n, now); }
        // Wary: it stands and looks, unless a need is stronger.
        let need = match a { Action::Eat { .. } | Action::WalkTo { .. } | Action::Stay => self.hunger_drive(&s.body), Action::Sleep => self.mods.fatigue / 2, _ => return a };
        if self.fear.wary > need { self.cont = None; self.napping = false; return Action::Freeze; }
        a
    }
    fn known(&self, f: &Fright, n: &mut Near, now: u32) {
        (n.calm, n.used) = self.fear.calm.iter().find(|c| c.kind == n.kind && n.kind != NO_KIND).map_or((0, 0), |c| (self.calm_now(c, now), c.d));
        if n.kind != NO_KIND { n.size = (n.size as i64 * (self.memo_d_kind(n.kind, now) as i64 * 1000 / f.strange.clamp(1, 1000) as i64) / 1000) as i32; }
    }
    /// How used it still is to a kind: it fades as what it learnt of harm does.
    fn calm_now(&self, c: &Calm, now: u32) -> i32 { crate::memo::faded(c.v as i16, 0, now.saturating_sub(c.at), self.d_tau()) as i32 }
    /// A while in company of `kind`, `d` cm off, in which nothing happened: it is more used to them, and to having them as near as that (`MemoCfg::alpha_unharmed`, the rate of a quiet meeting).
    fn company(&mut self, kind: KindIx, d: i32, now: u32) {
        let Some(rate) = self.cfg.memo.and_then(|m| m.alpha_unharmed) else { return };
        let (old, had) = self.fear.calm.iter().find(|c| c.kind == kind).map_or((0, d), |c| (self.calm_now(c, now), c.d));
        let had = if old == 0 { d } else { had };
        let d = had - (((had - d).max(0) as i64 * rate as i64 + 999) / 1000) as i32;
        let v = old + ((1000 - old) * rate as i32 + 999) / 1000;
        self.fear.calm.retain(|c| c.kind != kind);
        if self.fear.calm.len() >= CALM { self.fear.calm.remove(0); }
        self.fear.calm.push(Calm { kind, v: v.clamp(0, 1000), at: now, d });
    }
    /// **Where it runs, and how far in the next `secs` seconds**: of sixteen ways, the one that soonest brings it where nothing it sees is worth running
    /// from any further, or if none does, the one where the worst of them is least. By the same sum, over every creature it sees (`near`, and where each is
    /// from it), each taken as standing where it is now; on the way too, for those it would come nearer to. `open`: can it stand there? `v`: cm a second.
    /// Given: the way from it, in cm. (0, 0): it is well where it is, or has nowhere to go.
    pub fn way(&self, s: &Sense, near: &[(Near, (i32, i32))], v: i32, secs: i32, now: u32, open: &dyn Fn(i32, i32) -> bool) -> (i32, i32) {
        let Some(f) = self.cfg.fright else { return (0, 0) };
        let near: Vec<(Near, (i64, i64))> = near.iter().map(|&(n, p)| {
            let mut n = Near { size: n.size.clamp(0, 1000), straight: 0, speed: 0, ..n };
            if self.cfg.memo.is_some() { self.known(&f, &mut n, now); }
            (n, (p.0 as i64, p.1 as i64))
        }).collect();
        let hunger = self.hunger_drive(&s.body);
        let away = near.iter().find(|n| Some(n.0.id) == self.fear.flight).map_or((1, 0), |n| (-n.1.0, -n.1.1));
        let mut best: Option<((i64, i64, i64), (i32, i32))> = None;
        for (ux, uy) in WAYS {
            let mut on_way = 0;
            for t in 1..=secs as i64 {
                let (x, y) = (ux * v as i64 * t / 1000, uy * v as i64 * t / 1000);
                if !open(x as i32, y as i32) { break; }
                let mut worst = 0;
                for (n, p) in &near {
                    let d = isqrt(p.0 - x, p.1 - y);
                    let bad = f.danger(&Near { d: d.min(i32::MAX as i64) as i32, ..*n }, self.fear.wary);
                    worst = worst.max(bad);
                    if d < n.d as i64 { on_way = on_way.max(bad); }
                }
                let worst = worst.max(on_way);
                let cost = f.run_cost(self.fear.ran.saturating_add(t as i32), hunger);
                // (Straight away from what it runs from, when two ways are as good.)
                let turn = -((ux as i128 * away.0 as i128 + uy as i128 * away.1 as i128) * 1000 / (isqrt(away.0, away.1).max(1) as i128 * 1000)) as i64;
                let enough = worst <= cost;
                let key = if enough { (0, t, turn) } else { (1, worst, turn) };
                if best.is_none_or(|b| key < b.0) { best = Some((key, (x as i32, y as i32))); }
                if enough { break; }
            }
        }
        best.map_or((0, 0), |b| b.1)
    }
    /// A thing it has noticed comes at it between two ticks, as a rush does (`n`: as it is this second): does it go? By the same sum, against what
    /// staying was worth at its last think. If it does, it runs from there on and is wary after (`live_near`).
    pub fn comes(&mut self, n: &Near, now: u32) -> bool {
        let Some(f) = self.cfg.fright else { return false };
        let mut n = Near { size: n.size.clamp(0, 1000), ..*n };
        if self.cfg.memo.is_some() { self.known(&f, &mut n, now); }
        if f.danger(&n, self.fear.wary) <= (self.fear.stay as i64).max(f.stay(f.run_cost(self.fear.ran, 0), 0, false)) { return false; }
        if self.cfg.memo.is_some() && n.kind != NO_KIND {
            let harm = if come(&n, f.half) >= CHASE { (come(&n, f.half) * 1000 / RUSH) as i32 } else { 0 };
            match self.fear.met.iter_mut().find(|m| m.id == n.id && m.kind == n.kind) {
                Some(m) => { m.at = now; m.harm = m.harm.max(harm); }
                None => { self.fear.met.truncate(HELD - 1); self.fear.met.push(Meeting { id: n.id, kind: n.kind, at: now, harm, since: now, d: n.d }); }
            }
        }
        self.afraid(&f, &n, now);
        self.cont = None;
        true
    }
    /// Keeps count of its meetings, and learns from each when it is over (`Config::memo`).
    fn meet(&mut self, s: &Sense, f: &Fright, near: &[Near], now: u32) {
        let hurt = s.body.pain > self.prev_pain;
        let line = self.fear.held.iter().map(|h| h.stay as i64).min().unwrap_or(f.stay(f.run.max(1) as i64, 0, false)) * MET / 1000;
        for n in near.iter().filter(|n| n.kind != NO_KIND) {
            let i = self.fear.met.iter().position(|m| m.id == n.id && m.kind == n.kind);
            if i.is_none() && (f.danger(n, 0) <= line || self.fear.met.len() >= HELD) { continue; }
            let i = i.unwrap_or_else(|| { self.fear.met.push(Meeting { id: n.id, kind: n.kind, at: now, harm: 0, since: now, d: n.d }); self.fear.met.len() - 1 });
            let m = &mut self.fear.met[i];
            if f.danger(n, 0) > line { (m.at, m.d) = (now, n.d); }
            // (Hurt with it in reach: it did it. Run at: as bad as it came.)
            if hurt && n.d <= REACH { m.harm = 1000; }
            let c = come(n, f.half);
            if c >= CHASE && f.danger(n, 0) > line { m.harm = m.harm.max((c * 1000 / RUSH) as i32); }
        }
        let over: Vec<Meeting> = self.fear.met.iter().filter(|m| now.saturating_sub(m.at) >= OVER_S).copied().collect();
        self.fear.met.retain(|m| now.saturating_sub(m.at) < OVER_S);
        for m in over { if m.harm > 0 { self.hurt_by(m.kind, m.harm, now); } else { self.memo_unharmed(m.kind, now); } }
        // (Still in company, and it has gone on so long: it teaches as it goes.)
        for i in 0..self.fear.met.len() {
            let m = self.fear.met[i];
            if now.saturating_sub(m.since) < OVER_S { continue; }
            if m.harm > 0 { self.hurt_by(m.kind, m.harm, now); } else { self.company(m.kind, m.d, now); }
            (self.fear.met[i].since, self.fear.met[i].harm) = (now, 0);
        }
    }
    fn hurt_by(&mut self, kind: KindIx, harm: i32, now: u32) {
        self.memo_harm(NO_PLACE, kind, harm, now);
        self.fear.calm.retain(|c| c.kind != kind);
    }
    fn afraid(&mut self, f: &Fright, n: &Near, now: u32) {
        // (It runs from here on.)
        self.fear.ran_at = now;
        let bad = (f.born(n) * come(n, f.half) / 1000).min(1000) as i32;
        self.fear.wary = self.fear.wary.max(bad);
        self.fear.flight = Some(n.id);
        self.mods.arousal = self.mods.arousal.max(bad);
        self.goal = None;
        self.napping = false;
        self.flee_left = 0;
    }
    fn start(&mut self, s: &Sense, f: &Fright, n: Near, now: u32) -> Action {
        self.afraid(f, &n, now);
        let from = s.seen.iter().find(|e| e.id == n.id).map_or((s.body.x, s.body.y), |e| (e.x, e.y));
        self.flee_from = from;
        let a = Action::Flee { from_x: from.0, from_y: from.1, speed: 3 };
        self.cont = Some(a);
        a
    }
}

/// Only when on: minds without it keep their pinned hashes.
pub(crate) fn hash_config<H: std::hash::Hasher>(c: &Config, h: &mut H) {
    use std::hash::Hash;
    if let Some(f) = c.fright { 0x0187u16.hash(h); f.hash(h); }
}

/// Its saved form, written by the layer that turns it on. A file may come from anyone: every count and figure is checked.
pub fn fright_ck<S: Store>(m: &mut Mind<S>, c: &mut crate::long::ck::Cx, now: u32) {
    use crate::long::ck::Ck;
    if m.cfg.fright.is_none() { return; }
    let n = c.len(m.fear.held.len());
    if c.reading {
        if c.bad() { return; }
        if n > HELD { c.fail("more creatures held ready than a mind can"); return; }
        m.fear.held = vec![Held::default(); n];
    }
    for h in m.fear.held.iter_mut() { h.id.ck(c); h.at.ck(c); h.bad.ck(c); h.come.ck(c); h.stay.ck(c); }
    m.fear.flight.ck(c);
    m.fear.wary.ck(c);
    m.fear.stay.ck(c);
    m.fear.wary_at.ck(c);
    let n = c.len(m.fear.met.len());
    if c.reading {
        if c.bad() { return; }
        if n > HELD { c.fail("more meetings than a mind can keep"); return; }
        m.fear.met = vec![Meeting::default(); n];
    }
    for e in m.fear.met.iter_mut() { e.id.ck(c); e.kind.ck(c); e.at.ck(c); e.harm.ck(c); e.since.ck(c); e.d.ck(c); }
    m.fear.ran.ck(c);
    m.fear.ran_at.ck(c);
    let n = c.len(m.fear.calm.len());
    if c.reading {
        if c.bad() { return; }
        if n > CALM { c.fail("used to more kinds than a mind can be"); return; }
        m.fear.calm = vec![Calm::default(); n];
    }
    for e in m.fear.calm.iter_mut() { e.kind.ck(c); e.v.ck(c); e.at.ck(c); e.d.ck(c); }
    let nk = m.kinds.len();
    if c.reading && !c.bad() && !((0..=1000).contains(&m.fear.wary) && m.fear.stay >= 0 && m.fear.held.iter().all(|h| h.at >= 0 && (0..=2000).contains(&h.bad) && (0..=RUSH as i32).contains(&h.come) && h.stay > 0) && m.fear.met.iter().all(|e| (e.kind as usize) < nk && (0..=1000).contains(&e.harm) && e.d >= 0) && (0..=RAN_MAX).contains(&m.fear.ran) && m.fear.calm.iter().all(|e| (e.kind as usize) < nk && (0..=1000).contains(&e.v) && e.d >= 0)) { c.fail("a fear out of range"); return; }
    if c.reading && !c.bad() && (m.fear.wary_at > now || m.fear.met.iter().any(|e| e.at > now || e.since > now) || m.fear.ran_at > now || m.fear.calm.iter().any(|e| e.at > now)) { c.fail("a fright that hasn't happened yet"); }
}

/// The earlier looks' saved form, likewise.
pub fn looks_ck(l: &mut Looks, c: &mut crate::long::ck::Cx, now: u32) {
    use crate::long::ck::Ck;
    let n = c.len(l.v.len());
    if c.reading {
        if c.bad() { return; }
        if n > 2 * HELD { c.fail("more creatures looked at than a mind can"); return; }
        l.v = vec![(0, [(0, 0, 0); 2]); n];
    }
    for (id, at) in l.v.iter_mut() { id.ck(c); for (x, y, ms) in at.iter_mut() { x.ck(c); y.ck(c); ms.ck(c); } }
    if c.reading && !c.bad() && l.v.iter().any(|(_, at)| at[0].2 > at[1].2 || at[1].2 / 1000 > now as u64) { c.fail("a look that hasn't happened yet"); }
}
