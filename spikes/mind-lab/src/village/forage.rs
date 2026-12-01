//! Round 3 (11.2 A): **does a hungry person go to fruit it can see?** A measure only: it reads the
//! world and the minds from outside, and changes nothing.
//!
//! An **episode** starts on a tick when a person is awake, hungry (`HUNGRY`, the year's measure)
//! and a bush bearing fruit is in sight (within `SIGHT`), and was not so on the tick before. It is
//! followed for `WINDOW` ticks. Its outcome: did the person eat in that time, come within a cell of
//! a bush with fruit (where a body can eat), or get closer to one than at the start?
//!
//! **What the mind did** is read on the episode's first tick from the mind's own last think: the
//! action it chose and, for a walk or a stay, what its own map holds at that place (water, a bush,
//! the hut, nothing). Also read then: is the bush in sight at a learnt place of the mind's own
//! (within its place radius), is food (or that bush's node) on the mind (in the workspace), is it
//! thirsty too.

use crate::graph::tag;
use crate::mind::{key, Action, IGNORE_BELOW};
use crate::people::person::Person;
use crate::people::sim::Valley;
use crate::people::world::{d2, Kind, SIGHT};
use crate::store::Store;
use crate::think::Form;

pub const HUNGRY: i32 = 800;
pub const WINDOW: u32 = 60;
/// Thirsty, for the "thirsty too" column (the year's hunger line, for water).
pub const THIRSTY: i32 = 800;

/// What a mind chose on the episode's first tick.
pub const CHOICES: [&str; 14] = ["eat", "walk: water", "walk: bush", "walk: hut", "walk: other place", "stay: water", "stay: bush", "stay: hut", "stay: other / none", "sleep", "danger", "procedure / other", "walk: to fruit I see", "walk: to water I see"];

#[derive(Clone, Debug)]
struct Open { here: bool, start: u32, meals0: u32, d0: i32, dmin: i32, reached: bool, choice: usize, at_place: bool, food_on_mind: bool, thirsty: bool }

/// Totals over all episodes: by first choice, (episodes, ate, reached, got closer); and by
/// condition (bush at one of my places / not; food on my mind / not; thirsty / not), (episodes,
/// ate). Plus the distance at the start (sum, for a mean).
#[derive(Clone, Debug, Default)]
pub struct Forage {
    pub by_choice: [[u64; 5]; 14],
    /// The bush in sight is near (within the place radius of) the very place the person stands at,
    /// so a sight of it pulls that place: yes / no, (episodes, ate).
    pub here: [[u64; 2]; 2],
    pub at_place: [[u64; 2]; 2],
    pub on_mind: [[u64; 2]; 2],
    pub thirsty: [[u64; 2]; 2],
    pub episodes: u64, pub ate: u64, pub reached: u64, pub closer: u64, pub d0_sum: u64,
    /// Waking hungry person-ticks with fruit in sight, and of them with food on the mind.
    pub hungry_fruit_ticks: u64, pub hungry_fruit_on_mind: u64,
    open: Vec<Option<Open>>,
    prev: Vec<bool>,
    /// The bushes bearing fruit, and where each person stood, at the start of the tick (what the
    /// minds sensed when they chose).
    fruit: Vec<(i32, i32)>,
    at: Vec<(i32, i32)>,
    meals: Vec<u32>,
    /// (Review) hunger and sleep at the start of the tick too: read after it, whoever ate on the
    /// first tick had already dropped below `HUNGRY` and never started an episode.
    hunger: Vec<i32>,
    awake: Vec<bool>,
}

fn held(p: &Person, pi: usize) -> usize {
    let ex = &p.m.expect[pi];
    let k = [Kind::Water, Kind::Berry, Kind::Hut].iter().enumerate().map(|(q, k)| (ex.get(key(k.k(), false)).copied().unwrap_or(0) as i32, q)).filter(|x| x.0 >= IGNORE_BELOW).max();
    k.map_or(3, |x| x.1)
}

/// The class (`CHOICES`) of what this mind chose at its last think.
pub fn choice(p: &Person, x: i32, y: i32) -> usize {
    let m = &p.m;
    let why = &m.last.why;
    if m.held.response.is_some() || why.starts_with("danger") || why.starts_with("still fleeing") || why.starts_with("anger") { return 10; }
    if why.starts_with("procedure") { return 11; }
    if let Some(rest) = why.strip_prefix("go to what I see, ") {
        // (Review: a sight option can be water too, which is edible and always available.)
        let id: u32 = rest.split(' ').next().and_then(|x| x.parse().ok()).unwrap_or(0);
        let k = id % super::year::VID;
        return if k == crate::people::world::STREAM || k == crate::people::world::SPRING { 13 } else { 12 };
    }
    match m.last.action {
        Some(Action::Eat { .. }) => 0,
        Some(Action::Sleep) => 9,
        Some(Action::WalkTo { x: gx, y: gy }) => {
            let pi = m.place_nodes.iter().position(|&pn| m.store.anchor(pn).is_some_and(|a| a.xy() == (gx, gy)));
            match pi { Some(pi) => 1 + held(p, pi), None => 4 }
        }
        Some(Action::Stay) | None => {
            let pi = m.place_index_at(x, y);
            match pi { Some(pi) => match held(p, pi) { 3 => 8, h => 5 + h }, None => 8 }
        }
        _ => 11,
    }
}

impl Forage {
    pub fn new(n: usize) -> Forage { Forage { open: vec![None; n], prev: vec![false; n], ..Forage::default() } }
    /// Before a tick of the valley: what is there to be sensed.
    pub fn before(&mut self, v: &Valley) {
        let w = &v.w;
        self.fruit = w.things.iter().filter(|t| t.alive && t.kind == Kind::Berry && w.servings(t.id) > 0).map(|t| (t.x, t.y)).collect();
        self.at = w.people.iter().map(|q| (q.x, q.y)).collect();
        self.meals = w.village.as_ref().map_or(vec![], |v| v.meals.clone());
        self.hunger = w.village.as_ref().map_or(vec![], |v| v.hunger.clone());
        self.awake = w.people.iter().map(|q| !q.asleep && !q.away).collect();
    }
    /// After a tick of the valley (`before` was called before it): episodes start from what was
    /// sensed, and the mind's choice is the one it made on that tick.
    pub fn tick(&mut self, v: &Valley) {
        let w = &v.w;
        let Some(vs) = w.village.as_ref() else { return };
        let fruit = std::mem::take(&mut self.fruit);
        for i in 0..v.folk.len() {
            let q = &w.people[i];
            let (qx, qy) = self.at.get(i).copied().unwrap_or((q.x, q.y));
            let p = &v.folk[i];
            let near = fruit.iter().map(|&(x, y)| (x - qx).abs().max((y - qy).abs())).min().unwrap_or(i32::MAX);
            // Close an open episode, or follow it.
            if let Some(o) = self.open[i].as_mut() {
                o.dmin = o.dmin.min(near);
                if near <= 1 { o.reached = true; }
                if w.tick + 1 >= o.start + WINDOW {
                    let o = self.open[i].take().unwrap();
                    let ate = vs.meals[i] > o.meals0;
                    let closer = o.dmin < o.d0;
                    self.episodes += 1; self.ate += ate as u64; self.reached += o.reached as u64; self.closer += closer as u64; self.d0_sum += o.d0 as u64;
                    let c = &mut self.by_choice[o.choice]; c[0] += 1; c[1] += ate as u64; c[2] += o.reached as u64; c[3] += closer as u64; c[4] += o.d0 as u64;
                    for (t, on) in [(&mut self.at_place, o.at_place), (&mut self.on_mind, o.food_on_mind), (&mut self.thirsty, o.thirsty), (&mut self.here, o.here)] { t[on as usize][0] += 1; t[on as usize][1] += ate as u64; }
                }
            }
            let awake = self.awake.get(i).copied().unwrap_or(!q.asleep && !q.away);
            let hungry = awake && self.hunger.get(i).copied().unwrap_or(vs.hunger[i]) >= HUNGRY;
            let in_sight = fruit.iter().any(|&(x, y)| d2(x, y, qx, qy) <= SIGHT * SIGHT);
            let now = hungry && in_sight;
            let food_on_mind = p.m.last.ws.iter().any(|&n| n == p.ids.food || (p.m.store.tags(n) & tag::FOOD != 0 && p.m.entity_nodes.iter().zip(&p.m.entity_kinds).any(|(e, &k)| e.1 == n && k == Kind::Berry.k())));
            if now { self.hungry_fruit_ticks += 1; self.hungry_fruit_on_mind += food_on_mind as u64; }
            if now && !self.prev[i] && self.open[i].is_none() {
                // The nearest bush with fruit, and whether it is at a place of this mind's own.
                let (bx, by) = fruit.iter().copied().min_by_key(|&(x, y)| ((x - qx).abs().max((y - qy).abs()), x, y)).unwrap();
                let bp = p.m.place_index_at(bx, by);
                let at_place = bp.is_some();
                let here = bp.is_some() && bp == p.m.place_index_at(qx, qy);
                self.open[i] = Some(Open { here, start: w.tick, meals0: self.meals.get(i).copied().unwrap_or(vs.meals[i]), d0: near, dmin: near, reached: near <= 1, choice: choice(p, qx, qy), at_place, food_on_mind, thirsty: q.thirst >= THIRSTY });
            }
            self.prev[i] = now;
        }
    }
    pub fn report(&self) -> String {
        let pc = |a: u64, b: u64| if b == 0 { "-".to_string() } else { format!("{:.1}%", a as f64 * 100.0 / b as f64) };
        let mut s = format!("episodes {} (mean distance at start {:.1} cells): ate within {} ticks {}, reached a bush {}, got closer {}\n",
            self.episodes, self.d0_sum as f64 / self.episodes.max(1) as f64, WINDOW, pc(self.ate, self.episodes), pc(self.reached, self.episodes), pc(self.closer, self.episodes));
        s += &format!("hungry with fruit in sight: food on the mind in {} of person-ticks\n", pc(self.hungry_fruit_on_mind, self.hungry_fruit_ticks));
        s += "first choice | episodes | share | ate | reached | closer | cells away at start\n";
        for (k, c) in self.by_choice.iter().enumerate() { if c[0] > 0 { s += &format!("{} | {} | {} | {} | {} | {} | {:.1}\n", CHOICES[k], c[0], pc(c[0], self.episodes), pc(c[1], c[0]), pc(c[2], c[0]), pc(c[3], c[0]), c[4] as f64 / c[0] as f64); } }
        for (name, t) in [("bush at a place of mine", &self.at_place), ("food on my mind", &self.on_mind), ("thirsty too", &self.thirsty), ("bush near the place I stand at", &self.here)] {
            s += &format!("{name}: yes {} episodes, ate {}; no {} episodes, ate {}\n", t[1][0], pc(t[1][1], t[1][0]), t[0][0], pc(t[0][1], t[0][0]));
        }
        s
    }
    /// Episodes by first choice, as CSV rows (`prefix` first).
    pub fn csv(&self, prefix: &str) -> String {
        let mut s = String::new();
        for (k, c) in self.by_choice.iter().enumerate() { s += &format!("{prefix},{},{},{},{},{},{}\n", CHOICES[k], c[0], c[1], c[2], c[3], c[4]); }
        s
    }
}
