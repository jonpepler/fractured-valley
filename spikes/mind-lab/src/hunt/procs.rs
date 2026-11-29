//! Round 2, stage 4 (9.1): **procedures**, the owner's "brains with habits".
//!
//! The mind doesn't steer every step. Real thought **chooses** to enter a procedure; the procedure
//! then runs part of the body cheaply every tick, from the senses, and reports back as senses and
//! prediction errors; the mind can leave it at any time.
//!
//! - **Choosing.** While a plan is the held intent, the hunting layer offers its role to choice
//!   (`Mind::procs`, an `Offer`: the plan's node and where the role leads). `choose` scores it as
//!   it scores a place (activation, lifted by the intent's focus, times how the plan feels,
//!   discounted by distance), with the running procedure keeping the same margin as a goal on the
//!   way. Thirst (water on the mind, a stream near), fear (a danger response, which comes first),
//!   rest, or a tired or stressed mind that stops rehearsing the plan, can win; then the mind
//!   leaves the role. Nothing overrides choice any more (round 1's biggest piece of scripting).
//! - **The procedures.** `Drive` (go to my spot, wait for the signal, then go at the quarry),
//!   `Wait` (go to my spot unseen, keep still, close in when the quarry is within 4, strike within
//!   reach), `Stalk` (a lone hunter: go to where I believe the deer is, then at it when I see it),
//!   each with **travel** inside it: by the route the mind planned (`approach`, when it plans and
//!   can afford to) or straight, a step at a time. Planning a route is itself bounded, and charged
//!   to the slow brain on entry (and when the quarry has moved far from where the plan put it).
//! - **Reporting back.** A procedure that arrives, or loses sight of its quarry, or finds it
//!   gone from where it should be, makes the mind think now (`ProcState::wake`) and cues the
//!   node it is about. Between thinks (a mind thinking every 4 ticks) the procedure keeps running
//!   from the senses: a pursuit follows the deer it sees *now*.
//! - **Cost.** Each tick a procedure runs costs a few operations (`Log4::ops`: one, plus one per
//!   thing in sight, plus one per waypoint checked). Steering every step instead (`Stage4::steer`)
//!   re-plans the route every tick.
//!
//! Everything reads this person's senses and its own mind, never the world.

use super::approach::{self, Belief, Method};
use super::hunter::Held;
use crate::mind::{key, Action, Offer, Sense, IGNORE_BELOW};
use crate::people::person::Person;
use crate::people::talk::{Role, Target};
use crate::people::world::{dist, Kind, DEER_ID};

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub enum Doing { Drive, Wait, Stalk }

/// A procedure under way.
#[derive(Clone, Debug, Hash, PartialEq, Eq)]
pub struct Proc {
    pub doing: Doing,
    /// The node it is about (the plan's) and where it is going.
    pub node: u32, pub goal: (i32, i32),
    /// Waypoints still to pass (the last is the goal).
    pub route: Vec<(i32, i32)>,
    pub since: u32,
    /// Where the quarry was believed to be when the route was planned.
    pub planned_on: (i32, i32),
    pub arrived: bool,
    /// The quarry was in sight last tick.
    pub saw: bool,
}

/// Why a procedure was left.
pub const LEFT_THIRST: u8 = 0;
pub const LEFT_FEAR: u8 = 1;
pub const LEFT_PLACE: u8 = 2;
pub const LEFT_INTENT: u8 = 3;
pub const LEFT_ASLEEP: u8 = 4;
pub const LEFT_NAMES: [&str; 5] = ["thirst", "fear", "another place", "the plan left the mind", "asleep"];

/// For measures (never read by the mind).
#[derive(Clone, Debug, Default, Hash, PartialEq, Eq)]
pub struct Log4 {
    pub entered: u32,
    pub re_entered: u32,
    /// (tick, why).
    pub left: Vec<(u32, u8)>,
    /// Planning calls: (tick, method, fuel, bound, ceiling, cell, coarse steps exposed, stress).
    pub plans: Vec<(u32, u8, i64, i64, i64, i32, u32, i32)>,
    /// Operations the procedures used; ticks they ran; of those, ticks without a think.
    pub ops: u64, pub ticks: u32, pub idle_ticks: u32,
    /// Choices with a role on offer: won by the role, lost to something else.
    pub won: u32, pub lost: u32,
    pub reports: u32,
    /// Fuel spent re-planning every tick (steering).
    pub steer_fuel: u64,
    /// (tick, who) for each breach by a member that became a belief about them.
    pub blamed_breach: Vec<(u32, u8)>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Stage4 {
    /// Plan approaches (`approach`), within reach.
    pub plan_routes: bool,
    /// The comparison, the mind steering every step: re-plan the route every tick. 1: as a shadow
    /// (the cost is paid and counted, the route followed is the procedure's: equal behaviour by
    /// construction); 2: the re-planned route is taken (behaviour may differ). 0: off.
    pub steer: u8,
    pub proc: Option<Proc>,
    /// Reports for the next think: (node, cue).
    pub cues: Vec<(u32, i32)>,
    pub log: Log4,
    /// Round 2, stage 5: the hunting decisions stage 4 left open, settled by principles (hashed
    /// only when on): a waiter expects the driven deer at its post (a plan is a prediction), and a
    /// deer that never comes is a mounting prediction error that makes the plan feel worse.
    pub principled: bool,
}
impl std::hash::Hash for Stage4 {
    fn hash<H: std::hash::Hasher>(&self, h: &mut H) {
        self.plan_routes.hash(h); self.steer.hash(h); self.proc.hash(h); self.cues.hash(h); self.log.hash(h);
        if self.principled { true.hash(h); }
    }
}

/// The quarry within this many cells: a waiter closes in.
pub const CLOSE_IN: i32 = 4;
/// Re-plan (at a think) when the quarry is believed this far from where the route was planned.
pub const REPLAN_MOVED: i32 = 5;
/// (9.9) How strongly a breach by a member links them to "a broken plan" in my mind.
pub const BREACH_BELIEF: i32 = 150;
/// A report's cue on the node the procedure is about.
pub const REPORT_CUE: i32 = 300;

fn cheb(ax: i32, ay: i32, bx: i32, by: i32) -> i32 { (ax - bx).abs().max((ay - by).abs()) }

impl Person {
    fn s4(&self) -> &Stage4 { self.hunter().s4.as_ref().unwrap() }
    fn s4m(&mut self) -> &mut Stage4 { self.hunt.as_mut().unwrap().s4.as_mut().unwrap() }

    /// Turn stage 4 on for this hunter.
    /// The deer is food to a hunter (round 1 valued it as any good thing, so a role weighed little
    /// against the camp: found in the first trace, both arms alike).
    pub fn stage4(&mut self, plan_routes: bool, steer: u8) { self.stage4_with(plan_routes, steer, true, true) }
    /// (Review: the sensitivity runs) `food`: the deer is food; `context`: a running procedure is
    /// injected as context. Both on in every reported arm unless said otherwise.
    pub fn stage4_with(&mut self, plan_routes: bool, steer: u8, food: bool, context: bool) {
        let k = self.hunter().k;
        if food { for n in [k.deer, k.deer_kind] { crate::store::Store::add_tags(&mut self.m.store, n, crate::graph::tag::FOOD); } }
        self.m.procs.no_context = !context;
        self.hunt.as_mut().unwrap().s4 = Some(Box::new(Stage4 { plan_routes, steer, ..Stage4::default() }));
    }

    /// What I believe for planning: the watchers (the quarry, as my mind holds it; or, for an
    /// ambush I know of, the ones lying in wait, where the warning put them), and the things I
    /// believe block a view (my own landmark places whose expectations hold rock, windmill or oak).
    pub fn belief(&self, hp: &Held) -> Belief {
        let mut watchers = vec![];
        match hp.target {
            Target::Deer => { if let Some((x, y)) = self.believed(self.hunter().k.deer) { watchers.push((x, y, 2)); } }
            Target::Person(j) => {
                // The counter-plan: the members of the plan against me, as told, less those in my
                // own plan (the one who warned me).
                if let Some(am) = self.hunter().against_me.as_ref() { for m in am.members.iter().filter(|m| m.0 != self.i && m.0 != hp.by && !hp.members.iter().any(|x| x.0 == m.0)) { watchers.push((m.2, m.3, m.4)); } }
                else if let Some((x, y)) = self.believed(self.pnode[j as usize]) { watchers.push((x, y, 2)); }
            }
        }
        let blockers = self.lex.iter().filter_map(|&(_, n)| {
            let pi = self.m.place_nodes.iter().position(|&p| p == n)?;
            let hides = [Kind::Rock, Kind::Windmill, Kind::Oak].iter().any(|k| self.m.expect[pi][key(k.k(), false)] as i32 >= IGNORE_BELOW);
            hides.then(|| self.place_xy(pi))
        }).collect();
        Belief { watchers, blockers, grid: (self.m.geo.grid_w, self.m.geo.grid_h) }
    }

    fn quarry_believed(&self, hp: &Held) -> (i32, i32) { self.believed(self.target_node(hp.target)).unwrap_or((hp.tgt.0, hp.tgt.1)) }

    /// Where my role leads now (for the offer and the procedure).
    fn role_goal(&self, hp: &Held) -> (i32, i32) {
        if hp.solo || (hp.role == Role::Drive && hp.signal.is_some()) { self.quarry_believed(hp) } else { (hp.at.0, hp.at.1) }
    }

    /// Before a think: offer my role to choice while its plan is the held intent.
    pub fn offer4(&mut self, _s: &Sense) {
        let offer = self.hunter().plan.as_ref().filter(|hp| self.m.held.intent == Some(hp.node)).map(|hp| { let (x, y) = self.role_goal(hp); Offer { node: hp.node, x, y } });
        self.m.procs.offers = offer.into_iter().collect();
        if self.m.procs.offers.is_empty() { self.m.procs.running = None; }
    }

    /// (9.9) Breaches of my predictions of other members become a belief about them: a link from
    /// my node for them to my "broken plan" (which feels bad and links to danger and anger).
    pub fn breach_beliefs(&mut self, new: &[(u32, u32, i32, u8)]) {
        let k = self.hunter().k;
        let Some(hp) = self.hunter().plan.clone() else { return };
        for b in new {
            // (Stage 5) The deer missing from where the plan said it would be: the plan itself is
            // believed to be failing (its node linked to "a broken plan", so it feels worse).
            if self.s4().principled && b.1 == k.deer && b.3 == crate::mind::BREACH_MISSING {
                crate::people::person::strengthen(&mut self.m, hp.node, k.broken, crate::graph::lt::ASSOC, BREACH_BELIEF, None);
                continue;
            }
            let Some(j) = hp.members.iter().map(|m| m.0).chain([hp.by]).find(|&j| j != self.i && self.pnode[j] == b.1) else { continue };
            crate::people::person::strengthen(&mut self.m, self.pnode[j], k.broken, crate::graph::lt::ASSOC, BREACH_BELIEF, None);
            self.s4m().log.blamed_breach.push((b.0, j as u8));
        }
    }

    /// Reports since the last think, as cues.
    pub fn take_reports(&mut self, cues: &mut Vec<(u32, i32)>) { if self.hunter().s4.is_some() { cues.append(&mut self.s4m().cues); } }

    fn leave(&mut self, tick: u32, why: u8) {
        let st = self.s4m();
        if st.proc.take().is_some() { st.log.left.push((tick, why)); }
    }

    /// Plan my approach to `goal` (bounded; within reach or not at all).
    fn plan_route(&mut self, hp: &Held, from: (i32, i32), goal: (i32, i32), tick: u32) -> Vec<(i32, i32)> {
        if !self.s4().plan_routes { return vec![goal]; }
        let b = self.belief(hp);
        let p = approach::plan(from, goal, &b, self.m.mods.stress, self.m.temperament.stress_cut());
        let m = match p.method { Method::Direct => 0, Method::Around => 1, Method::Refused => 2, Method::Failed => 3 };
        let stress = self.m.mods.stress;
        self.s4m().log.plans.push((tick, m, p.fuel, p.bound, p.ceiling, p.cell, p.exposed, stress));
        p.route
    }

    /// After a think: what the body does. A danger response has the body first; then whatever
    /// choice chose. If it chose my role, the role's procedure runs (entered now if it wasn't).
    pub fn act4(&mut self, s: &Sense, a: Action) -> Action {
        let tick = s.tick;
        self.hunt.as_mut().unwrap().last_xy = (s.body.x, s.body.y);
        if s.body.asleep { self.leave(tick, LEFT_ASLEEP); return a; }
        if self.m.held.response.is_some() { self.leave(tick, LEFT_FEAR); return a; }
        // The betrayal's counter-intent (round 1's rule, kept): go to the one I mean to warn.
        if let Some((r, wn, _)) = self.hunter().warn.clone() {
            if self.m.held.intent == Some(wn) && self.hunter().log.warned_at.is_none() {
                let seen_r = self.m.last.percepts.iter().find(|p| p.node == self.pnode[r]).map(|p| (p.x, p.y));
                let (x, y) = seen_r.or(self.believed(self.pnode[r])).unwrap_or((s.body.x, s.body.y));
                return if dist(x, y, s.body.x, s.body.y) <= 1 { Action::Stay } else { Action::WalkTo { x, y } };
            }
        }
        let Some(hp) = self.hunter().plan.clone() else { self.leave(tick, LEFT_INTENT); return a };
        if self.m.held.intent != Some(hp.node) { self.leave(tick, LEFT_INTENT); return a; }
        if self.m.last.contest.is_some() { if self.m.last.option == Some(hp.node) { self.s4m().log.won += 1 } else { self.s4m().log.lost += 1 } }
        if self.m.last.option != Some(hp.node) {
            // Something else won: classify it, for measures.
            let thirsty = s.body.hunger >= 300;
            let to_water = match a {
                Action::Eat { .. } => true,
                Action::WalkTo { x, y } => self.water_things().iter().any(|&(_, pi)| { let (px, py) = self.place_xy(pi); cheb(px, py, x, y) <= 2 }),
                _ => false,
            };
            self.leave(tick, if thirsty && to_water { LEFT_THIRST } else { LEFT_PLACE });
            return a;
        }
        // Enter, or re-plan if the quarry has moved far from where the route was planned.
        let goal = self.role_goal(&hp);
        let doing = if hp.solo { Doing::Stalk } else if hp.role == Role::Wait { Doing::Wait } else { Doing::Drive };
        let fresh = match &self.s4().proc {
            None => true,
            Some(p) => p.node != hp.node || p.doing != doing || (goal != p.goal && dist(goal.0, goal.1, p.planned_on.0, p.planned_on.1) >= REPLAN_MOVED),
        };
        // (Review: a stalker or a driver after the signal whose quarry moved less than
        // `REPLAN_MOVED` kept its old goal, and stood still at it believing the deer 1-4 cells
        // away. The goal always follows the belief; only the costly re-plan waits for a big move.)
        if !fresh {
            let st = self.s4m();
            if let Some(p) = st.proc.as_mut() { if p.goal != goal { p.goal = goal; p.arrived = false; if p.route.len() <= 1 { p.route = vec![goal]; } else { *p.route.last_mut().unwrap() = goal; } } }
        }
        if fresh {
            let had = self.s4().log.left.len() as u32 + self.s4().log.entered;
            let route = self.plan_route(&hp, (s.body.x, s.body.y), goal, tick);
            let st = self.s4m();
            if st.proc.is_none() { st.log.entered += 1; if had > 0 && !st.log.left.is_empty() { st.log.re_entered += 1; } }
            st.proc = Some(Proc { doing, node: hp.node, goal, route, since: tick, planned_on: goal, arrived: false, saw: false });
        }
        self.proc_step(s, &hp, true)
    }

    /// A tick without a think: the running procedure goes on from the senses.
    pub fn proc_idle(&mut self, s: &Sense) -> Option<Action> {
        let st = self.hunter().s4.as_ref()?;
        let p = st.proc.as_ref()?;
        if self.m.procs.running != Some(p.node) { return None; }
        let hp = self.hunter().plan.clone().filter(|hp| hp.node == p.node)?;
        self.hunt.as_mut().unwrap().last_xy = (s.body.x, s.body.y);
        Some(self.proc_step(s, &hp, false))
    }

    /// One tick of the procedure: from the senses (what is in sight now) and my mind's beliefs.
    fn proc_step(&mut self, s: &Sense, hp: &Held, thought: bool) -> Action {
        let (bx, by) = (s.body.x, s.body.y);
        let ent = self.target_entity(hp.target);
        let q = s.seen.iter().find(|e| e.id == ent).map(|e| (e.x, e.y));
        let tick = s.tick;
        let steer = self.s4().steer;
        // Steering every step: the route is planned again every tick.
        if steer > 0 {
            let goal = self.role_goal(hp);
            let f0: i64 = self.s4().log.plans.iter().map(|p| p.2).sum();
            let route = self.plan_route(hp, (bx, by), goal, tick);
            let st = self.s4m();
            let f1: i64 = st.log.plans.iter().map(|p| p.2).sum();
            st.log.steer_fuel += (f1 - f0) as u64;
            st.log.plans.pop();
            if steer == 2 { if let Some(p) = st.proc.as_mut() { p.route = route; p.goal = goal; } }
        }
        let n_seen = s.seen.len() as u64;
        let st = self.s4m();
        st.log.ops += 1 + n_seen; st.log.ticks += 1; if !thought { st.log.idle_ticks += 1; }
        let Some(p) = st.proc.as_mut() else { return Action::Stay };
        // Lost sight of the quarry: report back.
        let lost = p.saw && q.is_none();
        p.saw = q.is_some();
        let mut report = lost;
        let act = 'a: {
            if let Some((x, y)) = q { if cheb(x, y, bx, by) <= super::rules::STRIKE_R { break 'a Action::Snap { entity: ent }; } }
            match p.doing {
                Doing::Wait => { if let Some((x, y)) = q { if cheb(x, y, bx, by) <= CLOSE_IN { break 'a Action::Charge { entity: ent, x, y }; } } }
                Doing::Drive => { if hp.signal.is_some() { if let Some((x, y)) = q { break 'a Action::WalkTo { x, y }; } } }
                Doing::Stalk => { if let Some((x, y)) = q { break 'a Action::WalkTo { x, y }; } }
            }
            // Travel: the next waypoint not yet reached (the goal itself must be reached exactly).
            while let Some(&w) = p.route.first() {
                st.log.ops += 1;
                if (p.route.len() > 1 && cheb(w.0, w.1, bx, by) <= 1) || (w.0, w.1) == (bx, by) { p.route.remove(0); } else { break; }
            }
            match p.route.first() {
                Some(&(x, y)) => Action::WalkTo { x, y },
                None => {
                    if !p.arrived { p.arrived = true; report = true; }
                    Action::Stay
                }
            }
        };
        if let Action::Snap { .. } = act { if hp.target == Target::Deer { self.hunt.as_mut().unwrap().struck = Some(tick); } }
        if report {
            let pn = hp.node;
            let st = self.s4m();
            st.log.reports += 1; st.cues.push((pn, REPORT_CUE));
            self.m.procs.wake = true;
        }
        let _ = DEER_ID;
        act
    }
}
