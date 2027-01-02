//! A roe's life: her mind (`fv_mind_lab`, founded as `fv_wildlife` founds every roe)
//! in a body in the blocks.
//!
//! Her mind ticks every [`BEAT`] world ticks, as in the animals' valley, and thinks
//! about once a minute. It is given what the valley gives it: the patch of ground she
//! is on, in 32 m squares ([`PATCH`]), her hunger, sleepiness and want of sleep, and
//! the best of the grass in sight with what each patch is worth. Here these come from
//! her body and the cells.
//!
//! - **Hunger**: how empty her fat is, damped by a full stomach.
//! - **Grass in sight**: a line from her eyes to each tile's best tuft, [`SIGHT`] cells of
//!   it a tick, nearest first and round again. What she saw counts as in sight until she
//!   looks there again and something is in the way, or she sleeps. Known gap: in a big
//!   world a round takes long (ten minutes in 200 m), and so does finding that out.
//! - **Worth**: what is there by the valley's own sums; and what eating paid, from
//!   what really went down her throat.
//!
//! `Eat` is one choice: her body goes to the patch's best tuft in view and crops, a
//! few mouthfuls a tuft, a step to the next, until her mind, asked again every beat,
//! wants something else.

use crate::grass::{Grass, TILE};
use crate::way::{far, Walk, Way, NEAR};
use crate::Date;
use fv_body::body::{Body, Mode, Outcome, FAT_UJ_PER_UG};
use fv_body::units::{mm_s, Q_PER_UJ};
use fv_body::wild::Posture;
use fv_body::{graze, Act, Bodies};
use fv_core::sim::Sim;
use fv_core::world::World;
use fv_mind_lab::mind::{self as ml, Action, Mind, Seen, Sense, Worth};
use fv_mind_lab::rng::hash;
use fv_mind_lab::store::Runtime;
use fv_wildlife::brain::{self, kind};
use fv_wildlife::species::{ALL, ROE_I};
use fv_wildlife::world::Habitat;

const CELL: i64 = fv_body::units::CELL;
/// World ticks to one of her mind's: 15 s.
pub const BEAT: u64 = 300;
/// A patch of her mind's map, in tiles: 32 m.
pub const PATCH: i64 = brain::PATCH as i64;
/// Cells of a look followed a tick: 5 m.
pub const SIGHT: i64 = 5_000_000 / CELL;
/// Her pace to food or a place, µm a tick: 1 m/s, the valley's.
const WALK: i64 = mm_s(1_000);
/// Mouthfuls at one tuft before a step, least and most \[U\].
const AT_ONE: [i64; 2] = [5, 10];
/// What of her time at a meal her mouth is at work, ‰: the rest is steps and her head
/// going down and up. Food in sight is priced by it, as she gets it. \[measured\]
pub const AT_WORK: i64 = 700;
/// Grass and its worth to her, `species` (`fk` 0).
const GRASS_FK: usize = 0;

/// What her body is doing about what she chose.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Doing {
    /// On her feet, her head up, watching.
    Stand,
    /// Asleep, or awake and resting.
    Lie,
    Walk(Walk),
    /// To the meal, then cropping: where she is going, if she is.
    /// `next`: the tuft she is stepping up to.
    Graze { to: Option<Walk>, patch: [i64; 2], tufts: u32, next: Option<[i64; 3]> },
}

pub struct Roe {
    /// Her body.
    pub id: u64,
    /// Her own seed, and through it the small valley her mind was founded in.
    pub seed: u64,
    pub mind: Mind<Runtime>,
    pub doing: Doing,
    /// What her mind last chose, and why, in its words.
    pub chose: Action,
    /// Her mind's ticks so far.
    pub ticks: u32,
    pub thinks: u32,
    /// When she last saw each tile (`Grass::ix`; none: not in sight), and the next to look at, in rings.
    pub saw: Vec<Option<u64>>,
    pub(crate) look: usize,
    /// The look she is at: which tile, and how far along.
    pub(crate) looking: Option<(usize, crate::Look)>,
    /// Every tile's place from hers, nearest first: always the same for a box.
    pub(crate) rings: Vec<[i64; 2]>,
    /// Dry matter cropped since her mind's last tick, and of the meal now, µg.
    pub(crate) got: i64,
    pub(crate) meal: i64,
    /// All she has cropped, µg.
    pub eaten: i64,
    pub(crate) eating: Option<Seen>,
    pub(crate) sated: bool,
    /// Her mind's ticks awake, for her want of sleep, and when she fell asleep.
    pub(crate) awake: u32,
    pub(crate) slept_from: Option<u32>,
    /// Her last sense, for showing: not saved.
    pub sense: Option<Sense>,
}

/// A valley of the animals' own as big as the box, with one roe in it and her mind: the
/// door every roe comes in by, so she is the game's roe and no other. It never runs.
pub(crate) fn founding(seed: u64, g: &Grass) -> (fv_wildlife::sim::Sim, brain::MindBrain) {
    let mut s = fv_wildlife::sim::Sim::new(seed, g.nx.max(8) as i32, g.ny.max(8) as i32);
    s.place(ROE_I, true, 900, 3_200, 3_200);
    let mut b = brain::MindBrain::new();
    b.adopt(&s);
    (s, b)
}

fn rings(g: &Grass) -> Vec<[i64; 2]> {
    let r = g.nx.max(g.ny);
    let mut rings: Vec<[i64; 2]> = (-r..=r).flat_map(|y| (-r..=r).map(move |x| [x, y])).collect();
    rings.sort_by_key(|t| (t[0] * t[0] + t[1] * t[1], t[1], t[0]));
    rings
}

impl Roe {
    pub fn new(body: u64, seed: u64, g: &Grass) -> Roe {
        let mind = founding(seed, g).1.minds.pop().unwrap().mind;
        Roe { id: body, mind, seed, doing: Doing::Stand, chose: Action::Stay, ticks: 0, thinks: 0, saw: vec![None; g.tiles.len()], look: 0, looking: None, rings: rings(g), got: 0, meal: 0, eaten: 0, eating: None, sated: false, awake: 0, slept_from: None, sense: None }
    }

    pub fn step(&mut self, sim: &mut Sim, bodies: &mut Bodies, done: &[(u64, Outcome)], g: &mut Grass, date: Date, looks: bool) {
        let Some(b) = bodies.list.iter().find(|b| b.id == self.id) else { return };
        let now = sim.world.tick;
        self.count(b);
        if looks && self.slept_from.is_none() { self.look(b, sim, g) }
        // (The first time round she looks about her before she thinks.)
        if now >= BEAT && (now + self.id * 37) % BEAT == 0 {
            let s = self.sense(b, sim, g, date);
            self.think(s);
            self.start(sim, bodies, g);
        }
        self.carry_on(sim, bodies, done, g);
    }

    /// In her first minute here.
    pub(crate) fn new_here(&self) -> bool { self.ticks < 4 }

    /// Her mind's own clock: its ticks, from the day the animals' valley begins at.
    pub(crate) fn time(&self) -> u32 { self.ticks + fv_wildlife::sim::EPOCH }

    /// What she has cropped since the last tick.
    fn count(&mut self, b: &Body) {
        let now = match &b.mode { Mode::Graze(m) => m.dry, _ => 0 };
        if now > self.meal { self.got += now - self.meal; self.eaten += now - self.meal }
        self.meal = now;
    }

    /// A few cells of a look at one tile after another, nearest first and round again.
    fn look(&mut self, b: &Body, sim: &Sim, g: &mut Grass) {
        let w = &sim.world;
        let (i, mut l) = match self.looking.take() {
            Some(l) => l,
            None => {
                let here = [b.pos[0].div_euclid(CELL * TILE), b.pos[1].div_euclid(CELL * TILE)];
                let (r, t) = loop {
                    let r = self.rings[self.look];
                    self.look = (self.look + 1) % self.rings.len();
                    let t = [here[0] + r[0], here[1] + r[1]];
                    if g.inside(t) { break (r, t) }
                };
                let i = g.ix(t);
                // (The one she stands on she sees.)
                if r == [0, 0] { self.saw[i] = Some(w.tick); g.look(w.tick, t); return }
                // (Unread, she looks at its middle; read, at its best tuft.)
                let at = if g.tiles[i].at.is_some() { g.tiles[i].best } else {
                    let (x, y) = ((t[0] * TILE + TILE / 2).min(w.nx as i64 - 1), (t[1] * TILE + TILE / 2).min(w.ny as i64 - 1));
                    [x, y, crate::grass::ground(w, x, y)]
                };
                (i, crate::Look::new(crate::eyes(b), [at[0], at[1], at[2] + 2]))
            }
        };
        match l.on(w, SIGHT) {
            Some(true) => { self.saw[i] = Some(w.tick); g.look(w.tick, [i as i64 % g.nx, i as i64 / g.nx]) }
            Some(false) => self.saw[i] = None,
            None => self.looking = Some((i, l)),
        }
    }

    /// The best tile of patch `p` she has in sight, and what is on it, mg.
    fn best(&self, g: &Grass, p: [i64; 2]) -> Option<(usize, i64)> {
        let mut best: Option<(usize, i64)> = None;
        for y in 0..PATCH { for x in 0..PATCH {
            let t = [p[0] * PATCH + x, p[1] * PATCH + y];
            if !g.inside(t) { continue }
            let i = g.ix(t);
            if g.tiles[i].at.is_some() && self.saw[i].is_some() && best.is_none_or(|b| g.tiles[i].grass > b.1) { best = Some((i, g.tiles[i].grass)) }
        } }
        best
    }

    /// What her body tells her mind.
    fn sense(&self, b: &Body, sim: &Sim, g: &Grass, date: Date) -> Sense {
        let (now, sp) = (sim.world.tick, &ALL[ROE_I as usize]);
        let (doy, second) = date.at(now);
        let here = [b.pos[0].div_euclid(CELL * TILE * PATCH), b.pos[1].div_euclid(CELL * TILE * PATCH)];
        let fat = (b.store / Q_PER_UJ / FAT_UJ_PER_UG as i128) as i64;
        let gut = b.stomach_mass * 1000 / fv_body::drink::stomach_max(b);
        // (Protein isn't counted in the blocks: never short of it. \[gap\])
        let hunger = brain::hunger_felt(ROE_I, fat / 1000 * 1000 / sp.body.fat_max_mg, 0, gut, self.sated);
        let debt = (self.awake as i64 * 1000 / brain::SLEEP_DEBT_FULL as i64).min(1000) as i32;
        let body = ml::Body { x: here[0] as i32, y: here[1] as i32, hunger, pain: b.harm as i32, asleep: false, drowsy: brain::drowsy_at(ROE_I, doy, second / 15), hunger2: 0, rh: [0; 3], debt, lying: false };
        // (Worth a tick of eating `mg` a tile; and a full bite's, for what she got.)
        // (Her table goes by months. Read by the month, grass lost 22 % of its worth at midnight on
        // 1 July and she waited 41 hours for June's. Until `wildlife`'s own tables slide.)
        let worth = |mg: i64| fv_body::food::by_day(doy as u16, |month| brain::food_worth(ROE_I, GRASS_FK, mg, brain::diet_weights(ROE_I, 0)[GRASS_FK], Habitat::Meadow, month));
        let weight = (worth(i64::MAX / 1_000_000) + 999) / 1000;
        let one = brain::RATE_ONE;
        // The patch she is on, and the best four others in sight.
        let mut food: Vec<(i64, i64, Seen)> = Vec::new();
        for py in 0..(g.ny + PATCH - 1) / PATCH { for px in 0..(g.nx + PATCH - 1) / PATCH {
            let Some((t, mg)) = self.best(g, [px, py]) else { continue };
            let d = (px - here[0]).abs().max((py - here[1]).abs());
            let pi = (py * ((g.nx + PATCH - 1) / PATCH) + px) as u32;
            let rate = worth(mg) * AT_WORK / 1000;
            // (The walk to its tuft, in world ticks: none to where she is already eating.)
            let eats_here = matches!(&self.doing, Doing::Graze { patch, .. } if *patch == [px, py]);
            let to = [0, 1].map(|k| g.tiles[t].best[k] * CELL + CELL / 2);
            let walk = if eats_here { 0 } else { far([b.pos[0], b.pos[1]], to) / WALK };
            let stay = brain::STAY_TICKS * BEAT as i64;
            let e = Seen { id: brain::PATCH_BASE + pi * brain::PATCH_STRIDE + GRASS_FK as u32, kind: kind::GRASS.into(), x: px as i32, y: py as i32, approaching: false, available: mg > 0 };
            food.push((if d == 0 { i64::MAX } else { rate / (1 + d) }, rate * stay / (stay + walk), e));
        } }
        food.sort_by_key(|f| (std::cmp::Reverse(f.0), hash(self.seed, f.2.id as u64, 0, 0x0e7)));
        food.truncate(5);
        // (A meal she couldn't get at, or that came to an end, paid nothing: said, so that she
        // can think better of it.)
        let at_it = match self.doing { Doing::Graze { to: None, .. } => true, Doing::Stand => matches!(self.chose, Action::Eat { .. }), _ => false };
        let got = (self.got > 0 || at_it).then(|| weight * (self.got / sp.food.bite_mg).min(1000) * one);
        Sense { tick: self.time(), seed: self.seed, body, seen: food.iter().map(|f| f.2).collect(), cues: vec![], alarms: vec![], smell: vec![], worth: Some(Worth { of: food.iter().map(|f| (f.2.id, f.1 * one)).collect(), got, trip: None }) }
    }

    fn think(&mut self, mut s: Sense) {
        let asleep = matches!(self.chose, Action::Sleep);
        self.awake = if asleep { self.awake.saturating_sub(2) } else { (self.awake + 1).min(brain::SLEEP_DEBT_FULL * 2) };
        let mut night = false;
        match (asleep, self.slept_from) {
            // (Her eyes shut: when she wakes she looks about her anew.)
            (true, None) => { self.slept_from = Some(s.tick); self.saw.fill(None) }
            (false, Some(t)) => { self.slept_from = None; night = s.tick - t >= brain::NIGHT_MIN_TICKS }
            _ => {}
        }
        let due = night || self.mind.due(&s);
        // (Between thinks, only the food she is eating, as the valley gives it.)
        let full = s.clone();
        if !due { let e = self.eating.map(|e| e.id); s.seen.retain(|x| Some(x.id) == e); if let Some(w) = &mut s.worth { w.of.retain(|x| Some(x.0) == e) } }
        if night { self.mind.night(&s); if !self.mind.due(&s) { self.mind.procs.wake = true } }
        self.chose = self.mind.live(&s);
        if !due && s.seen.len() == 1 && self.mind.buffered.last().is_some_and(|b| b.tick == s.tick) { self.mind.buffered.pop(); }
        self.sated = s.body.hunger < ml::EAT_AT;
        if due { self.thinks += 1; self.eating = match self.chose { Action::Eat { entity } => full.seen.iter().find(|e| e.id == entity).copied(), _ => None } }
        self.got = 0;
        self.ticks += 1;
        self.sense = Some(full);
    }

    /// Her body takes up what she chose, unless it is at it already.
    fn start(&mut self, sim: &mut Sim, bodies: &mut Bodies, g: &Grass) {
        let now = sim.world.tick;
        let side = PATCH * TILE * CELL;
        let new = match self.chose {
            Action::WalkTo { x, y } => {
                // A spot of her own in the patch, as the valley picks it.
                let r = hash(self.id, x as u64, y as u64, 0x5c47);
                let o = [r, r >> 20].map(|v| (v % side as u64) as i64 * 8 / 10 + side / 10);
                let goal = [(x as i64 * side + o[0]).clamp(CELL, sim.world.nx as i64 * CELL - CELL), (y as i64 * side + o[1]).clamp(CELL, sim.world.ny as i64 * CELL - CELL)];
                if matches!(&self.doing, Doing::Walk(w) if w.goal == goal) { return }
                Doing::Walk(Walk::to(goal, now))
            }
            Action::Eat { entity } => {
                let (pi, pw) = (((entity - brain::PATCH_BASE) / brain::PATCH_STRIDE) as i64, (g.nx + PATCH - 1) / PATCH);
                let patch = [pi % pw, pi / pw];
                if matches!(&self.doing, Doing::Graze { patch: p, .. } if *p == patch) { return }
                let Some((t, _)) = self.best(g, patch) else { return };
                let b = g.tiles[t].best;
                Doing::Graze { to: Some(Walk::to([b[0] * CELL + CELL / 2, b[1] * CELL + CELL / 2], now)), patch, tufts: 0, next: None }
            }
            // (An animal's `Stay` is rest, as in the animals' valley: a roe lies down to chew.
            // Watching has its own words, `Freeze` and `Hold`.)
            Action::Sleep | Action::Stay => Doing::Lie,
            // (`Freeze` and `Hold`, and flight and the rest: nothing she senses yet can bring them on.)
            _ => Doing::Stand,
        };
        if new == self.doing { return }
        self.doing = new;
        bodies.act(self.id, self.pose().map_or(Act::Stand, Act::Posture), sim);
    }

    /// How she holds herself in what she does; `None` on her feet and free, to walk and to eat.
    fn pose(&self) -> Option<Posture> {
        match self.doing { Doing::Lie => Some(Posture::Bedded), Doing::Stand => Some(Posture::Alert), _ => None }
    }

    /// The next leg, or the next tuft, when the last has ended.
    fn carry_on(&mut self, sim: &mut Sim, bodies: &mut Bodies, done: &[(u64, Outcome)], g: &Grass) {
        let _ = (done, g);
        let Some(b) = bodies.list.iter().find(|b| b.id == self.id) else { return };
        let held = match &b.mode { Mode::Posture(p) => Some(p.posture), Mode::Stand if b.vel == [0; 3] => None, _ => return };
        // (Her body may refuse an order when it is given: with her mouth in the grass it takes
        // none to lie down or look up, and in a faint none to get up. So she asks till it is so.)
        if held != self.pose() { bodies.act(self.id, self.pose().map_or(Act::Stand, Act::Posture), sim); return }
        let now = sim.world.tick;
        match &mut self.doing {
            Doing::Walk(w) | Doing::Graze { to: Some(w), .. } => match w.next(b, &sim.world, now) {
                Way::Go(goal) => { bodies.act(self.id, Act::WalkTo { goal, speed: WALK }, sim); }
                Way::Looking => {}
                Way::Arrived | Way::Stuck => match &mut self.doing { Doing::Graze { to, .. } => *to = None, d => *d = Doing::Stand },
            },
            Doing::Graze { to, tufts, next, .. } => {
                // (The one she stepped up to, if it is still there; and another if her body can't
                // crop the one she tried, but not for ever.)
                let mut at_it = next.take().filter(|c| graze::leaf(sim, *c) > 0 && near_mouth(b, *c)).map(|c| (c, None));
                for k in 0..TRIES {
                    let r = hash(self.seed, self.id, now, 0x7af7 + k);
                    let Some(b) = bodies.list.iter().find(|b| b.id == self.id) else { return };
                    match at_it.take().or_else(|| tuft(b, sim, r)) {
                        Some((c, None)) => {
                            let n = AT_ONE[0] + (r >> 8) as i64 % (AT_ONE[1] - AT_ONE[0] + 1);
                            let act = Act::Graze { cell: c, dry: n * graze::mouthful(b) };
                            if bodies.act(self.id, act, sim) != Some(Outcome::Refused) { *tufts += 1; return }
                        }
                        Some((c, Some(step))) => { *to = Some(Walk::to(step, now)); *next = Some(c); return }
                        None => break,
                    }
                }
                self.doing = Doing::Stand;
            }
            Doing::Lie | Doing::Stand => {}
        }
    }
}

/// Tufts she tries in a tick before the meal is over, when her body can't crop them.
const TRIES: u64 = 8;
/// How far ahead of her feet her mouth comes down, µm.
const MOUTH: i64 = 800_000;

/// Whether a cell is where her mouth comes down, give or take a step.
fn near_mouth(b: &Body, c: [i64; 3]) -> bool { far([b.pos[0], b.pos[1]], [c[0] * CELL + CELL / 2, c[1] * CELL + CELL / 2]) <= MOUTH + NEAR + CELL }

/// The next tuft to crop: the fullest close to where her mouth would come down after a
/// step or two, ahead rather than behind; and the step to take first, if it isn't in
/// reach from here.
fn tuft(b: &Body, sim: &Sim, r: u64) -> Option<([i64; 3], Option<[i64; 2]>)> {
    let w = &sim.world;
    let f = b.facing;
    let n = far([0, 0], f).max(1);
    // (A little to one side or the other each time, as grazers go.)
    let side = (r % 801) as i64 - 400;
    let way = [(f[0] * 1000 - f[1] * side) / n, (f[1] * 1000 + f[0] * side) / n];
    let fz = b.feet_cell()[2];
    let mut best: Option<(i64, [i64; 3])> = None;
    for dist in [MOUTH + 500_000, MOUTH + 900_000, MOUTH] {
        let at = [0, 1].map(|k| (b.pos[k] + way[k] * dist / 1000).div_euclid(CELL));
        for dy in -3..=3 { for dx in -3..=3 { for z in fz - 3..=fz + 4 {
            let c = [at[0] + dx, at[1] + dy, z];
            let there = graze::leaf(sim, c);
            if there > 8 * graze::mouthful(b) && approach(b, w, c).is_some() && best.is_none_or(|b| there - (dx * dx + dy * dy) * 50_000 > b.0) { best = Some((there - (dx * dx + dy * dy) * 50_000, c)) }
        } } }
        if best.is_some() { break }
    }
    let (_, c) = best.or_else(|| {
        // Nothing good ahead: whatever there is within two metres, nearest first.
        let (x, y) = (b.pos[0].div_euclid(CELL), b.pos[1].div_euclid(CELL));
        let m = 2_000_000 / CELL;
        (-m..=m).flat_map(|dy| (-m..=m).map(move |dx| (dx, dy))).filter(|d| d.0 * d.0 + d.1 * d.1 <= m * m).flat_map(|(dx, dy)| (fz - 3..=fz + 4).map(move |z| (-(dx * dx + dy * dy), [x + dx, y + dy, z]))).filter(|c| graze::leaf(sim, c.1) > 2 * graze::mouthful(b) && approach(b, w, c.1).is_some()).max()
    })?;
    Some((c, approach(b, w, c)?))
}

/// How she gets her mouth to a cell: from where she stands (`Some(None)`), by a step to
/// there first, or not at all (she would have to stand outside the world).
fn approach(b: &Body, w: &World, c: [i64; 3]) -> Option<Option<[i64; 2]>> {
    let p = [c[0] * CELL + CELL / 2, c[1] * CELL + CELL / 2];
    let d = far([b.pos[0], b.pos[1]], p);
    if (MOUTH - 200_000..=MOUTH + 200_000).contains(&d) || d < CELL { return Some(None) }
    let step = [0, 1].map(|k| p[k] + ((b.pos[k] - p[k]) as i128 * MOUTH as i128 / d as i128) as i64);
    if far(step, [b.pos[0], b.pos[1]]) <= NEAR { return Some(None) }
    let inside = step[0] >= CELL && step[1] >= CELL && step[0] < (w.nx as i64 - 1) * CELL && step[1] < (w.ny as i64 - 1) * CELL;
    inside.then_some(Some(step))
}

#[cfg(test)]
mod tests {
    use super::*;
    use fv_body::body::Build;

    /// Grass by the world's side that she would have to stand outside to crop isn't for her:
    /// she once asked her body for it every tick, was refused, and starved.
    #[test]
    fn she_looks_for_no_tuft_she_would_stand_outside_the_world_for() {
        let w = World::new(40, 40, 32, 1, fv_core::units::Temperature(288_150));
        let mut bodies = Bodies::default();
        let id = bodies.place(20, 6, 1, Build::DEER, &w);
        let b = bodies.list.iter_mut().find(|b| b.id == id).unwrap();
        let (x, y) = (b.pos[0].div_euclid(CELL), b.pos[1].div_euclid(CELL));
        // (Too near to crop without a step back, over the edge; the same the other way is well.)
        assert_eq!(approach(b, &w, [x, y + 2, 1]), None);
        assert!(matches!(approach(b, &w, [x + 2, y, 1]), Some(Some(_))));
        assert_eq!(approach(b, &w, [x + 8, y, 1]), Some(None));
    }
}
