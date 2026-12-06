//! Habits S3, stage A (decision 12.8): **passive rhythms.** The world and the body just change;
//! no habit is written for any of them. This is the world sim's business, and a person's body
//! senses its own levels (as it senses hunger and thirst). With `World::rhythms` off (every
//! earlier stage and pin) nothing here runs and nothing is hashed.
//!
//! What changes, every tick (all integers, 0..1000):
//! - **Cold after dark.** While the light is below `DIM` (evening, night and early dawn), a body
//!   cools by `COLD_RATE` a tick, unless it is in shelter (within `SHELTER_R` cells of a hut), where
//!   it warms by `SHELTER_WARM`. In daylight it warms by `SUN_WARM`.
//! - **Social need.** A body with no one awake within `COMPANY_R` cells grows lonelier by
//!   `LONELY_RATE` a tick; with company it eases by `COMPANY_EASE`.
//! - **Dirt.** Walking dirties a body by `DIRT_STEP` a cell, eating berries by `DIRT_MEAL`; standing
//!   at water (within a cell) cleans it by `WASH_RATE` a tick.
//! - **Fruit ripening on a cycle.** Each bush ripens during one window of the day (`RIPE_LEN`
//!   ticks from its seeded start, one of `RIPE_STARTS`): only then does it regrow, `RIPE_SPEED`
//!   times as fast as before; outside it, its fruit drops by a serving every `DROP_EVERY` ticks.
//! - (Already in the world before this stage: the light's day and night, hunger and thirst
//!   rising, sleepiness rising from dusk with sleep pressure from the day's backlog.)
//!
//! **Warmth for a person fades without contact** (in the person's own memory, `Person::night`):
//! each night, towards each person not seen that day, the baseline of warmth loses
//! `WARMTH_FADE` per mille of its distance to a floor (half the founding warmth; a cool or hostile
//! baseline doesn't fade).
//!
//! Every number here is hand-written and listed in the stage note.

use super::world::{d2, Kind, World};
use crate::store::Store;
use crate::rng::hash;

pub const DIM: i32 = super::world::DIM;
pub const COLD_RATE: i32 = 8;
pub const SUN_WARM: i32 = 15;
pub const SHELTER_WARM: i32 = 40;
pub const SHELTER_R: i32 = 4;
pub const COMPANY_R: i32 = 3;
pub const LONELY_RATE: i32 = 5;
pub const COMPANY_EASE: i32 = 15;
pub const DIRT_STEP: i32 = 4;
pub const DIRT_MEAL: i32 = 30;
pub const WASH_RATE: i32 = 40;
/// A bush's ripening window starts at one of these ticks of the day, and lasts `RIPE_LEN`.
pub const RIPE_STARTS: [u32; 3] = [10, 90, 170];
pub const RIPE_LEN: u32 = 110;
/// Inside its window a bush regrows this many times as fast as its rate (so a day's fruit is
/// about what it was without the cycle).
pub const RIPE_SPEED: u32 = 3;
pub const DROP_EVERY: u32 = 50;
/// Warmth's baseline loses this much (per mille of its distance to the floor) a night without contact.
pub const WARMTH_FADE: i32 = 50;

/// The rhythms' state: each person's cold, social need and dirt, and each bush's ripening window.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Rhythms {
    pub cold: Vec<i32>,
    pub lonely: Vec<i32>,
    pub dirty: Vec<i32>,
    /// (bush world id, first tick of the day it ripens).
    pub ripe: Vec<(u32, u32)>,
    /// Habits stage D (12.19, seeds on): each body's cooling, loneliness and dirt rates, per mille
    /// of `COLD_RATE`, `LONELY_RATE`, `DIRT_STEP`. Empty: everyone's are those.
    pub rate: Vec<[i32; 3]>,
}
// Hashed as the derive did; stage D's rates only when set (so earlier pins stand).
impl std::hash::Hash for Rhythms {
    fn hash<H: std::hash::Hasher>(&self, h: &mut H) {
        self.cold.hash(h); self.lonely.hash(h); self.dirty.hash(h); self.ripe.hash(h);
        if !self.rate.is_empty() { self.rate.hash(h); }
    }
}

impl Rhythms {
    /// Seeded: everyone starts warm, in company and clean; bushes get their windows.
    pub fn new(seed: u64, people: usize, bushes: &[u32]) -> Rhythms {
        let ripe = bushes.iter().map(|&b| (b, RIPE_STARTS[(hash(seed, b as u64, 0, 0x81be) % RIPE_STARTS.len() as u64) as usize])).collect();
        Rhythms { cold: vec![0; people], lonely: vec![0; people], dirty: vec![0; people], ripe, rate: vec![] }
    }
    /// Is this bush in its ripening window at this tick of the day?
    pub fn ripening(&self, id: u32, tick: u32) -> bool {
        let t = tick % super::scenarios::DAY;
        self.ripe.iter().find(|b| b.0 == id).is_none_or(|b| t >= b.1 && t < b.1 + RIPE_LEN)
    }
    /// The body's levels for person `i`: (cold, lonely, dirty).
    pub fn body(&self, i: usize) -> [i32; 3] { [self.cold.get(i).copied().unwrap_or(0), self.lonely.get(i).copied().unwrap_or(0), self.dirty.get(i).copied().unwrap_or(0)] }
}

/// After the people have acted (moved, eaten) on a tick: the bodies' rhythms. `meals0`: each
/// person's meals before the tick. Called from `World::post_step_full` when rhythms are on.
pub fn step(w: &mut World, meals0: &[u32]) {
    let Some(mut r) = w.rhythms.take() else { return };
    let n = w.people.len();
    if r.cold.len() < n { r.cold.resize(n, 0); r.lonely.resize(n, 0); r.dirty.resize(n, 0); }
    let light = w.light();
    let dark = light.level < DIM;
    let huts: Vec<(i32, i32)> = w.things.iter().filter(|t| t.alive && t.kind == Kind::Hut).map(|t| (t.x, t.y)).collect();
    let waters: Vec<(i32, i32)> = w.things.iter().filter(|t| t.alive && t.kind == Kind::Water).map(|t| (t.x, t.y)).collect();
    let meals: Vec<u32> = w.village.as_ref().map_or(vec![], |v| v.meals.clone());
    for i in 0..n {
        let p = &w.people[i];
        if p.away { continue; }
        let rt = r.rate.get(i).copied().unwrap_or([1000; 3]);
        let rate = |base: i32, k: usize| base * rt[k] / 1000;
        let sheltered = huts.iter().any(|&(x, y)| d2(x, y, p.x, p.y) <= SHELTER_R * SHELTER_R);
        let c = &mut r.cold[i];
        *c = if dark { if sheltered { *c - SHELTER_WARM } else { *c + rate(COLD_RATE, 0) } } else if sheltered { *c - SHELTER_WARM } else { *c - SUN_WARM };
        *c = (*c).clamp(0, 1000);
        let company = (0..n).any(|j| j != i && !w.people[j].away && !w.people[j].asleep && d2(w.people[j].x, w.people[j].y, p.x, p.y) <= COMPANY_R * COMPANY_R);
        let l = &mut r.lonely[i];
        *l = (if company { *l - COMPANY_EASE } else { *l + rate(LONELY_RATE, 1) }).clamp(0, 1000);
        let walked = (p.x - p.px).abs().max((p.y - p.py).abs());
        let ate = meals.get(i).zip(meals0.get(i)).is_some_and(|(a, b)| a > b);
        let at_water = waters.iter().any(|&(x, y)| (x - p.x).abs().max((y - p.y).abs()) <= 1);
        let d = &mut r.dirty[i];
        *d += rate(DIRT_STEP, 2) * walked + if ate { DIRT_MEAL } else { 0 };
        if at_water { *d -= WASH_RATE; }
        *d = (*d).clamp(0, 1000);
    }
    // Fruit: outside its window a bush drops a serving every `DROP_EVERY` ticks (the world's own
    // regrowth, in `post_step_full`, runs only inside the window).
    let tick = w.tick;
    if let Some(v) = w.village.as_mut() {
        for b in v.bushes.iter_mut() {
            if !r.ripening(b.id, tick) && tick % DROP_EVERY == 0 { b.servings = (b.servings - 1).max(0); }
        }
    }
    w.rhythms = Some(r);
}

// ------------------------------------------------- stage C (12.14): consequences others perceive

/// Others smell a body this dirty within this many cells (a sense, `World::smell_of`).
pub const SMELL_AT: i32 = 300;
pub const SMELL_R: i32 = 2;
/// Evidence about a person's warmth (thousandths of an event, as `person::EV_*`): smelling them
/// (bad, at most once a day a pair); sitting at the evening fire together (good, once an evening a
/// pair); missing from the fire when they have usually been there (bad, once a night).
pub const EV_SMELL: i32 = 300;
pub const EV_FIRE: i32 = 300;
pub const EV_MISSED: i32 = 300;
/// "At the fire": within this many cells of my own camp place, in the evening or after dark.
pub const FIRE_R: i32 = SHELTER_R;
/// Someone seen at the fire with me on at least this many evenings is missed when absent.
pub const USUAL_AT: u16 = 2;

/// Stage C: what this person has noticed of others' dirt and presence (`S5Config::consequences`).
#[derive(Clone, Debug, Default, Hash, PartialEq, Eq)]
pub struct Cons {
    pub smelt_today: Vec<bool>,
    pub fire_tonight: Vec<bool>,
    pub fire_evenings: Vec<u16>,
    pub at_fire_tonight: bool,
    /// Measures (hashed with the rest: they are counts of what happened to this mind).
    pub smelt: u32, pub met_at_fire: u32, pub missed: u32,
}

impl super::person::Person {
    /// After a think (stage C): what my senses tell me of others' dirt and of who is at the fire.
    pub fn rh_consequences(&mut self, s: &crate::mind::Sense, w: &World) {
        let n = self.pnode.len();
        // (Stage D, 12.19) my own seeds for how much smell and the fire move me.
        let (ev_smell, ev_fire) = self.s5.as_ref().and_then(|x| x.seeds.as_ref()).map_or((EV_SMELL, EV_FIRE), |sd| (EV_SMELL * sd.smell / 1000, EV_FIRE * sd.fire / 1000));
        let Some(c) = self.s5.as_mut().and_then(|x| x.cons.as_mut()) else { return };
        if c.smelt_today.len() < n { c.smelt_today.resize(n, false); c.fire_tonight.resize(n, false); c.fire_evenings.resize(n, 0); }
        // Smell: someone dirty close by; warmth towards them falls a little (once a day).
        let mut bad: Vec<(usize, i32)> = vec![];
        for &(id, _) in &s.smell {
            let Some(j) = super::world::person_of(id, n).filter(|&j| j != self.i) else { continue };
            if !c.smelt_today[j] { c.smelt_today[j] = true; c.smelt += 1; bad.push((j, ev_smell)); }
        }
        // The evening fire: I am at my camp in the evening or after dark, and so are they.
        let tod = self.sensed_tod(w);
        let mut good: Vec<usize> = vec![];
        // (Review C, L7: a dozer meets no one, and isn't met.)
        let dozing = |j: usize| w.dozing.get(j).copied().unwrap_or(false);
        if (tod == super::api::EVENING || tod == super::api::NIGHT_TOD) && !dozing(self.i) && !matches!(self.m.last.action, Some(crate::mind::Action::Sleep)) {
            let camp = self.lex.iter().find(|l| l.0 == super::world::CAMP).and_then(|l| self.m.store.anchor(l.1)).map(|a| a.xy());
            if let Some((cx, cy)) = camp {
                if d2(s.body.x, s.body.y, cx, cy) <= FIRE_R * FIRE_R {
                    let c = self.s5.as_mut().unwrap().cons.as_mut().unwrap();
                    c.at_fire_tonight = true;
                    for p in self.m.last.percepts.iter().filter(|p| self.m.last.now(p)) {
                        let Some(j) = (0..n).find(|&j| j != self.i && self.pnode[j] == p.node) else { continue };
                        if d2(p.x, p.y, cx, cy) <= FIRE_R * FIRE_R && !dozing(j) && !c.fire_tonight[j] { c.fire_tonight[j] = true; c.met_at_fire += 1; good.push(j); }
                    }
                }
            }
        }
        for (j, ev) in bad { if let Some(e) = self.s5.as_mut().and_then(|x| x.ev_about.get_mut(j)) { e[2] += ev as i64; } self.feel_evidence(j, 0, 0, 0, ev); }
        for j in good { if let Some(e) = self.s5.as_mut().and_then(|x| x.ev_about.get_mut(j)) { e[0] += ev_fire as i64; } self.feel_evidence(j, 0, 0, ev_fire, 0); }
    }
    /// A night (stage C): if I was at the fire, those who usually are and weren't are missed.
    pub fn rh_cons_night(&mut self) {
        let Some(c) = self.s5.as_mut().and_then(|x| x.cons.as_mut()) else { return };
        // (Stage D, 12.19) the seeds drift with tonight's fire and today's smells.
        let (fire_with, smelt) = (c.at_fire_tonight.then(|| c.fire_tonight.iter().any(|&x| x)), c.smelt_today.iter().any(|&x| x));
        if let Some(sd) = self.s5.as_mut().unwrap().seeds.as_mut() { sd.night(fire_with, smelt); }
        let c = self.s5.as_mut().unwrap().cons.as_mut().unwrap();
        let mut missed = vec![];
        for j in 0..c.fire_tonight.len() {
            if c.fire_tonight[j] { c.fire_evenings[j] = c.fire_evenings[j].saturating_add(1); }
            else if c.at_fire_tonight && c.fire_evenings[j] >= USUAL_AT { missed.push(j); c.missed += 1; }
            c.fire_tonight[j] = false; c.smelt_today[j] = false;
        }
        c.at_fire_tonight = false;
        for j in missed { if j != self.i { if let Some(e) = self.s5.as_mut().and_then(|x| x.ev_about.get_mut(j)) { e[1] += EV_MISSED as i64; } self.feel_evidence(j, 0, 0, 0, EV_MISSED); } }
    }
}
