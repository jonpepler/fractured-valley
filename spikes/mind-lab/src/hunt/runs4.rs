//! Round 2, stage 4: the hunt under the agreed rules (`rules`), with procedures (`procs`) and
//! bounded approach planning (`approach`). The valley, the people and the staging are round 1's
//! (`runs::build`, the same seed gives the same valley); what changes is the world's rules (line of
//! sight) and the hunters' minds: roles are options in choice, run as procedures, and (when
//! `routes`) each hunter plans its own approach out of the deer's believed sight.
//!
//! Arms (for a valley, everything else equal):
//! - `Planned`: Ash proposes a plan out loud, as in round 1; each hearer decides for itself.
//! - `Alone`: each hunts alone with a plan of its own (round 1's solo condition), no talk.
//! - `routes` on or off: whether hunters plan their approach (both arms can).

use super::hunter::start_solo;
use super::runs::{build, finish, Case, Mode, Outcome, HUNT_TICKS};
use crate::people::scenarios::ASH;
use crate::people::sim::{Valley, STUDY_EVERY};
use crate::people::world::{Event, PEOPLE};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Arm { Planned, Alone }

#[derive(Clone, Copy, Debug)]
pub struct Case4 {
    pub seed: u64, pub set: usize, pub arm: Arm,
    /// Hunters plan their approach.
    pub routes: bool,
    /// Steer every step (re-plan the route every tick) instead of following it: 0 off, 1 as a
    /// shadow (paid, not followed), 2 followed.
    pub steer: u8,
    /// The agreed rules (`rules`); false: round 1's world (no line of sight).
    pub rules: bool,
    /// Every mind thinks every this many ticks (1: every tick).
    pub every: u32,
    /// Procedures on; false: round 1's hunting layer (roles override choice), for comparison.
    pub procs: bool,
    /// (Review sensitivity) the deer is food to hunters (also with round 1's layer when on); a
    /// running procedure is context.
    pub food: bool, pub context: bool,
    /// Round 2, stage 5: the waiting ambusher's prediction (`Stage4::principled`).
    pub principled: bool,
}
impl Case4 {
    pub fn new(seed: u64, set: usize, arm: Arm, routes: bool) -> Case4 { Case4 { seed, set, arm, routes, steer: 0, rules: true, every: 1, procs: true, food: true, context: true, principled: false } }
}

/// The valley for a case.
pub fn build4(c: &Case4) -> Valley {
    let mut v = build(&Case { seed: c.seed, set: c.set, mode: match c.arm { Arm::Planned => Mode::Planned, Arm::Alone => Mode::Solo } });
    if c.rules { super::rules::apply(&mut v.w); }
    if c.procs { for p in v.folk.iter_mut() { p.stage4_with(c.routes, c.steer, c.food, c.context); if c.principled { p.hunt.as_mut().unwrap().s4.as_mut().unwrap().principled = true; } } }
    else if c.food { for p in v.folk.iter_mut() { let k = p.hunt.as_ref().unwrap().k; for n in [k.deer, k.deer_kind] { crate::store::Store::add_tags(&mut p.m.store, n, crate::graph::tag::FOOD); } } }
    let _ = (start_solo, ASH, PEOPLE);
    v
}

/// What stage 4 adds to a hunt's outcome.
#[derive(Clone, Debug, Default)]
pub struct Extra {
    /// Procedures entered, re-entered after leaving, and left (by why: `procs::LEFT_NAMES`).
    pub entered: u32, pub re_entered: u32, pub left: [u32; 5],
    /// Planning calls by method (direct, around, refused, failed), their fuel, and coarse steps
    /// believed exposed on planned routes.
    pub plans: [u32; 4], pub plan_fuel: u64, pub exposed: u32,
    /// Procedure operations, ticks run, of which without a think; choices won or lost by a role.
    pub ops: u64, pub proc_ticks: u32, pub idle_ticks: u32, pub won: u32, pub lost: u32,
    pub steer_fuel: u64,
    /// Thinks (mind steps) taken by people, and link visits in them.
    pub thinks: u32, pub visits: u64,
    /// Wall time of the brains' pass (ns; measures only).
    pub brain_ns: u64,
    /// Body positions of every person, every tick (for "equal behaviour").
    pub trace_hash: u64,
    /// People's stress summed over person-ticks, its maximum, and person-ticks counted.
    pub stress_sum: u64, pub stress_max: i32, pub person_ticks: u32,
}

pub fn hunt4(c: &Case4) -> (Outcome, Extra, Valley) { hunt4_ev(c, &[]) }

/// A hunt with staged world events (a hunter made thirsty partway).
pub fn hunt4_ev(c: &Case4, evs: &[(u32, Event)]) -> (Outcome, Extra, Valley) {
    let prev = STUDY_EVERY.with(|x| x.replace(if c.every > 1 { c.every } else { 0 }));
    let mut v = build4(c);
    for (t, e) in evs { v.at(*t, e.clone()); }
    let mut o = Outcome::default();
    let mut x = Extra::default();
    let order: Vec<usize> = (0..v.folk.len()).collect();
    let mut th: u64 = 0xcbf29ce484222325;
    for _ in 0..HUNT_TICKS {
        let before: Vec<(i32, i32)> = v.w.people.iter().map(|p| (p.x, p.y)).collect();
        let lt: Vec<Option<u32>> = v.folk.iter().map(|p| p.m.last_think).collect();
        v.step(1, &order);
        for (i, p) in v.w.people.iter().enumerate() {
            o.effort += (p.x - before[i].0).abs().max((p.y - before[i].1).abs()) as u32;
            for b in [p.x, p.y] { th ^= b as u32 as u64; th = th.wrapping_mul(0x100000001b3); }
        }
        for (i, p) in v.folk.iter().enumerate() {
            let thought = c.every <= 1 || p.m.last_think != lt[i];
            if thought { x.thinks += 1; x.visits += p.m.last.visits as u64; }
            x.stress_sum += p.m.mods.stress.max(0) as u64; x.stress_max = x.stress_max.max(p.m.mods.stress); x.person_ticks += 1;
            if p.m.held.intent.is_some() && p.hunt.as_ref().unwrap().plan.as_ref().is_some_and(|hp| Some(hp.node) == p.m.held.intent) { o.held_ticks += 1; }
        }
        if v.w.deer[0].caught.is_some() || v.w.deer[0].escaped.is_some() { break; }
    }
    STUDY_EVERY.with(|y| y.set(prev));
    finish(&mut o, &v);
    for p in &v.folk {
        let Some(s4) = p.hunt.as_ref().and_then(|h| h.s4.as_ref()) else { continue };
        let l = &s4.log;
        x.entered += l.entered; x.re_entered += l.re_entered;
        for &(_, w) in &l.left { x.left[w as usize] += 1; }
        for pl in &l.plans { x.plans[pl.1 as usize] += 1; x.plan_fuel += pl.2 as u64; x.exposed += pl.6; }
        x.ops += l.ops; x.proc_ticks += l.ticks; x.idle_ticks += l.idle_ticks; x.won += l.won; x.lost += l.lost; x.steer_fuel += l.steer_fuel;
    }
    x.brain_ns = v.brain_ns;
    x.trace_hash = th;
    (o, x, v)
}

/// The exact two-sided sign test on discordant pairs: p, per mille... as a float for printing.
pub fn sign_test(a_only: u32, b_only: u32) -> f64 {
    let (k, m) = (a_only.min(b_only) as u64, (a_only + b_only) as u64);
    if m == 0 { return 1.0; }
    let mut tail = 0f64; let mut b = 1f64;
    for i in 0..=m { if i <= k { tail += b; } b = b * (m - i) as f64 / (i + 1) as f64; }
    (2.0 * tail / 2f64.powi(m as i32)).min(1.0)
}

// ------------------------------------------------------------------------------- the betrayal

/// The betrayal valley (round 1's staging: `runs::build_betrayal`) under the agreed rules, with
/// procedures, and (when `routes`) approach planning for everyone: the group's ambushers and Dee's
/// counter-plan, which now plans its way round behind the waiter out of its believed sight.
pub fn build_betrayal4(c: &super::runs::BCase, routes: bool) -> Valley {
    let mut v = super::runs::build_betrayal(c);
    super::rules::apply(&mut v.w);
    for p in v.folk.iter_mut() { p.stage4(routes, 0); }
    v
}

/// What stage 4 adds to a betrayal run: blame from breaches (9.9).
#[derive(Clone, Debug, Default)]
pub struct BExtra {
    /// Breaches by members that became a belief about them, by (believer, member).
    pub breach_beliefs: Vec<(usize, usize)>,
    /// Planning calls by method, over everyone.
    pub plans: [u32; 4],
    /// Procedures left, by why.
    pub left: [u32; 5],
    /// Whether the counter-plan's members reached their spots behind the waiter before the
    /// signal, and blows struck by Dee's side before any blow on Dee.
    pub first_blow_by_dee_side: Option<bool>,
}

pub fn betrayal4(c: &super::runs::BCase, routes: bool) -> (super::runs::BOutcome, BExtra, Valley) {
    let v = build_betrayal4(c, routes);
    let (o, v) = super::runs::betrayal_on(c, v, None);
    let mut x = BExtra::default();
    for p in &v.folk {
        let Some(s4) = p.hunt.as_ref().and_then(|h| h.s4.as_ref()) else { continue };
        for &(_, j) in &s4.log.blamed_breach { x.breach_beliefs.push((p.i, j as usize)); }
        for pl in &s4.log.plans { x.plans[pl.1 as usize] += 1; }
        for &(_, w) in &s4.log.left { x.left[w as usize] += 1; }
    }
    let side = |i: usize| i == crate::people::scenarios::DEE || Some(i) == o.teller;
    x.first_blow_by_dee_side = v.w.blows.first().map(|b| side(b.1));
    (o, x, v)
}

/// Determinism: a case's valley stepped `ticks` on `threads` threads with people in `order`; the
/// hash of the world and every mind (the deer's included).
pub fn drive4(c: &Case4, threads: usize, order: &[usize], ticks: u32) -> u64 {
    let prev = STUDY_EVERY.with(|x| x.replace(if c.every > 1 { c.every } else { 0 }));
    let mut v = build4(c);
    for _ in 0..ticks { v.step(threads, order); }
    STUDY_EVERY.with(|y| y.set(prev));
    v.state_hash()
}
/// The same for the betrayal with procedures and route planning.
pub fn drive_betrayal4(c: &super::runs::BCase, threads: usize, order: &[usize], ticks: u32) -> u64 {
    let mut v = build_betrayal4(c, true);
    for _ in 0..ticks { v.step(threads, order); }
    v.state_hash()
}
